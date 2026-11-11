- Toolchain: one Cargo package `orda` at the repository root, binary `orda`, edition 2024, `rust-version = "1.98"`. The Rust sources are in `src/`, next to the TypeScript code, and the Rust tests are in `tests/` (`test/` has the TypeScript tests).
- Check: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`, and `npm run check` while the TypeScript code is in the repository. The last item of the change removes `npm run check`. The judge session runs the checks listed here.
- `docs/spec.md` is the behaviour spec. Update it in the same change as the behaviour. `docs/screens.md` has the text screens of the design: the UI that the user signed off, and the app matches it. Each screen keeps its blank rows and the trailing spaces that pad each row to the width of the screen, because the view tests compare the screens line by line. `.gitattributes` keeps `git diff --check` from flagging these trailing spaces. `README.md` has only the install, a short usage and development.
- Dependency versions are pinned exactly (`=x.y.z`), also the dev-dependencies, and `Cargo.lock` is in Git. Add as few crates as possible.

## Architecture

- Orda holds no store and calls no model.
- Orda finds the commands `harness` and `workflows` on `PATH`, or at the command lines of the environment variables `ORDA_HARNESS` and `ORDA_WORKFLOWS` (split on spaces), so that a checkout or a test gives its own.
- Modules:
  - `src/main.rs`: the arguments and the terminal.
  - `src/lib.rs`: declares the modules, so that the tests in `tests/` reach them.
  - `src/env.rs`: the process environment, read once into an `Env`. `Env::command` gives a child process the `HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `PATH` of the `Env`, and finds its program on that `PATH`.
  - `src/projects.rs`: the harness projects: `projects.json`, the project of `orda [<project>]`, and the branch of a project directory.
  - `src/app.rs`: the start of the app, and the update of the model by an event.
  - `src/host.rs`: the socket client: hello, requests, the watch of the tree, the watch of a conversation and its changes, `input`, and the `todo` add and the `spawn` of a start.
  - `src/follow.rs`: the stop of a thread that follows a socket of the host: the app keeps a `Handle`, whose drop shuts the socket, and the thread sends with a `Post`.
  - `src/agents.rs`: the khan and parley lines of home from the tree, and the thread that watches the tree, so that a watch blocks no key and no draw.
  - `src/parley.rs`: the parley files, read only, parsed with serde at the boundary, and the contracts of the new screen.
  - `src/start.rs`: the start of an agent from the new screen on a thread of its own: the start of the host, the `todo` add and the `spawn`, with the prompt files built into the binary.
  - `src/workflows.rs`: the `workflows` command as a child process, its JSON parsed with serde into typed structs at the boundary.
  - `src/runs.rs`: the runs of home and the library: one read of `workflows` with the Git checks, and the thread that reads them so that a read blocks no key and no draw. Also the read of the map of a run, on a thread of its own.
  - `src/todos.rs`: the open todos of the project, and the answers of the classifier that sort them.
  - `src/answer.rs`: the thread that watches the parley of the parley view, and the send of an answer (`input` or `workflows resume`) on a thread of its own.
  - `src/pi.rs`: an agent in Pi: the look at an agent for its view, and `o`, which opens it with `harness attach` in an hc terminal, each on a thread of its own.
  - `src/model.rs`: the state of the app as types. A status or a mark is an enum computed in one place.
  - `src/model/map.rs`: the levels of the map of a run, built from its steps and its phases, and the walk of the levels.
  - `src/model/agent.rs`: the agent view, what `o` opens in Pi, and the note of the key line.
  - `src/model/parley.rs`: the parley view: the question parsed from the last answer, and the keys that answer it.
  - `src/model/reply.rs`: the draft line, and the answers to send to an agent or to a waiting run.
  - `src/model/library.rs`: the library: its cursor and its filter line.
  - `src/model/new.rs`: the new screen: the work items, `with`, the slug of a work item, and the start that `enter` gives.
  - `src/views/`: home, map, agent, library, new, parley. Each view is a pure function of the model to ratatui widgets.
  - `src/keys.rs`: keys to actions.
- Views do no I/O. Outside data is parsed with serde at the boundary.

## Tests

- No real model, no real harness host of the user, no real `hc` or `gh`, and no configuration or state of the user. Each test sets `HOME`, `XDG_STATE_HOME` and `XDG_CONFIG_HOME` to a temporary directory: in the process, an `Env` with temporary directories; in each child process, the same directories in its environment. A test does not change the environment of the test process.
- The Rust tests are one crate, `tests/orda/main.rs`, with one module for each area and the shared helpers in `tests/orda/support.rs`. Clippy refuses a helper that one crate of several does not use.
- Test the socket client against a real Unix socket that the test serves with recorded JSON lines. Test the `workflows` boundary with the fake `workflows` script `tests/fixtures/workflows.sh`, which prints recorded or hand-written JSON. Test each view with ratatui's `TestBackend` at 40, 100 and 160 columns against `docs/screens.md`. Test the chain template with `node --check` on the script that it writes.
- A test of the binary with no terminal only takes the exits before the terminal starts. When stdin is not a TTY, raw mode opens `/dev/tty`, and takes the terminal of the test run. A test of the binary in its terminal runs it in a pseudo-terminal, in a session of its own whose controlling terminal is that pseudo-terminal (`tests/orda/terminal.rs`).
- Test `hc` with the fake `tests/fixtures/bin/hc`, first on the `PATH` of the `Env` (or of the child process), never on the `PATH` of the test process.
- Fixtures go in `tests/fixtures/`. Record real output read-only, from `/home/vzl/Dev/orda` (the project `orda`), with the reference CLI `node /home/vzl/Dev/.worktrees/orda-ref/workflows/src/cli.ts` (`list --json`, `show <run> --json`, `show <run> --agents --json`, `outline --json`). Never start, resume, stop or prune a run, and never send `spawn`, `input` or a todo change to the real host. The reference worktrees (`/home/vzl/Dev/.worktrees/orda-ref/harness` and `/home/vzl/Dev/.worktrees/orda-ref/workflows`, on `feat/orda`) are read-only.

## The TypeScript web app, until the last item of the change

- `src/**/*.ts`, `web/`, `test/`, `tools/oxlint/` and the npm and Vite files stay, and `npm run check` passes: `vp check --deny-warnings` (Oxfmt, then Oxlint with its type check), the build, `tsc -p tsconfig.json`, `tsc -p web/tsconfig.json` and `vp test`.
- Vite+ (`vite-plus`, the `vp` command): the config of every tool is in the root `vite.config.ts`: the Vite app, `fmt`, `lint`, `test` and `pack`. Oxfmt and Oxlint ignore `target/` and `tests/fixtures/`, and Oxfmt also ignores `docs/screens.md`.
- Oxlint has the anti-slop plugin, vendored in `tools/oxlint/anti-slop/`. Its rules apply to `src/`, `test/` and `web/src/`. Outside data is checked with TypeBox schemas, not `typeof`. Tests import from `vite-plus/test`.
- `npm run build` runs `vp pack` (`src/` to `dist/`, one file for each source) and `vp build` (the page to `dist/web/`). `dist/` is not in Git. The page uses Lit template functions and keyed lists, and puts text in with Lit text bindings, never as raw HTML. It loads `mountInspect` at run time from `/assets/inspect.js`, which the build keeps external; the `paths` entry of `web/tsconfig.json` maps it to `web/src/inspect.d.ts`. The checkout runs from source with Node type stripping (`node src/cli.ts`), so keep `src/` runnable that way.
- The npm versions are pinned exactly, except `@vzlentin/harness` and `@vzlentin/workflows`, which are Git SHAs until their release. Keep `@earendil-works/*` versions equal to those of harness and workflows.
