# Web client

`plaesy web` builds and serves the Dioxus web client from `plaesy-interface-client`.

## Start local development server

```sh
plaesy web start
```

The server binds to `127.0.0.1:8080` by default and stays in the foreground. Options:

- `--bind <ADDRESS>` — bind address; default `127.0.0.1`.
- `--port <PORT>` — HTTP port; default `8080`.
- `--open` — open the served page in a browser.

Example:

```sh
plaesy web start --bind 127.0.0.1 --port 9000 --open
```

## Build

```sh
plaesy web build
```

Both commands require Dioxus CLI (`dx`) on `PATH`. Install it with `cargo install dioxus-cli`. The web client also requires the Rust `wasm32-unknown-unknown` target; install it with `rustup target add wasm32-unknown-unknown`.
