# Flow

Flow defines and evaluates the `flow-ir/1` model. It contains pure semantic rules and evaluation behavior, separate from API, data, and design IRs.

**Flow document**:
A document represented using the `flow-ir/1` format and checked against Flow's semantic rules.
_Avoid_: API document; design document

**Flow semantic validation**:
Checks of Flow-specific meaning that complement JSON shape validation.
_Avoid_: schema validation

**Flow evaluation**:
Evaluation of a Flow document using the domain's evaluation model, producing a Flow evaluation status.
_Avoid_: workflow run state

**Flow evaluation status**:
A state reported by Flow evaluation. It is not a task status or workflow run state.
_Avoid_: task status; run state
