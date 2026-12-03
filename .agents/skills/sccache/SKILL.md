---
name: sccache
description: "Use when configuring or debugging sccache."
---

# sccache

Use sccache as compiler wrapper/cache to reuse compilation outputs. It supports local disk and configured remote storage; cache hits depend on compiler inputs/options matching, and not every compilation is cacheable.

## Start with discovery

- Identify OS, shell, compiler/toolchain, build system, language, CI environment, and local vs shared cache needs.
- Check `sccache --version`, `sccache --help`, and relevant subcommand help. Consult current upstream docs before relying on backend names, configuration keys, or version-specific behavior.
- Inspect existing project/CI configuration before editing. Keep credentials out of source files and logs.

## Install and integrate

- Prefer platform-documented package manager or official release instructions; verify executable and version.
- Rust: set `RUSTC_WRAPPER=sccache` for Cargo builds. Use `RUSTC_WORKSPACE_WRAPPER` only when its distinct workspace-wrapper semantics are intended. Confirm Cargo invokes wrapper and inspect stats.
- C/C++: configure build system compiler launcher (e.g. CMake `CMAKE_C_COMPILER_LAUNCHER=sccache` and `CMAKE_CXX_COMPILER_LAUNCHER=sccache`) or use project's supported wrapper method. Do not replace compilers blindly.
- CI: use stable, appropriately isolated backend and provide credentials through CI secrets. Avoid writable namespaces shared across untrusted tenants.

## Configure cache

- Use environment variables for simple/local setup and documented config for backend-specific settings. Confirm precedence for installed version.
- Cache directory/size and remote backend configuration vary by version. Do not invent keys; check upstream `docs/Configuration.md` and examples.
- Treat credentials and endpoints as secrets. Never print, commit, or expose them in examples.
- Confirm network, permissions, TLS, storage policy, and cache namespace before enabling remote writes.

## Verify behavior

1. Run representative build through intended wrapper.
2. Repeat unchanged; inspect `sccache --show-stats` or version-supported stats for hits.
3. Change controlled source input and rebuild to confirm invalidation; restore it afterward.
4. Use `sccache --stop-server` only when appropriate; it stops local daemon and may affect other builds.
5. Distinguish cache miss, unsupported invocation, and backend failure using stats/logs. Verify build correctness independently.

Do not clear caches or stop shared daemons without checking impact. Successful build alone does not prove cache hits.

## Troubleshooting

- No hits: verify wrapper invocation, stats, compiler path/version/arguments, build directory behavior, source/header inputs, and invocation support.
- Remote errors: verify endpoint reachability, TLS, credential availability without exposing values, permissions, config syntax, and version compatibility.
- Slow builds: compare cold/warm timing, local vs remote latency, compression, cache size. Cache helps only when lookup/transfer costs less than recompilation.
- Rust: inspect Cargo environment and wrapper selection. Do not assume build scripts or linking are cached.
- Do not promise cross-platform/toolchain reuse; validate exact compiler, target, flags, and backend combination.

## Sources

- Upstream: https://github.com/mozilla/sccache
- Configuration: https://github.com/mozilla/sccache/blob/main/docs/Configuration.md
- Architecture: https://github.com/mozilla/sccache/blob/main/docs/Architecture.md

Re-check upstream references for version-sensitive options.