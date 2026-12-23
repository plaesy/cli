# Presentation Model

This domain models a deck and its slides independently of presentation file I/O.

**Deck**:
A presentation containing an ordered collection of slides, an optional theme name, and reported losses for unsupported content.
_Avoid_: document

**Slide**:
A unit in a deck with an optional layout name, optional title, body paragraphs, and optional presenter notes.
_Avoid_: paragraph

**Presenter note**:
Text associated with a slide for the presenter rather than slide body content.
_Avoid_: slide body

**Presentation loss**:
A record of a presentation construct unsupported by the model, with optional slide number, kind, and detail. Such content is reported rather than silently discarded.
_Avoid_: document loss

**Outline**:
A text rendering of a deck that includes its theme, slide metadata and text, and reported losses.
_Avoid_: deck model
