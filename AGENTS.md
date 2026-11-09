- Toolchain: Vite+ (`vite-plus`, the `vp` command). The config of every tool is in the root `vite.config.ts`: the Vite app, `fmt`, `lint`, `test` and `pack`.
- Check: `npm run check` (`vp check --deny-warnings`, which formats with Oxfmt and lints with Oxlint and its type check, then the build, `tsc -p tsconfig.json`, `tsc -p web/tsconfig.json` and `vp test`). The judge session runs the checks listed here.
- Lint: Oxlint with the anti-slop plugin, vendored in `tools/oxlint/anti-slop/`. Its rules apply to `src/`, `test/` and `web/src/`. Outside data is checked with TypeBox schemas, not `typeof`. Tests import from `vite-plus/test`.
- `docs/spec.md` is the behaviour spec: CLI, exit codes, store schema, task lifecycle, HTTP routes and the UI. Update it in the same change as the behaviour. `docs/mock.html` is the UI that the user signed off: the UI matches it. `README.md` has only the install, a short usage and development.
- The package `@vzlentin/orda` publishes `dist/` only; `dist/` is not in Git. `npm run build` runs `vp pack` (`src/` to `dist/`, one file for each source) and `vp build` (the page to `dist/web/`). `web/` is the Vite app of the page: `web/index.html`, and TypeScript and CSS in `web/src/`, with Lit template functions and keyed lists. Put text in the page with Lit text bindings, never as raw HTML. The page loads `mountInspect` at run time from `/assets/inspect.js`, which the build keeps external; the `paths` entry of `web/tsconfig.json` maps it to `web/src/inspect.d.ts`. The checkout runs from source with Node type stripping (`node src/cli.ts`), so keep `src/` runnable that way.
- Dependency versions are pinned exactly, except `@vzlentin/harness` and `@vzlentin/workflows`, which are Git SHAs until their release. Keep `@earendil-works/*` versions equal to those of harness and workflows.

## Architecture

- Orda composes `@vzlentin/harness` (projects, state paths, the client, `@vzlentin/harness/inspect`), `@vzlentin/workflows/runs` (runs and their actions) and XDG parley files. It never writes the host store `durable.sqlite`.
- `src/` groups import one way: `parley` <- `store` <- `server` <- `cli`.
  - `src/parley/`: reads, checks, lists and answers XDG parley files.
  - `src/store/`: `orda.sqlite` of each project (`statePaths(project).dir`), the task lifecycle, decay, parley sync, run sync, drain and merge. It is the only code that writes the tables.
  - `src/server/`: the `node:http` server with the inspect handler, the Host guard, the body checks and the routes.
  - `src/cli.ts`: the `orda` command.
- A status or a stage is a union of string literals with one place that computes it. A task has a reason if and only if it is in the inbox; the schema and the store both enforce it.

## Tests

- Tests must not call a real model, a real `gh`, a real `hc`, a real `npm`, the user's configuration or the user's state. Set `HOME` and `XDG_STATE_HOME` to a temporary directory in each test.
- Test the store against a real SQLite file, the server over a real port (port 0), and the CLI as a child process.
