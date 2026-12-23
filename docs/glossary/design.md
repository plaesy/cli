# Design

Design validates the `design-ir/1` model, including token values, node types, token references, and component variants. Code generation and round trips are outside this domain model.

**Design document**:
A JSON value represented using the `design-ir/1` format and checked against Design semantic rules.
_Avoid_: Flow document; API document

**Design token**:
A design value represented using the token model, including design-token community group (DTCG) token forms.
_Avoid_: workflow token

**Token reference**:
A reference from a design value to a token, checked by Design validation.
_Avoid_: identifier

**Component variant**:
A variant of a component represented and validated in Design IR.
_Avoid_: presentation slide

**Design semantic validation**:
Checks of Design-specific meaning in addition to JSON shape validation.
_Avoid_: schema validation
