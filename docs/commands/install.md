# `install`

```bash

plaesy install
```

Install the `plaesy` CLI to a well-known bin directory. Copies the currently
running binary to `%LOCALAPPDATA%\Plaesy\bin\plaesy.exe` (Windows) or
`$HOME/.local/bin/plaesy` (Unix), then adds that directory to the current user's
PATH when possible. On Windows, it moves the managed directory to the start of user PATH so an
older same-name executable cannot shadow this install. The command never edits machine-wide PATH.
On Unix, it updates the active shell startup file, including Nushell's
`config.nu`; on Windows, it updates the user PATH. Open a new terminal after
installation. If the PATH update fails, it prints manual instructions and
leaves the installed binary in place. When the running binary belongs to a release bundle, the
adjacent packaged `web/` assets are copied beside the installed binary so `plaesy web start` does
not require the Dioxus `dx` development tool.

**No flags.** Detects the running executable and copies it into the managed install directory.

## `version`

```bash
plaesy version
```

Prints the running version, the path of the running binary, and the path of the installed binary
(or that nothing is installed). It does not use the network.

## `update --check`

```bash
plaesy update --check --manifest <PATH>
```

Compares the installed version with the `version` field of a local JSON manifest, for example
`{"version": "0.0.2"}`. The installed version comes from running the installed binary with
`--version`. The command prints whether the install is up to date, behind the manifest, or ahead
of it. It exits 0 in each case and exits 1 only on errors such as a missing or invalid manifest.

The command never contacts a release server. Downloading a new build is not implemented, so
`plaesy update` without `--check` fails with a message. To apply a newer build, build or fetch it
and run its `plaesy upgrade`.

## Clean-install validation

The CI workflow starts with a clean OS account on Linux, macOS, and Windows and uses each runner's
actual home, user configuration, and PATH. It runs the platform installer against the bundle and
checksum produced in that job, then checks PATH discovery from a new shell, commands from the
installed binary, repeat installation, repair, upgrade, uninstall, PATH cleanup, and preservation of
user data. The release workflow repeats this against every OS/architecture bundle before it can
create a draft release.

Both installer scripts accept `PLAESY_BUNDLE_PATH` and `PLAESY_SHA256SUMS_PATH` together to install
a local bundle while retaining the same checksum, extraction, and CLI install steps. CI uses this
path so it can test an unpublished build without a network release.

The opt-in post-install test is `cargo test --locked -p plaesy --test install_e2e -- --ignored --nocapture`.
It writes the current user's persistent PATH and briefly creates a uniquely named sentinel in
Plaesy's user data directory, so run it only on a disposable CI runner or when intentionally testing
that account. It requires `PLAESY_INSTALL_E2E=1` and `PLAESY_E2E_BINARY` to point to the extracted
bundle binary; the platform installer must have run first. Ordinary `cargo test --workspace --locked` skips this
test.

For local development, `make reload` builds the debug binary and runs its `install` command. This
replaces the binary in the normal per-user install directory and ensures that directory is on the
user PATH; it does not create a separate development install path.

For the reproducible install, repair, upgrade, uninstall, and bounded restore checks, see
[install lifecycle verification](install-lifecycle.md). That runbook keeps unavailable deployment
backup/rollback behavior explicitly **UNKNOWN** rather than inferring it from local tests.

See [command index](README.md).
