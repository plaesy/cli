# Realtime WebSocket (JSON-RPC 2.0) prototype

Status: prototype. Implemented in `crates/plaesy/interface/http/src/ws.rs` as `ws_router`, mounted at `GET /v1/ws`. It is not merged into the `plaesy server` router yet, and the chat method is a dummy echo that never calls a model.

## Handshake

`GET /v1/ws` with a WebSocket upgrade. The request is checked before the upgrade:

| Check | Rule | On failure |
| --- | --- | --- |
| `Authorization` | `Bearer <access token>`, a JWT verified by the same `auth::Verifier` as the tenancy routes (OIDC, RS256/ES256, `iss`/`aud`/`exp`/`sub`) | `401` with `WWW-Authenticate: Bearer` |
| `Origin` | Must be present and exactly equal to one entry of the configured allowlist | `403` |

A rejected handshake returns a normal HTTP response and no upgrade happens. A missing `Origin` is rejected too, so native clients must send an allowlisted `Origin` as well. Browsers always send `Origin`, which is what the check defends against (cross-site WebSocket hijacking).

After a successful upgrade the server sends one notification:

```json
{"jsonrpc":"2.0","method":"notification","params":{"message":"connected"}}
```

## Framing and limits

- Each WebSocket text frame carries exactly one JSON-RPC 2.0 message. Batches (JSON arrays) are not supported.
- Maximum message size is 64 KiB (65,536 bytes), the same limit as the HTTP body. A message of exactly 65,536 bytes is accepted. A larger message gets no reply; the server closes the connection with a close frame that has no status code.
- Binary frames get `-32600` with `"id": null`.

## Requests and responses

Request:

```json
{"jsonrpc":"2.0","id":1,"method":"chat.send","params":{"thread_id":"t1","text":"hello world"}}
```

- `id` must be a string or a number. A request with `id` is answered with a response carrying the same `id`.
- A message with no `id` is a notification. The server does not reply and does not run it.
- `jsonrpc` must be `"2.0"`.

Success response: `{"jsonrpc":"2.0","id":1,"result":{...}}`.
Error response: `{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"method not found"}}`.

Error codes used:

| Code | Meaning |
| --- | --- |
| `-32700` | Parse error. Sent with `"id": null`. |
| `-32600` | Invalid request: not an object, bad `jsonrpc`, missing `method`, invalid `id` type, or a binary frame. |
| `-32601` | Method not found. |
| `-32602` | Invalid params (missing or wrong-typed fields). |
| `-32000` | Thread busy: that `thread_id` already has an active `chat.send` stream. |
| `-32800` | Request cancelled by `chat.cancel` (LSP convention). |

## Methods

### `chat.send`

Params: `thread_id` (non-empty string), `text` (string, may be empty).

The text is split on whitespace. The server sends one `chat.delta` notification per word, then the response.

Delta notification (no `id`):

```json
{"jsonrpc":"2.0","method":"chat.delta","params":{"request_id":1,"thread_id":"t1","delta":"hello"}}
{"jsonrpc":"2.0","method":"chat.delta","params":{"request_id":1,"thread_id":"t1","delta":" world"}}
```

The deltas concatenate to the final text. The response arrives after the last delta:

```json
{"jsonrpc":"2.0","id":1,"result":{"thread_id":"t1","text":"hello world"}}
```

Only one stream may be active per `thread_id` on a connection. A second `chat.send` for the same thread gets `-32000` while the first is running. Streams from different threads run concurrently.

### `chat.cancel`

Params: `thread_id`.

Stops the active `chat.send` stream for that thread. The cancelled send gets error `-32800`. The cancel request itself always succeeds:

```json
{"jsonrpc":"2.0","id":2,"result":{"thread_id":"t1","cancelled":true}}
```

`cancelled` is `false` when no stream was active. No further `chat.delta` is sent for a cancelled stream after the cancel is processed, though a delta already in the outbound queue may still arrive first.

### Closing

When the connection closes, all active streams on it are cancelled.

## Test coverage

`crates/plaesy/interface/http/src/ws_test.rs` covers: missing, invalid, and wrong-origin, and missing-origin handshakes; a valid token; request/response ids and error codes; streaming deltas before the response; cancel; busy threads; parse and invalid-request errors; notifications without `id`; a message exactly at the limit; and a message over the limit.

## Not in the prototype

- No reconnection, resume, or replay. A dropped connection loses in-flight streams and the client must reload state.
- No sequence numbers or gap detection (the `plaesy-interface-ws` hub from ADR 0011 is not used here).
- No per-user authorization. The token's `sub` is verified but not used.
- No rate limiting, ping/keepalive policy, or idle timeout.
- The HTTP request timeout middleware is not applied to this route.
- Not mounted in `plaesy server`; no clients use it yet.
- Model calls, persistence, and thread storage are not implemented.
