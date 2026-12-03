# Realtime WebSocket (JSON-RPC 2.0) prototype

Status: prototype. Implemented in `crates/plaesy/interface/http/src/ws.rs` (protocol) and `ws/log.rs` (per-thread event log), mounted as `ws_router` at `GET /v1/ws` by `plaesy server`. The chat method is a dummy echo that never calls a model. All state is in memory.

## Enabling it in `plaesy server`

The WebSocket endpoint and the REST routes in [REST `/v1`](#rest-v1) are mounted only when both OIDC settings are present:

- `PLAESY_OIDC_ISSUER`: the issuer URL. Its discovery document and JWKS are fetched once at startup. `https://`, or `http://127.0.0.1` and `http://localhost` for local tests.
- `PLAESY_OIDC_AUDIENCE`: the `aud` a token must carry.
- `PLAESY_SERVER_CORS_ORIGINS`: the exact `Origin` values allowed to connect. An empty list rejects every WebSocket handshake with `403`.

Without the OIDC settings, `/v1/ws` and the `/v1` routes below are not mounted and answer `404`. The server writes a warning to stderr that names the missing settings. `/v1/health` is always open.

## Handshake

`GET /v1/ws` with a WebSocket upgrade. The request is checked before the upgrade:

| Check | Rule | On failure |
| --- | --- | --- |
| `Authorization` | `Bearer <access token>`, a JWT verified by the same `auth::Verifier` as the tenancy routes (OIDC, RS256/ES256, `iss`/`aud`/`exp`/`sub`) | `401` with `WWW-Authenticate: Bearer` |
| `Origin` | Must be present and exactly equal to one entry of the configured allowlist | `403` |

A missing `Origin` is rejected, so native clients must send an allowlisted `Origin` too. Browsers always send `Origin`, which is what the check defends against (cross-site WebSocket hijacking).

After the upgrade the server sends one notification:

```json
{"jsonrpc":"2.0","method":"notification","params":{"message":"connected"}}
```

## Framing and limits

- Each WebSocket text frame carries exactly one JSON-RPC 2.0 message. Batches (JSON arrays) are not supported.
- Maximum message size is 64 KiB (65,536 bytes), the same as the HTTP body limit. A message of exactly 65,536 bytes is accepted. A larger message gets no reply; the server closes the connection with a close frame that has no status code.
- Binary frames get `-32600` with `"id": null`.

## Requests and responses

```json
{"jsonrpc":"2.0","id":1,"method":"chat.send","params":{"thread_id":"t1","client_msg_id":"m-1","text":"hello world"}}
```

- `id` must be a string or a number. A request with `id` gets a response with the same `id`.
- A message without `id` is a notification. The server does not reply and does not run it.
- `jsonrpc` must be `"2.0"`.

Success: `{"jsonrpc":"2.0","id":1,"result":{...}}`. Error: `{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"method not found"}}`.

| Code | Meaning |
| --- | --- |
| `-32700` | Parse error. Sent with `"id": null`. |
| `-32600` | Invalid request: not an object, bad `jsonrpc`, missing `method`, invalid `id` type, or a binary frame. |
| `-32601` | Method not found. |
| `-32602` | Invalid params (missing or wrong-typed fields). |
| `-32000` | Thread busy: that thread already has an active `chat.send` stream with a different `client_msg_id`. |
| `-32800` | Request cancelled by `chat.cancel` (LSP convention). |

## Events and sequence numbers

Every event that belongs to a thread carries `params.seq`. `seq` starts at 1 for each thread and rises by one with every event. The events are:

| Method | `params` |
| --- | --- |
| `chat.delta` | `thread_id`, `seq`, `client_msg_id`, `delta` |
| `chat.done` | `thread_id`, `seq`, `client_msg_id`, `text` (full text) |
| `chat.cancelled` | `thread_id`, `seq`, `client_msg_id` |

The `delta` values of one stream concatenate to the `text` of its `chat.done`. Words are separated by one space, and `text` is the words joined with single spaces.

Events are not responses. Notifications and responses use separate paths, so their relative order is not guaranteed. Use `seq` for ordering and `chat.done`/`chat.cancelled` for completion.

Non-thread notifications, `session.resync_required` and the initial `notification`, have no `seq`.

### Buffer

The server keeps the last events of each thread in a buffer, limited to **500 events or 1 MiB** of JSON, whichever is reached first. Older events are dropped. The buffer is per thread and shared by all connections, so a resume works on a new connection.

## Methods

### `chat.send`

Params: `thread_id` (non-empty string), `client_msg_id` (**required**, non-empty string, at most 128 bytes), `text` (string, may be empty).

The text is split on whitespace. The server publishes one `chat.delta` per word, then `chat.done`, then sends the response:

```json
{"jsonrpc":"2.0","id":1,"result":{"thread_id":"t1","client_msg_id":"m-1","text":"hello world","duplicate":false}}
```

**Idempotency.** `client_msg_id` identifies one logical message on a thread. The server processes it once:

- A second `chat.send` with the same `client_msg_id` while the first is still running waits for the same outcome and then gets its response, with `"duplicate": true`. No new events are published.
- After the first has finished, the same `client_msg_id` returns the stored result (or the stored error `-32800`) with `"duplicate": true`.
- The last 1,000 finished requests per thread are remembered. A `client_msg_id` older than that is processed again.

A stream keeps running even if the connection that started it closes. Its events go to the buffer, so the client gets them through `session.resume`.

Only one stream may be active per thread. A `chat.send` with a new `client_msg_id` while another stream on that thread runs gets `-32000`.

### `chat.cancel`

Params: `thread_id`.

Stops the active stream on that thread. The cancelled stream publishes `chat.cancelled` and its `chat.send` gets error `-32800`. The cancel request itself succeeds:

```json
{"jsonrpc":"2.0","id":2,"result":{"thread_id":"t1","cancelled":true}}
```

`cancelled` is `false` when no stream is active on that thread.

### `session.resume`

Params: `thread_id` (non-empty string), `last_seq` (the last `seq` the client has processed for that thread; `0` if none).

The server replays the buffered events with `seq > last_seq` in order, then continues with live events on this connection. Replay and live delivery do not overlap and do not leave gaps. The response comes after the replayed events:

```json
{"jsonrpc":"2.0","id":2,"result":{"thread_id":"t1","last_seq":21,"replayed":5,"resync_required":false}}
```

`last_seq` in the result is the newest `seq` of the thread. Resuming on a connection replaces the previous subscription for that thread on that connection.

**Resync.** If `last_seq` is older than the oldest buffered event, or newer than the newest event (for example after a server restart), the server sends:

```json
{"jsonrpc":"2.0","method":"session.resync_required","params":{"thread_id":"t1","last_seq":21}}
```

and responds with `"resync_required": true` and no replayed events. The client must reload the full state of the thread through a read method or REST, then resume from the returned `last_seq`. The live subscription is still set up, so events after `last_seq` keep arriving.

A live subscriber that falls too far behind (more than 1,024 undelivered events) also receives `session.resync_required` and loses its live subscription. It should resume.

## Heartbeat

The server sends a WebSocket ping every **20 seconds**. If the previous ping has not been answered with a pong when the next one is due, the server closes the connection. A dead client is therefore detected within 20 to 40 seconds. Clients built on a standard WebSocket library answer pings automatically.

## Client guidance

A client should:

1. Keep `last_seq` per thread from the latest `seq` it processed.
2. On disconnect, reconnect with exponential backoff and jitter. `reconnect_delay(attempt, base, max, jitter)` in `ws.rs` computes this: `base * 2^attempt`, capped at `max`, multiplied by a factor in `[0.5, 1.0]`. Pass a random `jitter` in `[0, 1)`.
3. Send `session.resume` for each thread it follows, and handle `session.resync_required`.
4. Resend every `chat.send` that has no response yet, **with the same `client_msg_id`**. The server returns the stored result instead of running it again.
5. Drop any event whose `seq` is not greater than the last one processed (defensive; resume should not produce them).

The test `resume_after_disconnect_receives_rest_without_duplicates` in `ws_test.rs` follows these steps.

## Test coverage

`crates/plaesy/interface/http/src/ws_test.rs` covers:

- Handshake: missing or invalid token (401), foreign or missing origin (403), valid token.
- Request/response ids, `-32601`, `-32602`, and missing `client_msg_id`.
- Streaming: sequential `seq`, `chat.done` after the deltas.
- Cancel, busy threads, and invalid JSON or envelopes.
- Resume after a disconnect in the middle of a stream: the rest arrives with no duplicates and no gap.
- Resync when `last_seq` is outside the buffer, and resume inside a small buffer.
- Duplicate `chat.send` while in flight, and after completion: processed once.
- Heartbeat: a client that does not answer pings is disconnected; a client that answers stays connected.
- Message size: exactly 64 KiB accepted, one byte more rejected.
- `reconnect_delay`: growth, cap, and jitter range.

## REST `/v1`

These routes sit next to the WebSocket endpoint. Every one needs `Authorization: Bearer <access token>`, checked by the same verifier. A missing or invalid token gets `401` with `WWW-Authenticate: Bearer`. They are read-only (`GET`), allowed for the same exact origins through CORS, and time out after 30 seconds.

| Route | Response |
| --- | --- |
| `GET /v1/status` | `{"ok":true,"version":"...","threads":<n>,"tasks":"ok"|"unavailable"}` |
| `GET /v1/chat/threads` | `{"threads":[{"thread_id":"t1","latest_seq":2}]}`, sorted by id |
| `GET /v1/chat/threads/{id}` | `{"thread_id","latest_seq","truncated","events":[{"seq","message"}]}`. `message` is the stored notification. `truncated` is `true` when older events have left the buffer. `404` for a thread that has never been used; reading does not create one. |
| `GET /v1/tasks` | `{"tasks":[{"spec","status","name","title","phase"}]}`, all task folders of the vault. `503` when the vault cannot be read; the error text is not sent. |

The vault is found from the working directory of `plaesy server` with the same rules as `plaesy tasks` (`plaesy-tasks::tasks::location::locate`). Start the server from the repository, or from a folder inside it.

## Not in the prototype

- State is in memory only. A server restart loses the buffer and the idempotency records, and clients get `resync_required`.
- No durable storage, and no model calls.
- No per-user authorization. The token's `sub` is verified but not used to scope threads.
- No rate limiting and no idle timeout beyond the heartbeat.
- The HTTP request timeout middleware is not applied to this route.
- The web client has a sans-IO protocol layer (`plaesy-interface-client`, `adapter/ws/rpc.rs`) and chat state (`features/chat/state.rs`), with a chat screen in `platform/web_chat.rs` (example `chat`, `PLAESY_CHAT_WS_URL` at build time). Browsers cannot set the `Authorization` header on a WebSocket handshake. With a signed-in BFF session, the screen connects to `GET /bff/ws` on the same origin instead (see below), and the browser never holds a token. Without sign-in on the server, it connects to `/v1/ws` directly as before, and a direct connection without a bearer is refused (401). When no session exists, the screen shows a sign-in link to `/auth/login`.

### Browser through the BFF

- `GET /bff/ws` takes the session cookie `__Host-plaesy_session` (no CSRF token, because a WebSocket handshake is a read). It removes the client's `Cookie` and `Authorization`, sets `Authorization: Bearer <session access token>`, and passes the rest of the handshake unchanged to `/v1/ws`, so `Origin` is still checked against the allowlist. No session gives `401 {"error":"unauthorized"}`.
- The chat tab's task list uses `GET /bff/api/v1/tasks`, which the same proxy forwards to `GET /v1/tasks`. The proxy's allowlist permits only `GET` on that path.
- `session.resync_required` needs a full-state read through REST: use `GET /v1/chat/threads/{id}` (see below).
- Memory per thread is not reclaimed. Threads are never removed.
