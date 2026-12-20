//! Contract loading (spec.md Phase 1: a loader that parses a contract JSON
//! file into the typed structure with validation).
//!
//! Deliberately structural: serde handles shape and enum membership
//! (unknown lifecycle states, unknown fields and wrong types are rejected at
//! parse time), and [`Contract::validate`] enforces the cross-reference and
//! consistency rules. No heavyweight JSON-Schema crate is involved.

use crate::contract::Contract;
use crate::error::EicResult;
use std::path::{Path, PathBuf};

/// Parse a contract from a JSON string and validate it.
pub fn parse_contract(json: &str) -> EicResult<Contract> {
    let contract: Contract = serde_json::from_str(json)?;
    contract.validate()?;
    Ok(contract)
}

/// Load and validate a contract from a JSON file.
pub fn load_contract_file(path: &Path) -> EicResult<Contract> {
    let text = std::fs::read_to_string(path)?;
    parse_contract(&text)
}

/// The repo's `contracts/` directory, resolved relative to the crate.
pub fn contracts_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crate lives in <repo>/engine")
        .join("contracts")
}

/// Validate every JSON file in a directory as a contract, returning them in
/// sorted file-name order.
pub fn load_contracts_dir(dir: &Path) -> EicResult<Vec<Contract>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("json"))
        .collect();
    paths.sort();
    let mut contracts = Vec::with_capacity(paths.len());
    for path in &paths {
        contracts.push(load_contract_file(path)?);
    }
    Ok(contracts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::EicError;

    #[test]
    fn valid_contract_json_round_trips() {
        let json = r#"{
            "contract_id": "tiny-contract",
            "contract_type": "operating",
            "title": "Tiny",
            "version": "1.0.0",
            "owner": "p1",
            "parties": [{"party_id": "p1", "role": "owner", "name": null}],
            "subject": "s",
            "definitions": [],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [],
            "evidence": [],
            "lifecycle": {"current_state": "DRAFT", "history": []},
            "effective_at": "2026-12-20T00:00:00Z",
            "expires_at": null,
            "revocation": {"revocable": true, "conditions": [], "revoked_at": null, "revoked_by": null, "reason": null},
            "validation": {"requirements": []}
        }"#;
        let contract = parse_contract(json).expect("valid contract");
        assert_eq!(contract.contract_id, "tiny-contract");
        assert_eq!(contract.parties.len(), 1);
        assert_eq!(contract.lifecycle.current_state.as_str(), "DRAFT");
    }

    /// Malformed contract #1: missing contract_id must be rejected.
    #[test]
    fn missing_contract_id_is_rejected() {
        let json = r#"{
            "contract_type": "operating",
            "title": "No identity",
            "version": "1.0.0",
            "owner": "p1",
            "parties": [{"party_id": "p1", "role": "owner"}],
            "subject": "s",
            "definitions": [],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [],
            "evidence": [],
            "lifecycle": {"current_state": "DRAFT", "history": []},
            "effective_at": "2026-12-20T00:00:00Z",
            "expires_at": null,
            "revocation": {"revocable": true, "conditions": []},
            "validation": {"requirements": []}
        }"#;
        let err = parse_contract(json).expect_err("missing contract_id must be rejected");
        assert!(matches!(err, EicError::Json(_)));
        assert!(err.to_string().contains("contract_id"), "message: {err}");
    }

    /// Malformed contract #2: unknown lifecycle state must be rejected.
    #[test]
    fn unknown_lifecycle_state_is_rejected() {
        let json = r#"{
            "contract_id": "broken-lifecycle",
            "contract_type": "operating",
            "title": "Bad state",
            "version": "1.0.0",
            "owner": "p1",
            "parties": [{"party_id": "p1", "role": "owner"}],
            "subject": "s",
            "definitions": [],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [],
            "evidence": [],
            "lifecycle": {"current_state": "TELEPORTED", "history": []},
            "effective_at": "2026-12-20T00:00:00Z",
            "expires_at": null,
            "revocation": {"revocable": true, "conditions": []},
            "validation": {"requirements": []}
        }"#;
        let err = parse_contract(json).expect_err("unknown lifecycle state must be rejected");
        assert!(matches!(err, EicError::Json(_)));
        assert!(err.to_string().contains("TELEPORTED"), "message: {err}");
    }

    #[test]
    fn semantically_invalid_contract_is_rejected_after_parse() {
        // Parses fine (owner not a party) but fails structural validation.
        let json = r#"{
            "contract_id": "orphan-owner",
            "contract_type": "operating",
            "title": "Orphan",
            "version": "1.0.0",
            "owner": "nobody",
            "parties": [{"party_id": "p1", "role": "owner"}],
            "subject": "s",
            "definitions": [],
            "obligations": [],
            "permissions": [],
            "prohibitions": [],
            "conditions": [],
            "exceptions": [],
            "dependencies": [],
            "evidence": [],
            "lifecycle": {"current_state": "DRAFT", "history": []},
            "effective_at": "2026-12-20T00:00:00Z",
            "expires_at": null,
            "revocation": {"revocable": true, "conditions": []},
            "validation": {"requirements": []}
        }"#;
        let err = parse_contract(json).expect_err("owner must be a party");
        assert!(matches!(err, EicError::DanglingReference { kind: "owner", .. }));
    }

    /// The repo's own contract instances load and validate through the loader.
    #[test]
    fn repo_contract_instances_load_and_validate() {
        let instances_dir = contracts_dir().join("instances");
        let contracts = load_contracts_dir(&instances_dir).expect("instances load");
        assert!(!contracts.is_empty(), "expected at least one contract instance");
        assert!(
            contracts.iter().any(|c| c.contract_id == "engine-operations-v1"),
            "expected engine-operations-v1 among instances"
        );
    }

    /// Every schema file in contracts/schema/ is valid JSON, and the
    /// top-level contract schema covers the full §3 field table.
    #[test]
    fn schema_files_are_valid_json_and_cover_section3_fields() {
        let schema_dir = contracts_dir().join("schema");
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&schema_dir)
            .expect("schema dir exists")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|e| e.to_str()) == Some("json"))
            .collect();
        paths.sort();
        assert!(paths.len() >= 10, "expected the schema family, found {}", paths.len());

        let mut saw_contract_schema = false;
        for path in &paths {
            let text = std::fs::read_to_string(path).expect("readable schema");
            let value: serde_json::Value = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("schema {} is not valid JSON: {e}", path.display()));
            if path.file_name().and_then(|n| n.to_str()) == Some("contract.schema.json") {
                saw_contract_schema = true;
                let required = value["required"].as_array().expect("required array");
                let names: Vec<&str> = required
                    .iter()
                    .map(|v| v.as_str().expect("string"))
                    .collect();
                for field in [
                    "contract_id",
                    "contract_type",
                    "title",
                    "version",
                    "owner",
                    "parties",
                    "subject",
                    "definitions",
                    "obligations",
                    "permissions",
                    "prohibitions",
                    "conditions",
                    "exceptions",
                    "dependencies",
                    "evidence",
                    "lifecycle",
                    "effective_at",
                    "revocation",
                    "validation",
                ] {
                    assert!(names.contains(&field), "contract.schema.json missing '{field}'");
                }
                // expires_at is the optional field.
                assert!(!names.contains(&"expires_at"));
                let props = value["properties"].as_object().expect("properties");
                assert!(props.contains_key("expires_at"), "expires_at must be defined");
            }
        }
        assert!(saw_contract_schema, "contract.schema.json must exist");
    }
}
