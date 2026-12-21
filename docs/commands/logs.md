# `plaesy logs`

Read recent local diagnostic trace events from `.plaesy/trace.jsonl`. Tracing is opt-in; this command does not enable tracing or reconstruct events recorded before tracing was enabled. The trace contains events only from instrumented code paths, not a general system or application log. Current trace records include provider error text; protect the file as potentially sensitive and review it before sharing.

```sh
plaesy logs
```

By default, prints the most recent 100 valid JSON lines. Use `--limit <N>` to change that count or `--file <PATH>` to read another trace file. `PLAESY_TRACE` selects the trace file for instrumented processes; value `1`, `true`, or `on` selects `.plaesy/trace.jsonl`, while another non-empty value is treated as a path. An explicit `--file` overrides the environment variable for the reader.

Malformed non-empty lines are skipped and counted in a warning on stderr. Missing trace files produce a notice and successful exit. Trace write failures are best-effort and do not fail the operation that emitted the event.

```sh
PLAESY_TRACE=1 plaesy <instrumented-command>
plaesy logs --limit 20
```

`telemetry` is separate: it summarizes command runs from `.plaesy/telemetry.jsonl`; see [telemetry](telemetry.md). Run `plaesy logs --help` for exact options.
