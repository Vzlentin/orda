- Toolchain: one Cargo package `orda` at the repository root, binary `orda`, edition 2024, `rust-version = "1.98"`. The sources are in `src/`, and the tests are in `tests/`.
- Check: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`. The judge session runs the checks listed here.
- `docs/spec.md` is the behaviour spec. Update it in the same change as the behaviour. `docs/screens.md` has the text screens of the design: the UI that the user signed off, and the app matches it. Each screen keeps its blank rows and the trailing spaces that pad each row to the width of the screen, because the view tests compare the screens line by line. `.gitattributes` keeps `git diff --check` from flagging these trailing spaces. `README.md` has only the install, a short usage and development.
- Dependency versions are pinned exactly (`=x.y.z`), also the dev-dependencies, and `Cargo.lock` is in Git. Add as few crates as possible.

## Architecture

- Orda holds no store and calls no model.
- Orda finds the commands `harness` and `workflows` on `PATH`, or at the command lines of the environment variables `ORDA_HARNESS` and `ORDA_WORKFLOWS` (split on spaces), so that a checkout or a test gives its own.
- Modules:
  - `src/main.rs`: the arguments and the terminal.
  - `src/lib.rs`: declares the modules, so that the tests in `tests/` reach them.
  - `src/env.rs`: the process environment, read once into an `Env`, with the time zone of the times. `Env::command` gives a child process the `HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `PATH` of the `Env`, and finds its program on that `PATH`.
  - `src/projects.rs`: the harness projects: `projects.json`, the project of `orda [<project>]`, and the branch of a project directory.
  - `src/app.rs`: the start of the app, and the update of the model by an event.
  - `src/host.rs`: the socket client: hello, requests, the watch of the tree, the watch of a conversation and its changes, `input`, the `todo` add and the `spawn` of a start, the `stop` of a parley, and the `watch-project`, `held`, `message mark` and `thread read` requests.
  - `src/follow.rs`: the stop of a thread that follows a socket of the host: the app keeps a `Handle`, whose drop shuts the socket, and the thread sends with a `Post`.
  - `src/watch.rs`: the skeleton of a watch of the host: the `Link` state of a watch, the `Watcher` thread that opens, follows and tries again, and its outbox, which drops a repeated no-host state or error. Each watch gives only its open and its event loop.
  - `src/agents.rs`: the khan and parley lines of home from the tree, and the event loop of the watch of the tree, so that a watch blocks no key and no draw.
  - `src/parley.rs`: the parley files, read only, parsed with serde at the boundary, their terms, the read of the file of the parley view on a thread of its own, and the read of the parley folder, on the thread of the runs or on a thread of its own.
  - `src/start.rs`: the start of an agent from the new screen on a thread of its own: the start of the host, the `todo` add and the `spawn`, with the prompt files built into the binary, and the model and the thinking level of the role `parley` or `khan` from the saved and the user tables `agents.json`.
  - `src/workflows.rs`: the `workflows` command as a child process, its JSON parsed with serde into typed structs at the boundary.
  - `src/runs.rs`: the runs of home and the library: one read of `workflows` with the Git checks and the titles of the runs on a parley file, and the thread that reads the parley folder and the runs so that a read blocks no key and no draw. Also the read of the map of a run, on a thread of its own.
  - `src/project.rs`: the store of the project from `watch-project`: its typed lists, the group of a rule, the apply of an event, the event loop of its watch, the send of a `held` or `message mark` request and the `thread read` of a thread, each on a thread of its own, and the search of the source of a rule in the threads, on a thread of its own.
  - `src/day.rs`: the day in UTC of a time and its form `YYYY-MM-DD`, the time zone (`Zone`, local from `libc` or a fixed offset), and the display forms `13 Nov`, `13 Nov 13:12` and `11-09 07:46` in a time zone, also the start of a run from its run ID in UTC.
  - `src/todos.rs`: the open todos of the project, and the answers of the classifier that sort them.
  - `src/vault.rs`: the folder of a project, `$XDG_STATE_HOME/orda/projects/<name>/`, and the files `vault/rules.md` and `vault/glossary.md` that it writes from the store, whole and read-only, on the thread of the `Writer`.
  - `src/answer.rs`: the thread that watches the parley of the parley view, the send of an answer (`input` or `workflows resume`), and the stop of a parley at its contract, each on a thread of its own.
  - `src/link.rs`: the open of a link in the default browser (`open` on macOS, `xdg-open` elsewhere), on a thread of its own.
  - `src/pi.rs`: an agent in Pi: the look at an agent for its view, and `o`, which opens it with `harness attach` in an hc terminal, each on a thread of its own.
  - `src/model.rs`: the state of the app as types. A status or a mark is an enum computed in one place.
  - `src/model/map.rs`: the levels of the map of a run, built from its steps and its phases.
  - `src/model/walk.rs`: the map of a run as a view: the walk of its levels with their cursors, the view that it goes back to, and the follow of the map while its run runs.
  - `src/model/agent.rs`: the agent view, what `o` opens in Pi, and the note of the key line.
  - `src/model/parley.rs`: the parley view: its stage from the parley file (question, read-back, contract), the question parsed from the last answer, and the keys that answer it.
  - `src/model/reply.rs`: the draft line, and the answers to send to an agent or to a waiting run.
  - `src/model/home.rs`: the lines of home, their keys, and their order.
  - `src/model/library.rs`: the library: its cursor and its filter line.
  - `src/model/runs.rs`: the runs of the project in the model: the state of their first read, the take of a read, and the lines of the runs that `R` starts until a read has them.
  - `src/model/store.rs`: the store of the project in the model: the state of its watch, the lines of home and of the page for the held actions and the waits, the names of persons, authors and threads, and the requests of their keys.
  - `src/model/page.rs`: the views of the store as one view (the page, a thread, a source), and the page of the project: its lines, its lists of the rules, terms, threads and parts, and their cursors.
  - `src/model/thread.rs`: the thread view and the view of the source of a rule, and the reads that they take.
  - `src/model/todo.rs`: the open todos of the project with the answers of the classifier, and their order on home.
  - `src/model/contract.rs`: the parley files in the model, the contracts of the project that no run has built, the title of a run on a parley file, and the contract view that home opens with no agent.
  - `src/model/new.rs`: the new screen: the work items, `with`, the slug of a work item, and the start that `enter` gives.
  - `src/views/`: home, map, agent, library, new, parley, page (the page and its lists), thread (the thread view and the source view). Each view is a pure function of the model to ratatui widgets.
  - `src/keys.rs`: keys to actions.
- Views do no I/O. Outside data is parsed with serde at the boundary.

## Tests

- No real model, no real harness host of the user, no real `hc` or `gh`, and no configuration or state of the user. Each test sets `HOME`, `XDG_STATE_HOME` and `XDG_CONFIG_HOME` to a temporary directory: in the process, an `Env` with temporary directories; in each child process, the same directories in its environment. A test does not change the environment of the test process.
- The Rust tests are one crate, `tests/orda/main.rs`, with one module for each area and the shared helpers in `tests/orda/support.rs`. Clippy refuses a helper that one crate of several does not use.
- Every `cargo test` ends. A test that waits on a poll, a join or a child process has a deadline, and fails with a message when the deadline passes.
- Test the socket client against a real Unix socket that the test serves with recorded JSON lines. Test the `workflows` boundary with the fake `workflows` script `tests/fixtures/workflows.sh`, which prints recorded or hand-written JSON. Test each view with ratatui's `TestBackend` at 40, 100 and 160 columns against `docs/screens.md`. Test the chain template with `node --check` on the script that it writes.
- A test of the binary with no terminal only takes the exits before the terminal starts. When stdin is not a TTY, raw mode opens `/dev/tty`, and takes the terminal of the test run. A test of the binary in its terminal runs it in a pseudo-terminal, in a session of its own whose controlling terminal is that pseudo-terminal (`tests/orda/terminal.rs`).
- No test opens the real browser: the `PATH` of each `Env` of a test, and of each child process, has the fake `open` and `xdg-open` of `tests/fixtures/browser` first (`support::safe_path`), or no such command.
- Test `hc` with the fake `tests/fixtures/bin/hc`, first on the `PATH` of the `Env` (or of the child process), never on the `PATH` of the test process.
- Fixtures go in `tests/fixtures/`. Record real output read-only, from `/home/vzl/Dev/orda` (the project `orda`), with the reference CLI `node /home/vzl/Dev/.worktrees/orda-ref/workflows/src/cli.ts` (`list --json`, `show <run> --json`, `show <run> --agents --json`, `outline --json`). Never start, resume, stop or prune a run, and never send `spawn`, `input` or a todo change to the real host. The reference worktrees (`/home/vzl/Dev/.worktrees/orda-ref/harness` and `/home/vzl/Dev/.worktrees/orda-ref/workflows`, on `feat/orda`) are read-only.
