# Work Management — Portfolio Planning

This vocabulary describes portfolio planning, separate from Markdown-backed task lifecycle, workflow runs, and Relay protocol tasks.

## Portfolio model

**Portfolio**:
The serializable portfolio data model containing projects, work packages, and time entries.
_Avoid_: project (a project is one member of a portfolio)

**Project**:
A record containing an ID and name. Work packages refer to it by ID, and portfolio operations apply role checks to project management. This meaning is distinct from workflow and identity project identifiers.
_Avoid_: workflow project; identity project

**Work package**:
A record identified within a project, with a title, status, optional start and due dates, and same-project finish-to-start dependencies. Portfolio rules govern adding it, changing its status, and reporting on it.
_Avoid_: Markdown task; Relay task

**Time entry**:
A record with an ID, package ID, date, minutes, and author. Logging checks portfolio role, package existence, unique ID, and a limit of 1 to 1,440 minutes.
_Avoid_: task contract

**Portfolio role**:
A CLI-supplied Viewer, Member, or Manager value used by portfolio rules to permit read, edit, status-change, time-logging, and project-management actions. The code does not model persisted project membership.
_Avoid_: user role; principal role

**Portfolio status**:
A work package's lifecycle value: Todo, InProgress, Done, or Cancelled. Rules govern permitted transitions; completed status affects overdue reporting.
_Avoid_: task status; run state

**Work-package dependency**:
A finish-to-start dependency on another work package in the same project. The schedule derives dates from these dependencies.
_Avoid_: workflow dependency

**Schedule**:
A report grouping work packages by derived scheduling data such as start and due dates, dependency validity, and overdue state. It sorts packages by computed start date and then ID.
_Avoid_: project plan (no portfolio plan entity is modeled)
