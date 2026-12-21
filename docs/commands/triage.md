# `plaesy triage`

Create a redacted local diagnostics bundle for a bug report. The command does not send data.

```sh
plaesy triage [--out <FILE>]
```

Without `--out`, the bundle is printed to stdout. With `--out <FILE>`, the command writes the bundle to that path (replacing an existing file) and prints the destination notice to stderr. The bundle includes Plaesy version, OS and architecture, Git version when available, whether the current directory is inside a Plaesy project, configured delegate provider names/kinds/statuses, and collection notes. Output passes through Plaesy's secret redactor, but review it before sharing: redaction is not a guarantee that every sensitive detail is removed. Run `plaesy triage --help` for exact options.
