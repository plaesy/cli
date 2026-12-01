# Plaesy FigCraft — Prototype Journey Audit

Status audit: 2026-11-24  
Baseline artifact reviewed: `docs/Plaesy.figcraft` (96 frames, 5,832 nodes; counts from the inspected snapshot).  
Recovery working copy: `docs/Plaesy-session-recovery-v4.figcraft` (opened after save; `dirty: false`). The original file is still modified and must not be replaced until its external-write conflict is reconciled.
Scope: UI/UX prototype coverage and navigability only; not production feature parity.  
Validation: 1,146 navigate actions inspected; 0 missing destination-node IDs; only frame 508 (`Plaesy / Flow editor — target concept`) has no outgoing navigate action. This structural check does not prove semantic correctness or playability.

## Executive result

The file contains many product surfaces and 3 declared flows, but it is **not yet a complete, coherent end-to-end prototype**. Inspection found a task-flow metadata mismatch, at least one incorrect task-review destination, confirmation-dialog wiring that does not match the declared flow, and multiple concept screens without end-to-end recovery/interactions. Therefore do not claim replacement-level coverage for Jira, ClickUp, Hermes, Hermes Harness, or OpenBot based on frame count.

## Evidence and verified issues

Visual evidence: FigCraft rendered frames 2435, 2465, 957 and 986 individually. On frame 2465, the rendered screen is titled “Check task before creating” with a “Create task” CTA and an English task summary, but a large light-gray Indonesian approval card (“Menunggu”, “Setuju / Tolak”) overlays and obscures the task details. This is visibly inconsistent with the surrounding dark Plaesy UI and blocks review content. Frame 957 renders as a full-page confirmation card (“Complete this task?”), not as a modal dialog; its own primary action confirms completion. Therefore the `ConfirmDialog` component/metadata and actual page structure are not aligned. This visual observation is based on the rendered frames, not on a live user interaction.

Frame 2435 and 986 were rendered, but not fully reviewed for all text/layout details in this pass.

### Structural navigation validation

A script inspected every node interaction in the archive: 1,146 `navigate` actions, zero destinations missing from the node table. Exactly one frame has zero outgoing navigation actions: frame 508, `Plaesy / Flow editor — target concept`. This only validates destination existence and per-frame edge presence; it does not prove the click target is appropriate, that controls are visually accurate, or that all screens are reachable from the declared starts.

There are duplicate frame names: `Plaesy / Review new task — target workflow` appears at IDs 2465 and 5708. Audit findings tied to ID 2465 must not be assumed to apply to 5708 without separate inspection.

### Journey status corrections

- Frames 1616 (Offline recovery) and 2048 (Change conflict resolution) have no outgoing navigation interactions in the inspected archive; they are not recoverable interactive flows yet.
- Frame 2075 (Permission denied recovery) has Back actions to frame 1921.
- Mobile journey frames are 2022 (Create task), 2172 (Review), 2186 (Created), and 780 (Review inbox). The forward path inspected is 2022 → 2172 → 2186 → 780; verify task identity and recovery behavior in the final interactive pass.
- The flow named “Create → Review → Confirm → Receipt” must not be conflated with task completion: frame 2465 is explicitly “Review new task” and its primary CTA says “Create task,” while frame 957 is explicitly “Confirm task completion.” These represent distinct product actions and should become separate journeys unless product requirements say otherwise.

## Detailed journey evidence

### Recovery v4 updates (2026-11-24)

Verified in `docs/Plaesy-session-recovery-v4.figcraft` after saving and reopening it (`dirty: false`): frame 986 renders without the large gray overlay; the receipt content and both CTAs are legible. The “View completed task” rectangle and label (IDs 1011 and 1012) both navigate to task-detail frame 4098. The “Back to task board” rectangle and label (IDs 1013 and 1014) both use FigCraft's `back` action. These are action-property checks; full interactive playback of the back-stack behavior was not run. Recovery v4 is not yet reconciled into the original `docs/Plaesy.figcraft`, which remains modified and had previously reported an external-write conflict.

**Journey remains incomplete:** no full playback of all product journeys, no final coverage matrix, and no all-screen visual/design-system audit have been completed. The findings below describe the earlier inspected baseline unless explicitly marked as v4.

---

### Baseline journey evidence

| Journey / evidence | Current evidence | Status |
|---|---|---|
| Task create → review | Frame 2435 `CreateForm` → 2465; Cancel returns to board (375) | Connected, inspect content/validation states |
| Task review → completion | Frame 2465 `ReviewCard` (4412) navigates to 986; primary Confirm (2479) navigates to 2482 | **Incorrect/mismatched**: review CTA bypasses confirmation (957); separate confirm CTA creates task receipt (2482) |
| Completion confirmation | Frame 957 has Confirm (983) navigating directly to 986 and also setting dialog visible; instance 5834 has a navigate-to-986 interaction and the saved archive reports it visible, but the rendered frame looks like a full-page confirmation card rather than a modal | **Inconsistent**: interaction intent, saved visibility, and rendered page/dialog role do not agree; separate and wire explicit states using a supported editor |
| Task creation receipt | Frame 2482 is the task creation receipt; confirm CTA in 2465 points here | Exists, but is not part of declared `flow_create_to_completion` |
| Agent creation | 2497 → 2531 → 2548 → 1455 via explicit button interactions | Connected happy path; cancellation and post-create detail need usability review |
| Project creation | 2563 → 2594 → 375 | Connected happy path; verify receipt leads to the created project rather than generic board |
| Knowledge note creation | 2609 → 2638 → 452 | Connected happy path; verify saved item is locatable and edits/errors recover |
| Schedule activation | 2923 → 2953 → 2970 → 1662 | Connected happy path; verify permissions, validation, disabled, failure and pause states |
| Member invitation | 2741 → 2783 → 1921 | Connected happy path; verify invite failure, role change, revoke, pending/expired states |
| Backend/plugin | 2712 → 2769 → 1519; plugin review 1749 → 2138 → 1519 | Connected happy paths; credential/auth failure and destructive removal not verified |
| Desktop action consent | 1563 → 1591 → 2200 → 1563 | Connected happy path; safety preview/cancel exist, but denial/timeout/undo/replay not verified |
| Mobile task | 2022 → 2172 → 2186 → 780 (declared screen name in prior inventory; verify current node id before use) | Partially connected; mobile review/action and return-to-task identity need audit |
| Offline recovery / conflict / access denied | Frames 1616, 2048, 2075 exist; 2075 Back → 1921 | Screens exist, but offline recovery and conflict resolution have no outgoing recovery interactions in inspected frames |

## Declared flow consistency

The document declares three flows:

1. `flow_create_to_completion`: 2435 → 2465 → 957 → 986 plus a cancel edge back to 2465. Actual inspected edges do not match: 2465 ReviewCard goes to 986, and Confirm goes to 2482.
2. `flow_agent_creation`: 2497 → 2531 → 2548. Matches inspected button destinations.
3. `flow_project_creation`: 2563 → 2594. Matches inspected button destinations.

The `flows` metadata is descriptive, not proof of prototype connectivity. Reconcile it with actual clickable layer interactions before calling a flow complete.

## Coverage checklist for product-level UI/UX

“Present” means a named screen or surface was inventoried; it does not imply a complete playable journey.

| Product area | Required end-to-end states | Status / next design work |
|---|---|---|
| Work management (Jira/ClickUp-like) | Workspace/project onboarding; issue/task CRUD; backlog/sprint or equivalent planning; board/list/timeline; filters/search/saved views; dependencies; comments/attachments; activity/audit; notifications; bulk actions; templates; import/export; permissions; errors/empty/loading/offline | Partial. Inventory has board, timeline, reports, task activity and create/review screens. Explicit backlog/sprint-equivalent planning, robust search/filter, task detail edits, bulk operations, imports and their edge states need coverage matrix and design decisions. |
| Agent operations (Hermes-like) | Create/configure agent; model/provider credentials; tools/skills; policies/approvals; run/stream/cancel; outputs/artifacts; logs; retries; budgets; schedules; failure recovery; agent identity/permissions | Partial. Create agent, conversation, backend/skills, schedule, budgets and run-related screens exist; run lifecycle, provider setup errors, approval queue, cancel/retry and logs are not established by current three flows. |
| Harness/evaluation (Hermes Harness-like) | Dataset/case creation; run configuration; execution progress; traces; scoring; compare runs; regressions; export/report; failures and retry | Gap not proven covered. Add journey screens only after agreeing the actual Plaesy scope and vocabulary. |
| Desktop/automation (OpenBot-like) | Device/session discovery; connection and permission consent; safe preview; execution; live status; stop/rollback; audit; disconnected/denied/timeout recovery | Partial. Consent and receipt exist; device/session lifecycle and recovery/undo are not verified. |
| Cross-cutting | Sign-in/onboarding; account/workspace switch; global search; notifications/inbox; settings; roles/permissions; accessibility; responsive layouts; empty/loading/error/success; destructive confirmation; undo; localization | Not established by the existence of individual frames. Audit component states and connect flows. |

## Design-system and consistency gate

Before calling the prototype coherent, inspect representative screens from Work, Studio, Knowledge, Settings, agent operations, mobile and recovery states. Verify shared navigation, typography, semantic colors, spacing, button hierarchy, overlays, empty/error/loading patterns, focus/disabled/selected states, and responsive adaptations. A token inventory or one screenshot alone does not establish cross-screen consistency or accessibility conformance.

## Safe completion sequence

1. Fix task creation vs task completion as two distinct journeys; create a canonical screen map and align labels/CTAs.
2. Rewire each journey through FigCraft's supported interaction editor/API; do not hand-edit the internal archive unless format/version integrity is guaranteed.
3. Make dialogs explicit interaction states: hidden initially, opened by a clear trigger, confirm/cancel branches, keyboard/close behavior, and recovery destination.
4. Build a frame-to-requirement matrix for agreed product scope, including system/error states; avoid treating competitor feature lists as product requirements by default.
5. Audit representative screen screenshots for visual coherence and accessibility risks; test prototype paths interactively from each start point.
6. Run a structural validator over every interaction destination (existing node), flow metadata (matches actual edges), and journey reachability; export/reopen the final document in FigCraft.

## Limits

This audit used archive node/interactions inspection and FigCraft open-file verification. It did not click through all 96 frames, test keyboard/screen-reader behavior, measure rendered contrast across themes, or conduct user testing. No UI edits were made in this audit because the available FigCraft MCP operations did not expose a safe interaction-list editor; hand-editing the packaged format risks corrupting its version history. The existing backup `docs/Plaesy.figcraft.bak` was left untouched.
