//! Permission-gated OS automation (spec R9, R10; task
//! `high_feature-deliver-selected-approved-os-automation-workflow`).
//!
//! An action runs only when four checks pass, in this order. Each refusal names the check
//! that stopped it:
//!
//! 1. a pin exists (the owner's local `.plaesy/os-automation.json`); without one nothing runs;
//! 2. the running platform is the pinned platform;
//! 3. the pin allows this action;
//! 4. the action has a grant in the approval store, and external effects are enabled.
//!
//! The pin is owner state, not repository content. An action's input cannot widen it.
//! This module performs no I/O. The sandboxed filesystem work is in `plaesy-adapter-runtime`.

use crate::policy::{may_run, Block, Effect};
use std::path::{Component, Path};

/// Platforms the pin can name. Only the platform the process runs on can match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Microsoft Windows.
    Windows,
    /// Linux.
    Linux,
    /// Apple macOS.
    MacOs,
}

impl Platform {
    /// The platform this binary was built for, or `None` when it is not one of the three.
    #[must_use]
    pub fn current() -> Option<Self> {
        if cfg!(windows) {
            Some(Self::Windows)
        } else if cfg!(target_os = "linux") {
            Some(Self::Linux)
        } else if cfg!(target_os = "macos") {
            Some(Self::MacOs)
        } else {
            None
        }
    }

    /// Parses the pin name: `windows`, `linux`, or `macos`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "windows" => Some(Self::Windows),
            "linux" => Some(Self::Linux),
            "macos" => Some(Self::MacOs),
            _ => None,
        }
    }

    /// Pin name of the platform.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::MacOs => "macos",
        }
    }
}

/// Actions the workflow knows. Each one touches only the sandbox root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Read one file inside the sandbox.
    ReadFile,
    /// Create or replace one file inside the sandbox.
    WriteFile,
    /// List the entries of one directory inside the sandbox.
    ListDir,
}

impl Action {
    /// Parses the action name: `read_file`, `write_file`, or `list_dir`.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "read_file" => Some(Self::ReadFile),
            "write_file" => Some(Self::WriteFile),
            "list_dir" => Some(Self::ListDir),
            _ => None,
        }
    }

    /// Action name, as written in the pin.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReadFile => "read_file",
            Self::WriteFile => "write_file",
            Self::ListDir => "list_dir",
        }
    }

    /// Approval id under which a grant for this action is stored.
    #[must_use]
    pub fn grant_id(self) -> String {
        format!("os.{}", self.as_str())
    }
}

/// The owner's pin: the one platform, the actions allowed on it, and the sandbox root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The only platform on which actions run.
    pub platform: Platform,
    /// Actions allowed on that platform. Anything else is refused.
    pub actions: Vec<Action>,
    /// Absolute folder that every path must stay inside.
    pub sandbox_root: String,
}

/// Why an action was refused. The order of the variants is the order of the checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// No pin file: nothing is allowed.
    NoPin,
    /// The running platform is not the pinned one.
    PlatformNotPinned,
    /// The pin does not allow this action.
    ActionNotPinned,
    /// External effects are off for this deployment.
    ExternalEffectsDisabled,
    /// No grant exists for this action.
    GrantRequired,
}

impl Refusal {
    /// Stable reason string for audit and output.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::NoPin => "no_pin",
            Self::PlatformNotPinned => "platform_not_pinned",
            Self::ActionNotPinned => "action_not_pinned",
            Self::ExternalEffectsDisabled => "external_effects_disabled",
            Self::GrantRequired => "approval_required",
        }
    }
}

/// Decides whether `action` may run, applying the four checks in order.
///
/// # Errors
///
/// Returns the first check that fails.
pub fn decide(
    pin: Option<&Pin>,
    platform: Option<Platform>,
    action: Action,
    granted: bool,
    external_effects: bool,
) -> Result<(), Refusal> {
    let pin = pin.ok_or(Refusal::NoPin)?;
    if platform != Some(pin.platform) {
        return Err(Refusal::PlatformNotPinned);
    }
    if !pin.actions.contains(&action) {
        return Err(Refusal::ActionNotPinned);
    }
    match may_run(Effect::External, granted, external_effects) {
        Ok(()) => Ok(()),
        Err(Block::ExternalEffectsDisabled) => Err(Refusal::ExternalEffectsDisabled),
        Err(Block::ApprovalRequired) => Err(Refusal::GrantRequired),
    }
}

/// Parses the pin file:
/// `{"platform": "...", "actions": ["..."], "sandbox_root": "<absolute path>"}`.
///
/// # Errors
///
/// Returns a message naming the first field that is missing or invalid.
pub fn parse_pin(text: &str) -> Result<Pin, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| format!("pin is not valid JSON: {error}"))?;
    let platform_name = value
        .get("platform")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "pin needs a platform string".to_owned())?;
    let platform = Platform::parse(platform_name)
        .ok_or_else(|| format!("unknown platform: {platform_name}"))?;

    let items = value
        .get("actions")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "pin needs an actions array".to_owned())?;
    let mut actions = Vec::new();
    for item in items {
        let name = item
            .as_str()
            .ok_or_else(|| "actions must be strings".to_owned())?;
        let action = Action::parse(name).ok_or_else(|| format!("unknown action: {name}"))?;
        if !actions.contains(&action) {
            actions.push(action);
        }
    }

    let sandbox_root = value
        .get("sandbox_root")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "pin needs a sandbox_root string".to_owned())?
        .to_owned();
    if !Path::new(&sandbox_root).is_absolute() {
        return Err("sandbox_root must be an absolute path".to_owned());
    }
    Ok(Pin {
        platform,
        actions,
        sandbox_root,
    })
}

/// True when `relative` is a non-empty path with only normal components: no root, no drive
/// prefix, no `.`, and no `..`.
#[must_use]
pub fn relative_path_ok(relative: &str) -> bool {
    let path = Path::new(relative);
    !relative.is_empty()
        && !path.is_absolute()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

#[cfg(test)]
#[path = "os_automation_test.rs"]
mod os_automation_test;
