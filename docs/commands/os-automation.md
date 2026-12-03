# OS automation (permission-gated)

`plaesy os-automation run --action <read_file|write_file|list_dir> --path <relative> [--content-file <file>]` runs one filesystem action inside a sandbox. It is refused unless the owner has pinned the platform, the allowed actions, and the sandbox folder. Nothing runs by default.

## The pin (owner state)

Create `.plaesy/os-automation.json` in the project. It is local state and is not committed.

```json
{
  "platform": "windows",
  "actions": ["read_file", "list_dir"],
  "sandbox_root": "C:\\Users\\you\\sandbox"
}
```

- `platform` is `windows`, `linux`, or `macos`. The action runs only when the binary runs on that platform.
- `actions` lists what is allowed: `read_file`, `write_file`, `list_dir`. Anything else is refused.
- `sandbox_root` must be an absolute path to an existing folder. Every path stays inside it.

The pin is the owner's decision. Inputs to a command cannot widen it, and a missing pin refuses every action.

## Approved pin (decision 2026-12-02)

The owner approved this pin. Platform `windows`; actions `read_file`, `write_file`, `list_dir`; sandbox root `C:/Users/User/.plaesy/sandbox` (created for this purpose). The pin file lives at `.plaesy/os-automation.json` in the project and is not committed. Changing the platform, the actions, or the sandbox needs a new owner decision.

## Grants and external effects

Each action also needs:

1. a grant for that action: `plaesy approvals approve os.read_file` (or `os.write_file`, `os.list_dir`);
2. external effects on for this deployment: `PLAESY_EXTERNAL_EFFECTS=1`.

## Checks, in order

| Check | Refusal reason |
|---|---|
| Pin exists | `no_pin` |
| Running platform is the pinned one | `platform_not_pinned` |
| Pin allows the action | `action_not_pinned` |
| External effects are on | `external_effects_disabled` |
| Grant exists | `approval_required` |
| Path is relative, has no `..`, and resolves inside the sandbox | `path_outside_sandbox` |

A refused action changes nothing, and the decision is appended to `.plaesy/audit.log` with the action name and the reason.

## Confinement

- The sandbox root and the target are canonicalized, so symlinks and junctions are resolved. The result must stay under the root.
- A dangling symlink is refused, because writing through it could create a file outside the sandbox.
- `write_file` takes its bytes from `--content-file`. The audit log never stores content or paths.

## Output

- `read_file` prints the file's text to stdout.
- `write_file` prints the byte count and the SHA-256 of the content.
- `list_dir` prints the entry names, sorted.

## Limits

- Actions are synchronous filesystem calls. Cancel is honored before the write, and there is no separate timeout.
- The actions keep the host user's permissions. This is a path boundary, not an isolation boundary.
- A process that swaps a path between the check and the write is not covered.
- Platform support is only what the owner pins. The repository does not decide it.
