# Agent relay (`plaesy agent serve`)

`plaesy agent serve` serves the agent protocol over HTTP on loopback. Agents send messages, claim messages addressed to them, and acknowledge them. Messages are kept in `<repo>/.plaesy/relay.sqlite`, so they survive a restart of the server.

The server binds to `127.0.0.1` only. It is not a network service. Put it behind a TLS-terminating proxy only after a separate design decides that.

## Start the server

```sh
export PLAESY_AGENT_TOKENS_FILE=<path-outside-the-repo>/agent-tokens.toml
plaesy agent serve --port 8765 --path <repo>
```

With `PLAESY_AGENT_TOKENS_FILE` set, every request needs `Authorization: Bearer <token>`. The file is re-read about every two seconds, so adding or revoking a token needs no restart. A missing or invalid file stops the server before it listens. Keep the file outside `<repo>/.plaesy`.

`PLAESY_AGENT_TOKEN` is a single token for one client whose label is `default`. It is only useful for a quick local check.

## Create tokens

Each label owns one token. The label is the agent's identity. The token is printed once, so store it.

```sh
PLAESY_MCP_TOKENS_FILE=<path-outside-the-repo>/agent-tokens.toml plaesy memory token add alice
PLAESY_MCP_TOKENS_FILE=<path-outside-the-repo>/agent-tokens.toml plaesy memory token add bob
PLAESY_MCP_TOKENS_FILE=<path-outside-the-repo>/agent-tokens.toml plaesy memory token revoke bob
```

`plaesy memory token` writes the same token-file format that `PLAESY_AGENT_TOKENS_FILE` reads. Use a file for agents only, not the memory MCP file, so revoking one does not disconnect the other.

## Routes used by a relay client

| Route | Caller | Purpose |
| --- | --- | --- |
| `POST /message:send` `{"id","from","to","text"}` | sender | Queue a message. `from` must be the caller's label (403 otherwise). A repeat with the same content returns the stored state. The same id with other content is 409. |
| `GET /tasks/{from}/{id}` | sender | Task state. |
| `POST /claims:next` `{}` | recipient | Claim the oldest message addressed to the caller. `204` when none. The reply has `lease.token`. |
| `GET /claims/{from}/{id}` | recipient | State of a message addressed to the caller. |
| `POST /claims/{from}/{id}:complete` `{"lease":"<token>"}` | recipient | Acknowledge with the lease token from the claim. |

Other callers get `404` for a message or task that is not theirs, so the existence of other messages is not revealed.

## End-to-end with curl

With the server running on port 8765 and the tokens in `$ALICE` and `$BOB`:

```sh
# Alice sends to Bob.
curl -s -X POST http://127.0.0.1:8765/message:send \
  -H "Authorization: Bearer $ALICE" -H "Content-Type: application/json" \
  -d '{"id":"m-1","from":"alice","to":"bob","text":"hello bob"}'

# Bob claims the message.
curl -s -X POST http://127.0.0.1:8765/claims:next \
  -H "Authorization: Bearer $BOB" -H "Content-Type: application/json" -d '{}'

# Bob acknowledges with the lease token from the claim.
curl -s -X POST http://127.0.0.1:8765/claims/alice/m-1:complete \
  -H "Authorization: Bearer $BOB" -H "Content-Type: application/json" \
  -d '{"lease":"<lease.token from the claim>"}'

# Alice reads the state. It is "completed".
curl -s http://127.0.0.1:8765/tasks/alice/m-1 -H "Authorization: Bearer $ALICE"
```

Requests without a token get `401`. A revoked token gets `401` within a few seconds of revocation.

## Limits

- Delivery is truthful. The server reports a message as queued, accepted, or completed. It never reports that a recipient read it or is online. `GET /claims/...` is the only receipt.
- A claim holds a lease that expires. After expiry another claim can take the message again, so processing can happen twice. Acknowledge only after the work is done.
- The relay database is private project data. Anyone who can read `relay.sqlite` can read the messages.

## Verify

`cargo test -p plaesy --locked --test agent_relay_e2e` starts the built binary, runs the flow above over TCP, restarts the server, and revokes a token. The test uses synthetic labels and writes only under temporary directories.
