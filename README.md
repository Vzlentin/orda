# Orda

Orda is the terminal app of the harness stack. It shows the runs, the work items and the parleys of a harness host.

## Install

```sh
cargo install --path .
```

## Usage

```text
usage: orda [<host>]
```

The host is the argument, else `HARNESS_HOST`, else the host of the current directory, else `main`.

On home, `↑` and `↓` move the cursor, `enter` opens the line of the cursor (the map of a run, the agent of khan, or a parley), `n` opens the new screen, `t` answers the line of the cursor, `o` opens an agent in Pi, `tab` opens the library, `1` to `9` select a host, and `q` or `Ctrl-C` quits. `orda --help` prints the usage.

Orda finds `harness`, `workflows` and `projects` on `PATH`. The environment variables `ORDA_HARNESS`, `ORDA_WORKFLOWS` and `ORDA_PROJECTS` give other command lines, split on spaces.

## Development

Run `git config core.hooksPath .githooks` once in each clone. The pre-commit hook formats the staged Rust files.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
