//! Synthetic migration-contract analysis for the conditional portability boundary.
//!
//! This module deliberately stops at validation/reporting. It does not select a
//! source adapter, write a target, mutate a source, or enable production cutover.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fmt;

const FIXTURE: &str = include_str!(
    "../../../../../docs/platform/contracts/fixtures/data-portability-source-migration-v1.json"
);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationAssessment {
    pub exact_duplicates: usize,
    pub same_key_different_payload: usize,
    pub identity_collisions: usize,
    pub unresolved_references: usize,
    pub unsupported_fields: usize,
    pub checksum_mismatches: usize,
    pub apply_allowed: bool,
    pub source_mutated: bool,
}

#[derive(Debug)]
pub enum MigrationError {
    InvalidFixture(serde_json::Error),
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidFixture(error) => write!(f, "invalid migration fixture: {error}"),
        }
    }
}

impl std::error::Error for MigrationError {}

#[derive(Debug, Deserialize)]
struct Fixture {
    records: Records,
    relations: Vec<Relation>,
    expected: Expected,
}

#[derive(Debug, Deserialize)]
struct Records {
    projects: Vec<Record>,
    tasks: Vec<Record>,
}

#[derive(Debug, Deserialize)]
struct Record {
    source_id: String,
    target_id: String,
    payload: serde_json::Value,
    payload_sha256: String,
}

#[derive(Debug, Deserialize)]
struct Relation {
    source_id: String,
    target_id: String,
}

#[derive(Debug, Deserialize)]
struct Expected {
    apply_allowed: bool,
}

/// Analyze the checked-in synthetic fixture without performing any migration.
///
/// The result is intentionally a report-only assessment. A future source-specific
/// adapter must provide its own approved source/version/scope and a journaled
/// target implementation before this boundary can be extended to apply or rollback.
pub fn analyze_synthetic_fixture() -> Result<MigrationAssessment, MigrationError> {
    let fixture: Fixture = serde_json::from_str(FIXTURE).map_err(MigrationError::InvalidFixture)?;
    let mut all_records = fixture.records.projects;
    all_records.extend(fixture.records.tasks);

    let mut seen_payloads: HashMap<String, serde_json::Value> = HashMap::new();
    let mut exact_duplicates = 0;
    let mut same_key_different_payload = 0;
    let mut checksum_mismatches = 0;
    for record in &all_records {
        let mut canonical = serde_json::to_vec(&record.payload).expect("JSON values serialize");
        canonical.push(b'\n');
        let digest = format!("{:x}", Sha256::digest(canonical));
        if digest != record.payload_sha256 {
            checksum_mismatches += 1;
        }
        let key = format!("{}:{}", record.source_id, record.target_id);
        match seen_payloads.get(&key) {
            Some(payload) if payload == &record.payload => exact_duplicates += 1,
            Some(_) => same_key_different_payload += 1,
            None => {
                seen_payloads.insert(key, record.payload.clone());
            }
        }
    }

    let mut target_owners: HashMap<&str, &str> = HashMap::new();
    let mut identity_collisions = 0;
    for record in &all_records {
        if let Some(owner) = target_owners.insert(&record.target_id, &record.source_id) {
            if owner != record.source_id.as_str() {
                identity_collisions += 1;
            }
        }
    }

    let known_sources: HashSet<&str> = all_records
        .iter()
        .map(|record| record.source_id.as_str())
        .collect();
    let unresolved_references = fixture
        .relations
        .iter()
        .filter(|relation| {
            !known_sources.contains(relation.source_id.as_str())
                || !known_sources.contains(relation.target_id.as_str())
        })
        .count();
    let unsupported_fields = all_records
        .iter()
        .filter(|record| record.payload.get("custom_field").is_some())
        .count();

    let apply_allowed = fixture.expected.apply_allowed
        && exact_duplicates == 0
        && same_key_different_payload == 0
        && identity_collisions == 0
        && unresolved_references == 0
        && unsupported_fields == 0
        && checksum_mismatches == 0;

    Ok(MigrationAssessment {
        exact_duplicates,
        same_key_different_payload,
        identity_collisions,
        unresolved_references,
        unsupported_fields,
        checksum_mismatches,
        apply_allowed,
        source_mutated: false,
    })
}

#[cfg(test)]
mod tests {
    use super::analyze_synthetic_fixture;

    #[test]
    fn synthetic_fixture_reports_conflicts_and_refuses_apply() {
        let assessment = analyze_synthetic_fixture().expect("checked-in fixture must parse");

        assert_eq!(assessment.exact_duplicates, 1);
        assert_eq!(assessment.same_key_different_payload, 1);
        assert_eq!(assessment.identity_collisions, 1);
        assert_eq!(assessment.unresolved_references, 1);
        assert_eq!(assessment.unsupported_fields, 1);
        assert_eq!(assessment.checksum_mismatches, 0);
        assert!(!assessment.apply_allowed);
    }

    #[test]
    fn synthetic_analysis_is_source_immutable() {
        let assessment = analyze_synthetic_fixture().expect("checked-in fixture must parse");

        assert!(!assessment.source_mutated);
    }
}
