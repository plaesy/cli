# Relay Messaging

Relay provides durable, explicitly acknowledged messages between agents, plus a shared inbox and an agent protocol task state machine. Relay protocol tasks are not Markdown work-management tasks.

## Direct messages

**Message**:
A durable direct communication with sender, recipient, body, creation time, delivery status, and optional acknowledgement, lease, or input exchange.
_Avoid_: task

**Message status**:
The delivery condition of a message: pending, claimed, done, failed, or awaiting input. It is derived from stored fields and current time; an expired lease is reported as pending.
_Avoid_: Relay task state; task status

**Claim**:
A time-limited lease by which a recipient takes responsibility for a claimable message. A stale lease token or non-claimable message cannot be used to settle the claim.
_Avoid_: acknowledgement

**Acknowledgement**:
The recipient's explicit confirmation that a message was handled, recorded as completion.
_Avoid_: claim

**Attempt**:
A claim made for a message. Relay caps claims at five; after the final attempt is released or expires, the message becomes failed.
_Avoid_: run

**Input exchange**:
A protocol in which a recipient marks a task as needing input, the sender supplies an answer, and the task can resume.
_Avoid_: message body

## Shared inbox

**Shared inbox**:
A Relay messaging surface for messages available to a shared set of agents rather than only a single direct recipient.
_Avoid_: direct message

## Agent protocol task

**Relay task**:
An agent-to-agent protocol item whose lifecycle state is submitted, working, input-required, completed, failed, or canceled. Its state machine specifies allowed transitions; it is separate from message delivery status.
_Avoid_: Markdown task; work package; workflow run

**Relay task state**:
The protocol lifecycle position of a Relay task. Completed, failed, and canceled are terminal states.
_Avoid_: message status; task status; run state
