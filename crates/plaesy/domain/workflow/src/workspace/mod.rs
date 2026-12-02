//! Isolated workspace sessions for parallel coding (spec R8, `feature-deliver-selected-visual-workspace-and-parallel-coding-workflow`).
//!
//! This module holds the rules only: session identity, the session lifecycle, and the decision
//! for each file when a session is integrated into the main checkout. It does no I/O. The git
//! worktree and file operations live in `plaesy-adapter-worktree`.
//!
//! Integration compares git blob ids, never timestamps. A file is applied only when the main
//! checkout still holds the blob the session started from. Otherwise the main file is left
//! alone and the session's version is kept for recovery.

/// Longest accepted session id.
pub const MAX_SESSION_ID_LEN: usize = 40;

/// Lifecycle of one session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// The worktree exists and the session can still change files.
    Active,
    /// All non-conflicting changes were applied to the main checkout.
    Integrated,
    /// The worktree and its branch were removed.
    Removed,
}

impl SessionState {
    /// Stable label stored in the session file.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Integrated => "integrated",
            Self::Removed => "removed",
        }
    }

    /// Parses a label written by [`SessionState::label`].
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "active" => Self::Active,
            "integrated" => Self::Integrated,
            "removed" => Self::Removed,
            _ => return None,
        })
    }
}

/// An event that changes a session's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEvent {
    /// Changes were integrated and no conflict remains.
    Integrate,
    /// The worktree was removed.
    Remove,
}

/// Why a session transition was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTransitionError {
    pub state: SessionState,
    pub event: SessionEvent,
}

impl std::fmt::Display for SessionTransitionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "session in state {} cannot apply {:?}",
            self.state.label(),
            self.event
        )
    }
}

impl std::error::Error for SessionTransitionError {}

/// Pure transition for a session. A removed session accepts nothing.
///
/// # Errors
///
/// Returns [`SessionTransitionError`] when the event is not allowed in the current state.
pub fn transition(
    state: SessionState,
    event: SessionEvent,
) -> Result<SessionState, SessionTransitionError> {
    match (state, event) {
        (SessionState::Active, SessionEvent::Integrate) => Ok(SessionState::Integrated),
        (SessionState::Active | SessionState::Integrated, SessionEvent::Remove) => {
            Ok(SessionState::Removed)
        }
        _ => Err(SessionTransitionError { state, event }),
    }
}

/// Checks a session id: 1 to [`MAX_SESSION_ID_LEN`] characters from `a-z`, `0-9`, and `-`,
/// not starting or ending with `-`. The id is used in branch and folder names.
///
/// # Errors
///
/// Returns the reason the id is refused.
pub fn validate_session_id(id: &str) -> Result<(), &'static str> {
    if id.is_empty() || id.len() > MAX_SESSION_ID_LEN {
        return Err("session id must be 1 to 40 characters");
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err("session id may contain only a-z, 0-9 and '-'");
    }
    if id.starts_with('-') || id.ends_with('-') {
        return Err("session id must not start or end with '-'");
    }
    Ok(())
}

/// What integration does with one changed file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// The main checkout still matches the session's starting point: write the session version.
    Apply,
    /// The main checkout already has the session's version (or the file is absent in both).
    Unchanged,
    /// The main checkout changed since the session started and differs from the session.
    Conflict,
}

/// Decides one file from three blob ids: `base` (the file at the session's starting commit),
/// `main` (the file in the main checkout now), and `session` (the file in the session worktree
/// now). `None` means the file does not exist on that side.
///
/// The result is the same when run again after a successful apply, so integration is idempotent.
#[must_use]
pub fn decide(base: Option<&str>, main: Option<&str>, session: Option<&str>) -> Decision {
    if main == session {
        Decision::Unchanged
    } else if main == base {
        Decision::Apply
    } else {
        Decision::Conflict
    }
}

/// Checks the number of changed paths in one session against its budget. A budget keeps a
/// worker from touching more paths than the operator approved. It does not confine the worker:
/// a process can still write outside its worktree (see the task contract for the boundary).
///
/// # Errors
///
/// Returns the number of changed paths and the budget when the budget is exceeded.
pub fn check_change_budget(changed: usize, max_paths: usize) -> Result<(), (usize, usize)> {
    if changed > max_paths {
        Err((changed, max_paths))
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "workspace_test.rs"]
mod workspace_test;
