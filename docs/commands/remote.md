# `plaesy remote`

Serve a read-only HTTP API for local project status and tasks. Endpoints include `/health`, `/tasks`, and `/events`; server binds to loopback by default.

```sh
plaesy remote serve
```

Use `plaesy remote serve --help` for bind and project options. Keep the service on loopback unless network exposure is explicitly required and protected.
