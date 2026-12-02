# Investigate, build, and compare workflow

`plaesy workflow run --spec <file.json> [--run <id>]` runs an ordered list of stages. Each stage runs one program as a bounded child process, and the run ends with a verdict on the criteria you name in the spec. It is for checks such as "does this build give the same output as the incumbent" where the answer must come from recorded evidence, not from a claim in a log.

## Spec

```json
{
  "name": "compare-version",
  "stages": [
    {
      "id": "revision",
      "program": "C:\\Tools\\plaesy.exe",
      "args": ["--version"],
      "work_dir": ".",
      "timeout_secs": 60,
      "idempotent": true
    }
  ],
  "criteria": [
    {"id": "C1", "stage": "revision", "field": "exit", "expected": "0"},
    {"id": "C2", "stage": "revision", "field": "output_head", "expected": "plaesy 0.1.0"}
  ]
}
```

- `program` must be an absolute path. A bare name is refused, because there is no `PATH` lookup.
- `work_dir` is relative to the folder of the spec file. The default is `.`.
- `timeout_secs` defaults to 60. The process tree is killed when the timeout passes.
- `idempotent` defaults to `false`. Set it to `true` only when running the stage again cannot change anything that matters (see Recovery).
- `field` is one of `exit` (the exit code, as text), `output_sha256` (hash of the complete stdout), or `output_head` (the first line of stdout, without control characters, at most 200 characters).

## Approval and effects

The spec is repository content, so it cannot grant anything:

1. Each program must be approved for this project: `plaesy approvals approve exec:<absolute program path>`.
2. External effects must be on for this deployment: `PLAESY_EXTERNAL_EFFECTS=1`.

Both checks run before a stage starts. A refused stage runs nothing and writes no start record. Every decision is appended to `.plaesy/audit.log`.

## Evidence and verdict

Each finished stage writes one evidence record to `.plaesy/workflow.log`: the argv, the names (not values) of the environment variables passed, the exit code, the output hash, and the output head. The printed report shows the same fields.

The verdict is one of:

- `pass`: every criterion has evidence and matches.
- `fail`: at least one criterion has evidence that does not match.
- `unknown`: no criterion fails, but at least one has no evidence (a stage was refused, interrupted, or not reached), or the spec has no criteria.

A criterion is never passed by the text a stage prints. The command exits with status 0 only for `pass`.

## Recovery

Running the same run id again (the default id is the spec `name`) resumes the run:

- a stage that is done is not run again;
- a stage that was started and not finished runs again only when it is `idempotent`;
- otherwise the run stops at that stage with `interrupted by a restart`, so a side effect is not doubled. An operator decides what to do next.

## Limits

- The stage runs as a host process with the host's permissions. It is not a sandbox. Container or VM isolation is still required before real tools run (see `plaesy-adapter-runtime`).
- The source revision is whatever the stage prints. Choose a command that reports the revision you mean (for example, `git rev-parse HEAD` in the repository under test).
- The compare criteria come from the spec. The concrete criteria for the incumbent comparison are not decided yet; they belong to the open audit task `high_chore-complete-evidence-backed-feature-audit-for-11-incumbents`.
