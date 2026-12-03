//! Checks that the three scheduler commands say what each one schedules (UX-CLI-001).

use super::Cli;
use clap::CommandFactory;

/// The `about` text of the command reached by following `path` from the top-level `plaesy` command.
fn about(path: &[&str]) -> String {
    let mut cmd = Cli::command();
    for name in path {
        cmd = cmd
            .find_subcommand(*name)
            .cloned()
            .unwrap_or_else(|| panic!("missing subcommand {name}"));
    }
    cmd.get_about().map(ToString::to_string).unwrap_or_default()
}

#[test]
fn gap_ux_cli_001_each_scheduler_says_what_it_schedules() {
    let automation = about(&["automation"]);
    let chat = about(&["chat-schedule"]);
    // `memory` forwards its arguments to the memory engine, whose tree holds `schedule`.
    let memory = crate::memory::cli::help_command()
        .find_subcommand("schedule")
        .and_then(|cmd| cmd.get_about().map(ToString::to_string))
        .unwrap_or_default();
    assert!(automation.contains("agent prompt"), "{automation}");
    assert!(chat.contains("/goal"), "{chat}");
    assert!(memory.contains("maintenance"), "{memory}");
    assert_ne!(automation, chat);
    assert_ne!(chat, memory);
}
