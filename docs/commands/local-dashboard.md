# Local web dashboard

Plaesy can run the web flow editor locally with SQLite. This path does not require PostgreSQL, OIDC, or a remote service.

## Start the local dashboard

The shortest path starts both the SQLite API and the packaged web editor:

```sh
target/debug/plaesy.exe --plain web start
```

For an installed release, the installer/package must place the compiled web assets in a `web/`
directory beside the Plaesy binary. End users do **not** need to install `dx`. Developers can use
the explicit development mode instead:

```sh
target/debug/plaesy.exe --plain web start --dev
```

`--dev` is the only mode that requires the Dioxus `dx` tool. A custom packaged asset directory can
be supplied with `--web-dir <path>` or `PLAESY_WEB_DIR`.

Then open:

```text
http://127.0.0.1:8080/flows/flw_01J9Z3K8
```

Use `plaesy web start --help` to override the API bind, web port, SQLite path, or web asset path.

## Run the components separately

For debugging, the API and web editor can still be started independently.

### Start the local document API

From the repository root, start the loopback-only server in one terminal:

```sh
PLAESY_SERVER_CORS_ORIGINS=http://127.0.0.1:8080 \
target/debug/plaesy.exe --plain server \
  --bind 127.0.0.1:8790 \
  --db .plaesy/local-dashboard.sqlite
```

The API stores documents in `.plaesy/local-dashboard.sqlite`. The default bind is loopback; do not expose this development server directly to a network.

Check that it is alive:

```sh
curl http://127.0.0.1:8790/v1/health
```

Expected response:

```json
{"ok":true}
```

### Start the web editor

In a second terminal, start the Dioxus web client and point it at the local API:

```sh
dx serve --web \
  --package plaesy-interface-client \
  --features web \
  --bin plaesy-web \
  --addr 127.0.0.1 \
  --port 8080 \
  --open=false
```

Open the printed local address, normally:

```text
http://127.0.0.1:8080/flows/flw_01J9Z3K8
```

The seeded flow is `kirim-faktur`. The editor defaults to the local API at `http://127.0.0.1:8790`; `PLAESY_WEB_API_BASE_URL` can override it for another development endpoint. The editor keeps its in-browser fallback when the API is unavailable.

## Verify persistence

A document written through the API survives a server restart because it is stored in SQLite:

```sh
curl -X PUT \
  -H 'Content-Type: application/json' \
  --data '{"ir":"flow-ir/1","id":"local-e2e","version":1,"name":"Local E2E","inputs":{},"outputs":{},"scope":[],"modules":[],"failure_handler":null,"early_return":null}' \
  http://127.0.0.1:8790/v1/documents/flow-ir%2F1/local-e2e

curl http://127.0.0.1:8790/v1/documents/flow-ir%2F1/local-e2e
```

Stop and restart the API with the same `--db` path, then repeat the `GET`; the document remains available.

## Run a flow locally

The editor's **Jalankan lokal** button exercises the same loopback API used by the CLI run
lifecycle. It submits, authorizes, executes, and reads back a durable run with deterministic
development evidence. The endpoint is development-only and does not invoke an external side effect.

The equivalent API calls are:

```sh
curl -X POST \
  -H 'Content-Type: application/json' \
  --data '{"project_id":"local","task_id":"task-local","run_id":"run-local","session_id":"web","idempotency_key":"request:run-local","owner":"alice","max_attempts":3,"payload":{"kind":"local"}}' \
  http://127.0.0.1:8790/v1/runs

curl -X POST \
  -H 'X-Plaesy-Owner: alice' \
  http://127.0.0.1:8790/v1/runs/task-local/run-local/execute

curl \
  -H 'X-Plaesy-Owner: alice' \
  http://127.0.0.1:8790/v1/runs/task-local/run-local
```

The final response contains `state: "succeeded"` and an evidence reference beginning with
`sha256:`. The owner header is a local development authorization boundary; production identity must
be supplied by the configured authenticated server rather than by a browser-controlled header.

## Current boundary

This is the local single-user development path. PostgreSQL, production deployment, non-loopback binding, OIDC, and multi-user tenancy are separate gates. Do not treat this SQLite setup as production evidence.

For browser verification, run:

```sh
PLAESY_WEB_URL=http://127.0.0.1:8080/ \
  cargo test -p plaesy-interface-client --locked --features web --test web_visual_test -- --nocapture
```
