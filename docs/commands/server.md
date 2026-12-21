# `plaesy server`

Serve the document API used by the web client over HTTP. The server binds to loopback by default.

```sh
plaesy server [OPTIONS]
```

Options include `--config <CONFIG>` for a TOML configuration file, `--bind <BIND>` for the listen address, and `--db <DB>` for the SQLite document database. Configuration file values apply below environment variables and command-line flags. Run `plaesy server --help` for the full precedence and option list.

Keep the service on loopback unless network exposure is explicitly required and protected.
