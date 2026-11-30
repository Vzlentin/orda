- Toolchain: one Cargo package `orda` at the repository root, binary `orda`, edition 2024, `rust-version = "1.98"`. The sources are in `src/`, and the tests are in `tests/`.
- Check: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`. The judge session runs the checks listed here.
- The pre-commit hook in `.githooks/` runs `cargo fmt`. A clone runs it only after `git config core.hooksPath .githooks`.
- `docs/spec.md` is the behaviour spec. Update it in the same change as the behaviour. `docs/screens.md` has the text screens of the design: the UI that the user signed off, and the app matches it. Each screen keeps its blank rows and the trailing spaces that pad each row to the width of the screen, because the view tests compare the screens line by line. `.gitattributes` keeps `git diff --check` from flagging these trailing spaces. `README.md` has only the install, a short usage and development.
- `docs/drive.md` is the path of the drive, `.workflows/scripts/drive.js` its script, `.workflows/prompts/drive.md` its tester, and `tools/term.py` its terminal. Keep the path true when a screen or a behaviour changes.
- Dependency versions are pinned exactly (`=x.y.z`), also the dev-dependencies, and `Cargo.lock` is in Git. Add as few crates as possible.

## Architecture

- Orda holds no store and calls no model.
- Orda finds the commands `harness`, `workflows` and `projects` on `PATH`, or at the command lines of the environment variables `ORDA_HARNESS`, `ORDA_WORKFLOWS` and `ORDA_PROJECTS` (split on spaces), so that a checkout or a test gives its own.
- Each file in `src/` starts with a `//!` line that says what the module owns. To find the module of a change, read these lines: `rg -m1 '^//!' src`. Keep the line true when you change what a module owns.
- Each view in `src/views/` is a pure function of the model to ratatui widgets. Views do no I/O. Outside data is parsed with serde at the boundary.

## Tests

- No real model, no real harness host of the user, no real `hc` or `gh`, and no configuration or state of the user. Each test sets `HOME`, `XDG_STATE_HOME` and `XDG_CONFIG_HOME` to a temporary directory: in the process, an `Env` with temporary directories; in each child process, the same directories in its environment. A test does not change the environment of the test process.
- The Rust tests are one crate, `tests/orda/main.rs`, with one module for each area and the shared helpers in `tests/orda/support.rs`. Clippy refuses a helper that one crate of several does not use.
- Every `cargo test` ends. A test that waits on a poll, a join or a child process has a deadline, and fails with a message when the deadline passes.
- The watchdog of `Sandbox` (`tests/orda/support.rs`) ends the test process with exit 1 and the test name when a test that holds a sandbox runs longer than `TEST`. A slow test that is correct raises `TEST`, and does not drop its sandbox to escape it.
- Each spawn of a child in `src/` goes through `env::spawn`, which holds the spawn lock: `rg '\.spawn\(|\.output\(|\.status\(' src` finds only its call.
- Test the socket client against a real Unix socket that the test serves with recorded JSON lines. Test the `workflows` boundary with the fake `workflows` script `tests/fixtures/workflows.sh`, which prints recorded or hand-written JSON. Test each view with ratatui's `TestBackend` at 40, 100 and 160 columns against `docs/screens.md`. Test the chain template with `node --check` on the script that it writes.
- A test of the binary with no terminal only takes the exits before the terminal starts. When stdin is not a TTY, raw mode opens `/dev/tty`, and takes the terminal of the test run. A test of the binary in its terminal runs it in a pseudo-terminal, in a session of its own whose controlling terminal is that pseudo-terminal (`tests/orda/terminal.rs`).
- No test opens the real browser: the `PATH` of each `Env` of a test, and of each child process, has the fake `open` and `xdg-open` of `tests/fixtures/browser` first (`support::safe_path`), or no such command.
- Never run the tests under `git rebase -x` or in a Git hook. The `git` of `tests/fixtures/git`, first on `support::safe_path`, clears the `GIT_*` variables of the caller, but other children still get them.
- Test `hc` with the fake `tests/fixtures/bin/hc`, first on the `PATH` of the `Env` (or of the child process), never on the `PATH` of the test process.
- Fixtures go in `tests/fixtures/`. Record real output read-only, from the directory of the project `harness-stack`, with the `workflows` command (`list --json`, `show <run> --json`, `outline --json`). Never start, resume, stop or sweep a run, and never send `spawn`, `input` or a todo change to the real host. A reference worktree of harness or workflows (`../.worktrees/orda-ref/`) is read-only.
- `node tools/fixture-check.mjs <harness> <workflows> <projects>` checks the fixtures against the schemas of checkouts built with `npm ci` at the commits of `tools/stack.json`. CI runs it. Each new fixture file needs a row in its table.
