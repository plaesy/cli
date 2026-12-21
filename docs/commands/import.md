# `plaesy import`

Create an IR document from a SQLite schema or Rust/Python source file. Import is local and reads the specified input file.

```sh
plaesy import --from sql --name <NAME> <SQLITE_FILE>
plaesy import --from rust --name <NAME> <SOURCE_FILE>
plaesy import --from python --name <NAME> <SOURCE_FILE>
```

`--from` accepts `sql`, `rust`, or `python`. Run `plaesy import --help` for exact options and output location behavior.
