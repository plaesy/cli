# Workflow

This context defines workflow task execution, runs, run logging, and recovery.

## Run lifecycle

**Run**:
One execution attempt for a task or operation. A task can have multiple runs.
_Avoid_: task

**Run state**:
The current lifecycle position of a **Run**, such as queued, running, succeeded, failed, timed out, cancelled, or interrupted.
_Avoid_: task status

**Run log**:
The ordered record of events that determines a **Run**'s state and supports recovery after restart.
_Avoid_: run status (the log is the record; state is its current interpretation)

**Event**:
A recorded occurrence that starts, completes, fails, cancels, or otherwise changes or describes a **Run**.
_Avoid_: state

**Evidence**:
A reference or record that supports a claim about an execution result. A successful **Run** must include evidence.
_Avoid_: proof (unless the evidence has been independently verified)

**Interruption**:
A condition where a **Run** stops before a terminal result is recorded, for example when its controller restarts.
_Avoid_: failure (an interruption does not by itself establish failure)

**Workspace session**:
A tracked working context associated with workflow operations. It is distinct from a project identity or a workflow run.
_Avoid_: run; project

**Recovery**:
Reconstructing or reconciling workflow execution after interruption using recorded run events and outcomes.
_Avoid_: retry (recovery may determine whether retry is safe)
