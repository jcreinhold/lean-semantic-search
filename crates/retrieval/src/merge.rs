//! The one rule that merges lexical search hits with semantic hits.
//!
//! A host that answers one goal with both a lexical declaration search (by
//! name, conclusion head or required constants) and semantic retrieval merges
//! the two with [`merge_hits`]. The rule reads only the order each source
//! already gives and how each lexical name matched. It computes no score.

use std::collections::HashMap;

/// How a lexical hit's full name matched the name its search asked for.
///
/// A lexical search returns its rows in this order: exact matches, then
/// prefix matches, then substring matches.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum NameMatch {
    /// The full name is the searched name.
    Exact,
    /// The full name starts with the searched name.
    Prefix,
    /// The full name contains the searched name after its start.
    Substring,
}

/// One row of a lexical declaration search, as [`merge_hits`] reads it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LexicalHit {
    /// The declaration's full Lean name.
    pub name: String,
    /// How the name matched, or `None` when the search asked for no name and
    /// matched on the conclusion head or required constants alone.
    pub name_match: Option<NameMatch>,
}

/// One declaration in the merged order, with the inputs that found it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MergedHit {
    /// The declaration's full Lean name.
    pub name: String,
    /// Where this name sits in the semantic input, when retrieval found it.
    pub semantic: Option<usize>,
    /// Where this name sits in the lexical input, in ascending order.
    pub lexical: Vec<usize>,
}

/// Merge lexical search hits and semantic hits into one order, one entry per
/// declaration.
///
/// `lexical` holds the rows of the caller's lexical searches: each search's
/// rows in the order the search returned them, and the searches in the order
/// the caller trusts them. `semantic` holds the full names of retrieval's
/// candidates in rank order. Both name declarations of one Lean environment,
/// where a full name is unique, so the merge matches hits by name.
///
/// The merged order has three parts:
///
/// 1. lexical hits whose name matched exactly, in input order, since an exact
///    match is the declaration the caller named;
/// 2. semantic hits in rank order, since retrieval compares elaborated
///    statements and is the only source here that orders hits by meaning;
/// 3. the other lexical hits, in input order. The merge does not regroup them
///    by how they matched: across searches, a prefix match on a namespace word
///    such as `nat` says less than a substring match on a rarer word, and only
///    the caller knows which of its searches to trust.
///
/// A declaration takes the place of its first sighting in this order, and its
/// later sightings join it, so each name appears once with all the evidence
/// for it. A name repeated in `semantic` keeps only its first position;
/// retrieval returns each declaration once, so that happens only when a caller
/// passes a name twice. The merge drops no declaration and has no limit: the
/// caller takes as many hits as it wants from the front.
#[must_use]
pub fn merge_hits(lexical: &[LexicalHit], semantic: &[String]) -> Vec<MergedHit> {
    let exact = |hit: &LexicalHit| hit.name_match == Some(NameMatch::Exact);
    let lexical_sightings = |keep_exact: bool| {
        lexical
            .iter()
            .enumerate()
            .filter(move |(_, hit)| exact(hit) == keep_exact)
            .map(|(position, hit)| (hit.name.as_str(), Sighting::Lexical(position)))
    };
    let semantic_sightings = semantic
        .iter()
        .enumerate()
        .map(|(position, name)| (name.as_str(), Sighting::Semantic(position)));

    let mut merged: Vec<MergedHit> = Vec::new();
    let mut places: HashMap<&str, usize> = HashMap::new();
    for (name, sighting) in lexical_sightings(true)
        .chain(semantic_sightings)
        .chain(lexical_sightings(false))
    {
        let place = *places.entry(name).or_insert_with(|| {
            let place = merged.len();
            merged.push(MergedHit {
                name: name.to_owned(),
                semantic: None,
                lexical: Vec::new(),
            });
            place
        });
        let Some(hit) = merged.get_mut(place) else {
            continue;
        };
        match sighting {
            Sighting::Semantic(position) => hit.semantic = hit.semantic.or(Some(position)),
            Sighting::Lexical(position) => hit.lexical.push(position),
        }
    }
    // Exact sightings join first, so restore input order.
    for hit in &mut merged {
        hit.lexical.sort_unstable();
    }
    merged
}

/// Where one sighting of a name came from.
#[derive(Clone, Copy)]
enum Sighting {
    Semantic(usize),
    Lexical(usize),
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{LexicalHit, MergedHit, NameMatch, merge_hits};

    fn hit(name: &str, name_match: Option<NameMatch>) -> LexicalHit {
        LexicalHit {
            name: name.to_owned(),
            name_match,
        }
    }

    fn semantic(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    fn names(merged: &[MergedHit]) -> Vec<&str> {
        merged.iter().map(|hit| hit.name.as_str()).collect()
    }

    fn merged(name: &str, semantic: Option<usize>, lexical: &[usize]) -> MergedHit {
        MergedHit {
            name: name.to_owned(),
            semantic,
            lexical: lexical.to_vec(),
        }
    }

    #[test]
    fn exact_matches_lead_then_semantic_hits_then_the_rest() {
        let lexical = [
            hit("Nat.add_comm", Some(NameMatch::Substring)),
            hit("named", Some(NameMatch::Exact)),
            hit("Nat.le_refl", None),
            hit("Nat.succ_le", Some(NameMatch::Prefix)),
        ];
        let result = merge_hits(&lexical, &semantic(&["Sem.first", "Sem.second"]));
        assert_eq!(
            names(&result),
            [
                "named",
                "Sem.first",
                "Sem.second",
                "Nat.add_comm",
                "Nat.le_refl",
                "Nat.succ_le"
            ]
        );
    }

    /// A prefix match from a later search does not jump a substring match
    /// from an earlier one.
    #[test]
    fn other_lexical_hits_keep_the_callers_order() {
        let lexical = [
            hit("Nat.factorization_mul", Some(NameMatch::Substring)),
            hit("Nat.add_comm", Some(NameMatch::Prefix)),
            hit("le_refl", None),
            hit("Int.factorization_neg", Some(NameMatch::Substring)),
        ];
        assert_eq!(
            names(&merge_hits(&lexical, &[])),
            [
                "Nat.factorization_mul",
                "Nat.add_comm",
                "le_refl",
                "Int.factorization_neg"
            ]
        );
    }

    #[test]
    fn a_declaration_found_twice_appears_once_with_each_sighting() {
        let lexical = [
            hit("Y", Some(NameMatch::Substring)),
            hit("Z", Some(NameMatch::Prefix)),
            hit("Y", None),
        ];
        assert_eq!(
            merge_hits(&lexical, &semantic(&["X", "Y"])),
            [
                merged("X", Some(0), &[]),
                merged("Y", Some(1), &[0, 2]),
                merged("Z", None, &[1])
            ]
        );
    }

    #[test]
    fn an_exact_match_brings_its_other_sightings_forward() {
        let lexical = [hit("X", Some(NameMatch::Substring)), hit("X", Some(NameMatch::Exact))];
        assert_eq!(
            merge_hits(&lexical, &semantic(&["S", "X"])),
            [merged("X", Some(1), &[0, 1]), merged("S", Some(0), &[])]
        );
    }

    #[test]
    fn a_repeated_semantic_name_keeps_its_first_rank() {
        assert_eq!(
            merge_hits(&[], &semantic(&["X", "Y", "X"])),
            [merged("X", Some(0), &[]), merged("Y", Some(1), &[])]
        );
    }

    #[test]
    fn one_source_alone_keeps_its_order() {
        assert!(merge_hits(&[], &[]).is_empty());
        assert_eq!(names(&merge_hits(&[], &semantic(&["B", "A"]))), ["B", "A"]);
        let lexical = [hit("B", None), hit("A", Some(NameMatch::Exact))];
        assert_eq!(names(&merge_hits(&lexical, &[])), ["A", "B"]);
    }

    /// Checks the laws on every lexical input of up to three rows over three
    /// names and the four kinds of match, against every semantic input of up
    /// to two names.
    #[test]
    fn every_small_input_merges_by_the_stated_order() -> Result<(), String> {
        let words = ["a", "b", "c"];
        let kinds = [
            Some(NameMatch::Exact),
            Some(NameMatch::Prefix),
            Some(NameMatch::Substring),
            None,
        ];
        let rows: Vec<LexicalHit> = words
            .iter()
            .flat_map(|&name| kinds.iter().map(move |&name_match| hit(name, name_match)))
            .collect();
        let semantic_names = semantic(&words);
        for lexical in sequences(&rows, 3) {
            for semantic in sequences(&semantic_names, 2) {
                check(&lexical, &semantic, &merge_hits(&lexical, &semantic))?;
            }
        }
        Ok(())
    }

    /// Every sequence of `items` no longer than `longest`.
    fn sequences<T: Clone>(items: &[T], longest: usize) -> Vec<Vec<T>> {
        let mut all = vec![Vec::new()];
        let mut last: Vec<Vec<T>> = vec![Vec::new()];
        for _ in 0..longest {
            last = last
                .iter()
                .flat_map(|start| {
                    items.iter().map(move |item| {
                        let mut next = start.clone();
                        next.push(item.clone());
                        next
                    })
                })
                .collect();
            all.extend(last.iter().cloned());
        }
        all
    }

    /// The merged hits name no declaration twice, cover each lexical row once
    /// and each semantic name at its first rank, and come sorted by the order
    /// `merge_hits` documents.
    fn check(lexical: &[LexicalHit], semantic: &[String], result: &[MergedHit]) -> Result<(), String> {
        let context = || format!("lexical {lexical:?}, semantic {semantic:?}, merged {result:?}");
        let mut seen = HashSet::new();
        if !result.iter().all(|hit| seen.insert(hit.name.as_str())) {
            return Err(format!("a name repeats: {}", context()));
        }
        let mut positions: Vec<usize> = result.iter().flat_map(|hit| hit.lexical.iter().copied()).collect();
        positions.sort_unstable();
        if positions != (0..lexical.len()).collect::<Vec<_>>() {
            return Err(format!("the lexical rows are not each covered once: {}", context()));
        }
        for hit in result {
            if !hit
                .lexical
                .windows(2)
                .all(|pair| matches!(pair, [first, second] if first < second))
            {
                return Err(format!(
                    "{} lists its lexical rows out of order: {}",
                    hit.name,
                    context()
                ));
            }
            let lexical_agrees = hit
                .lexical
                .iter()
                .all(|&position| lexical.get(position).is_some_and(|row| row.name == hit.name));
            let semantic_agrees = hit
                .semantic
                .is_none_or(|position| semantic.iter().position(|name| *name == hit.name) == Some(position));
            if !(lexical_agrees && semantic_agrees) {
                return Err(format!(
                    "{} carries a sighting of another name: {}",
                    hit.name,
                    context()
                ));
            }
        }
        if !semantic
            .iter()
            .all(|name| result.iter().any(|hit| hit.name == *name && hit.semantic.is_some()))
        {
            return Err(format!("a semantic name is missing: {}", context()));
        }
        let keys = result
            .iter()
            .map(|hit| order_key(lexical, hit))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| format!("a hit has no sighting: {}", context()))?;
        if !keys
            .windows(2)
            .all(|pair| matches!(pair, [first, second] if first < second))
        {
            return Err(format!("the hits are out of order: {}", context()));
        }
        Ok(())
    }

    /// The documented order as a sort key: exact matches by their first exact
    /// row, then semantic hits by rank, then the rest by their first row.
    fn order_key(lexical: &[LexicalHit], hit: &MergedHit) -> Option<(u8, usize)> {
        let first_exact = hit.lexical.iter().copied().find(|&position| {
            lexical
                .get(position)
                .is_some_and(|row| row.name_match == Some(NameMatch::Exact))
        });
        match (first_exact, hit.semantic, hit.lexical.first()) {
            (Some(position), _, _) => Some((0, position)),
            (None, Some(position), _) => Some((1, position)),
            (None, None, Some(&position)) => Some((2, position)),
            (None, None, None) => None,
        }
    }
}
