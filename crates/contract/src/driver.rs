//! The request and reply of the Lean driver that `lean-semantic-search-runtime`
//! ships, and the one check a host runs on the reply.
//!
//! A host runs the driver as its own Lean process. It writes a
//! [`DriverRequest`] and the Lake module setup of the goal's source file to
//! two files, runs
//! `lean --run LeanSemanticSearchDriver.lean SETUP REQUEST`, and passes the
//! process's standard output to [`DriverReply::parse`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    CAPABILITY_SCHEMA_VERSION, CommandResponse, DECLARATION_FEATURE_COMMAND_VERSION, DECLARATION_FEATURES_COMMAND,
    DeclarationFeatureRequest, DeclarationFeatureRow, PROOF_GOAL_FEATURE_COMMAND_VERSION, PROOF_GOAL_FEATURES_COMMAND,
    ProofGoalFeatureRequest, ProofGoalFeatureRow, SEMANTIC_FEATURE_VERSION,
};

/// One request to the driver: a module search path and the two commands to
/// answer against it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DriverRequest {
    /// The module search path the driver installs before either command, in
    /// order. The driver refuses a request with no roots.
    pub roots: Vec<PathBuf>,
    /// The proof-goal request, elaborated with the module setup the host
    /// passes beside the request.
    pub goal: ProofGoalFeatureRequest,
    /// The declaration request.
    pub declarations: DeclarationFeatureRequest,
}

/// The driver's reply, one envelope per command.
///
/// The type has no `Deserialize`: [`parse`](Self::parse) is the only way to
/// read one, so a reply read from the driver has passed its check.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct DriverReply {
    /// The proof-goal envelope.
    pub goal: CommandResponse<ProofGoalFeatureRow>,
    /// The declaration envelope.
    pub declarations: CommandResponse<DeclarationFeatureRow>,
}

/// Why [`DriverReply::parse`] refused a reply.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ReplyError {
    /// The output is not a driver reply: it is not JSON, or a field is missing
    /// or has the wrong type.
    #[error("the semantic search driver's reply is not valid: {0}")]
    Malformed(#[source] serde_json::Error),
    /// An envelope names another command, or another version, than this
    /// contract.
    #[error("the semantic search driver's {part} reply has {field} {found:?}, but this contract expects {expected:?}")]
    Mismatch {
        /// The envelope that differs: `goal` or `declarations`.
        part: &'static str,
        /// The envelope field that differs.
        field: &'static str,
        /// The value the reply carries.
        found: String,
        /// The value this contract expects.
        expected: &'static str,
    },
}

impl DriverReply {
    /// Read the driver's standard output.
    ///
    /// This is the one check on a reply. Each envelope must carry this
    /// contract's schema version, its command's name and version, and the
    /// feature version. The check reads them before any row, so a reply from
    /// another release names the version it carries instead of failing on a
    /// row field.
    ///
    /// # Errors
    ///
    /// [`ReplyError::Malformed`] when the output is not a reply, and
    /// [`ReplyError::Mismatch`] when an envelope names another command or
    /// version.
    pub fn parse(stdout: &[u8]) -> Result<Self, ReplyError> {
        let headers: Headers = serde_json::from_slice(stdout).map_err(ReplyError::Malformed)?;
        headers
            .goal
            .check("goal", PROOF_GOAL_FEATURES_COMMAND, PROOF_GOAL_FEATURE_COMMAND_VERSION)?;
        headers.declarations.check(
            "declarations",
            DECLARATION_FEATURES_COMMAND,
            DECLARATION_FEATURE_COMMAND_VERSION,
        )?;
        let Wire { goal, declarations } = serde_json::from_slice(stdout).map_err(ReplyError::Malformed)?;
        Ok(Self { goal, declarations })
    }
}

/// The envelope fields of each part, read before the rows.
#[derive(Deserialize)]
struct Headers {
    goal: Header,
    declarations: Header,
}

#[derive(Deserialize)]
struct Header {
    schema_version: String,
    command: String,
    command_version: String,
    feature_version: String,
}

impl Header {
    fn check(self, part: &'static str, command: &'static str, command_version: &'static str) -> Result<(), ReplyError> {
        let fields = [
            ("schema_version", self.schema_version, CAPABILITY_SCHEMA_VERSION),
            ("command", self.command, command),
            ("command_version", self.command_version, command_version),
            ("feature_version", self.feature_version, SEMANTIC_FEATURE_VERSION),
        ];
        for (field, found, expected) in fields {
            if found != expected {
                return Err(ReplyError::Mismatch {
                    part,
                    field,
                    found,
                    expected,
                });
            }
        }
        Ok(())
    }
}

/// The whole reply, read once the envelopes pass.
#[derive(Deserialize)]
struct Wire {
    goal: CommandResponse<ProofGoalFeatureRow>,
    declarations: CommandResponse<DeclarationFeatureRow>,
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{DriverReply, DriverRequest, ReplyError};
    use crate::{
        CAPABILITY_SCHEMA_VERSION, DECLARATION_FEATURE_COMMAND_VERSION, DECLARATION_FEATURES_COMMAND,
        DeclarationFeatureRequest, DeclarationKind, ModuleSpec, PROOF_GOAL_FEATURE_COMMAND_VERSION,
        PROOF_GOAL_FEATURES_COMMAND, ProofGoalFeatureRequest, SEMANTIC_FEATURE_VERSION,
    };

    fn fingerprints() -> Value {
        json!({
            "statement": "s",
            "safe_binder_permutation": "p",
            "connective_shape": "c",
            "conclusion_shape": "k"
        })
    }

    fn envelope(command: &str, command_version: &str, rows: &Value) -> Value {
        json!({
            "schema_version": CAPABILITY_SCHEMA_VERSION,
            "command": command,
            "command_version": command_version,
            "feature_version": SEMANTIC_FEATURE_VERSION,
            "rows": rows,
            "diagnostics": []
        })
    }

    /// A reply in the shape `LeanSemanticSearch.Driver.run` prints.
    fn reply() -> Value {
        json!({
            "goal": envelope(PROOF_GOAL_FEATURES_COMMAND, PROOF_GOAL_FEATURE_COMMAND_VERSION, &json!([{
                "goal_id": "goal:0",
                "feature_version": SEMANTIC_FEATURE_VERSION,
                "fingerprints": fingerprints(),
                "role_features": [],
                "low_signal_markers": []
            }])),
            "declarations": envelope(DECLARATION_FEATURES_COMMAND, DECLARATION_FEATURE_COMMAND_VERSION, &json!([{
                "declaration_id": "lean-host-mcp:Example.Basic:Example.add_comm",
                "module": "Example.Basic",
                "name": "Example.add_comm",
                "kind": "theorem",
                "feature_version": SEMANTIC_FEATURE_VERSION,
                "fingerprints": fingerprints(),
                "role_features": [],
                "binder_count": 2,
                "low_signal_markers": [],
                "source": null
            }]))
        })
    }

    fn bytes(value: &Value) -> Result<Vec<u8>, serde_json::Error> {
        let mut line = serde_json::to_vec(value)?;
        line.push(b'\n');
        Ok(line)
    }

    #[test]
    fn a_reply_from_this_release_parses() -> Result<(), Box<dyn std::error::Error>> {
        let reply = DriverReply::parse(&bytes(&reply())?)?;
        assert_eq!(reply.goal.rows.len(), 1);
        let row = reply.declarations.rows.first().ok_or("one declaration row")?;
        assert_eq!(row.name, "Example.add_comm");
        assert_eq!(row.kind, DeclarationKind::Theorem);
        assert_eq!(DriverReply::parse(&serde_json::to_vec(&reply)?)?, reply);
        Ok(())
    }

    #[test]
    fn each_envelope_field_is_checked() -> Result<(), Box<dyn std::error::Error>> {
        let fields = [
            ("goal", "schema_version"),
            ("goal", "command"),
            ("goal", "command_version"),
            ("goal", "feature_version"),
            ("declarations", "schema_version"),
            ("declarations", "command"),
            ("declarations", "command_version"),
            ("declarations", "feature_version"),
        ];
        for (part, field) in fields {
            let mut value = reply();
            let slot = value
                .get_mut(part)
                .and_then(|envelope| envelope.get_mut(field))
                .ok_or("the envelope field exists")?;
            *slot = json!("other");
            let error = DriverReply::parse(&bytes(&value)?)
                .err()
                .ok_or("the reply is refused")?;
            assert!(
                matches!(
                    &error,
                    ReplyError::Mismatch { part: found_part, field: found_field, found, .. }
                        if *found_part == part && *found_field == field && found == "other"
                ),
                "{part}.{field}: {error}"
            );
        }
        Ok(())
    }

    /// A reply from a release with another row shape names its version, not
    /// the row field it lacks.
    #[test]
    fn the_version_is_checked_before_the_rows() -> Result<(), Box<dyn std::error::Error>> {
        let mut value = reply();
        let declarations = value.get_mut("declarations").ok_or("declarations")?;
        *declarations = envelope(
            DECLARATION_FEATURES_COMMAND,
            "declaration_features.v1",
            &json!([{ "declaration_id": "lean-host-mcp:Example.Basic:Example.add_comm" }]),
        );
        let error = DriverReply::parse(&bytes(&value)?)
            .err()
            .ok_or("the reply is refused")?;
        assert_eq!(
            error.to_string(),
            "the semantic search driver's declarations reply has command_version \"declaration_features.v1\", but \
             this contract expects \"declaration_features.v2\""
        );
        Ok(())
    }

    #[test]
    fn output_that_is_not_a_reply_is_malformed() -> Result<(), Box<dyn std::error::Error>> {
        let mut missing_part = reply();
        missing_part
            .as_object_mut()
            .ok_or("the reply is an object")?
            .remove("goal");
        let mut bad_row = reply();
        let rows = bad_row
            .get_mut("declarations")
            .and_then(|envelope| envelope.get_mut("rows"))
            .ok_or("rows")?;
        *rows = json!([{ "declaration_id": 3 }]);
        for output in [
            b"uncaught exception: no roots\n".to_vec(),
            bytes(&missing_part)?,
            bytes(&bad_row)?,
        ] {
            let error = DriverReply::parse(&output).err().ok_or("the output is refused")?;
            assert!(matches!(error, ReplyError::Malformed(_)), "{error}");
        }
        Ok(())
    }

    #[test]
    fn a_request_has_the_shape_the_driver_reads() -> serde_json::Result<()> {
        let request = DriverRequest {
            roots: vec!["/project/.lake/build/lib/lean".into(), "/toolchain/lib/lean".into()],
            goal: ProofGoalFeatureRequest {
                module: "Example.Basic".to_owned(),
                source_text: "theorem t : True := by\n  trivial".to_owned(),
                file_label: Some("Example/Basic.lean".to_owned()),
                declaration: Some("t".to_owned()),
                position: None,
                namespace: None,
            },
            declarations: DeclarationFeatureRequest {
                modules: vec![ModuleSpec {
                    module: "Example.Basic".to_owned(),
                    origin: Some("lean-host-mcp".to_owned()),
                }],
                declaration_ids: Vec::new(),
            },
        };
        let value = serde_json::to_value(&request)?;
        assert_eq!(
            value.get("roots"),
            Some(&json!(["/project/.lake/build/lib/lean", "/toolchain/lib/lean"]))
        );
        assert_eq!(value.pointer("/goal/module"), Some(&json!("Example.Basic")));
        assert_eq!(
            value.get("declarations"),
            Some(&json!({ "modules": [{ "module": "Example.Basic", "origin": "lean-host-mcp" }] }))
        );
        Ok(())
    }
}
