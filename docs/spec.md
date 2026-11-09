# Orda Specification

Orda (`@vzlentin/orda`) is the project app of the harness stack. It keeps the tasks of each project in a database next to the durable host store of that project, places XDG parley state into it, and composes `@vzlentin/harness/inspect`, `@vzlentin/workflows/runs` and `parley` into one web page with three panes. The signed-off UI reference is `docs/mock.html`.

## Projects

A project is a harness project: `main`, or a name that `checkProject` of `@vzlentin/harness/projects` accepts. Its state directory is `statePaths(project).dir` of `@vzlentin/harness/protocol`. Every input that names a project is checked with `checkProject` at the boundary (CLI argument, HTTP body or path). A raw directory path is never accepted.

## Store

Each project has one Orda database, `statePaths(project).dir/orda.sqlite`, next to the host store `durable.sqlite`. Orda owns this file and its schema. Orda never writes `durable.sqlite`; it reads runs only through `@vzlentin/workflows/runs`.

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

The store module is the only code that writes these tables. It exposes typed operations (`createTask`, `moveTask`, `editTask`, `listTasks`, `getSettings`, `setSettings`, `syncParleys`, `syncRuns`, `decay`, `readState`), and each operation checks its input once. A refused input throws one line with the name of the operation. `createTask` takes the place of the task as one value: the inbox with a reason, the backlog with `parked`, or another stage. So no caller can build an inbox task with no reason.

`updated_at` changes only when a field of the task changes. An operation that changes nothing writes nothing, and a sync that finds nothing new writes nothing.

`listTasks({ stage? })` gives the tasks in stage order (`inbox`, `backlog`, `ready`, `running`, `done`), the newest `created_at` first in each stage, and the newest row first for an equal `created_at`.

`readState(port, project?)` is the state read, the one place where the CLI and the server read the tasks. It reads `project`, or `main` and then each project of `readProjects()`, in that order. It lists the parley files one time. For each project, it runs `decay(now)` with the time of the read, then `syncParleys`, then `syncRuns` with the workflows port `port`, then reads the tasks and the settings. It gives `{ projects, tasks, settings, warnings }`:

- `projects`: the projects that it read, in order.
- `tasks`: the tasks of each project in `listTasks` order, in the order of the projects. Each task has its `project`, its `parley` and its `run`:
  - `parley`: the parley as the file gives it, or `null` for a task with no `parley_slug` or with no valid file.
  - `run`: the summary of its run from `projectRuns` (`{ runId, workflow, title, status, runStatus }`, where `status` is the shown status and `runStatus` the run status), or `null` for a task with no `run_id` or with a run that `projectRuns` does not list.
- `settings`: the settings of each project, keyed by project.
- `warnings`: one line for each parley file that the list skipped.

An unknown project, or a move or an edit of an unknown task ID, throws a not-found error (`ProjectNotFound` or `TaskNotFound`, both a `NotFound`).

## Task lifecycle

- **Ingress.** A task that the user or the agent captures starts in `inbox` with `reason = 'todo'`. A sync creates its task in the place that its parley or run gives.
- **Moves.** `moveTask(id, stage)` sets the stage. Moving into `inbox` sets `reason = 'parley'` for a task whose parley is open in the list of the parley files, else `reason = 'todo'`. Moving out of `inbox` clears `reason`. Moving into `backlog` sets `parked = 'move'`, and moving out of `backlog` clears `parked`. A move to the current stage writes nothing, so it keeps the reason, `parked` and `updated_at`.
- **Park.** `inbox -> backlog`, by the `b` key, the Park button or `orda task move <id> backlog`.
- **Decay.** `decay(now)` moves each task with `stage = 'inbox'`, `reason = 'todo'`, no `parley_slug` and no `run_id`, whose `now - updated_at >= inboxDecayDays * 86_400_000`, to `backlog`, with `parked = 'decay'` and `updated_at = now`. It runs in each state read (`readState`), before the parley sync. With `inboxDecayDays = 0`, nothing decays.
- **Ready.** A task in `ready` waits for a run. With `autoDrain` on, moving a task to `ready` starts its run at once (see Drain).

## Parleys

Parley state stays in `${XDG_STATE_HOME:-$HOME/.local/state}/parley/<slug>.json`, owned by the parley skill. Orda reads and writes these files with the same schema rules as `skills/parley/decisions.mjs`.

- A slug is checked against `^[a-z0-9]+(-[a-z0-9]+)*$` before any path is built.
- The state read lists the files one time, and gives the list to `syncParleys(store, parleys)` of each project. A file that does not parse or does not pass the schema is skipped, and the state carries one warning line for it. The others still sync.
- A warning line is the error of the file, on one line: `<path>: not valid JSON: <message>`, or `<path>: <JSON path>: <what is expected>` (for example `.../parley/a.json: decisions[0].plan: expected a key of its options (a, b)`), with the wording of `decisions.mjs`.
- **Owner project.** A parley belongs to the project whose `tasks` row has its `parley_slug`. A parley that no project links belongs to `main`. The sync of `main` looks for links in `main` and in each project of `readProjects()`, and creates the task of each parley that no project links: `origin = 'parley'`, `stage = 'inbox'`, `reason = 'parley'`, the `parley_slug` and the title of the parley. The sync of another project never creates a task, and the sync sets the title only at creation. So each parley has one task in the merged queue, never one per project.
- While a parley has `status = 'open'`, its task in `inbox` has `reason = 'parley'`: the sync gives `reason = 'parley'` to an inbox task with `reason = 'todo'` whose parley is open.
- When the file reaches `status = 'contract'`, the sync moves its task from `inbox` with `reason = 'parley'` to `ready`. This happens once: a move back into `inbox` of a task whose parley is a contract sets `reason = 'todo'`, so the sync does not move that task again.
- The sync never moves a task into `inbox`, so a task that the user moved out of the inbox stays where he put it. A task whose file is gone or skipped does not change. The sync runs in one write transaction, so a new contract parley is in `ready` after one sync, and a sync that finds nothing new writes nothing.
- **Answers from the app.** `POST /api/parleys/<slug>/answer` applies the answers to the decisions of the file (a pick sets `answer`; an own answer sets `answer: "own"`, `label` and `words`), checks the result with the schema, and writes the file. The app never sets `status` or `design_sense`: the read-back and the contract stay with the agent. Then the server sends the answer line (`[<slug>] 1a 3:"..."`) to the project agent of the owner project as an `input` request of the harness client, which starts a turn. The agent continues the parley, and sets the contract when it is time.
- **Answer line.** `[<slug>]`, then one part for each answer, in the order of the request. A pick gives `<n><key>`, also when it has words. An own answer gives `<n>:<text>`, where `<text>` is the JSON string of its words joined with one space, or of its label when it has no words: `[orda-mobile] 1a 3:"keep the inbox first"`.

## Runs

Orda reads runs through a typed workflows port, in `src/store/`. The real port uses `@vzlentin/workflows/runs`, read-only, and is the only Orda code that imports its runtime. Tests pass a fake port. The port has these operations:

- `projectRuns(project)`: the root runs of the project that have a run directory, newest run ID first, each with its run ID, workflow, title, shown status and run status. A run directory whose run has no task is `unstarted`. A project with no host store has no runs.
- `runResult(runId)`: the result of a run that ended, from the task outcome that `readRun` gives for `savedRun`.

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

- `drain(project, taskIds?)` starts one background `ship` run for each task in `ready` (or for each of `taskIds`, which must be in `ready`), with the title and body of the task as the work item, in the repository of the project (`projectDir(project)`), and moves each task to `running` with its `run_id`. It uses the actions of `@vzlentin/workflows/runs` (the `workflows` command as a child process).
- `POST /api/queue/run` with a project drains that project. With no project, it drains every project.
- With `autoDrain` on for a project, moving one of its tasks to `ready` drains that task.

## Merge

- `POST /api/tasks/<project>/<id>/merge` works only on a task with `reason = 'to-merge'`. It runs `git merge --ff-only <branch>` in the repository of the run, on its base branch, then `workflows prune <run-id> --yes`. It never pushes. On success the task moves to `done`. A merge that is not a fast-forward fails with `409` and the Git message, and the task stays.

## CLI

```text
orda serve [--port <n>] [--host <ip> | --tailscale]
orda task list [--project <p> | --all] [--stage <s>] [--json]
orda task add <title> [--project <p>] [--body <text>]
orda task move <id> <stage> [--project <p>]
orda queue run [--project <p> | --all]
```

- `--project` defaults to `HARNESS_PROJECT`, else `main`. So the project agent, whose shell has `HARNESS_PROJECT`, adds and moves the tasks of its own project. `orda task add` from an agent sets `origin = 'agent'` when `HARNESS_PROJECT` is set.
- `serve` listens on port `7502` of `127.0.0.1` by default. `--tailscale` binds the addresses of `resolveBindHosts` of `@vzlentin/harness/inspect`. It prints one URL for each address and runs until `SIGINT` or `SIGTERM`.
- Bad usage exits `2`. An unknown task or project exits `4`. Other errors exit `1`.
- Before it listens, `serve` sets the `workflows` entry in harness's `entries.json` to the `dist/entry.js` of the `@vzlentin/workflows` that Orda imports, because the inspect view and the drain can start a host.

## HTTP

Every route refuses with `403` a `Host` header that is not an IP address or `localhost` (DNS rebinding), as harness inspect does. `POST` and `PATCH` take only `application/json` bodies of at most 1 MiB. Every body is checked with a TypeBox schema at the route.

- `/api/inspect/*` and `/assets/inspect.*`: `createInspectHandler` of `@vzlentin/harness/inspect`.
- `GET /api/state[?project=<p>]`: `{ projects, tasks, settings, warnings }`. Without `project`, it merges all projects. Each task has its `project`. `settings` is keyed by project. Each parley task carries its parley (decisions with plan and answer); each run task carries its run summary.
- `GET /api/state/stream[?project=<p>]`: Server-Sent Events of the same snapshot, sent when it changes, read every 1 s.
- `POST /api/tasks`: `{ project, title, body? }` -> `201` with the task.
- `PATCH /api/tasks/<project>/<id>`: `{ title?, body?, stage? }` -> `200` with the task.
- `POST /api/tasks/<project>/<id>/merge` -> `200` with the task, or `409`.
- `POST /api/parleys/<slug>/answer`: `{ answers: [{ n, answer, label?, words? }] }` -> `200` with the parley.
- `POST /api/queue/run`: `{ project?, taskIds? }` -> `{ started: [{ project, taskId, runId }] }`.
- `PATCH /api/settings`: `{ project?, autoDrain?, inboxDecayDays? }` -> `{ settings }`. Without `project`, it sets every project.
- `GET /api/runs/<id>` and `GET /api/runs/<id>/stream`: the step tree of one run (`readRun` and `showEntries` of `@vzlentin/workflows/runs`), with the conversation of each step.
- `POST /api/runs/<id>/stop` and `POST /api/runs/<id>/resume` (`{ answer? }`): the `workflows stop` and `workflows resume` commands.

## Browser UI (`web/orda.js`, `web/orda.css`)

As in `docs/mock.html`:

- **Top bar:** one filter button for `all` and one for each project, each with its inbox count; **List** / **Board**; **Auto-drain** (for the filtered project, or all with `all`); **Run ready queue** with the count of ready tasks in the filter.
- **Left pane (List):** capture, with a project select next to the input (`Enter` adds to the inbox of that project); the five stages in order, inbox first; each task with its project, its age, its note (parked, or aged out), and its reason badge; a checkbox on todo tasks (`-> done`).
- **Board:** the five stages as columns, in place of the left and center panes; the detail pane stays.
- **Center pane:** the project agent of the filter, or of the project of the selected task with `all`, in the `mountInspect` view of `/assets/inspect.js`.
- **Right pane:** the selected task:
  - a todo: body editor, Done (`x`), Park (`b`), Ready (`r`), Ship now;
  - a parley: its decision cards, with the plan marked; a tap answers;
  - a run: the step tree, updated in place, with Stop or Resume, an answer box for a waiting run, and `#<conversation>` pills that open that conversation in the inspect view of the right pane;
  - a branch to merge: branch, head, diff stat, **Merge (ff-only) and prune**.
- **Keys:** `b`, `x` and `r` act on the selected task, except while the focus is in a field.
- **Phone (under 900 px):** one pane at a time, with a tab bar Tasks / Chat / Detail.
