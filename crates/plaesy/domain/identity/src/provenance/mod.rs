//! Provenance and trust of knowledge items (task `high_feature-add-provenance-aware-knowledge-and-memory-controls`).
//!
//! Pure rules, no I/O. Trust comes from the adapter that ingested an item (its [`Origin`]), from
//! the scanner verdict, and from review decisions. A value that the source declares about itself
//! (`declared_trust`, for example a frontmatter `trust: high`) is kept as information only and
//! never raises trust. A refused activation is an error the caller must honour, so a quarantined,
//! denied, or pending item is not used. Every trust change is recorded in the review lineage.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt;

/// Which adapter path wrote the item. Set by the adapter, never by the source document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Written by the project owner directly in the vault.
    Owner,
    /// Written by an agent while a person was attending the session.
    Attended,
    /// Written by an agent or hook with no person attending.
    Background,
    /// Imported from an external adapter, such as a skill or a foreign source.
    Imported { adapter: String },
}

/// Result of the content scanner for the item's source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scan {
    NotScanned,
    Clean,
    /// Suspicious content. The item is quarantined until a clean rescan or a review.
    Flagged,
    /// Content that must never be used. The item is denied.
    Blocked,
}

/// Trust state of one item. Ordered from least to most trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Trust {
    Denied,
    Quarantined,
    /// Awaiting review. Not accepted, and not refused either.
    Pending,
    /// Accepted by a reviewer after ingest.
    Accepted,
    /// Written by the owner.
    Owner,
}

/// A reviewer's decision on an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    Accept,
    Reject,
}

/// One review decision in the item's lineage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewEvent {
    pub reviewer: String,
    pub decision: Decision,
    pub at: u64,
}

/// Provenance of one knowledge item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Provenance {
    pub item_id: String,
    pub profile: String,
    pub source_id: String,
    pub source_location: String,
    /// Source revision at ingest, when known.
    pub revision: Option<String>,
    pub ingested_by: String,
    pub origin: Origin,
    pub ingested_at: u64,
    pub scan: Scan,
    /// What the source claims about its own trust. Informational; it never sets `trust`.
    pub declared_trust: Option<String>,
    pub trust: Trust,
    /// Review decisions, oldest first.
    pub review: Vec<ReviewEvent>,
    /// Ids of the items this one was derived from, nearest first.
    pub inputs: Vec<String>,
    /// Other `source_id@location` pairs for content merged into this item by deduplication.
    pub aliases: Vec<String>,
    /// Scopes this item may be used in. A derived item never gets a wider scope than its input.
    pub access_scope: Vec<String>,
}

/// Why an item may not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActivationError {
    /// The item belongs to another profile. Requests across profiles fail closed.
    CrossProfile { item: String, profile: String },
    /// The item is pending review. It is neither accepted nor refused.
    PendingReview,
    /// The scanner flagged the item; it waits for a clean rescan or a review.
    Quarantined,
    /// The item was blocked or rejected.
    Denied,
}

impl fmt::Display for ActivationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CrossProfile { item, profile } => {
                write!(f, "item {item} is not in profile {profile}")
            }
            Self::PendingReview => write!(f, "item is pending review"),
            Self::Quarantined => write!(f, "item is quarantined"),
            Self::Denied => write!(f, "item is denied"),
        }
    }
}

impl std::error::Error for ActivationError {}

/// Why a review or a transformation was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineageError {
    /// The scanner blocked the item; no review can accept it.
    Blocked,
    /// A quarantined item cannot be accepted until the scanner clears it.
    QuarantineNotCleared,
    /// Dropping provenance fields needs an approved disposition.
    LossNotApproved,
}

impl fmt::Display for LineageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blocked => write!(f, "item is blocked by the scanner and cannot be accepted"),
            Self::QuarantineNotCleared => {
                write!(f, "item is quarantined; a clean rescan must come first")
            }
            Self::LossNotApproved => {
                write!(
                    f,
                    "dropping provenance fields needs an approved disposition"
                )
            }
        }
    }
}

impl std::error::Error for LineageError {}

/// Trust that an item gets on ingest. Depends on origin and scan only.
#[must_use]
pub fn initial_trust(origin: &Origin, scan: Scan) -> Trust {
    match scan {
        Scan::Blocked => Trust::Denied,
        Scan::Flagged => Trust::Quarantined,
        Scan::NotScanned | Scan::Clean => match origin {
            Origin::Owner => Trust::Owner,
            Origin::Attended | Origin::Background | Origin::Imported { .. } => Trust::Pending,
        },
    }
}

impl Provenance {
    /// Records a new item. The trust comes from `origin` and `scan`; `declared_trust` is kept
    /// as information and never raises it.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn ingest(
        item_id: &str,
        profile: &str,
        source_id: &str,
        source_location: &str,
        ingested_by: &str,
        origin: Origin,
        ingested_at: u64,
        scan: Scan,
        declared_trust: Option<&str>,
        access_scope: &[String],
    ) -> Self {
        Self {
            item_id: item_id.to_owned(),
            profile: profile.to_owned(),
            source_id: source_id.to_owned(),
            source_location: source_location.to_owned(),
            revision: None,
            ingested_by: ingested_by.to_owned(),
            trust: initial_trust(&origin, scan),
            origin,
            ingested_at,
            scan,
            declared_trust: declared_trust.map(str::to_owned),
            review: Vec::new(),
            inputs: Vec::new(),
            aliases: Vec::new(),
            access_scope: access_scope.to_vec(),
        }
    }

    /// Checks that the item may be used by a request from `profile`.
    ///
    /// # Errors
    ///
    /// Returns the [`ActivationError`] for another profile, a pending, quarantined, or denied item.
    pub fn check_activation(&self, profile: &str) -> Result<(), ActivationError> {
        if self.profile != profile {
            return Err(ActivationError::CrossProfile {
                item: self.item_id.clone(),
                profile: profile.to_owned(),
            });
        }
        match self.trust {
            Trust::Owner | Trust::Accepted => Ok(()),
            Trust::Pending => Err(ActivationError::PendingReview),
            Trust::Quarantined => Err(ActivationError::Quarantined),
            Trust::Denied => Err(ActivationError::Denied),
        }
    }

    /// Records a reviewer's decision. Accepting needs a scan that is not blocked or flagged.
    /// Rejecting always denies the item.
    ///
    /// # Errors
    ///
    /// Returns [`LineageError::Blocked`] or [`LineageError::QuarantineNotCleared`] when an
    /// accept is refused by the scanner state.
    pub fn review(
        &mut self,
        reviewer: &str,
        decision: Decision,
        at: u64,
    ) -> Result<(), LineageError> {
        match (decision, self.scan) {
            (Decision::Accept, Scan::Blocked) => return Err(LineageError::Blocked),
            (Decision::Accept, Scan::Flagged) => return Err(LineageError::QuarantineNotCleared),
            _ => {}
        }
        self.trust = match decision {
            Decision::Accept => Trust::Accepted,
            Decision::Reject => Trust::Denied,
        };
        self.review.push(ReviewEvent {
            reviewer: reviewer.to_owned(),
            decision,
            at,
        });
        Ok(())
    }

    /// Applies a new scanner verdict. A reviewer's last decision still applies: a reject keeps
    /// the item denied, and an accept keeps it accepted unless the new verdict is blocking or
    /// flagging. Otherwise the trust is the one ingest would give.
    pub fn rescan(&mut self, scan: Scan) {
        self.scan = scan;
        self.trust = match self.review.last().map(|event| event.decision) {
            Some(Decision::Reject) => Trust::Denied,
            Some(Decision::Accept) if !matches!(scan, Scan::Blocked | Scan::Flagged) => {
                Trust::Accepted
            }
            _ => initial_trust(&self.origin, scan),
        };
    }

    /// Derives a new item from this one, such as a summary or a chunk. The child keeps the
    /// profile and the access scope, its trust never exceeds the input's, and it links to the
    /// input as its first entry in `inputs`.
    #[must_use]
    pub fn derive(&self, child_id: &str, ingested_by: &str, at: u64) -> Self {
        let mut inputs = vec![self.item_id.clone()];
        inputs.extend(self.inputs.iter().cloned());
        Self {
            item_id: child_id.to_owned(),
            profile: self.profile.clone(),
            source_id: self.source_id.clone(),
            source_location: self.source_location.clone(),
            revision: self.revision.clone(),
            ingested_by: ingested_by.to_owned(),
            origin: self.origin.clone(),
            ingested_at: at,
            scan: self.scan,
            declared_trust: None,
            trust: self.trust,
            review: Vec::new(),
            inputs,
            aliases: Vec::new(),
            access_scope: self.access_scope.clone(),
        }
    }

    /// Merges a duplicate into this item. The duplicate's source is kept as an alias. Trust is
    /// the lower of the two, so a merge never elevates an item.
    pub fn absorb_duplicate(&mut self, duplicate: &Self) {
        self.aliases.push(format!(
            "{}@{}",
            duplicate.source_id, duplicate.source_location
        ));
        self.aliases.extend(duplicate.aliases.iter().cloned());
        self.trust = self.trust.min(duplicate.trust);
    }

    /// Returns the item as JSON for export. Every field is kept.
    #[must_use]
    pub fn export(&self) -> Value {
        json!(self)
    }

    /// Reads an item back from [`Provenance::export`] output.
    ///
    /// # Errors
    ///
    /// Returns the serde error when the JSON does not describe a provenance record.
    pub fn restore(value: Value) -> Result<Self, serde_json::Error> {
        serde_json::from_value(value)
    }

    /// Returns a copy without the revision and the source location, for an export that must not
    /// reveal where the source lives. This drops fields, so it needs an approved disposition.
    ///
    /// # Errors
    ///
    /// Returns [`LineageError::LossNotApproved`] when `approved` is false.
    pub fn redacted(&self, approved: bool) -> Result<Self, LineageError> {
        if !approved {
            return Err(LineageError::LossNotApproved);
        }
        let mut copy = self.clone();
        copy.revision = None;
        copy.source_location = "redacted".to_owned();
        Ok(copy)
    }

    /// Builds provenance for an item stored before provenance was recorded. The item is
    /// `Pending` whatever it declared, so a legacy `trust` value cannot elevate it.
    #[must_use]
    pub fn from_legacy(
        item_id: &str,
        profile: &str,
        source_id: &str,
        legacy_trust: Option<&str>,
    ) -> Self {
        let mut record = Self::ingest(
            item_id,
            profile,
            source_id,
            "unknown",
            "migration",
            Origin::Imported {
                adapter: "legacy".to_owned(),
            },
            0,
            Scan::NotScanned,
            legacy_trust,
            &[],
        );
        record.trust = Trust::Pending;
        record
    }
}

#[cfg(test)]
#[path = "provenance_test.rs"]
mod provenance_test;
