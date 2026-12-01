# Rust Coding Style and API Design

## Idiomatic code and naming

- Prefer simple, clear code; small functions and early returns where they improve readability.
- Crates/modules: short `snake_case`, without redundant crate-name prefixes. Types/traits: `UpperCamelCase`; functions, variables, and modules: `snake_case`; constants/statics: `SCREAMING_SNAKE_CASE`.
- Use `new`/`with_*` for constructors and `from_*`/`try_from_*`, `as_*`/`to_*`/`into_*` according to conversion and ownership semantics.
- Use single-letter generic names only when conventional and obvious; otherwise descriptive type parameters.
- `///` documents public API (begin with a one-sentence summary); `//!` explains crate purpose. Implementation comments explain why, not what.

## Types, ownership, and traits

- Make invalid states hard to represent: use enums with data instead of boolean/string flags, `Option` rather than sentinels, and newtypes for domain values.
- Prefer borrowing (`&T`, `&mut T`) over cloning. Use `Cow` where a caller may borrow or provide owned data; make lifetimes explicit when they clarify a necessary relationship.
- Accept generics or `impl Trait` where useful; return concrete types unless dynamic dispatch is needed. Derive standard traits when appropriate.
- Keep items private by default; prefer `pub(crate)` for internal sharing and minimize public API surface.
- Use sealed traits only when intentionally restricting downstream implementations.

## Modules and architecture

- Keep reusable logic in a library/shared layer; keep CLI, MCP, and other adapters focused on protocol translation and dependency wiring.
- Put binaries in `src/bin/` or dedicated binary crates; keep reusable crate behavior in `src/lib.rs`.
- Choose `foo.rs` + `foo/` or `mod.rs` consistently with the project.
- Trace existing crate ownership/dependencies before moving behavior. Verify adapters invoke the same shared behavior after architectural changes.

## Errors and API design

- Use custom error enums implementing `std::error::Error` for library errors; `thiserror` may reduce boilerplate. Use `anyhow` for application-level aggregation when callers do not need to match variants.
- Propagate errors with `?`; add context at boundaries. Choose one layer to log/report rather than logging and returning the same error at every layer.
- Use builders for many optional fields; implement `Default` only when a meaningful default exists. Avoid public fields when invariants must be maintained; expose accessors.
- Document `# Errors`, `# Panics`, and `# Examples` where relevant. Keep public docs and examples compiling.

## Serialization

- `serde` derives are common; use explicit renames for wire-format differences. Validate untrusted input after deserialization at the boundary.

## Concurrency and async

- Use `std::thread` or scoped threads according to ownership needs; `Send`/`Sync` bounds express thread safety. Do not add `unsafe impl` without proving soundness.
- Follow the project's async runtime. Async functions return futures; do not block inside them. Treat `.await` as a yield point and keep critical sections short.
- Prefer channels for message passing; use `Arc<Mutex<T>>` or `RwLock` when shared state is appropriate, and minimize lock scope.

## Performance

- Avoid unnecessary clones, `to_owned`, and intermediate collections; reserve known capacities when useful.
- Measure before optimizing. Use the project's benchmark/profiling setup (for example Criterion, `cargo flamegraph`, or `perf`) before considering unsafe or hand-rolled optimizations.

## Quick idiom reminders

- Parse into a typed representation at boundaries rather than repeatedly validating loosely typed values.
- Use `?` for recoverable errors; reserve panics for justified invariant violations.
- Avoid wildcard matches for business-critical enums when exhaustive handling is important.
- Do not discard `Result` values silently.
