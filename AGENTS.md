- Check: `npm run check` (Biome, oxlint, TypeScript, Vitest). The judge session runs the checks listed here.
- Lint: oxlint with the anti-slop plugin, vendored in `tools/oxlint/anti-slop/`. Biome only formats and sorts imports. Outside data is checked with TypeBox schemas, not `typeof`.
- `docs/spec.md` is the behaviour spec: CLI, exit codes, store schema, task lifecycle, HTTP routes and the UI. Update it in the same change as the behaviour. `docs/mock.html` is the UI that the user signed off: the UI matches it. `README.md` has only the install, a short usage and development.
- The package `@vzlentin/orda` publishes `dist/` and `web/`. `web/` holds the browser files (`orda.js`, `orda.css`), plain JavaScript and CSS that the server serves as they are. `prepack` builds `dist/` with `tsconfig.build.json`; `dist/` is not in Git. The checkout runs from source with Node type stripping (`node src/cli.ts`), so keep `src/` runnable that way.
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
