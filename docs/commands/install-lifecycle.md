# Install lifecycle verification

This runbook records only lifecycle checks that can be reproduced from this
checkout. It does not establish a production deployment, HA, compliance, or a
release-artifact result when the required bundle is absent.

## Declared profile

The executable profile is a single-user, local installation:

- Unix install path: `$HOME/.local/bin/plaesy`.
- Windows install path: `%LOCALAPPDATA%\Plaesy\bin\plaesy.exe`.
- The installer accepts a local bundle and matching `SHA256SUMS` file through
  `PLAESY_BUNDLE_PATH` and `PLAESY_SHA256SUMS_PATH`.
- User data is outside the install directory and must survive uninstall.

The CI workflow creates disposable release bundles and runs the ignored install
E2E test on Linux, macOS, and Windows. A local checkout without an extracted
bundle cannot reproduce that target check; its status is **UNKNOWN**, not pass.

## Reproducible checks

### Install, repair, upgrade, and uninstall

On a disposable OS account, after building or extracting a platform bundle:

```sh
export PLAESY_INSTALL_E2E=1
export PLAESY_E2E_BINARY=/absolute/path/to/extracted/plaesy
sh scripts/install.sh
cargo test --locked -p plaesy --test install_e2e -- --ignored --nocapture
```

On Windows, run the equivalent PowerShell installer first:

```powershell
$env:PLAESY_INSTALL_E2E = '1'
$env:PLAESY_E2E_BINARY = 'C:\absolute\path\to\extracted\plaesy.exe'
./scripts/install.ps1
cargo test --locked -p plaesy --test install_e2e -- --ignored --nocapture
```

The test proves, on the runner where it executes:

- installed bytes equal the extracted bundle;
- PATH discovery resolves to the managed install;
- repeated install does not duplicate the PATH entry;
- user data survives uninstall;
- a missing install is repaired;
- an intentionally modified installed binary is replaced by `upgrade`;
- uninstall removes the managed binary and PATH entry.

The test writes persistent PATH configuration, so it is intentionally ignored
and must use a disposable account.

### Run-log backup and restore drill

The runstore has a disposable-file restore drill that exercises a bounded,
content-checked backup/restore path and reports the RPO window:

```sh
cargo test --locked -p plaesy-adapter-runstore restore_drill -- --nocapture
```

It verifies that every record present at backup time is restored exactly, that
post-backup records are explicitly outside the restored snapshot, and that a
simulated torn append is reported rather than silently accepted. The test does
not claim a product-level backup scheduler, remote storage, or a deployment
rollback.

### Snapshot corruption fallback

The memory adapter's snapshot tests exercise disposable snapshot reuse and
fallback after corruption:

```sh
cargo test --locked -p plaesy-adapter-memory snapshot -- --nocapture
```

These are local cache-rebuild checks, not backup/restore of the vault's durable
notes, task records, run records, or messages.

## Evidence boundary

| Lifecycle claim | Status | Evidence or limitation |
| --- | --- | --- |
| Clean install, PATH discovery, repair, upgrade replacement, uninstall | VERIFIED only when the ignored `install_e2e` runs with a real extracted bundle | `tests/install_e2e.rs`; CI/release workflows provide the bundle. |
| Run-log backup and restore integrity | VERIFIED for the bounded local drill | `plaesy-adapter-runstore::restore_drill`. |
| Corrupt snapshot fallback | VERIFIED for the rebuildable memory index cache | `plaesy-adapter-memory` snapshot tests. |
| Backup/restore of task, run, and message stores as one product operation | UNKNOWN | No single product backup/restore command or deployment artifact is present in this checkout. |
| Checkpoint metadata/store ownership, retention, size pruning, and exclusion of the backup store from its own snapshot | UNKNOWN | No reproducible deployment backup implementation or artifact is present. |
| Restore preview, conflict preservation, recovery-point creation, partial/failed restore reporting, repeated restore, and interrupted restore | UNKNOWN | No product restore-preview workflow is exposed by the current CLI. |
| Failed upgrade transaction rollback | UNKNOWN | `upgrade` replacement and `repair` are tested; a failed-upgrade rollback contract is not exposed. |
| Secret backup/restore handling | UNKNOWN | The installer consumes bundles/checksums only; no secret-bearing backup workflow is implemented here. |
| HA, compliance, production RPO/RTO, or target-environment acceptance | UNKNOWN | These require an authorized deployment profile and artifacts outside this checkout. |

Do not convert an UNKNOWN row into a pass from local unit tests alone.
