//! Unit tests for `gateway.rs`, included via `#[path]`.

use super::*;

#[test]
fn gap_ux_gateway_003_interval_help_says_it_is_a_fallback() {
    let cmd = <ServeArgs as clap::Args>::augment_args(clap::Command::new("serve"));
    let help = cmd
        .get_arguments()
        .find(|arg| arg.get_long() == Some("interval"))
        .and_then(|arg| arg.get_help())
        .map(ToString::to_string)
        .unwrap_or_default();
    assert!(help.to_lowercase().contains("fallback"), "{help:?}");
    assert!(!help.contains("Seconds between polls"), "{help:?}");
}

#[test]
fn escape_sequences_are_stripped_before_terminal_output() {
    let clear = terminal_safe("\u{1b}[2J\u{1b}[H");
    assert_eq!(clear, "[2J[H");
    assert!(!clear.contains('\u{1b}'), "{clear:?}");
}

#[test]
fn osc_clipboard_sequence_loses_its_escape_and_bell() {
    let out = terminal_safe("\u{1b}]52;c;aGVsbG8=\u{7}");
    assert!(!out.contains('\u{1b}') && !out.contains('\u{7}'), "{out:?}");
    assert_eq!(out, "]52;c;aGVsbG8=");
}

#[test]
fn carriage_return_cannot_overwrite_the_line() {
    let out = terminal_safe("ok\rFAKE");
    assert!(!out.contains('\r'), "{out:?}");
    assert_eq!(out, "okFAKE");
}

#[test]
fn c1_control_characters_are_stripped() {
    let out = terminal_safe("\u{9b}31mmerah");
    assert!(!out.contains('\u{9b}'), "{out:?}");
    assert_eq!(out, "31mmerah");
}

#[test]
fn line_feeds_and_tabs_are_kept() {
    assert_eq!(
        terminal_safe("[pesan baru]\n\tdari: a"),
        "[pesan baru]\n\tdari: a"
    );
}

#[test]
fn ordinary_text_including_unicode_is_unchanged() {
    let text = "Selamat pagi, résumé ✓ 👋 — 日本語";
    assert_eq!(terminal_safe(text), text);
}

#[test]
fn identity_control_characters_are_visible_escapes() {
    assert_eq!(
        terminal_visible("chat-\rFAKE\u{1b}[2J"),
        "chat-\\u{d}FAKE\\u{1b}[2J"
    );
}

/// A writer whose pipe is closed, as after `plaesy gateway serve | head -1` exits.
struct ClosedPipe;

impl Write for ClosedPipe {
    fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn gap_bug_gateway_002_closed_stdout_is_an_error_not_a_silent_park() {
    assert!(write_line(&mut ClosedPipe, "pesan").is_err());
    let mut buf = Vec::new();
    write_line(&mut buf, "halo").expect("write to a buffer");
    assert_eq!(buf, b"halo\n");
}
