//! Agent principals and grants (spec R5, single organization).
//!
//! A principal is bound to one project. Grants name tools. A revoked grant stays
//! recorded so a later denial can say why it was denied.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Stable identifier of an agent principal.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PrincipalId(String);

impl PrincipalId {
    /// Wraps a principal identifier.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Stable identifier of a project.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProjectId(String);

impl ProjectId {
    /// Wraps a project identifier.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the identifier text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Project role of a principal (spec section 12.1). A principal holds at most one role.
///
/// `Owner` and `Operator` both control runs in their project. Only `Owner` may manage roles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// Starts and cancels any run in the project, and manages roles.
    Owner,
    /// Starts and cancels any run in the project.
    Operator,
}

impl Role {
    /// Stable lowercase name used in files and on the command line.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Operator => "operator",
        }
    }

    /// Parses `owner` or `operator`. Any other text returns `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "owner" => Some(Self::Owner),
            "operator" => Some(Self::Operator),
            _ => None,
        }
    }
}

/// One agent principal, bound to one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    project: ProjectId,
    grants: BTreeSet<String>,
    revoked: BTreeSet<String>,
    // Files written before roles existed have no `role` key; they read as no role.
    #[serde(default)]
    role: Option<Role>,
}

impl Principal {
    /// Returns the project this principal belongs to.
    #[must_use]
    pub fn project(&self) -> &ProjectId {
        &self.project
    }

    /// Returns the project role, or `None` when the principal has no role.
    #[must_use]
    pub fn role(&self) -> Option<Role> {
        self.role
    }

    /// Returns true when the tool is currently granted.
    #[must_use]
    pub fn has_grant(&self, tool: &str) -> bool {
        self.grants.contains(tool)
    }

    /// Returns true when the tool grant was granted and later revoked.
    #[must_use]
    pub fn was_revoked(&self, tool: &str) -> bool {
        self.revoked.contains(tool)
    }
}

/// Errors from identity management.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    /// The principal identifier is already registered.
    Duplicate(PrincipalId),
    /// No principal with this identifier exists.
    Unknown(PrincipalId),
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Duplicate(id) => write!(f, "principal {} already registered", id.as_str()),
            Self::Unknown(id) => write!(f, "unknown principal {}", id.as_str()),
        }
    }
}

impl std::error::Error for IdentityError {}

/// Holds principals and their grants for the organization.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct IdentityStore {
    principals: BTreeMap<PrincipalId, Principal>,
}

impl IdentityStore {
    /// Creates an empty store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a principal bound to one project, with no grants.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Duplicate`] when the identifier already exists.
    pub fn register(&mut self, id: PrincipalId, project: ProjectId) -> Result<(), IdentityError> {
        if self.principals.contains_key(&id) {
            return Err(IdentityError::Duplicate(id));
        }
        self.principals.insert(
            id,
            Principal {
                project,
                grants: BTreeSet::new(),
                revoked: BTreeSet::new(),
                role: None,
            },
        );
        Ok(())
    }

    /// Sets or clears the project role of a principal.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Unknown`] when the principal does not exist.
    pub fn set_role(&mut self, id: &PrincipalId, role: Option<Role>) -> Result<(), IdentityError> {
        let principal = self
            .principals
            .get_mut(id)
            .ok_or_else(|| IdentityError::Unknown(id.clone()))?;
        principal.role = role;
        Ok(())
    }

    /// Returns true when some principal of `project` holds the owner role.
    #[must_use]
    pub fn has_owner(&self, project: &ProjectId) -> bool {
        self.principals
            .values()
            .any(|p| p.project() == project && p.role() == Some(Role::Owner))
    }

    /// Grants a tool to a principal. A previous revocation of the same tool is cleared.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Unknown`] when the principal does not exist.
    pub fn grant(&mut self, id: &PrincipalId, tool: &str) -> Result<(), IdentityError> {
        let principal = self
            .principals
            .get_mut(id)
            .ok_or_else(|| IdentityError::Unknown(id.clone()))?;
        principal.revoked.remove(tool);
        principal.grants.insert(tool.to_owned());
        Ok(())
    }

    /// Revokes a tool grant. Takes effect on the next authorization check.
    ///
    /// # Errors
    ///
    /// Returns [`IdentityError::Unknown`] when the principal does not exist.
    pub fn revoke(&mut self, id: &PrincipalId, tool: &str) -> Result<(), IdentityError> {
        let principal = self
            .principals
            .get_mut(id)
            .ok_or_else(|| IdentityError::Unknown(id.clone()))?;
        if principal.grants.remove(tool) {
            principal.revoked.insert(tool.to_owned());
        }
        Ok(())
    }

    /// Returns the principal, if registered.
    #[must_use]
    pub fn get(&self, id: &PrincipalId) -> Option<&Principal> {
        self.principals.get(id)
    }
}

impl IdentityStore {
    /// Serializes the store for durable storage.
    ///
    /// # Errors
    ///
    /// Returns the serializer error, if any.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Restores a store written by [`IdentityStore::to_json`].
    ///
    /// # Errors
    ///
    /// Returns the parser error for malformed input.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

#[cfg(test)]
#[path = "identity_test.rs"]
mod identity_test;
