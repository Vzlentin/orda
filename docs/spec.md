# Orda Specification

Orda (`@vzlentin/orda`) is the project app of the harness stack. It keeps the tasks of each project in a database next to the durable host store of that project, places XDG parley state into it, and composes `@vzlentin/harness/inspect`, `@vzlentin/workflows/runs` and `parley` into one web page with three panes.

## Projects

A project is a harness project: `main`, or a name that `checkProject` of `@vzlentin/harness/projects` accepts. Its state directory is `statePaths(project).dir` of `@vzlentin/harness/protocol`. Every input that names a project is checked with `checkProject` at the boundary (CLI argument, HTTP body or path). A raw directory path is never accepted.

## Store

Each project has one Orda database, `statePaths(project).dir/orda.sqlite`, next to the host store `durable.sqlite`. Orda owns this file and its schema. Orda never writes `durable.sqlite`; it reads, starts, stops, resumes and prunes runs only through the workflows port (see Runs).

- Open with `node:sqlite`, WAL mode and a busy timeout of 5 s, so the server and the CLI can write at the same time.
- The open order: `readProjects()`, then `checkProject` of the name, then the folder (created when it is missing), then the file. A bad `projects.json` throws its own error. An unknown or malformed project name throws a not-found error, and no folder or file appears.
- The schema has a version in `PRAGMA user_version`. The open reads it before the WAL switch. Version 0 (a new file) gets the tables and version 1, in one write transaction. Any other version is an error, and the open does not change the file. There is no migration code before version 2.

Tables:

1. `tasks`
   - `id TEXT PRIMARY KEY` (a random UUID)
   - `title TEXT NOT NULL`
   - `body TEXT NOT NULL DEFAULT ''`
   - `stage TEXT NOT NULL CHECK (stage IN ('inbox','backlog','ready','running','done'))`
   - `reason TEXT CHECK (reason IN ('todo','parley','waiting','to-merge','failed'))`
   - `CHECK ((stage = 'inbox') = (reason IS NOT NULL))`: a task has a reason if and only if it is in the inbox.
   - `parked TEXT CHECK (parked IN ('move','decay'))`: why a task is in the backlog, so the list can show it (parked, or aged out of the inbox).
   - `CHECK ((stage = 'backlog') = (parked IS NOT NULL))`: a task has a `parked` value if and only if it is in the backlog.
   - `origin TEXT NOT NULL CHECK (origin IN ('user','agent','parley','run'))`
   - `parley_slug TEXT UNIQUE`
   - `run_id TEXT UNIQUE`
   - `run_status TEXT`: the run status that the last sync saw.
   - `branch TEXT`, `head TEXT`: from the result of the run.
   - `created_at INTEGER NOT NULL`, `updated_at INTEGER NOT NULL` (ms since the epoch)
2. `settings`
   - `key TEXT PRIMARY KEY`, `value_json TEXT NOT NULL`
   - `autoDrain` (boolean, default `false`) and `inboxDecayDays` (integer `0..365`, default `7`; `0` turns decay off).
   - Each key is one row: `key` is the name (`autoDrain`, `inboxDecayDays`) and `value_json` is the JSON of its value. A key with no row has its default value. `setSettings` takes some or all of the keys, and writes only the keys whose value changes. Each value that the store reads back is checked: a value that is not valid JSON or not valid throws one line with the path of the file and the key.

The store module is the only code that writes these tables. It exposes typed operations (`createTask`, `moveTask`, `editTask`, `listTasks`, `getSettings`, `setSettings`, `syncParleys`, `parleyOwner`, `syncRuns`, `decay`, `readState`, `drain`, `drainAll`, `merge`), and each operation checks its input once. A refused input throws one line with the name of the operation. `createTask` takes the place of the task as one value: the inbox with a reason, the backlog with `parked`, or another stage. So no caller can build an inbox task with no reason.

`updated_at` changes only when a field of the task changes. An operation that changes nothing writes nothing, and a sync that finds nothing new writes nothing.

`listTasks({ stage? })` gives the tasks in stage order (`inbox`, `backlog`, `ready`, `running`, `done`), the newest `created_at` first in each stage, and the newest row first for an equal `created_at`.

`readState(port, project?)` is the state read, the one place where the CLI and the server read the tasks. It reads `project`, or `main` and then each project of `readProjects()`, in that order. It lists the parley files one time. For each project, it runs `decay(now)` with the time of the read, then `syncParleys` and `syncRuns` with the workflows port `port`, then reads the tasks, their merge summaries and the settings. It gives `{ projects, tasks, settings, warnings }`:

- `projects`: the projects that it read, in order.
- `tasks`: the tasks of each project in `listTasks` order, in the order of the projects. Each task has its `project`, its `parley`, its `run` and its `merge`:
  - `parley`: the parley as the file gives it, or `null` for a task with no `parley_slug` or with no valid file.
  - `run`: the summary of its run from `projectRuns` (`{ runId, workflow, title, status, runStatus }`, where `status` is the shown status and `runStatus` the run status), or `null` for a task with no `run_id` or with a run that `projectRuns` does not list.
  - `merge`: `null` for a task that is not `to-merge`. A `to-merge` task has `{ base, diffStat }`: `base` is the base branch (`main`, see Merge), and `diffStat` is the line of `git diff --shortstat <base>...<branch>` in the repository of its run as `projectRuns` lists it, with no white space at the start or the end (empty when the branch changes nothing). `diffStat` is `null` when the task has no branch, the run has no listed repository, or Git fails.
- `settings`: the settings of each project, keyed by project.
- `warnings`: one line for each parley file that the list skipped.

An unknown project, or a move, an edit, a drain or a merge of an unknown task ID, throws a not-found error (`ProjectNotFound` or `TaskNotFound`, both a `NotFound`). An action that the task cannot take in its current state, such as a drain of a task that is not in `ready` or a merge that is not a fast-forward, throws `Conflict`, so that a route can give `409` and the CLI exits `1`.

## Task lifecycle

- **Ingress.** A task that the user or the agent captures starts in `inbox` with `reason = 'todo'`. A sync creates its task in the place that its parley or run gives.
- **Moves.** `moveTask(id, stage)` sets the stage. Moving into `inbox` sets `reason = 'parley'` for a task whose parley is open in the list of the parley files, else `reason = 'todo'`. Moving out of `inbox` clears `reason`. Moving into `backlog` sets `parked = 'move'`, and moving out of `backlog` clears `parked`. A move to the current stage writes nothing, so it keeps the reason, `parked` and `updated_at`. `moveTask(store, id, stage, port)` takes the workflows port for auto-drain.
- **Park.** `inbox -> backlog`, by the `b` key, the Park button or `orda task move <id> backlog`.
- **Decay.** `decay(now)` moves each task with `stage = 'inbox'`, `reason = 'todo'`, no `parley_slug` and no `run_id`, whose `now - updated_at >= inboxDecayDays * 86_400_000`, to `backlog`, with `parked = 'decay'` and `updated_at = now`. It runs in each state read (`readState`), before the parley sync. With `inboxDecayDays = 0`, nothing decays.
- **Ready.** A task in `ready` waits for a run. With `autoDrain` on, a move of a task from another stage to `ready` starts its run at once (see Drain), and `moveTask` gives the task in `running`.

## Parleys

Parley state stays in `${XDG_STATE_HOME:-$HOME/.local/state}/parley/<slug>.json`, owned by the parley skill. Orda reads and writes these files with the same schema rules as `skills/parley/decisions.mjs`.

- A slug is checked against `^[a-z0-9]+(-[a-z0-9]+)*$` before any path is built.
- The state read lists the files one time, and gives the list to `syncParleys(store, parleys, port)` of each project. A file that does not parse or does not pass the schema is skipped, and the state carries one warning line for it. The others still sync.
- A warning line is the error of the file, on one line: `<path>: not valid JSON: <message>`, or `<path>: <JSON path>: <what is expected>` (for example `.../parley/a.json: decisions[0].plan: expected a key of its options (a, b)`), with the wording of `decisions.mjs`.
- **Owner project.** A parley belongs to the project whose `tasks` row has its `parley_slug`. A parley that no project links belongs to `main`. The sync of `main` looks for links in `main` and in each project of `readProjects()`, and creates the task of each parley that no project links: `origin = 'parley'`, `stage = 'inbox'`, `reason = 'parley'`, the `parley_slug` and the title of the parley. The sync of another project never creates a task, and the sync sets the title only at creation. So each parley has one task in the merged queue, never one per project. `parleyOwner(slug)` gives the owner project: the project of `readProjects()` whose task links the slug, else `main`. When more than one project links a slug, the first one in the order of `readProjects()` wins.
- While a parley has `status = 'open'`, its task in `inbox` has `reason = 'parley'`: the sync gives `reason = 'parley'` to an inbox task with `reason = 'todo'` whose parley is open.
- When the file reaches `status = 'contract'`, the sync moves its task from `inbox` with `reason = 'parley'` to `ready`. This happens once: a move back into `inbox` of a task whose parley is a contract sets `reason = 'todo'`, so the sync does not move that task again. With `autoDrain` on for the project, the sync then starts the runs of the tasks that it moved to `ready` (see Drain), after its write transaction. A start that fails makes the sync and its state read fail, and the task stays in `ready`.
- The sync never moves a task into `inbox`, so a task that the user moved out of the inbox stays where he put it. A task whose file is gone or skipped does not change. The sync runs in one write transaction, so a new contract parley is in `ready` after one sync, and a sync that finds nothing new writes nothing.
- **Answers from the app.** `POST /api/parleys/<slug>/answer` applies the answers to the decisions of the file (a pick sets `answer`; an own answer sets `answer: "own"`, `label` and `words`), checks the result with the schema, and writes the file. The app never sets `status` or `design_sense`: the read-back and the contract stay with the agent. Then the server sends the answer line (`[<slug>] 1a 3:"..."`) to the project agent of the owner project as an `input` request of the harness client (`followUp: true`, and `start: true`, so a host starts when none runs), which starts a turn. The agent continues the parley, and sets the contract when it is time.
  - The route finds the owner project before it writes the file, so a failed lookup writes nothing.
  - A bad slug, an empty `answers` list, and answers that `answerParley` refuses (`ParleyRefused`: an unknown `n`, an `n` given twice, or a result that does not pass the check) get `400`. A missing file gets `404`. A file that does not parse or does not pass the check gets `500`: it is the input of the parley skill, not of the caller. In each of these cases, the file does not change and nothing is sent.
  - A send that fails gets `502` with its error on one line, and the file keeps the answers.
- **Answer line.** `[<slug>]`, then one part for each answer, in the order of the request. A pick gives `<n><key>`, also when it has words. An own answer gives `<n>:<text>`, where `<text>` is the JSON string of its words joined with one space, or of its label when it has no words: `[orda-mobile] 1a 3:"keep the inbox first"`.

## Runs

Orda reads, starts, stops, resumes and prunes runs through a typed workflows port, in `src/store/`. The real port uses `@vzlentin/workflows/runs`: it reads the runs read-only, and runs the `workflows` command of that package as a child process (`runCli`) to start, stop, resume and prune them, with Orda's environment and `HARNESS_PROJECT` set to the project. It is the only Orda code that imports the runtime of `@vzlentin/workflows`. Tests pass a fake port. The port has these operations:

- `projectRuns(project)`: the root runs of the project that have a run directory, newest run ID first, each with its run ID, workflow, title, shown status, run status and repository. A run directory whose run has no task is `unstarted`. A project with no host store has no runs.
- `runResult(runId)`: the result of a run that ended, from the task outcome that `readRun` gives for `savedRun`.
- `runView(runId)`: the view of one run (see `GET /api/runs/<id>`), from `readRun` of `savedRun` with the call records, so that each line can get its conversation, and `shownLines`. A run with no run directory, or with no task in its host store, throws `RunNotFound` (a `NotFound`). It reads the host store read-only, and creates no file.
- `startShip(project, item)`: `workflows ship --background --json` in the directory of the project (`projectDir(project)`), with the work item `item` on stdin. It gives the run ID of the `started` outcome, which the command prints once the host has the task of the run. Any other outcome, or a command that prints no outcome, throws.
- `stopRun(runId)`: `workflows stop <run-id>`.
- `resumeRun(runId, answer)`: `workflows resume <run-id> --background`, with `--answer=<answer>` before `--background` when an answer is given. The `=` form keeps an answer that starts with `-` as one value.
- `stopRun` and `resumeRun` read the project of the run from its run directory (`savedRun`) first, so a run with no run directory throws `RunNotFound` and runs no command. The command runs in the directory of that project (`projectDir(project)`), with `HARNESS_PROJECT` set to it. Exit code `0` succeeds. `GONE_EXIT` (`4`, a gone run) throws `RunNotFound`. Any other code throws a `Conflict`. The error text is the stderr lines joined by a space, else `workflows <args> exited with <code>`.
- `pruneRun(project, runId, repository)`: `workflows prune <run-id> --yes` in `repository`. An exit code other than `0` throws the stderr lines, joined by a space.

`syncRuns(store, port)` syncs the root runs of the project of `store` into its tasks:

- A root run with no task gets one: `origin = 'run'`, `run_id`, the title of the run, in the place of its status. A run that Orda started already has its task, so it gets no second task. The new tasks are created oldest run first, so the newest run lists first.
- An `unstarted` run gets no task and changes nothing.
- A task changes only when the status of its run differs from `run_status`. Then the task goes to the place of the new status, and `run_status` gets the new status. The places of the run statuses:
  - `running`, `earlier-version` and `later-version` -> stage `running`.
  - `waiting` -> `inbox`, `reason = 'waiting'`.
  - `failed`, `aborted` and `orphaned` -> `inbox`, `reason = 'failed'`.
  - `done` with a string `result.branch` -> `inbox`, `reason = 'to-merge'`, with `branch` from the result, and `head` from the result when it is a string, else `null`.
  - `done` with no string branch -> `done`.
- `branch` and `head` are `null` for every other status.
- The sync reads the result of a run only for a `done` run whose task is new or has another `run_status`. It reads the tasks, then the runs and the results, then writes in one write transaction. A task that another sync created or changed after that first read stays as it is, and the next sync places it.
- A task whose run is not in the list does not change. A project with no host store has no runs, and the sync writes nothing. A sync that finds nothing new writes nothing.
- So a task that the user moved (for example a `to-merge` task to `done`) stays where he put it until its run changes again.

## Drain

- `drain(project, port, taskIds?)` starts one background `ship` run with `port.startShip` for each task that it takes, and gives the started runs, `[{ project, taskId, runId }]`, in the order of the starts.
  - With no `taskIds`, it takes every task in `ready` of the project, in `listTasks` order (the order of the list).
  - With `taskIds`, it takes these tasks in the given order, each ID once. It checks every ID before any start: an unknown ID throws `TaskNotFound`, and a task that is not in `ready` throws `Conflict`. A `taskIds` that is not a list of strings throws one line that starts with `drain: `.
- The work item of a task is its title, then a blank line and its body when the body has a character that is not white space. The drain gives no `--base`, so each run has the base branch `main`.
- The starts run one at a time. Just before its start, the drain reads the task again, and skips a task that is no longer in `ready`. Right after its start, in one write transaction, the task moves to `running` with the new `run_id`, and `run_status`, `branch` and `head` set to `null`, so that the next run sync places it and no branch of an older run stays.
- The host has the task of a run before `startShip` gives its run ID, so a run sync can list the run first and create a task for it (`origin = 'run'`). The write of the drain deletes that task, so each run has one task.
- A start that fails throws its error. The tasks that started before it stay in `running`, and the task that failed and the tasks after it stay in `ready`.
- `drainAll(port)` drains each project, `main` first, then each project of `readProjects()`, and gives the started runs of all of them in that order.
- `POST /api/queue/run` with a project drains that project, with its `taskIds` when the body gives them. With no project, it drains every project, and `taskIds` with no project gets `400`. An unknown task ID gets `404`, and a task that is not in `ready` gets `409`; then nothing starts.
- **Auto-drain.** With `autoDrain` on for a project, a move of one of its tasks into `ready` from another stage, and a parley sync that moves its tasks to `ready`, start the runs of these tasks in the same way.

## Merge

- `merge(project, taskId, port)` merges the branch of a `to-merge` task into its base branch, and gives the task. `POST /api/tasks/<project>/<id>/merge`, with the JSON body `{}`, runs it. It never pushes.
- The base branch is `main`. The saved input and the result of a ship run do not keep its base, `--base` defaults to `main`, the drain gives no `--base`, and `workflows prune` checks the merges against `origin/main`. A run that started with another `--base` is also merged into `main`.
- The steps, in order:
  1. The task must have `reason = 'to-merge'`, a `branch` and a `run_id`, else `Conflict`. An unknown task ID throws `TaskNotFound`.
  2. The repository is the `repository` of its run as `projectRuns` lists it. A run that the list does not give, or a run with no repository, gives `Conflict`.
  3. `git rev-parse --abbrev-ref HEAD` in the repository must give `main`, else `Conflict` with the branch of the repository and `main` (`HEAD` for a detached HEAD). A failure of this Git command, such as a folder that is not a repository, throws its own error.
  4. `git merge --ff-only <branch>` in the repository. A merge that Git refuses, such as one that is not a fast-forward, gives `Conflict` with the Git message.
  5. `port.pruneRun(project, runId, repository)`.
  6. The task moves to `done`.
- A `Conflict` changes nothing: no merge, no prune, and the task stays. A Git message is one line: `git <args>: `, then the stderr lines of Git with no `hint:` lines, joined by a space.
- A prune that fails throws its own error (not a `Conflict`), after the merge. The task stays `to-merge`, so a second merge is safe: Git prints `Already up to date.` and exits `0`, and the prune runs again.

## CLI

```text
orda serve [--port <n>] [--host <ip> | --tailscale]
orda task list [--project <p> | --all] [--stage <s>] [--json]
orda task add <title> [--project <p>] [--body <text>]
orda task move <id> <stage> [--project <p>]
orda queue run [--project <p> | --all]
```

- `--project` defaults to `HARNESS_PROJECT`, else `main`. An empty `HARNESS_PROJECT` counts as unset. So the project agent, whose shell has `HARNESS_PROJECT`, adds and moves the tasks of its own project. The project is checked with `checkProject` when the command opens its store (`openStore`), before any read or write of that project.
- The commands use the real workflows port, and write the tables only through the store operations.
- `orda task list` reads the state (`readState` of the project, or of every project with `--all`), so decay and the syncs run first. `--stage` keeps only the tasks of that stage. Then it prints the tasks in the order of the state:
  - Without `--json`: one line for each task on stdout, with a tab between the fields: ID, project, stage, reason (`-` for no reason) and title. A tab or a line break in the title prints as a space, so each task stays on one line. With no task, it prints nothing.
  - With `--json`: one line on stdout with one JSON array of the tasks of the state, each as `readState` gives it, with its `project`, `parley`, `run` and `merge`.
  - Then each warning line of the state on stderr. The warnings do not change the exit code.
- `orda task add` creates a task in the inbox with `reason = 'todo'`, the title, and the body of `--body` (empty by default), and prints its ID on one line. The origin is `agent` when `HARNESS_PROJECT` is set, else `user`.
- `orda task move` moves the task with `moveTask`, which includes auto-drain, and prints nothing.
- `orda queue run` drains the project with `drain`, or every project with `drainAll` and `--all`, and prints one line `<project> <task-id> <run-id>` for each run that started, in the order of the starts. With no ready task, it prints nothing.
- `serve` starts the server (see HTTP) with the real workflows port and the real agent sender, on port `7502` of `127.0.0.1` by default. `--port` takes an integer from `0` to `65535`, and `0` takes a free port. `--host` takes one IP address or `localhost`. `--tailscale` binds the addresses of `resolveBindHosts` of `@vzlentin/harness/inspect`: `127.0.0.1` and the IPv4 addresses of `tailscale ip -4`. It prints one URL line for each address, `http://<address>:<port>/` (an IPv6 address in brackets), and runs until `SIGINT` or `SIGTERM`. Then it closes the server and exits `0`. A failed `tailscale ip -4` or a failed listen exits `1`.
- Exit codes. Each error prints on stderr, after `orda: `:
  - `2`, bad usage: an unknown command or option, an option with no value, a missing or extra argument, an unknown stage, `--project` with `--all`, a `--port` that is not an integer from `0` to `65535`, a `--host` that is not an IP address or `localhost`, or `--host` with `--tailscale`. It prints the reason on one line, then the usage of the commands that exist. Bad usage opens no store and writes nothing.
  - `4`: an unknown task or project (`NotFound`). It prints the error on one line.
  - `1`: any other error. It prints the error on one line: each line break, with the white space around it, prints as one space.
- Before it listens, and after the checks of its arguments and addresses, `serve` sets the `workflows` entry in harness's `entries.json` to the `dist/entry.js` of the `@vzlentin/workflows` that Orda imports, because the inspect view and the drain can start a host. So bad usage writes nothing.

## HTTP

The server (`src/server/`) takes typed options: the workflows port, the agent sender (`agent`, which sends the answer line of a parley to the project agent of a project; tests pass a fake sender), whether the inspect handler can start the host of a project (`start`), the addresses, the port, and the folder of the built page (`webDir`, by default `dist/web/` of the package). It listens with one `node:http` server on each address, all on the same port: port `0` takes one free port, which every address shares. It gives the URL of each address. Its `close()` stops listening, closes every connection, which ends each open stream, and waits for the requests that still run. When an address fails to listen, the servers that listen close.

Each request goes through these steps, in order:

1. The `Host` guard. Every path, the inspect routes and assets included, refuses with `403` a `Host` header that is not an IP address or `localhost` (DNS rebinding), with or without a port, by the rule of `isAddress` of harness inspect.
2. The inspect handler, `createInspectHandler` of `@vzlentin/harness/inspect`, for `/api/inspect/*` and `GET /assets/inspect.{js,css}`. The inspect routes read and check their own bodies, with their own `400` replies.
3. The Orda routes below. A `POST` or a `PATCH` body is checked in this order: `415` when the `Content-Type` is not `application/json` (a parameter such as `charset` is allowed), `413` when the body is longer than 1 MiB, `400` when it is not valid JSON, then `400` when the TypeBox schema of the route refuses it, with its first error (`<JSON path>: <what is expected>`, as the store gives its errors). A schema refuses an unknown key.
4. The built page, for a `GET` only. `GET /` gives `<webDir>/index.html`. A `GET` of another path gives the file at that path under `webDir`, such as the `/assets/index-<hash>.js` bundle. Only `.html` (`text/html; charset=utf-8`), `.js` (`text/javascript; charset=utf-8`), `.css` (`text/css; charset=utf-8`), `.json` (`application/json; charset=utf-8`) and `.svg` (`image/svg+xml`) files go, with `cache-control: no-cache`. A path out of `webDir`, a file that does not exist and a file with another extension go to step 5. `GET /` when `<webDir>/index.html` does not exist (a checkout that did not build) gets `503`, with an error that says to run `npm run build`.
5. Any other path: `404`.

The status codes of a refusal or an error: `403` for the `Host` guard; `415`, `413` and `400` for the body checks; `400` for answers that the parley refuses (`ParleyRefused`) and for a malformed run ID; `404` for an unknown project or task (`NotFound`, and no folder appears), for a gone run (`RunNotFound`), for an unknown parley (`ParleyNotFound`) and for an unknown path; `409` for a `Conflict` of the store or of a run command; `502` for a send to the project agent that fails; `503` for `GET /` with no built page; `500` for any other error. The body of each is `{ "error": "<one line>" }`. An error after the headers of a stream went ends the stream.

The path segments of a route are not decoded: project names, task IDs, parley slugs and run IDs need no encoding. Each project, from the path, the query or the body, is checked by `openStore`, so an empty `?project=` gets `404`. A run ID is letters, digits, `_` and `-` (`^[\w-]+$`); any other segment gets `400` before the port reads or runs anything. A `POST` route checks its body first, then the run ID.

- `/api/inspect/*` and `/assets/inspect.*`: `createInspectHandler` of `@vzlentin/harness/inspect`.
- `GET /` and `GET /<file>`: the built page and its files, or `503` on `GET /` with no build.
- `GET /api/state[?project=<p>]`: `{ projects, tasks, settings, warnings }`. Without `project`, it merges all projects. Each task has its `project`. `settings` is keyed by project. Each parley task carries its parley (decisions with plan and answer); each run task carries its run summary.
- `GET /api/state/stream[?project=<p>]`: Server-Sent Events of the same snapshot. Each event is one `data: <JSON of the state>` line. The first goes at once. Then the server reads the state every 1 s, and sends it only when its JSON differs from the last one sent. The first read runs before the headers, so an unknown project gets `404`. A later read that fails ends the stream. The reads stop when the client goes or the server closes.
- `POST /api/tasks`: `{ project, title, body? }` -> `201` with the task as the store gives it: in `inbox` with `reason = 'todo'`, origin `user`, and an empty body by default.
- `PATCH /api/tasks/<project>/<id>`: `{ title?, body?, stage? }` -> `200` with the task as the store gives it. It edits the title and the body first (`editTask`), then moves the task to `stage` with `moveTask`, the move of the CLI, so auto-drain works and the run gets the new title and body. `{}` gives the task unchanged.
- `POST /api/tasks/<project>/<id>/merge`: `{}` -> `200` with the task, or `409`.
- `POST /api/parleys/<slug>/answer`: `{ answers: [{ n, answer, label?, words? }] }`, with one answer or more -> `200` with the parley as it was written, or `502` when the send fails.
- `POST /api/queue/run`: `{ project?, taskIds? }` -> `{ started: [{ project, taskId, runId }] }`. `taskIds` needs a `project`.
- `PATCH /api/settings`: `{ project?, autoDrain?, inboxDecayDays? }` -> `{ settings }`, the settings of each project that it set, keyed by project. Without `project`, it sets every project: `main`, then each project of `readProjects()`.
- `GET /api/runs/<id>`: the view of the run, as `workflows show` reads it (`runView` of the port), or `404` for a gone run. Its fields: `runId`; `project`; `workflow`, the name of its workflow; `title`; `status`, the shown status, as in the run summary of the state; `runStatus`, the run status; `ended`; `resumable`, true for a run that ended, is not `done`, and that `resume` continues; `question`, the question of a `waiting` run, else `null`; `end`, `{ report }` with the report lines of a `done` or `waiting` run, `{ error }` for a run that ended with an error, else `null`; and `lines`, the lines as `shownLines` gives them (the head line, the step lines, or the call lines of a run with no steps, then the footer lines), each `{ text, conversation }`, with the conversation of its agent, or `null`.
- `GET /api/runs/<id>/stream`: Server-Sent Events of the same view, with the rules of the state stream: the first read before the headers (so a gone run gets `404`), a read every 1 s, a frame only when the JSON changes, and the end of the stream after a failed read, when the client goes or when the server closes.
- `POST /api/runs/<id>/stop`: `{}` -> `200` with `{ runId }` once `workflows stop` succeeds, `404` for a gone run, or `409` when the command fails, such as for a run that does not run.
- `POST /api/runs/<id>/resume`: `{ answer? }` -> `200` with `{ runId }` once `workflows resume --background` succeeds, `404` for a gone run, or `409` when the command fails, such as for a waiting run with no answer, or an answer to a run that does not wait. The resumed run goes on in its host, and the stream shows it.

## Browser UI (`web/`, built to `dist/web/`)

The page is a Vite app in `web/`: `web/index.html`, and TypeScript and CSS in `web/src/`. `vp build` writes it to `dist/web/`, which the server gives. The view uses Lit template functions, with lists keyed by ID, so that a row updates in place. Text goes in as Lit text bindings, never as raw HTML. `web/index.html` links `/assets/inspect.css`, and the page takes its theme (`<body class="inspect-page">`). `web/src/inspect.d.ts` types `mountInspect` of `/assets/inspect.js`, which the center pane loads at run time; a `paths` entry of `web/tsconfig.json` maps `/assets/inspect.js` to that file. The build keeps an import of `/assets/inspect.js` external, and `vp dev` proxies it to the server.

The page opens `GET /api/state/stream`, with no `project`, and filters on the client. It checks each frame with a TypeBox schema; a frame that the schema refuses shows a one-line status, and the page keeps the last state. While the stream is down, a status line shows it.

The page has the top bar, the List or the Board, the center pane, the detail pane and the phone tabs. Before the first good frame, it shows only the status line.

- **Top bar:** one filter button for `all` and one for each project of `state.projects`, each with its inbox count; **List** / **Board**; **Auto-drain**, checked when it is on for the filtered project, or for every project with `all`, and a change sends `PATCH /api/settings` with `{ project, autoDrain }`, or `{ autoDrain }` with `all`; **Run ready queue** with the count of ready tasks in the filter, which sends `POST /api/queue/run` with `{ project }`, or `{}` with `all`.
- **Left pane (List):** capture, with a project select next to the input. `Enter` sends `POST /api/tasks` with `{ project, title }`, the title with no white space at the start or the end, and selects the new task; a blank title sends nothing. A click on a filter button for a project selects that project in the capture. Then the five stages in order, inbox first; each task with its project, its age from `createdAt` (`today`, else `<n>d`), its note (`parked with b` for a move to the backlog, or `aged out of the inbox after <n> days` with the decay days of its project), and its badge (its reason, else `running` or `done` for those stages). The inbox header always shows `decay <n>d`: the decay days of the filtered project, or of `main` with `all`, else `7`. A todo (see the right pane) with no run (`runId === null`) has a checkbox, checked in `done`: a click moves it to `done`, or from `done` back to the inbox. A click on a task selects it.
- **Board:** the five stages as columns in the left pane, in place of the List and of the center pane; the detail pane stays. A Board row has the project and the age, with no checkbox and no note. The Board closes the inspect view of the center pane.
- **Center pane:** `chief of staff · project agent of <p>`, the project agent of the filter, or with `all` of the project of the selected task (`main` with no selected task), in the `mountInspect` view of `/assets/inspect.js`. It mounts after the first good frame, and it closes the old view and mounts again when its project changes.
- **Right pane:** the head of the selected task (its project, its stage and its badge), and its title. The mode of the task comes from its stage and its reason only: `parley` for the reason `parley`, else `merge` for `to-merge`, else `run` for the stage `running` or the reason `waiting` or `failed`, else a todo. So a locked contract in `ready` and a `done` task with a run are todos. A todo has:
  - a body editor. Its text stays while the same task is selected, across frames; another task loads its body. It saves on `change` (the blur after an edit) with `PATCH /api/tasks/<project>/<id>` and `{ body }`, only when the text differs from the body;
  - `Contract: ~/.local/state/parley/<parleySlug>.json` when the task has a parley;
  - `Landed: <head>` when the task has a head;
  - Done (`x`) out of `done`, Park (`b`) in the inbox, To inbox in the backlog, and Ready (`r`) out of `ready` and `done`. Each sends `PATCH /api/tasks/<project>/<id>` with `{ stage }`, except Ready, which sends `{ body: <draft>, stage: "ready" }`: the server saves the body, then moves the task, in one call;
  - Ship now out of `done`: `PATCH` with `{ body: <draft>, stage: "ready" }`, then `POST /api/queue/run` with `{ project, taskIds: [<id>] }` only when the reply is in `ready`. With Auto-drain on, the reply is in `running`, so the page sends no second start.
- **Parley:** `Parley <slug> · <status>`, then one card for each decision of `task.parley`: `<n> · <title>`, its tension, the label of an own answer, and one button for each option, `<key> · <label>`, with ` · plan` on the plan option and `on` on the answer. A click sends `POST /api/parleys/<slug>/answer` with `{ answers: [{ n, answer: <key> }] }`, and the next frame shows the answer. With no valid parley file (`task.parley === null`), the pane shows only `Parley <slug>`.
- **Merge:** `<branch> at <head>`, the diff stat of `task.merge` when it is not empty, and **Merge (ff-only) and prune**, which sends `POST /api/tasks/<project>/<id>/merge` with `{}`. On a refusal, the task stays where it is.
- **Run:** the page follows `GET /api/runs/<runId>/stream` while the task is selected in the run mode, checks each frame with a TypeBox schema, and closes the stream when the selection, the run ID or the mode changes. The pane shows `<workflow> · <runId>`, each line of the view, with a `#<n>` pill when the line has a conversation, then the error or the report lines of the end. Then one action: **Stop** (`POST /api/runs/<id>/stop` with `{}`) while the run has not ended, else for a waiting run the question, an answer box and **Resume** with `{ answer }` (disabled while the answer is blank), else **Resume** with `{}` when the run is resumable, else nothing. A status line shows a run stream that is down or a frame that the schema refuses.
- **Conversation:** a click on a pill shows, in the right pane, `← back` and `conversation #<n> · harness inspect` above the `mountInspect` view of `{ project, conversation: "<n>" }`. `← back`, or the selection of another task, closes the view.
- **Errors of the panes:** a refusal of an answer shows on its card; a refusal of a merge, a stop or a resume shows on the pane. The next success of the same action, or a new selection, clears it.
- **Errors:** a route that fails shows one error line under the top bar: the `error` of its reply, else `<METHOD> <path>: <status>`, else the message of the network error. The next call that succeeds clears it.
- **Keys:** they act on the selected task, of any mode, with their own rules. `b` parks it in the inbox. `x` moves a todo that is not in `done` to `done`. `r` moves a task that is not in `ready` or `done` to `ready`; on a todo it sends the draft as Ready does. The store refuses an illegal move, and the error line shows it. A key does nothing while the focus is in a field (`input`, `textarea` or `select`), with `Ctrl`, `Alt` or `Meta`, or when a handler took it.
- **Phone (under 900 px):** one pane at a time, with a tab bar Tasks / Chat / Detail. A click on a task opens Detail. Chat goes back to the List. A hidden Chat pane keeps its inspect view.

## Roles

Two prompt files in `.workflows/prompts/` give the roles that work under the project agent:

- `khan.md`: khan, the chief of staff. It takes one work item, delegates it with the `workflow` tool to the workflow that fits its size (`ship`, `campaign` or `thermoloop`), answers the small questions of its runs, and lands them.
- `parley.md`: a parley agent. It asks the user what only he can decide, one question at a time, and keeps the decisions in `${XDG_STATE_HOME:-$HOME/.local/state}/parley/<slug>.json` until the contract.

The files start as copies of the chief-of-staff and parley skills, which stay in the skill repository.

An agent starts a role as a child, with a `subagent` spawn or `harness spawn --name <name> --cwd <dir> --file <path> --prompt <text>`:

- `name`: `khan`, or `parley: <slug>`.
- `files`: the absolute path of the prompt file in a checkout of Orda. A relative path resolves against the working directory of the caller.
- `prompts`: the work item.
  - For khan: the path of a contract (a parley file with `status: "contract"`), or the ID and the text of a todo of the project list, and the target branch when it is not `main`.
  - For a parley agent: the slug and the question, as two lines, `slug: <slug>` and `question: <text>`.
- `cwd`: the repository of the work item, because the `workflow` tool starts its runs in the working directory of the agent.

A `spawn` request of `host.sock` has only `prompt`, with no `files` or `prompts`. Build it as the tool does: the text of the prompt file in a `<file name="<path>">` block, then a line `Task:`, then the work item.

The roles need a harness with the `todo` tool and `harness page`.

A file in `.workflows/prompts/` with the name of a workflows prompt, such as `judge.md`, replaces that prompt in every workflows run of this repository. `khan` and `parley` are not names of workflows prompts, so they replace nothing.

## Terminal app (`Cargo.toml`, `src/*.rs`)

The Cargo package `orda` builds the terminal app, the binary `orda`. It draws the screens of `docs/screens.md`.

### Command line and exit codes

`orda [<project>]`. One argument is a project name, also when it starts with `-`.

- Two or more arguments print `usage: orda [<project>]` on stderr, and exit 2.
- Orda reads the projects and finds the project before it changes the terminal. An error prints `orda: <message>` on stderr, and exits 1:
  - `Unknown harness project: <name>`, for an argument or a `HARNESS_PROJECT` that is not a project.
  - `<path>: <error>`, for a `projects.json` that does not read or does not parse as JSON.
  - `<path> is not an object of project names to directories`.
  - `<path> has an invalid project: <name>`.
- `q` exits 0. An error of the terminal restores it, prints `orda: <error>` on stderr, and exits 1.

### Projects

The projects are those of `$XDG_CONFIG_HOME/harness/projects.json` (default `~/.config/harness/projects.json`), with the rules of `readProjects` of harness. An empty `XDG_CONFIG_HOME` or `HARNESS_PROJECT` counts as unset.

- A missing file gives no project.
- The file is an object of project names to absolute directories, in creation order. A name has 1 to 32 characters: `a-z` first, then `a-z`, `0-9` or `-`. It cannot be `main`.
- `main` is always a project, after the others, with the home directory.

The project is the argument, else `HARNESS_PROJECT`, else the project with the longest directory that is the current directory or contains it, else `main`. When two projects have the same directory, the first one wins.

The branch of a project is the output of `git rev-parse --abbrev-ref HEAD` in its directory, `HEAD` when the head is detached. Orda reads it at the start and when a digit selects a project. `main` has no branch. A directory where `git` fails, such as one outside Git or a repository with no commit, has no branch.

### Frame

Orda puts the terminal in raw mode on the alternate screen, and restores it at exit and on a panic. A resize draws the frame again at the new size. The frame shows one view at a time, in three parts:

- The top line, on the first row. On home and in the library, its left part is `Orda` in bold and the accent color `#c0a172`, the project with one space on each side in `#ffffff` on the selected background `#54371d`, then one space and the branch. On a map and on an agent, its left part is the place in the run (see [Map](#map) and [Agent](#agent)), on a parley, `parley` and its work item (see [Parley](#parley)), on the new screen, `new` in bold `#ffffff`, with no right part, and on a map before a run, `new` and its place (see [Map before the run](#map-before-the-run)). The view gives the right part of the top line, which ends at the last column of the frame.
- The view, from the third row to the row above the key line: home, the library, a map, an agent, a parley, the new screen or a map before a run.
- The key line, on the last row, in the muted color `#b2a492`: the keys of the view, `enter open · n new · t answer · o in Pi · tab library · q quit` on home (`enter open · n new · tab library` below 60 columns), `enter open · / filter · tab runs` in the library, `←→ ↑↓ move · enter down · esc up` on a map (`enter down · esc up` below 60 columns), `o open in Pi, beside Orda · esc up` on an agent, the keys of the parley on a parley (see [Parley](#parley)), `type, or ↑↓ · tab · enter` on the new screen, and on a map before a run, `+ add · - remove · enter down · R run · s save` on its chain (`+ add · - remove · R run · s save` below 60 columns), `↑↓ select · enter add · esc back` while the list of `+` is open, and `m model · p prompt · e editor · esc up · R run · s save` on a level under the chain (`m model · p prompt · e editor · s save` below 60 columns). On home with no host, ` · no host` follows the keys, and while the watch runs, ` · no classifier` follows them when the last request to the classifier of the todos failed. After a read of the runs that failed, the key line shows the error line of the read in place of the keys, in the error color `#e9877f`, until a read succeeds. On a map and on a map before a run, the error of the read of the map comes first. On home, the error that ended the watch of the tree, such as a version mismatch, shows the same way while no watch runs. The error of the read wins. On a parley, the error that ended its watch comes first. A note comes before all of them, until the next key: the note of `o` (see [Open in Pi](#open-in-pi)), the error of a send (see [Answer](#answer)), the link of the page of a parley, the error of a start (see [New](#new)), or what `R`, `m`, `p`, `e` and `s` say on a map before a run (see [Map before the run](#map-before-the-run)).
- The draft line (see [Answer](#answer)) comes before the note and the keys while it is open: its prompt in the muted color, two spaces, then the typed text in `#ffffff`. A text that does not fit shows its end after `…`. `m` on a map before a run opens it too.

Outside an hc terminal, the editor of `p` and `e` takes the terminal: Orda leaves raw mode and the alternate screen while the editor runs, then takes the terminal again and draws the whole frame.

Below 100 columns, the frame has no margin, and one space follows `Orda`: `Orda  orda  main`. From 100 columns, the frame has a margin of one column on each side, and two spaces follow `Orda`: ` Orda   orda  main`.

### Runs

Orda reads the runs of the selected project with the `workflows` command: the words of `ORDA_WORKFLOWS`, split on spaces, else `workflows` on `PATH`. The command runs in the directory of the project (the home directory for `main`), with `HARNESS_PROJECT=<project>`, the `HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` of Orda, and no input.

- `workflows list --json` gives the root runs of the project, the newest first. Orda uses `runId`, `workflow`, `title`, `status` and `repository`.
- `workflows show <run> --json` gives one run. Orda uses `status`, `report` and `steps`. It reads the show only of a run whose place needs it: at each read for a run that runs or waits, and once for a run that ended with a repository. Orda keeps the last show of each run until it exits, also after a project change. It reuses that show only for a run that ended, while the list gives the status of the show. So it reads the show of a run that ended again when the list gives it another status, and after a resume when the run ends again. Up to 4 shows run at the same time.
- The map of a run reads `workflows show <run> --json` and `workflows show <run> --agents --json` once, when `enter` opens it, on a thread of its own. From the first one, Orda uses `runId`, `workflow`, `title`, `status`, `todos`, `steps` and `calls`, and of each call `kind`, `label`, `startedAt`, `endedAt`, `conversation`, `result`, the `profile` and the `conversation` of its `args`, and the `todos` and `calls` of a `run` call. From the second one, Orda uses the phase lines `{ kind, depth, text }` and the run lines `{ kind, depth, mark, text }` of `agents`, and parses the agent lines with all their fields. Orda does not read the map again while its run runs: `esc` then `enter` reads it again.
- `workflows outline --json` gives the workflows and the steps of their scripts, for the new screen and the map before a run (see [Map before the run](#map-before-the-run)). Orda uses `workflow` and `steps`, and of each step `kind` (`agent`, `run` or `loop`), `label`, the `role` of an agent, the `workflow` of a run and the `steps` of a loop. For the new screen, it runs in the directory of the project when `n` opens the screen, on a thread of its own.
- `workflows <workflow> --help` gives the usage line of the workflow: the line that starts with `usage: `. Orda reads it because workflows gives no JSON of the arguments of a workflow. A part `[<…> | <text>]`, such as `[<item.md> | <text>]`, is the positional text argument. An option whose value ends with `| text>`, such as `[--item <item.md | text>]`, is a text option, `item`. The positional text argument wins over a text option. The part `--repo <…>` says that the workflow takes `--repo`.
- The meta of a workflow, `export const meta = { … }` in its script, gives its arguments for a chain (see [Map before the run](#map-before-the-run)). workflows gives no JSON of it, so Orda reads the script and parses the literal: objects, arrays, strings, numbers, booleans and `null`, with comments and trailing commas. A meta that computes a value does not parse. Orda uses `args`, with the `type` and `positional` of each argument, `worktree`, `repo` and `exit`. The script is `.workflows/scripts/<workflow>.js` of the folder of the map, else `workflows/scripts/<workflow>.js` of the package of workflows. The package is the parent of the parent of the real path of the last word of the `workflows` command, such as `<package>/dist/cli.js` or `<package>/src/cli.ts`. A word with no `/` is found on `PATH`. A script without meta takes no arguments.
- `workflows <workflow> --background --json …` starts a run (see [Map before the run](#map-before-the-run)). Orda reads the last line of its output, `{ runId, status, error? }`, where `status` is `started` for a run that started.
- An answer to a waiting run runs `workflows resume <run> --answer=<text> --background`, with the answer in the same argument as `--answer=`, on a thread of its own (see [Answer](#answer)). Orda does not read its output.
- A command that fails gives one error line: its stderr lines joined with a space, else `workflows <args> exited with <code>`. Output that does not parse gives `workflows <args>: <error>`. One error fails the whole read, and Orda keeps the runs of the last read that succeeded.

Orda reads the runs at the start, after a digit that changes the project, and 5 s after the end of each read while no watch of the tree runs. While the watch runs, Orda reads them after an event of a run node instead (see [Host](#host)). When the watch ends, the timer starts again: the next read is 5 s later. A thread reads them, so a read blocks no key and no draw. One read serves home and the library. A project change empties home and the library, and Orda drops a read of another project.

The status of a run is the one of its show when Orda read it, else the one of the list: `running`, `waiting`, `failed`, `aborted`, `orphaned`, `earlier-version`, `later-version`, `unstarted`, or the `status` of the result of a finished run, such as `shipped`, `done` or `blocked`. A run ended when it finished, failed, or was aborted or orphaned. A waiting run did not end. The mark of a run comes from its status:

- `◉` at work: `running`.
- `?` needs you: `waiting`.
- `✗` failed: `failed`, `aborted`, `orphaned`, `earlier-version`, `later-version`, and the results `blocked`, `stopped` and `unjudged`, for which the scripts of the package workflows exit 1.
- `✓` ended well: the other results.
- `○` open: `unstarted`.

A run is on main when it ended, and it has no repository, or its branch does not exist in its repository, or `git merge-base --is-ancestor <branch> main` succeeds there. Its branch is the last line of its report that is exactly `branch <name>`, with a name of one word, else `<workflow>/<run-id>`. Orda checks it with Git at each read.

### Host

Orda is a client of the socket of the harness host of the selected project, `$XDG_STATE_HOME/harness/<project>/host.sock` (default `~/.local/state/harness/<project>/host.sock`), with the protocol of `src/client/client.ts` of harness. It starts the host only for a start from the new screen (see [New](#new)).

- Each request is one JSON line. The first request of a connection is `{"type":"hello","version":15}`. The replies come in request order, as `{"ok":true,"value":...}` or `{"ok":false,"error":"..."}`, and a line `{"event":...}` is an event of the watch of the connection. A request skips the events before its reply. Any other line, and a reply whose value does not have the shape of its request, end the connection with `The harness host sent an invalid reply: <line>`. An error reply gives its error.
- A host that refuses `hello`, because it has another protocol version, gives its error. A host that accepts it with another version gives the error of harness: `The harness host (pid <pid>) uses protocol <n>, not 15. The host is older: stop it with kill <pid> and run the command again` for an older host, else `This client uses harness protocol 15 and the host (pid <pid>) uses <n>. Reload Pi with /reload, or use the harness CLI of the host's install`.
- A watch holds its own connection. Each other request opens a connection, sends `hello` and the request, and closes it after the reply. The `watch` of a target (`{ handle }` or `{ conversation }`) is such a request: Orda uses its reply `{ view, child }` and closes the connection. Of the view, it uses `entries` (with the `id`, `kind` and `model` of each entry), `before` and the todos of the doc `harness.todos`, and of the child, `handle`, `name`, `state`, `provider`, `model`, `thinking` and `cwd`. The last answer of a view is the text of its last entry of the kind `pi.assistant` whose first message has the role `assistant`, when the text is not empty.
- The parley view holds the connection of the `watch` of its parley open (see [Parley](#parley)). After the reply, each event is `{ change, child }` or `{ stopped: true }`. A change is `{ view }`, the whole view, or the parts `{ entries?, docs? }`: `entries` is `{ from, items }`, which replaces the entries from the index `from` on (from the end when `from` is past it), and `docs` has each doc that changed by kind, with `null` for a doc that went. The other parts of a change are not used.
- A start from the new screen (see [New](#new)) sends three requests, each on a connection of its own. The `watch` of `{ handle: "agent" }` gives the caller and the model of the spawn: the `id` of the `conversation` of its view, a number or a string, and the `provider`, `model` and `thinking` of its child, as no other request gives them. `{"type":"todo","caller":"<id>","action":"add","text":"<text>","handle":"agent"}` adds a todo to the list of the project, and its reply is the todo `{ id, text, state }`. `{"type":"spawn","requestId":"orda-<pid>-<nanoseconds>-<counter>","caller":"<id>","notify":true,"name":"<name>","provider":"<provider>","model":"<model>","callerThinking":"<thinking>","cwd":"<dir>","prompt":"<prompt>"}` spawns a child of the project agent, and its reply is the child.
- An answer to an agent is the request `{"type":"input","requestId":"orda-<pid>-<nanoseconds>-<counter>","handle":"<handle>","message":"<text>","followUp":true}`, on a connection of its own. Its reply is `{ verb, child }`. The request ID is new for each answer, as the host takes a request ID once.

A thread watches the tree of the selected project with `watch-tree`: the reply `{ nodes }`, then the events `{ nodes }`, with the new or changed nodes, and `{ removed }`, with the IDs of the nodes that went. A node has `id`, `parent`, `kind` (`agent`, with the state `busy`, `idle`, `error` or `closed`, or `run`, with the state `pending`, `running`, `completed`, `failed` or `aborted`), `name`, `state` and `todos` (`{ id, text, state }`, with the state `open`, `doing`, `done` or `dropped`). Orda keeps the nodes in tree order: a changed node keeps its place, and a new node goes at the end of the subtree of its parent, or at the end for a root, as the host orders the siblings by creation.

- No socket, a socket that nothing listens at, and a connection that the host closes give no host. Another error of the connection gives its error. Orda then tries again every 5 s. A project change ends the watch, and starts the watch of the new project with no host.
- While the watch runs, Orda asks the classifier about the open todos of the list of the project (the todos of the node `agent` in the state `open`) with `{"type":"classify-todos","ids":[...]}`, after the reply of `watch-tree` and after each event, for the open todos that have no answer. The reply `{ answers: [{ id, needsYou, repeats? }] }` gives one answer for each todo. Orda keeps an answer for the text of its todo: it drops the answer when the todo is no longer open or its text changes. It does not ask again about the same todos after a request that failed or that left them with no answer, until a new watch of the tree starts. A request that fails keeps the answers that Orda has.
- While the watch runs, Orda reads `workflows list --json` again when an event has a run node of workflows (`task:wf:<run-id>#<n>`) that is new, changed or removed. The run nodes of the reply and the nodes of the child tasks give no read.

### Home

Home is the first view. It has one line for each agent of the host, for each run of the project that is not `unstarted` and not on main, and for each open todo of the list of the project that repeats no other todo: what needs you first, then the agents in tree order, then the runs, the newest first, then the todos. A line has its mark, what runs it, its work item (the title), and where it is, at the end of the line.

The agents are the children of the project agent (the nodes with the parent `agent`) with the name `khan` or `parley: <slug>`. A closed agent has no line. The mark of an agent is `◉` busy, `?` idle and `✗` error.

- khan: what runs it is `khan`. Its work item is the first line that is not blank after the line `Task:` of the first user message (`pi.user`) of the view of a `watch` of its handle. Orda watches each khan once, when its node comes. When the window of the view does not start the transcript (it has `before`), or the message has no such line, or the watch fails, the work item is the text of its first todo, else `khan`. Where it is: the text of its `doing` todo, else its state. An idle khan with no todo that is `open` or `doing` has no line.
- parley: what runs it is `parley`. Its work item is the `title` of its parley file, `$XDG_STATE_HOME/parley/<slug>.json` (default `~/.local/state/parley/`), else the slug. Where it is: `question <n> of <m>`, where `<m>` counts its decisions and `<n>` is the place of the first decision with no `answer`, or `<n> of <m>` below 60 columns. When each decision has an answer, it is at its state. A parley whose file has the status `contract` has no line. Orda only reads the file, at each event of the tree. A file that does not read or does not parse, and a slug that is not lowercase words of letters and digits joined by hyphens, count as a missing file.

A line of a todo has the mark `?` when the classifier said that it needs you, else `○`, then `todo`, and its text as the work item. It is nowhere, so its text can take the whole room. The todos that need you come first, then the others, each in ID order. A todo that the classifier said repeats another todo has no line. With no answer, such as with no classifier, the todos stay in ID order, which is the order of their adds.

A run does not name the agent that started it, so a run that khan started also has its own line. A line of a run has the mark of the run, its workflow, its title, and where it is:

- A running run: its status chain, the text of each step that runs (`◉` in `steps`), outermost first, joined with a space, `›` and a space, such as `item 2/2: Add the view › implement`.
- A waiting run: the first line of its question, which is its report.
- A run that ended: the first judge score of its report, such as `judge 1.00`, when it has one, else its status, then ` · not on main`.
- A running run with no step that runs, a waiting run with no question, and a run that another version saved: its status.

The right part of the top line has the counts of the lines `<n> needs you · <m> at work`, without a part of 0. A part that does not fit, with two spaces after the left part of the top line, drops from the end.

From 100 columns, a line has the mark, 2 spaces, and a field of 10 columns for what runs it. Below 100, it has the mark, 1 space, and a field of 8 columns. The field is wider for a longer text: the longest one and 2 spaces. The rest of the line is the room of the title and the place, with 2 spaces between them. From 60 columns, the title comes first: it is cut only when it is wider than the room less 2 columns, and the place gets what the title leaves. Below 60 columns, the place keeps up to half of the room, the title gets the rest, and the place gets what the title leaves. Below 60 columns, the place also has its short form: the innermost step that runs, the question line, `not on main`, `<n> of <m>` for a parley, or the status. The place of khan has no short form. A text that is cut loses its trailing spaces and ends with `…`. So more columns give more room, not more data.

The cursor is on one line, the first line at the start. `↑` and `↓` move it, and it stops at the first and the last line. It stays on its line after a read and after an event of the tree, and is on the first line while its line is not there. Its row has the selected background `#54371d`, and keeps the colors of its texts. The lines scroll to keep the cursor in view. `enter` on the line of a run opens the map of the run, `enter` on the line of khan opens its agent (see [Agent](#agent)), and `enter` or `t` on the line of a parley opens the parley (see [Parley](#parley)). `enter` on the line of a todo does nothing. `t` on the line of a waiting run, or of an idle khan, opens the draft line of an answer (see [Answer](#answer)), and does nothing on another line. `o` on the line of an agent or of a run opens it in Pi (see [Open in Pi](#open-in-pi)), and does nothing on the line of a todo. `n` opens the new screen (see [New](#new)).

The colors of the marks are `#b3a950` for `?`, the accent color for `◉`, `#a2af5f` for `✓`, `#e9877f` for `✗`, and the muted color for `○` and `·`. The place has the color of the mark, and the muted color for a run that ended. What runs it is bold `#ffffff`. In the counts, `needs you` has the color of `?`, `at work` the color of `◉`, and `·` is muted.

### Library

`tab` on home opens the library, and `tab` in the library goes back to home. The library has one line for each run of the project that ended, except a run of a script from stdin (the workflow `stdin`): the newest run ID first. The first row of the view is the header `when`, `workflow`, `result`, `in` and `title`. A line has:

- `when`: the month, the day and the time of the run ID `YYYYMMDDTHHMMSS-<hex>`, as `MM-DD HH:MM`, or nothing for a run ID of another form.
- `workflow`: what ran it.
- `result`: its status.
- `in`: the name of the folder of its repository, or nothing for a run without one.
- `title`: its work item.

`when` has 11 columns. `workflow`, `result` and `in` each have the columns of their widest value in the library without the filter, or of their header word when it is wider. From 100 columns, 2 spaces follow each of these four fields. Below 100, 1 space follows each one. The title gets the rest of the line. A title that is wider keeps the start that fits before `…`, also its trailing spaces, and ends with `…`, as the title that ends with `turns …` on the library screen. So more columns give the title more room, not more columns.

From 20 columns, the line of each run fits in the view. When the rest of the line is narrower than the header word `title`, `workflow`, `result` and `in` get at most the same number of columns each: the largest number that leaves the title the columns of its header word. So the widest of these fields lose columns first, and a field that is cut ends with `…` as a title. At 40 columns, the data of the library screen gives fields of 6 columns, such as `shipp…`, and titles of 7 columns.

After the last line that shows, the line `and <n> runs of a script from stdin` (`1 run` for one) counts the runs of a script from stdin that ended. It keeps its row, so the lines scroll in the rows above it. It is not there when there are none. The right part of the top line is `library · <n> runs` (`1 run` for one), where `<n>` counts every run that ended, also those of a script from stdin. The filter changes neither count.

The cursor is on one line, the first line when `tab` opens the library. `↑` and `↓` move it, and it stops at the first and the last line. It stays on its run after a read and after a change of the filter, and is on the first line while its run has no line. The lines scroll to keep the cursor in view.

`enter` opens the map of the run of the cursor. `esc` from the root level of the map goes back to the library, with its cursor and its filter.

`/` opens the filter line on the last row of the view: `/`, a space and the typed text. A line stays when it has each word of the text in its when, workflow, result, in or title, in any case. While the filter line is open, every character types in it, also `q` and the digits, and `backspace` erases the last character. `esc` clears the filter and closes its line. `tab` drops the filter: the library opens again with no filter.

The header, `when`, `in`, the stdin line and the count are in the muted color. `library` is bold `#ffffff`. The result has the color of its mark, as on home. The workflow and the title have the default color. The line of the cursor has `#ffffff` on the selected background `#54371d` across the width of the view, and no other color.

### Map

The map shows one level of a run at a time: the steps of the level as boxes in rows. It opens on the first box of the root level, and shows nothing in the view until its read ends.

The steps come from the `steps` of the show. A step line is its indent of 2 spaces for each level, its mark and a space, then its text: `◉` at work, `✓` ended well, `✗` failed, and `·` stopped, in the muted color. When the text has two spaces and a duration after them, such as `12s`, `3m05s` or `1h02m`, the duration is not part of the text. Any other line is a log line. A log line at indent k belongs to the step above it at indent k - 1, and at indent 0 to the run. The steps under a step are the level under it.

- `item k/n: t` is the box `item k`. Its title is the text of the todo that the run of the level set to `doing` (the call `todo set <id> doing`) for the same item step, in order, else `t`.
- `round r/n: l` is the box `l` in the row of round r. The main row has the steps in no round and the steps of the lowest round. Each higher round has a row of its own. The round anchor is the first box of the lowest round in the main row.
- Any other step is the box of its text in the main row.

Each step is one try of its box, so a step that ran again adds a try. A box is at the place of its first try. A box shows its tries when it has more than one, or when a try has a level under it. The workflow of a level under a step comes from the agents: Orda pairs the steps, in the order of a walk of the tree, with the phase lines of the same text, in order, and the workflow is that of the first `run` line at the depth of the phase, before another line at that depth or less.

A step with no step under it has its sessions under it: the agent lines after its phase line, before a line at a lower depth or a phase line at the same depth, without the agents of the role `summarizer`, which compress the notes of the run memory. The role of an agent is the `profile` of the `session` call of its conversation, else `conversation <id>`. A step with one session has its agent under it (see [Agent](#agent)). A step with two or more sessions has the level of their boxes under it: one box for each session, in order, with its role as its label, and its mark, the duration from its start to its end and the diff of the step as its facts.

A box has its mark (the mark of its last try) and its label, its title, then its facts when it shows no tries, from its last try: the verdict `SHIP` or `FIX` of its own log lines, else its judge score (`judge 1.00` gives `1.00`), else its duration; then its diff (`+i -d in n files` gives `+i −d`). A box that shows its tries has a blank line, then one line for each try: its mark, `try <n>`, the last judge score of the lines of its step and the steps under it, and its duration in short form. A duration has the long form `59s`, `5m 24s` or, from one hour, the minutes rounded half up, `2h 14m`. The short form of a try rounds to the minute below one hour, such as `30m`.

The top line is the workflow in bold `#ffffff`, two spaces and the title at the root level. On a level under it, it is the workflow, then for each level down `round <r>` when the box is in the row of a round, the label of the box, `try <n>`, and the workflow of the level under it, joined with a space, `›` in the muted color and a space. The right part of the top line is the outcome: at the root, the mark of the status of the run with its last judge score, how long the run took (from the first start to the last end of its calls, when it ended) and its last commit (`commit <sha>`). On a level under it, the same parts of the try above it. The first part has the color of its mark, and the others are muted. A part that does not fit drops from the end, and the left part is cut with `…`.

From 60 columns, the boxes of the main row start 2 columns into the view, with 3 columns between two boxes and `───` between them on the row of their labels. A box is 4 columns wider than its widest line, and than one more column than the widest first fact, with its two spaces, of the boxes of the level that show no tries. When the view is wider than 98 columns, each box gets `width × view / 98` columns while the main row fits. The row of a round has `round <r>` in the muted color, 2 columns after the left of the round anchor, on the row after the lowest bottom border above it, and its boxes from the left of the round anchor on the next row. The box of the cursor has thick borders, and the other boxes have round ones. The line of the selected try has `#ffffff` on the selected background inside its box. The boxes shift left and up to keep the box of the cursor in view.

Below 60 columns, the map is a list: one line for each box of the main row, with its mark and its label, and its first fact (or the title of a box that shows tries) at the end of the line. Each try of a box has a line under it, indented by 3, with its facts at the end. The boxes of the higher rounds come after the round anchor and its tries, indented by 3, with no `round` line. The top line has no right part. The line of the box of the cursor and the line of its selected try have the selected background. The lines scroll to keep the cursor in view.

- `←` and `→` move the cursor to the box before or after it in its row, and stop at the ends. They select the first try.
- `↓` selects the next try. From the last try of the round anchor or of a box in the row of a round, it goes to the first box of the next round row.
- `↑` selects the try before. From the first try, it goes to the last try of the first box of the round row above, or of the round anchor from the first round row.
- `enter` goes down to the level under the selected try, on its first box, or opens the agent under it. It does nothing when the try has neither.
- `esc` goes up a level, back to the box and the try that it went down from. From the root level, it goes back to home or to the library.
- `tab` does nothing on a map. A digit that changes the project goes back to home or to the library.

### Agent

The agent view shows one agent: the session of a step at the last level of a map, or khan from home. It shows what Orda read when it opened. It is not read again while it shows.

- The top line of the agent of a map is the place of the level of its step, then the label of the box of the step, and `try <n>` when the box has more than one try, joined with `›`, with the workflow in bold. Its right part is the mark of the try with its duration, in the color of the mark, then its diff `+<i> −<d> in <n> files`, muted. Below 60 columns, it has no right part.
- The top line of khan is `khan` in bold, and its right part is its mark and its state, such as `◉ busy`.

The view has the name of the agent in bold `#ffffff`, with its model `<provider>/<model> · <thinking>` in the muted color at the end of the line when it fits after two spaces. A blank line follows, then these lines, each after its label in the muted color in a column of 9 columns:

- `prompt`: the first line of the prompt of the agent, as workflows cuts it at 80 characters, or the work item of khan.
- `todos`: one line for each todo, with the mark of its state (`○` open, `◉` doing, `✓` done, `✗` dropped), its ID and its text. There is no line when it has no todo.
- `answer`: the lines of its answer, as many as fit: the result of the last `ask` of its conversation when it is a string, else the string `text` of the result, else the result as JSON. For khan, the last answer of the view of its `watch` (see [Host](#host)). There is no line when it has no answer.

A text that is wider than its room is cut with `…`.

When the view opens, Orda watches its target once on a thread: the conversation of the agent, or the handle of khan. The name is the `name` of the child, else its handle, and the model is that of the child. The todos are those of the tree for khan, else those of the view. While the watch has not answered, or when it fails, the name is the role of the agent (`khan` for khan), with the model of the agent line, and no todo. The model of the agent lines of workflows is empty.

`esc` goes back to the map, on the box and the try that opened the agent, or to home. A digit that changes the project goes back to home or to the library. `tab`, `enter` and the arrows do nothing on an agent.

### Parley

The parley view shows the last question of a parley agent, and sends the keys that answer it. When it opens, Orda watches the handle of the parley on a thread, and holds the watch until the view closes. The state of the view comes from the `state` of the child of the reply and of each event: `busy` is busy, `idle` and `error` wait for an answer, and `closed` or `{ stopped: true }` end the watch with `The parley stopped`. A watch that ends shows its error in the error color on the key line, and is not tried again: `esc` then `enter` opens it again.

The view takes the last answer of the reply, and after the reply, a last answer with a new entry ID only while the agent waits, so the text of a turn that runs does not show. The answer, with no blank line at its ends, is the question: its last block of lines that are not blank are the options when each line is a letter from `a` to `z`, one or more spaces, and a label that is not empty. A label that ends with `my plan` after two or more spaces is the plan. When a line of that block is not an option, the answer has no options. The lines before the options, with no blank line at their end, are its text: the sketch and the question. The key of your own words is the letter after the last option, `a` with no options, and there is none after `z`.

- The top line is `parley` in bold `#ffffff`, two spaces and the work item of its line of home, cut with `…` so that its place fits after two spaces. Its right part is the place of its line of home, `question <n> of <m>` (`<n> of <m>` below 60 columns) or the state, in the color of the mark of the agent. Orda takes the line again at each event of the tree.
- The view, 2 columns in: the lines of the text, each wrapped at the last space that fits, else at the last character that fits. Then a blank line, one line for each option, `<key>  <label>`, with `my plan` in the muted color at the end of the line of the plan, and the line `<key>  your own words`. A label that is wider than its room is cut with `…`. When the lines do not fit, the first ones drop, so the options stay in view.
- The key line: `<keys> answer · ? explain · A artifact · esc back` while the agent waits, where `<keys>` are the keys of the options and of your own words, joined with a space. `the parley works · esc back` while it is busy, and `esc back` before the reply.

While the agent waits, each key is an answer, sent with `input` (see [Answer](#answer)):

- The key of an option sends that key.
- The key of your own words opens an empty draft line with the prompt `your own words`. Another letter, except `A`, opens it with that letter typed.
- `?` sends `?<n>`, with the place `<n>` of `question <n> of <m>`, or `?` when no decision is open.
- `A` sends `A`, which asks for the page of the open questions. The next answer, the link of the page, shows on the key line in the muted color until the next key, and the view keeps its question.

While the agent is busy, and before the reply, the keys do nothing. `esc` goes back to home, and ends the watch. A digit that changes the project goes back to home. `tab` and the arrows do nothing on a parley.

### Answer

The draft line takes an answer to send. It opens on the key line (see [Frame](#frame)) with `t` on home, on the line of a waiting run with its question as the prompt (`answer` when it has none), or on the line of an idle khan with the prompt `khan`, and in the parley view (see [Parley](#parley)). While it is open, every character types in it, also `q`, `o`, `t` and the digits, `backspace` erases, `esc` closes it, and the other keys do nothing. `enter` sends its text and closes it. A text that is empty or blank sends nothing, as an empty answer to a run stops the run. In the parley view, `enter` sends only while the agent waits. A digit that changes the project is a character on the draft line.

An answer to a waiting run resumes it with `workflows resume` (see [Runs](#runs)), and an answer to an agent goes with `input` as a follow-up (see [Host](#host)). Each send runs on a thread of its own, so it blocks no key and no draw. A send that succeeds shows nothing: the event of the tree brings the new state. A send that fails shows its error in the error color on the key line until the next key.

### New

The new screen takes a work item, and starts an agent on it. `n` on home opens it, on the typed line and `parley`, and `esc` goes back to home. It has two sections, and `tab` moves the focus between them:

- `work item`: the line of a new work item, `› `, the typed text and `▏`, then the list of the work items: the open todos of the list of the project in their order on home, with no repeat, then the contracts, the parley files with the status `contract`, in slug order. A todo line is `○  todo  <text>`, or `?` when the classifier said that it needs you, and a contract line is `✓  parley  <title>` (else its slug), with `contract` at the end of the line. A todo that has a parley is not in the list: the slug of its text is the slug of a parley file, in any status, or of a parley node of the tree, in any state. The data has no other link between a todo and a parley.
- `with`: `parley` (`the questions first`) and `khan` (`it picks the workflows, and it lands`), then the workflows of `workflows outline --json` (see [Runs](#runs)): `campaign` (`split it into items, and ship each one`), `ship` (`one item, onto a new branch`) and `thermoloop` (`review a change, and fix it in rounds`), each on a row of its own, then `custom` (`an empty map`) when `outline` gives a workflow, then one row of the other workflows in the order of `outline`, joined with a space, `·` and a space. Orda holds the descriptions, as `outline` gives none. A workflow that `outline` does not give is not there. A read of `outline` that fails shows its error on the key line, and `with` has no workflow.

The slug of a text is its lowercase words of the letters `a` to `z` and the digits, joined with `-`, with the whole words that fit in 40 characters. A first word that is longer is cut at 40 characters. Orda reads the parley files once, when `n` opens the screen. A file whose name is not a valid slug is not read.

Every character types on the typed line, also `q`, `n`, `o`, `t` and the digits, and `backspace` erases. A character or `backspace` selects the typed line. `↑` and `↓` select a row of the section of the focus, and stop at the first and the last row. On the row of the other workflows, `↑` and `↓` select its first workflow, and `←` and `→` select the workflow before or after it, and stop at the ends. The selected row of each section has the selected background across the view. The heading of the section of the focus is bold `#ffffff`, the other one is muted. On the selected row of the other workflows, the selected workflow is bold `#ffffff`, and the other names and the dots are muted. A row that does not fit is cut with `…`. `›`, `contract` and the descriptions are muted, and `▏` has the accent color. A typed text that does not fit shows its end after `…`. The lines of the work items have the columns of the lines of home, after 2 columns, and the names of `with` have a field as wide as the mark, the gap and the field of what runs it, so that the descriptions start with the work items. The heading, the typed line, a blank line, the heading of `with` and its entries keep their rows, and the work items scroll in the rows that are left, to keep the selected one in view.

`enter` on a workflow opens its map before the run on the selected work item, and `enter` on `custom` opens the map with an empty chain (see [Map before the run](#map-before-the-run)). `enter` on an agent starts it on the selected work item, whatever the focus, on a thread of its own:

- When no host listens at the socket, Orda starts it with `<harness> --project <project> tree --json`, which starts the host when none runs, and then connects again (see [Host](#host)).
- `parley` spawns the child `parley: <slug>`. Its work item is the slug and the question: the slug of the typed text and the text, the slug of the text of a todo and the text, or the slug of a contract and the path of its file.
- `khan` spawns the child `khan`. Its work item is `todo <id>: <text>` for a todo, or the path of the file of a contract. A typed text first goes into the list of the project with a `todo` add, and khan gets the ID and the text of its reply. Khan gets no target branch.
- The prompt of the spawn is the text of the prompt file of the role, `.workflows/prompts/parley.md` or `.workflows/prompts/khan.md` of the checkout that built Orda, which the binary holds, as the `subagent` tool builds it: `<file name="<path>">`, a line break, the text of the file, a line break, `</file>`, a line break, then `Task:`, a line break and the work item. Its `cwd` is the directory of the project.
- A parley that starts opens its parley view (see [Parley](#parley)), with the title of the contract, else the slug, at the state of the child of the reply. After khan, Orda goes back to home, where khan shows. A child that the reply gives closed is the error `The parley stopped` or `The khan stopped`.
- A start that succeeds while no watch of the tree runs starts the watch again at once.
- A start that fails shows its error in the error color on the key line until the next key, and the new screen stays: the error of the command, its stderr lines joined with a space, else `harness --project <project> tree --json exited with <code>`, or the error of a request.

`enter` does nothing while a start runs, for a typed text with no letter or digit, and for a parley whose work item has no slug. The end of a start, of any project, ends it.

### Map before the run

The map before a run shows a chain of workflows and their outlines, before their run, on the work item of the new screen: the typed text, the text of a todo, or a contract, as its title. `enter` on a workflow of the new screen opens it on a chain of that workflow, `enter` on `custom` opens it on an empty chain, and `esc` from its first level goes back to the new screen, as it was.

When it opens, Orda makes a new folder in the temporary directory of the system, on a thread of its own. When `$XDG_STATE_HOME/orda/.workflows` (default `~/.local/state/orda/.workflows`) exists, the folder starts with a copy of it as its `.workflows`. In that folder, Orda reads `workflows outline --json`, `workflows <workflow> --help` of the workflow that opened the map, and the meta of that workflow and of each workflow of `outline` (see [Runs](#runs)), so that a script of the folder wins over the script of the package. A meta that does not read keeps its error, which shows only when the chain needs that meta. The view shows nothing until the read ends, and a read that fails shows its error on the key line in the error color. Orda removes the folder when the map closes, after its start command returned: after `esc` from its first level, a run that started, a project change, or `q`. Each map that opens makes a new folder.

- The first level is the chain: one box for each workflow, in order, with its name, and the labels of the top-level steps of its outline joined with a space, `─` and a space. From 60 columns, `───+` in the muted color follows the last box, and an empty chain has `+` alone, 2 columns into the second row of the view. Its top line is `new` in bold `#ffffff`, two spaces and the work item, and its right part is the directory of the project, with `~` for the home directory, muted, when the run takes it: a chain of one workflow that takes `--repo`, or a chain of two or more workflows. A workflow takes `--repo` when its usage line has it, for the workflow that opened the map, else when its meta has `worktree` or `repo`. `main` has no right part.
- `+` on the chain opens the list of the workflows of `outline`, in its order, in place of the boxes at every width: one line for each workflow, with its name on the left and the labels of its top-level steps at the end of the line. `↑` and `↓` select a workflow, and stop at the ends. The line of the selected one has the selected background. `enter` adds the selected workflow after the box of the cursor, or first in an empty chain, puts the cursor on it, and closes the list. `esc` closes the list. While it is open, `+`, `-`, `R`, `←` and `→` do nothing.
- A workflow goes into the chain when its meta has one argument of the type `text` and one status that exits 0 (`exit`). With two or more workflows, each workflow of the chain needs them. Else the chain does not change, the list stays open, and the key line says why in the muted color: `<workflow> takes no work item`, `<workflow> takes <n> work items`, `<workflow> has no status that exits 0` or `<workflow> has <n> statuses that exit 0`. A meta that did not read shows its error in the error color.
- `-` on the chain removes the last workflow. The cursor stays at its place, or goes to the last box. `+` and `-` do nothing while the start of `R` runs.
- A chain of two or more workflows is the script `.workflows/scripts/chain.js` of the folder, which Orda writes at each change of the chain, and removes when the chain has fewer workflows. Its meta has the positional text argument `item` and `worktree: true`. Then it has one block for each workflow, which runs it as a child run on the work item and the start commit, `const step<n> = await run("<workflow>", { <argument>: item, start })`, with the name of the text argument of the workflow. A block stops the chain with `if (step<n>.status !== "<status>") return step<n>`, where `<status>` is the status that exits 0. The last block gives `return { ...step<n>, subject: subjectOf(item) }`. The names and the statuses are JSON strings. A write that fails shows its error on the key line in the error color.
- `enter` on a box goes down into a workflow: the chain into its workflow, a `run` step into its workflow, and a loop whose only step is a `run` step into the workflow of that step, when `outline` gives the workflow. Each step of the workflow is a box. `enter` does nothing on an `agent` step and on another loop. The top line is `new` in bold, then each workflow down to that level, joined with a space, `›` and a space (`new › campaign › ship`), and has no right part. `esc` goes up a level, back to the box that it went down from.
- An `agent` step shows its label, its role, and the model and the thinking level of its role. A `run` step shows its label, and the role, the model and the thinking level of the agent of its workflow when that outline has one `agent` step, at any depth. A loop shows its label.
- The model and the thinking level of a role come from the tables `agents.json` of the folder, `<folder>/.workflows/agents.json`, then of the user, `$XDG_CONFIG_HOME/workflows/agents.json` (default `~/.config/workflows/agents.json`), as workflows reads them: for each field, a table gives the field of the role, else the field of `"*"`, and the first table that gives the field wins. A missing file is an empty table, and a file that does not parse fails the read with `<path>: <error>`. The table of the package is not read. The box shows the model ID without its provider: the text after the last `/`. A field that no table gives has no line.
- From 60 columns, the boxes are in a row 2 columns into the view, with 3 columns and `───` between them, as on the map of a run. A box is 4 columns wider than its widest line, and than the widest role, model or thinking line of the boxes of the level. When the view is wider than 98 columns, each box gets `width × view / 98` columns while the row fits. The box of the cursor has thick borders, and the other boxes have round ones. The boxes shift left to keep the box of the cursor in view.
- Below 60 columns, the map is a list: one line for each box, with its first line on the left and its second line at the end of the line. The line of the cursor has the selected background, and the top line has no right part.
- `←` and `→` move the cursor to the box before or after it, and stop at the ends. `↑` and `↓` do nothing outside the list of `+`, and `tab` does nothing. `q` quits, and a digit that changes the project goes back to home.

`R` runs the chain on a thread of its own: `workflows <workflow> --background --json` for a chain of one workflow, else `workflows chain --background --json`, then `--repo <project directory>` when the run takes it, then the work item, in the folder, so that the run reads its `.workflows`, with `HARNESS_PROJECT=<project>`, as the folder is in no project. The work item is the typed text, the text of a todo, or the path of the file of a contract. It goes to the text argument of the workflow: as the positional argument, or as `--<name> <text>` for a text option. The text argument comes from the usage line for the workflow that opened the map, else from its meta: the positional text argument, else the option of the text argument. A chain of two or more workflows gets the work item as its positional argument.

- A run that started (`status` `started`) goes back to home from the new screen and from the map before a run, where the run shows after a read of the runs.
- Another outcome shows its `error`, else `The run <id> is <status>`, and a command that fails shows its error, on the key line in the error color until the next key. The map stays.
- For an empty chain, `R` does not run, and the key line says `add a workflow with +` in the muted color. In `main`, which has no directory, it says `select a project`. For a workflow with no text argument, it says `<workflow> takes no work item`.
- `R` does nothing while its start runs, while the list of `+` is open, before the read ends, and for a work item with no letter or digit.

Each change of the map goes into its folder, for this run, and leaves the saved folder and the user table as they are. `m`, `p`, `e` and `s` do nothing while the start of `R` runs and while the list of `+` is open.

- `m` on a box under the chain whose box shows a role (an `agent` step, or a `run` step with one agent) opens the draft line, with the role as its prompt, and `<model>:<thinking>` of the tables as its text, or the fields that the tables give. `enter` closes the line. A text `<provider>/<id>:<thinking>`, split on its last `:`, sets the entry of the role in the table of the folder to `{ "model": "<provider>/<id>", "thinking": "<thinking>" }`, keeps the other entries, and the box shows the new model. Another text writes nothing, and the key line says `write the model as <provider>/<id>:<thinking>` in the muted color. On a box with no role, the key line says `<label> has no role`. `m` does nothing on the chain.
- `p` on a box under the chain opens the prompt of its label, `.workflows/prompts/<label>.md`, in the editor. `e` opens a script in the editor: on a level under the chain, the script of its workflow, and on the chain, the script of its one workflow, or `chain.js` for two or more. On an empty chain, the key line says `add a workflow with +`. `p` does nothing on the chain.
- The editor opens the copy of the folder. When the folder has no copy, Orda copies the file from the saved folder, else from `workflows/prompts/` or `workflows/scripts/` of the package of workflows. When no folder has it, the key line says `no prompt <label>.md` or `no script <workflow>.js` in the muted color. A label with `/` has no prompt.
- The editor is the words of `EDITOR`, split on spaces, with the path of the file as its last argument, in the folder. When `EDITOR` is not set, the key line says `EDITOR is not set`. Outside an hc terminal, the editor runs in the terminal of Orda (see [Frame](#frame)), and Orda does not read its exit status. In an hc terminal, Orda runs `hc get --json $HC_TERMINAL_ID` for its labels (see [Open in Pi](#open-in-pi)), then `hc run --bg --rm --no-parent --cwd <folder> --label herdr.space=<space> --label herdr.tab=<tab> -- <editor> <file>`, on a thread of its own. From the first open of a file, also when `hc` fails, a thread reads the file every 200 ms until the map closes, one thread for each file. An `hc` command that fails shows its error on the key line in the error color.
- A file whose content changed is a change. For a script, Orda then reads `workflows outline <workflow> --json` and the meta of the workflow again in the folder, on a thread of its own, and the map takes them, so that its boxes, `+` and `R` follow the script. It does not read `--help` again. A read that fails shows its error in the error color. `chain.js` is no change, as Orda writes it again at each change of the chain.
- A role that `m` set and a file that the editor changed are changes. While the map has changes, the right part of the top line ends with `● changed, for this run` in the muted color: after the repository on the chain, and alone under it. A part that does not fit goes first.
- `s` copies each changed file into the saved folder, and makes the folders that are missing. For each changed role, it gives the whole entry of the table of the folder to the saved table, `agents.json` of the saved folder, which keeps its other entries. Then the map has no changes. A write that fails shows its error in the error color. `s` does nothing with no change. The changes that `s` did not save go with the folder.

### Open in Pi

`o` opens an agent in Pi with the `harness` command: the words of `ORDA_HARNESS`, split on spaces, else `harness`. On an agent, it opens that agent. On home, it opens the agent of the line of the cursor: khan or a parley by its handle, or for a run, its last agent that works (the last `◉` in `workflows show <run> --agents --json`), else the agent that started last. A run with no agent gives the error `The run <id> has no agent`. The command is `<harness> --project <project> attach <handle>` for a handle, and `<harness> --project <project> attach --conversation <id>` for a conversation.

- Outside an hc terminal (no `HC_TERMINAL_ID`), the key line shows `not in hc: run <command>` in the muted color.
- In an hc terminal, Orda watches the target for its child, and runs `hc get --json $HC_TERMINAL_ID` for the labels `herdr.space` and `herdr.tab` of its terminal. A label that the terminal does not have, or has empty, is the error `The hc terminal <id> has no <label> label`. Then it runs `hc run --bg --keep --no-parent --cwd <cwd> [--name <name>] --label herdr.space=<space> --label herdr.tab=<tab> -- [env XDG_STATE_HOME=<dir> XDG_CONFIG_HOME=<dir>] <command>`, so that herdr-app shows Pi in a new pane to the right of Orda. The cwd is that of the child, and the name is the name of the child, else its handle, in lowercase, with `-` in place of each character other than `a-z`, `0-9`, `-` and `_`, without the characters before the first letter or digit, and cut to 32 characters. There is no name when nothing is left or when it has the shape of an hc terminal ID, such as `t7`. When the watch fails, the cwd is the directory of the project and there is no name. The `env` part has the `XDG_STATE_HOME` and `XDG_CONFIG_HOME` of Orda that are set, and is not there when none is. A run that succeeds shows nothing.
- An `hc` command that fails gives its stderr lines joined with a space, else `hc <args> exited with <code>`. The error shows on the key line in the error color.

The note shows until the next key. `o` runs on a thread, so it blocks no key and no draw. Orda finds `hc` on its `PATH`.

### Keys

- `1` to `9` select the project at that place in the list of `harness projects`: the projects in creation order, then `main`. The top line and the view follow. A digit with no project does nothing.
- `q` quits.
- `tab` opens the library from home, and goes back to home from the library.
- On home and in the library: `↑` and `↓` move the cursor, and `enter` opens the map of the run of the cursor.
- In the library: `/` opens the filter line, and `esc` clears the filter.
- On a map: the arrows move the cursor, `enter` goes down a level or opens an agent, and `esc` goes up a level (see [Map](#map)).
- On home and on an agent: `o` opens an agent in Pi (see [Open in Pi](#open-in-pi)). On an agent, `esc` goes back to the view above it.
- On home: `t` answers the line of the cursor (see [Answer](#answer)), and `n` opens the new screen (see [New](#new)).
- On the new screen: every character types on the typed line, also `q` and the digits, `backspace` erases, `↑` and `↓` select a row, `←` and `→` select one of the other workflows, `tab` moves the focus, `enter` starts and `esc` goes back to home.
- On a map before a run: `←` and `→` move the cursor, `enter` goes down a level, `esc` goes up a level, `+` opens the list of the workflows to add to the chain, where `↑` and `↓` select one, `enter` adds it and `esc` closes the list, `-` removes the last workflow from the chain, `R` runs the chain, `m` sets the model of a role, `p` and `e` open a prompt and a script in the editor, and `s` saves the changes (see [Map before the run](#map-before-the-run)).
- On a parley: every letter and `?` answer the parley, also `q`, `o` and `t` (see [Parley](#parley)). The digits still select a project, and `esc` goes back to home.
- While the draft line is open, a character types in it, `backspace` erases, `enter` sends it and `esc` closes it. The other keys do nothing.
- While the filter line is open, a character types in it, also `q` and the digits, and `backspace` erases. `tab`, `enter`, `esc` and the arrows keep their action.
- A key with `Ctrl` or `Alt` does nothing, so `Ctrl-C` does not quit. The other keys do nothing.
