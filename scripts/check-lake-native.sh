#!/usr/bin/env bash
# Fail when shipped code reads Lake's files: the manifest, paths under `.lake`,
# trace files, or build outputs named by hand. Lake decides what to build, where
# outputs live and whether they are current, so ask Lake instead.
#
# Shipped code is each crate's `src/` above `mod tests`, which clippy's
# `items_after_test_module` keeps last, and the Lean library. Tests may build a
# fake Lake layout or name sample import roots, and scripts and CI may copy or
# compare the manifest without parsing it.
#
# One exception: `ensure_zero_package_manifest` in crates/runtime/src/lib.rs.
# It reads the runtime payload's own manifest and refuses a payload that names a
# package, so a build of the payload fetches nothing.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

if ! command -v rg >/dev/null 2>&1; then
	printf 'required command not found: rg (install ripgrep)\n' >&2
	exit 2
fi

PATTERNS=(
	-e 'lake-manifest'               # the manifest
	-e 'packagesDir|lakeDir'         # its directory fields
	-e '\.lake/'                     # a path under .lake
	-e '"\.lake"\s*\)'               # .lake joined onto a path in Rust
	-e '/\s*"\.lake"'                # .lake joined onto a path in Lean
	-e '\.(trace|nobuild)\b|\.hash"' # trace files
	-e '\.(olean|ilean|so|dylib)"'   # a build output named by hand
)

files=()
while IFS= read -r -d '' file; do
	if [[ -f "$file" ]]; then
		files+=("$file")
	fi
done < <(git ls-files -z --cached --others --exclude-standard -- 'crates/*/src/*.rs' \
	lean/LeanSemanticSearch.lean 'lean/LeanSemanticSearch/*.lean' lean/LeanSemanticSearchDriver.lean)
if ((${#files[@]} == 0)); then
	printf 'found no shipped source to check\n' >&2
	exit 2
fi

# Print each shipped line as FILE:LINE: TEXT, leaving out test modules and the
# exception's body.
shipped="$(awk '
	FNR == 1 { tests = 0; exempt = 0 }
	/^mod tests \{$/ { tests = 1 }
	tests { next }
	/^fn ensure_zero_package_manifest\(/ { exempt = 1 }
	exempt { if ($0 == "}") exempt = 0; next }
	{ print FILENAME ":" FNR ": " $0 }
' "${files[@]}")"

status=0
hits="$(rg "${PATTERNS[@]}" <<<"$shipped")" || status=$?
if ((status == 0)); then
	printf 'shipped code reads Lake files; ask Lake instead (see %s):\n%s\n' "$0" "$hits" >&2
	exit 1
elif ((status != 1)); then
	exit "$status"
fi
printf 'shipped code reads no Lake file but its payload manifest check\n'
