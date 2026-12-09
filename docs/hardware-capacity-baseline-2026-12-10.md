# Local hardware capacity baseline (2026-12-10)

Status: measured on the current Windows development host. This is a local
development/test profile, not a deployment qualification. Deployment capacity
remains `UNKNOWN` until the target profile is measured.

Task: `high_chore-establish-local-hardware-capacity-baseline`.

Related inventory: [CLI and API feature inventory](features/README.md).

## Scope and safety

Measurements used repository revision
`adbafee55bd3bd05c6de7a8af936db1c90ca9d73` (`main`) and the pinned Rust
configuration in `rust-toolchain.toml`. Commands ran from the repository root
at `2026-12-10T00:19:14+07:00` or later. Only synthetic/disposable build and
test outputs were used. No production system, credentials, or user data was
accessed.

A clean build was not run: the C: volume had 15,152,603,136 bytes available
before measurement, and the existing `target/` directory was already 24 GB.
Deleting it or creating a second clean target could consume unsafe disk
headroom. Measurements are therefore incremental/warm measurements. The
observed free space remained about 15.15 GB after the runs. No unrelated data
was deleted.

The explicit safety rule for this pass was to retain the existing target,
use one Cargo build job, stop if the free-space check approached the existing
15 GB margin, and use only the repository's focused test with no external
services. Peak process RSS was not available from the permitted sampler and is
reported as `NOT MEASURED` rather than inferred.

## Host allocation and actual resources

Source commands:

```text
cmd.exe /c ver
Get-CimInstance Win32_OperatingSystem
Get-CimInstance Win32_ComputerSystem
Get-CimInstance Win32_Processor
Get-CimInstance Win32_VideoController
Get-CimInstance Win32_PageFileUsage
df -P -B1 .
```

Observed values:

- OS: Microsoft Windows 11 Home, version `10.0.26300`, build `26300`, 64-bit.
- Hardware: HP Pavilion Laptop 15-eh1xxx, reported by Windows as a physical
  laptop. `HypervisorPresent` was `True`; this does not establish a full VM
  boundary.
- CPU: AMD Ryzen 7 5700U with Radeon Graphics; 8 physical cores and 16 logical
  processors; WMI `MaxClockSpeed` 1801 MHz.
- Installed RAM: 25,045,688,320 bytes (about 23.33 GiB).
- Available RAM in the captured sample: 6,867,100 KiB (about 6.55 GiB).
  This is a point-in-time sample, not an idle or sustainable baseline.
- Pagefile: `C:\pagefile.sys`, allocated base size 19,679 MB, current usage
  3,876 MB in the captured sample.
- C: volume: 254,866,710,528 bytes total and 15,152,603,136 bytes available
  before the benchmark. The final check reported 15,153,909,760 bytes
  available.
- Visible display adapter: AMD Radeon(TM) Graphics, reported adapter RAM
  536,870,912 bytes, driver `31.0.12044.3`. Accelerator compute capability
  and performance were not measured and remain `UNKNOWN`.
- No cgroup files were available under `/sys/fs/cgroup/` in this MSYS
  environment. Windows job/container limits were not separately established.

## Toolchain and runtime availability

Source commands:

```text
rustc -Vv
cargo -V
cat rust-toolchain.toml
command -v docker; docker version --format '{{.Server.Version}}'
command -v podman; podman info --format '{{.Version.Version}}'
```

Observed values:

- `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, host
  `x86_64-pc-windows-msvc`, LLVM `23.1.1`.
- `cargo 1.99.1 (5f94df478 2026-08-27)`.
- `rust-toolchain.toml` pins channel `1.99.1` with `rustfmt` and `clippy`.
- Docker was not found. Podman was not found. Container build duration and
  resource peaks are `NOT MEASURED`; container capability is not inferred from
  their absence.

## Rust build measurements

Test discovery and each benchmark used the exact commands below:

```bash
CARGO_BUILD_JOBS=1 cargo test -p plaesy --locked --test architecture_test -- --list
CARGO_BUILD_JOBS=1 cargo build -p plaesy --locked
```

The build command was repeated three times with the existing repository
`target/` retained. A Bash millisecond timestamp surrounded each exact Cargo
command. All commands exited 0. Cargo reported the existing `esaxx-rs` MSVC
warning about ignoring `-std=c++11`; it did not fail the build.

| Run | Wrapper elapsed | Cargo reported elapsed | Exit | Peak process RSS |
| --- | ---: | ---: | ---: | --- |
| 1 | 10.554 s | 9.66 s | 0 | `NOT MEASURED` |
| 2 | 2.195 s | 1.92 s | 0 | `NOT MEASURED` |
| 3 | 2.011 s | 1.76 s | 0 | `NOT MEASURED` |

Run 1 rebuilt cached workspace artifacts; runs 2 and 3 were incremental/warm.
A clean-build duration and parallel-build capacity were not established.

## Focused test measurements

Test discovery listed three architecture tests. The selected focused workload
was the synthetic repository architecture assertion:

```bash
CARGO_BUILD_JOBS=1 cargo test -p plaesy --locked \
  --test architecture_test -- \
  --exact domain_crates_do_not_depend_on_io_crates
```

The command was repeated three times. Every run reported `1 passed; 0 failed;
0 ignored; 0 measured; 2 filtered out` and exited 0.

| Run | Wrapper elapsed | Test body time | Exit | Peak process RSS |
| --- | ---: | ---: | ---: | --- |
| 1 | 11.096 s | 8.68 s | 0 | `NOT MEASURED` |
| 2 | 3.377 s | 1.42 s | 0 | `NOT MEASURED` |
| 3 | 3.783 s | 1.62 s | 0 | `NOT MEASURED` |

The first run included test-profile compilation; later runs reused the built
test artifacts. No application behavior or production data was exercised.

## Local feasibility and limits

This host supports bounded local Rust development and focused-test work when
one Cargo build job is used and existing artifacts are reused. The main
observed constraint is filesystem headroom: the repository `target/` directory
was 24 GB while the C: volume had about 15.15 GB available. The captured RAM
sample had about 6.55 GiB available, but this was not a sustained capacity
measurement.

The following remain `UNKNOWN` or `NOT MEASURED` rather than being generalized:

- target deployment CPU, RAM, swap, disk, cgroup/job limits, and provider;
- production capacity, multi-zone/HA capability, and cutover thresholds;
- accelerator compute performance;
- Docker/Podman container build performance;
- clean-build duration and peak CPU/RAM/disk resource use;
- parallel Cargo-build capacity and maximum workload before a latency
  threshold.

This record updates the local development/test assumption only. It does not
set production NFRs, deployment topology, a supported platform matrix, or
cutover thresholds.

## Follow-up

- Before a clean or parallel build benchmark, provision additional disk
  headroom and record an owner-approved safety floor; do not delete unrelated
  caches or data.
- Measure container builds only on a host where a container runtime is
  explicitly installed and disposable.
- Qualify deployment capabilities separately on the target profile; this local
  record must not be used as deployment evidence.
