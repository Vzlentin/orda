# Orda Specification

Orda is the terminal app of the harness stack: the binary `orda` of the Cargo package `orda`. It draws the screens of `docs/screens.md`. It holds no store and calls no model.

## Command line and exit codes

`orda [<project>]`. One argument is a project name, also when it starts with `-`.

```text
usage: orda [<project>]
```

- Two or more arguments print the usage on stderr, and exit 2.
- Orda reads the projects and finds the project before it changes the terminal. An error prints `orda: <message>` on stderr, and exits 1:
  - `Unknown harness project: <name>`, for an argument or a `HARNESS_PROJECT` that is not a project.
  - `<path>: <error>`, for a `projects.json` that does not read or does not parse as JSON.
  - `<path> is not an object of project names to directories`.
  - `<path> has an invalid project: <name>`.
- `q` exits 0. An error of the terminal restores it, prints `orda: <error>` on stderr, and exits 1.

## Projects

The projects are those of `$XDG_CONFIG_HOME/harness/projects.json` (default `~/.config/harness/projects.json`), with the rules of `readProjects` of harness. An empty `XDG_CONFIG_HOME` or `HARNESS_PROJECT` counts as unset.

- A missing file gives no project.
- The file is an object of project names to absolute directories, in creation order. A name has 1 to 32 characters: `a-z` first, then `a-z`, `0-9` or `-`. It cannot be `main`.
- `main` is always a project, after the others, with the home directory.

The project is the argument, else `HARNESS_PROJECT`, else the project with the longest directory that is the current directory or contains it, else `main`. When two projects have the same directory, the first one wins.

The branch of a project is the output of `git rev-parse --abbrev-ref HEAD` in its directory, `HEAD` when the head is detached. Orda reads it at the start and when a digit selects a project. `main` has no branch. A directory where `git` fails, such as one outside Git or a repository with no commit, has no branch.

## Frame

Orda puts the terminal in raw mode on the alternate screen, and restores it at exit and on a panic. A resize draws the frame again at the new size. Orda keeps the size of the terminal from each draw and each resize, for the room of the parley view (see [Parley](#parley)). The frame shows one view at a time, in three parts:

- The top line, on the first row. On home, in the library, on the page and in its lists, its left part is `Orda` in bold and the accent color `#c0a172`, the project with one space on each side in `#ffffff` on the selected background `#54371d`, then one space and the branch. On a map and on an agent, its left part is the place in the run (see [Map](#map) and [Agent](#agent)), on a parley, `parley` and its work item (see [Parley](#parley)), on the new screen, `new` in bold `#ffffff`, with no right part, on a map before a run, `new` and its place (see [Map before the run](#map-before-the-run)), on a thread, `thread` and its title (see [Thread](#thread)), and on a source, `source` and the name of its rule (see [Source of a rule](#source-of-a-rule)). The view gives the right part of the top line, which ends at the last column of the frame.
- The view, from the third row to the row above the key line: home, the library, a map, an agent, a parley, the new screen, a map before a run, the page, a list of the page, a thread or a source.
- The key line, on the last row, in the muted color `#b2a492`: the keys of the view, `enter open · n new · P page · t answer · o in Pi · tab library · q quit` on home (`enter open · n new · tab library` below 60 columns), or the keys of a held action or a wait of the cursor (see [Home](#home)), `enter open · / filter · tab runs` in the library, `←→ ↑↓ move · enter down · esc up` on a map (`enter down · esc up` below 60 columns), `o open in Pi, beside Orda · esc up` on an agent, the keys of the parley on a parley (see [Parley](#parley)), `type, or ↑↓ · tab · enter` on the new screen, and on a map before a run, `+ add · - remove · enter down · R run · s save` on its chain (`+ add · - remove · R run · s save` below 60 columns), `↑↓ select · enter add · esc back` while the list of `+` is open, and `m model · p prompt · e editor · esc up · R run · s save` on a level under the chain (`m model · p prompt · e editor · s save` below 60 columns), the keys of the page and of its lists (see [Page](#page) and [Lists](#lists)), and `esc back` on a thread and on a source. On home with no host, ` · no host` follows the keys, on the page and in its lists while no watch of the store runs, ` · no host` follows them too, and while the watch runs, ` · no classifier` follows them when the last request to the classifier of the todos failed. After a read of the runs that failed, the key line shows the error line of the read in place of the keys, in the error color `#e9877f`, until a read succeeds. On a map and on a map before a run, the error of the read of the map comes first. On a thread and on a source, the error of its read comes first. On home, the error that ended the watch of the tree, such as a version mismatch, shows the same way while no watch runs, then the error that ended the watch of the store, which also shows on the page and in its lists. The error of the read wins. On a parley, the error that ended its watch comes first, except on a contract. A note comes before all of them, until the next key: the note of `o` (see [Open in Pi](#open-in-pi)), the error of a send (see [Answer](#answer)), the error of the stop of a parley (see [Parley](#parley)), the error of a start (see [New](#new)), the error of a make or a write of the project folder (see [Project folder](#project-folder)), or what `R`, `m`, `p`, `e` and `s` say on a map before a run (see [Map before the run](#map-before-the-run)).
- The draft line (see [Answer](#answer)) comes before the note and the keys while it is open: its prompt in the muted color, two spaces, then the typed text in `#ffffff`. A text that does not fit shows its end after `…`. `m` on a map before a run opens it too.

Outside an hc terminal, the editor of `p` and `e` takes the terminal: Orda leaves raw mode and the alternate screen while the editor runs, then takes the terminal again and draws the whole frame.

Below 100 columns, the frame has no margin, and one space follows `Orda`: `Orda  orda  main`. From 100 columns, the frame has a margin of one column on each side, and two spaces follow `Orda`: ` Orda   orda  main`.

## Runs

Orda reads the runs of the selected project with the `workflows` command: the words of `ORDA_WORKFLOWS`, split on spaces, else `workflows` on `PATH`. The command runs in the directory of the project (the home directory for `main`), with `HARNESS_PROJECT=<project>`, the `HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` of Orda, and no input.

- `workflows list --json` gives the root runs of the project, the newest first. Orda uses `runId`, `workflow`, `title`, `status` and `repository`.
- `workflows show <run> --json` gives one run. Orda uses `status`, `report` and `steps`. It reads the show only of a run whose place needs it: at each read for a run that runs or waits, and once for a run that ended with a repository. Orda keeps the last show of each run until it exits, also after a project change. It reuses that show only for a run that ended, while the list gives the status of the show. So it reads the show of a run that ended again when the list gives it another status, and after a resume when the run ends again. Up to 4 shows run at the same time.
- The map of a run reads `workflows show <run> --json` and `workflows show <run> --agents --json` when `enter` opens it, on a thread of its own. From the first one, Orda uses `runId`, `workflow`, `title`, `status`, `todos`, `steps` and `calls`, and of each call `kind`, `label`, `startedAt`, `endedAt`, `conversation`, `result`, the `profile` and the `conversation` of its `args`, and the `todos` and `calls` of a `run` call. From the second one, Orda uses the phase lines `{ kind, depth, text }` and the run lines `{ kind, depth, mark, text }` of `agents`, and parses the agent lines with all their fields. While the run of the map that shows, or of the map under the agent view, runs or waits, Orda reads the map again at each read of the runs that it takes, on a thread of its own, one read at a time. The read that sees that the run ended is the last. A new read keeps the level, the box and the try of the cursor, or the last level, box and try that the new map has. A new read that fails keeps the map, with no error of its own.
- `workflows outline --json` gives the workflows and the steps of their scripts, for the new screen and the map before a run (see [Map before the run](#map-before-the-run)). Orda uses `workflow` and `steps`, and of each step `kind` (`agent`, `run` or `loop`), `label`, the `role` of an agent, the `workflow` of a run and the `steps` of a loop. For the new screen, it runs in the directory of the project when `n` opens the screen, on a thread of its own.
- `workflows <workflow> --help` gives the usage line of the workflow: the line that starts with `usage: `. Orda reads it because workflows gives no JSON of the arguments of a workflow. A part `[<…> | <text>]`, such as `[<item.md> | <text>]`, is the positional text argument. An option whose value ends with `| text>`, such as `[--item <item.md | text>]`, is a text option, `item`. The positional text argument wins over a text option. The part `--repo <…>` says that the workflow takes `--repo`.
- The meta of a workflow, `export const meta = { … }` in its script, gives its arguments for a chain (see [Map before the run](#map-before-the-run)). workflows gives no JSON of it, so Orda reads the script and parses the literal: objects, arrays, strings, numbers, booleans and `null`, with comments and trailing commas. A meta that computes a value does not parse. Orda uses `args`, with the `type` and `positional` of each argument, `worktree`, `repo` and `exit`. The script is `.workflows/scripts/<workflow>.js` of the folder of the map, else `workflows/scripts/<workflow>.js` of the package of workflows. The package is the parent of the parent of the real path of the last word of the `workflows` command, such as `<package>/dist/cli.js` or `<package>/src/cli.ts`. A word with no `/` is found on `PATH`. A script without meta takes no arguments.
- `workflows <workflow> --background --json …` starts a run (see [Map before the run](#map-before-the-run)). Orda reads the last line of its output, `{ runId, status, error? }`, where `status` is `started` for a run that started.
- An answer to a waiting run runs `workflows resume <run> --answer=<text> --background`, with the answer in the same argument as `--answer=`, on a thread of its own (see [Answer](#answer)). Orda does not read its output.
- A command that fails gives one error line: its stderr lines joined with a space, else `workflows <args> exited with <code>`. Output that does not parse gives `workflows <args>: <error>`. One error fails the whole read, and Orda keeps the runs of the last read that succeeded.

Orda reads the runs at the start, after a digit that changes the project, and 5 s after the end of each read while no watch of the tree runs. While the watch runs, Orda reads them after an event of a run node or of a node under one instead (see [Host](#host)). When the watch ends, the timer starts again: the next read is 5 s later. A thread reads them, so a read blocks no key and no draw. One read serves home and the library. A project change empties home and the library, and Orda drops a read of another project. Until the first read of the runs of a project ends, also when it fails, home and the library show `reading…` (see [Home](#home) and [Library](#library)).

The status of a run is the one of its show when Orda read it, else the one of the list: `running`, `waiting`, `failed`, `aborted`, `orphaned`, `earlier-version`, `later-version`, `unstarted`, or the `status` of the result of a finished run, such as `shipped`, `done` or `blocked`. A run ended when it finished, failed, or was aborted or orphaned. A waiting run did not end. The mark of a run comes from its status:

- `◉` at work: `running`.
- `?` needs you: `waiting`.
- `✗` failed: `failed`, `aborted`, `orphaned`, `earlier-version`, `later-version`, and the results `blocked`, `stopped` and `unjudged`, for which the scripts of the package workflows exit 1.
- `✓` ended well: the other results.
- `○` open: `unstarted`.

A run is on main when it ended, and it has no repository, or its branch does not exist in its repository, or `git merge-base --is-ancestor <branch> main` succeeds there. Its branch is the last line of its report that is exactly `branch <name>`, with a name of one word, else `<workflow>/<run-id>`. Orda checks it with Git at each read.

## Host

Orda is a client of the socket of the harness host of the selected project, `$XDG_STATE_HOME/harness/<project>/host.sock` (default `~/.local/state/harness/<project>/host.sock`), with the protocol of `src/client/client.ts` of harness. It starts the host only for a start from the new screen (see [New](#new)).

- Each request is one JSON line. The first request of a connection is `{"type":"hello","version":21}`. The replies come in request order, as `{"ok":true,"value":...}` or `{"ok":false,"error":"..."}`, and a line `{"event":...}` is an event of the watch of the connection. A request skips the events before its reply. Any other line, and a reply whose value does not have the shape of its request, end the connection with `The harness host sent an invalid reply: <line>`. An error reply gives its error.
- A host that refuses `hello`, because it has another protocol version, gives its error. A host that accepts it with another version gives the error of harness: `The harness host (pid <pid>) uses protocol <n>, not 21. The host is older: stop it with kill <pid> and run the command again` for an older host, else `This client uses harness protocol 21 and the host (pid <pid>) uses <n>. Reload Pi with /reload, or use the harness CLI of the host's install`.
- A watch holds its own connection. Each other request opens a connection, sends `hello` and the request, and closes it after the reply. The `watch` of a target (`{ handle }` or `{ conversation }`) is such a request: Orda uses its reply `{ view, child }` and closes the connection. Of the view, it uses `entries` (with the `id`, `kind` and `model` of each entry), `before` and the todos of the doc `harness.todos`, and of the child, `handle`, `name`, `state`, `provider`, `model`, `thinking` and `cwd`. The last answer of a view is the text of its last entry of the kind `pi.assistant` whose first message has the role `assistant`, when the text is not empty.
- The parley view holds the connection of the `watch` of its parley open (see [Parley](#parley)). After the reply, each event is `{ change, child }` or `{ stopped: true }`. A change is `{ view }`, the whole view, or the parts `{ entries?, docs? }`: `entries` is `{ from, items }`, which replaces the entries from the index `from` on (from the end when `from` is past it), and `docs` has each doc that changed by kind, with `null` for a doc that went. The other parts of a change are not used.
- The parley view stops its parley at the contract with `{ type: "stop", caller, handle }` on a connection that closes after its reply, where `caller` is the ID of the conversation of the project agent, from a `watch` of the handle `agent`, as for a spawn (see [New](#new)). The host refuses the stop of a child that another caller spawned.
- A start from the new screen (see [New](#new)) sends three requests, each on a connection of its own. The `watch` of `{ handle: "agent" }` gives the caller and the model of the spawn: the `id` of the `conversation` of its view, a number or a string, and the `provider`, `model` and `thinking` of its child, as no other request gives them. `{"type":"todo","caller":"<id>","action":"add","text":"<text>","handle":"agent"}` adds a todo to the list of the project, and its reply is the todo `{ id, text, state }`. `{"type":"spawn","requestId":"orda-<pid>-<nanoseconds>-<counter>","caller":"<id>","notify":true,"name":"<name>","provider":"<provider>","model":"<model>","callerThinking":"<thinking>","cwd":"<dir>","prompt":"<prompt>"}` spawns a child of the project agent, and its reply is the child. The spawn has `"thinking":"<level>"` only when a table of the models of the roles gives the level of its role (see [New](#new)), and else the host uses `callerThinking`.
- An answer to an agent is the request `{"type":"input","requestId":"orda-<pid>-<nanoseconds>-<counter>","handle":"<handle>","message":"<text>","followUp":true}`, on a connection of its own. Its reply is `{ verb, child }`. The request ID is new for each answer, as the host takes a request ID once.

A thread watches the tree of the selected project with `watch-tree`: the reply `{ nodes }`, then the events `{ nodes }`, with the new or changed nodes, and `{ removed }`, with the IDs of the nodes that went. A node has `id`, `parent`, `kind` (`agent`, with the state `busy`, `idle`, `error` or `closed`, or `run`, with the state `pending`, `running`, `completed`, `failed` or `aborted`), `name`, `state` and `todos` (`{ id, text, state }`, with the state `open`, `doing`, `done` or `dropped`). Orda keeps the nodes in tree order: a changed node keeps its place, and a new node goes at the end of the subtree of its parent, or at the end for a root, as the host orders the siblings by creation.

- No socket, a socket that nothing listens at, and a connection that the host closes give no host. Another error of the connection gives its error. Orda then tries again every 5 s. A project change ends the watch, and starts the watch of the new project with no host.
- While the watch runs, Orda asks the classifier about the open todos of the list of the project (the todos of the node `agent` in the state `open`) with `{"type":"classify-todos","ids":[...]}`, after the reply of `watch-tree` and after each event, for the open todos that have no answer. The reply `{ answers: [{ id, needsYou, repeats? }] }` gives one answer for each todo. Orda keeps an answer for the text of its todo: it drops the answer when the todo is no longer open or its text changes. It does not ask again about the same todos after a request that failed or that left them with no answer, until a new watch of the tree starts. A request that fails keeps the answers that Orda has.
- While the watch runs, Orda reads `workflows list --json` again when an event has a run node of workflows (`task:wf:<run-id>#<n>`), or a node under one, that is new, changed or removed, such as a conversation of a step. A run node stays `running` for its whole run, so the nodes under it tell that a step changed. The nodes of the reply, and the nodes that are under no run node of workflows, give no read.

A second thread watches the store of the selected project with `{"type":"watch-project"}`: the reply `{ persons, rules, terms, threads, parts, held }`, then the events `{ persons, rules, terms, threads, parts, held, removed }`. Orda keeps the six lists in ID order:

- A person is `{ id, name }`. A rule is `{ id, name, kind, value, status, saidBy, source, replaces?, at, by }`, with the kind `conduct` or `domain` and the status `open`, `decided` or `retired`. A term is `{ id, name, meaning, avoid, saidBy, source, at, by }`. A part is `{ id, kind, path, rules, terms, checked, stale, by }`, with the kind `diagram`, `table`, `example` or `widget`. A held action is `{ id, requestId, agent, tool, command, rule?, reason, state, at, by }`, with the state `held`, `approved` or `dropped`.
- A thread is `{ id, topic, persons, last?, waits }`, where `waits` are its messages in the state `draft` or `sent`, oldest first. A message is `{ id, thread, from, direction, state, at, text, by }`, with the direction `in` or `out` and the state `received`, `draft`, `sent`, `answered` or `dropped`. An author, `from` or `saidBy`, is the ID of a person or `"user"`. Every ID and every time (epoch milliseconds) is an integer.
- An event replaces each object of the same kind and ID, puts each new object at its place in ID order, and removes the IDs of each kind of `removed` from that kind only, as the persons, the rules, the terms, the parts and the held actions share the IDs 1, 2, 3.
- The watch of the store ends, tries again and changes with the project as the watch of the tree does: no host gives no store and no alert, and another error gives its error, which home shows after an error of the tree. A project change drops the store. A start that succeeded while no watch of the store runs starts it again at once.

Orda sends three requests to the store, each on a connection of its own and on a thread of its own, with the caller `orda`:

- `{"type":"held","action":"approve","caller":"orda","id":<id>}`, or with the action `drop`, approves or drops a held action. Its reply is the held action.
- `{"type":"message","action":"mark","caller":"orda","message":<id>,"state":"<state>"}` marks a message out `sent`, `draft` or `dropped`. Its reply is the message.
- `{"type":"thread","action":"read","id":<id>}` reads a thread. Its reply `{ thread, messages }` is the thread without `waits`, and all its messages, oldest first. The thread view reads its thread with it (see [Thread](#thread)), and the view of a source reads the threads with it until one has its message (see [Source of a rule](#source-of-a-rule)).

An error reply of an approve, a drop or a mark is a failed note on the key line. An error reply of a read is the error of its view. An approve, a drop and a mark that succeed change nothing at once: the event of the watch of the store brings the change.

## Project folder

Each project, `main` too, has a folder `$XDG_STATE_HOME/orda/projects/<name>/` (default `~/.local/state/orda/projects/<name>/`), with the folders `vault/`, `memory/` and `.workflows/`. The store is not there: it stays with the host.

- Orda makes the folder of the project and its missing folders at the start, and when a digit changes the project. It changes nothing in a folder that exists.
- Orda writes `vault/rules.md` and `vault/glossary.md` from the store: after the reply of the watch of the store, and after each of its events. One thread does the makes and the writes in order, so that an older text never replaces a newer one. A write first makes the folders, and changes a file only when its text differs from the file.
- A write is whole: Orda writes the text to a temporary file `.<file>.<unique>.tmp` in `vault/`, makes it read-only, and renames it over the file. A file with no text, as a project with no rule that is not retired or with no term gives, is removed. Orda never changes or removes another file of the vault.
- An error of a make or a write is a failed note on the key line, `<path>: <error>`, as an error of the store is.

The first line of both files is `Orda writes this file from the store of the project <name>. An edit by hand is lost at the next write.`, then a blank line. Values and meanings are written as they are.

`rules.md` has `# Rules`, then the sections `## Decided conduct`, `## Decided domain` and `## Open`, with no empty section and no retired rule. A section has its rules in ID order, as `- **<name>**: <value> (<author>, <YYYY-MM-DD>, message <source>)`, with the author as the page shows it and the day of the change of the rule in UTC:

```markdown
Orda writes this file from the store of the project orda. An edit by hand is lost at the next write.

# Rules

## Decided conduct

- **no-push**: Do not push without asking. (user, 2026-11-12, message 16)

## Open

- **own-brand**: Own brand is C+P. (Sam, 2026-11-13, message 99)
```

`glossary.md` has `# Glossary`, then the terms in ID order, as `- **<name>**: <meaning> Avoid: <word>, <word>.`, without `Avoid:` for a term with no word to avoid:

```markdown
Orda writes this file from the store of the project orda. An edit by hand is lost at the next write.

# Glossary

- **store**: The lists of the project. Avoid: db.
- **held action**: A command that the gate stopped.
```

## Home

Home is the first view. It has one line for each held action and each wait of the store, for each agent of the host, for each run of the project that is not `unstarted` and not on main, and for each open todo of the list of the project that repeats no other todo: what needs you first, then the held actions in ID order, the drafts, the agents in tree order, the runs, the newest first, the sent messages, then the todos. A line has its mark, what runs it, its work item (the title), and where it is, at the end of the line.

- A held action in the state `held` has a line: the mark `?`, `held`, its command, and the name of the rule that it breaks, or its reason when it has no rule or the store does not have its rule. A held action in another state has no line.
- A wait is a message of the `waits` of a thread: a draft or a sent message, in thread ID order and oldest first in a thread. Its line has `draft` or `sent`, the names of the persons of its thread joined with `, ` (`person <id>` for a person that the store does not have), ` · ` and the topic of the thread, then `not sent` for a draft, or `sent <day> <month> <HH:MM>` in UTC for a sent message, such as `sent 13 Nov 13:12`. A draft has the mark `?`. A sent message has the mark `·`, and counts in no count.

The agents are the children of the project agent (the nodes with the parent `agent`) with the name `khan` or `parley: <slug>`. A closed agent has no line. The mark of an agent is `◉` busy, `?` idle and `✗` error.

- khan: what runs it is `khan`. Its work item is the first line that is not blank after the line `Task:` of the first user message (`pi.user`) of the view of a `watch` of its handle. Orda watches each khan once, when its node comes. When the window of the view does not start the transcript (it has `before`), or the message has no such line, or the watch fails, the work item is the text of its first todo, else `khan`. Where it is: the text of its `doing` todo, else its state. An idle khan whose todos are all `done` or `dropped` has no line. An idle khan with no todo has a line, because it waits for you.
- parley: what runs it is `parley`. Its work item is the `title` of its parley file, `$XDG_STATE_HOME/parley/<slug>.json` (default `~/.local/state/parley/`), else the slug. Where it is: `question <n> of <m>`, where `<m>` counts its decisions and `<n>` is the place of the first decision with no `answer`, or `<n> of <m>` below 60 columns. When the file has the status `open` and each decision has an answer, it is at `read-back`, with the mark of its state: `?` while it waits. Else, when each decision has an answer, it is at its state. A parley whose file has the status `contract` has no line. Orda only reads the file, at each event of the tree. A file that does not read or does not parse, and a slug that is not lowercase words of letters and digits joined by hyphens, count as a missing file.

A line of a todo has the mark `?` when the classifier said that it needs you, else `○`, then `todo`, and its text as the work item. It is nowhere, so its text can take the whole room. The todos that need you come first, then the others, each in ID order. A todo that the classifier said repeats another todo has no line. With no answer, such as with no classifier, the todos stay in ID order, which is the order of their adds.

A run does not name the agent that started it, so a run that khan started also has its own line. A line of a run has the mark of the run, its workflow, its title, and where it is:

- A running run: its status chain, the text of each step that runs (`◉` in `steps`), outermost first, joined with a space, `›` and a space, such as `item 2/2: Add the view › implement`.
- A waiting run: the first line of its question, which is its report.
- A run that ended: the first judge score of its report, such as `judge 1.00`, when it has one, else its status, then ` · not on main`.
- A running run with no step that runs, a waiting run with no question, and a run that another version saved: its status.

After `R` starts a run from a map before the run (see [Map before the run](#map-before-the-run)), home has a line for it at once, first among the runs: the mark `○`, its workflow, or `chain` for a chain of two or more workflows, the work item of the map, and `starting…` in the muted color where it is. It counts in no count. The line goes when a read of the runs has its run on home or in the library, or when the start fails. `enter`, `t` and `o` do nothing on it.

Until the first read of the runs of the project ends, also when it fails, home shows `reading…` in the muted color on its first row, and its lines below it. A project change shows it again.

The right part of the top line has the counts of the lines `<n> needs you · <m> at work`, without a part of 0. A part that does not fit, with two spaces after the left part of the top line, drops from the end.

From 100 columns, a line has the mark, 2 spaces, and a field of 10 columns for what runs it. Below 100, it has the mark, 1 space, and a field of 8 columns. The field is wider for a longer text: the longest one and 2 spaces. The rest of the line is the room of the title and the place, with 2 spaces between them. At every width, the place keeps up to half of the room, the title gets the rest, and the place gets what the title leaves. So a long title does not hide the place. Below 60 columns, the place has its short form: the innermost step that runs, the question line, `not on main`, `<n> of <m>` for a parley, or the status. The place of khan has no short form. A text that is cut loses its trailing spaces and ends with `…`. The place of a sent message has the short form `<day> <month> <HH:MM>`. The other places of the store have no short form. So more columns give more room, not more data.

The cursor is on one line, the first line at the start. `↑` and `↓` move it, and it stops at the first and the last line. It stays on its line after a read and after an event of the tree or of the store, and is on the first line while its line is not there. Its row has the selected background `#54371d`, and keeps the colors of its texts. The lines scroll to keep the cursor in view. `enter` on the line of a run opens the map of the run, `enter` on the line of khan opens its agent (see [Agent](#agent)), and `enter` or `t` on the line of a parley opens the parley (see [Parley](#parley)). `enter` on the line of a todo does nothing. `t` on the line of a waiting run, or of an idle khan, opens the draft line of an answer (see [Answer](#answer)), and does nothing on another line. `o` on the line of an agent or of a run opens it in Pi (see [Open in Pi](#open-in-pi)), and does nothing on the line of a todo. `n` opens the new screen (see [New](#new)), and `P` opens the page of the project (see [Page](#page)).

On the line of a held action, `y` approves it and `x` drops it. On a draft, `y` marks it `sent` and `x` marks it `dropped`. On a sent message, `u` marks it `draft`. Each key sends its request to the store (see [Host](#host)), and does nothing on another line. The line changes or goes when the event of the watch of the store brings the change. `enter` on a draft or a sent message opens its thread (see [Thread](#thread)), and does nothing on a held action. `t` and `o` do nothing on a held action and on a wait. While the cursor is on such a line, the key line has its keys: `y approve · x drop · n new · P page · tab library · q quit` on a held action, `y mark sent · x drop · enter open · n new · P page · tab library · q quit` on a draft, and `u mark draft · enter open · n new · P page · tab library · q quit` on a sent message. Below 60 columns, it has the keys of the line without `enter open`, and `tab library`, such as `y approve · x drop · tab library`.

The colors of the marks are `#b3a950` for `?`, the accent color for `◉`, `#a2af5f` for `✓`, `#e9877f` for `✗`, and the muted color for `○` and `·`. The place has the color of the mark, and the muted color for a run that ended. What runs it is bold `#ffffff`. In the counts, `needs you` has the color of `?`, `at work` the color of `◉`, and `·` is muted.

## Page

`P` on home opens the page of the project, on its first line, and `esc` goes back to home. The page is short, and the state comes first:

- The held actions, the drafts and the sent messages, in this order, each in its order on home, as the same lines as home.
- A blank row, then up to 5 rules that are not retired, the latest change (`at`) first, and the higher ID first for the same time. A rule has the mark `✓` when it is decided, `○` when it is open, its kind (`conduct` or `domain`) as what runs it, `<name> · <value>` as its title, and at the end of the line, muted, who said it and the day of its change in UTC, such as `user · 13 Nov`. Who said it is `user`, or the name of a person, `person <id>` for a person that the store does not have.
- With a watched store and no such line, one muted line: `Nothing needs you here.` With no store, the page is empty.

The lines have the columns of home, with the short places below 60 columns. The cursor is on one line, and the blank row has none: `↑` and `↓` move it, and it stops at the first and the last line. It stays on its line after an event of the store, and is on the first line while its line is not there. Its row has the selected background, and the lines scroll to keep it in view.

On the line of a held action or a wait, `y`, `x` and `u` act as on home (see [Home](#home)), and `enter` on a draft or a sent message opens its thread (see [Thread](#thread)). `enter` on a rule opens its source (see [Source of a rule](#source-of-a-rule)), and does nothing on a held action. `r`, `g`, `c` and `v` open the lists of the rules, the terms, the threads and the parts (see [Lists](#lists)). `tab`, `t`, `o` and `n` do nothing on the page. A digit that changes the project goes back to home.

The right part of the top line is `page` in bold `#ffffff`. The key line has the keys of the line of the cursor, then `r rules · g terms · c threads · v parts · esc home`: `y approve · x drop` on a held action, `y mark sent · x drop · enter open` on a draft, `u mark draft · enter open` on a sent message, and `enter source` on a rule. Below 60 columns, it has the keys of the line without `enter open`, then ` · esc home`. With no line, it is `r rules · g terms · c threads · v parts · esc home` (`r rules · g terms · c threads · v parts` below 60 columns).

## Lists

A key of the page opens one list of the store in place of its lines, on its first line, and `esc` goes back to the page. Each list has one line for each object:

- `r`, the rules: the decided conduct rules, then the decided domain rules, then the open rules, each group in ID order. A retired rule has no line. A line is as a rule on the page.
- `g`, the terms, in ID order: the name as what runs it, the meaning as the title, and `avoid <words>`, the words to avoid joined with `, `, muted at the end of the line. A term with no word to avoid has no place.
- `c`, the threads: the newest last message first, then the threads with no message in ID order. A line has the day of the last message, such as `13 Nov`, as what runs it, and the title of the thread, the names of its persons joined with `, ` (`person <id>` for a person that the store does not have), ` · ` and its topic.
- `v`, the parts, in ID order: the kind as what runs it, the path as the title, and at the end of the line the names of its rules then of its terms, joined with `, ` (`rule <id>` or `term <id>` for one that the store does not have), muted. A stale part has `stale · ` before them, in the color of `?`.

The lines of the terms, the threads and the parts have no mark: what runs them starts at the first column. The cursor stays on the object of its line after an event of the store, and is on the first line while that object is not there. It moves and scrolls as on home. An empty list has one muted line: `No rules.`, `No terms.`, `No threads.` or `No parts.`

`enter` on a thread opens it (see [Thread](#thread)), and on a rule opens its source (see [Source of a rule](#source-of-a-rule)). It does nothing on a term and a part. The right part of the top line is the name of the list in bold `#ffffff`, such as `rules`. The key line is `enter source · esc page` for the rules, `enter open · esc page` for the threads, and `esc page` for the terms and the parts. `y`, `x`, `u`, `r`, `g`, `c` and `v` do nothing in a list.

## Thread

The thread view shows the messages of one thread. `enter` on a draft or a sent message, of home or of the page, or on a line of the list of the threads opens it, and `esc` goes back to the view that opened it. When it opens, Orda reads the thread with `thread read` on a thread of its own (see [Host](#host)), once: `esc` then `enter` reads it again.

- The top line is `thread` in bold `#ffffff`, two spaces, and the title of the thread, as the list of the threads gives it, cut with `…`, with no right part.
- The view: for each message, oldest first, a header with its author in bold `#ffffff` (`user`, the name of a person, or `person <id>`), two spaces and its time, as `13 Nov 13:12` in UTC, muted, and for a message out, two spaces and its state (`draft`, `sent`, `answered` or `dropped`), muted. Then the lines of its text, each wrapped 2 columns in as the parley view wraps them. A blank row comes between two messages. When the rows do not fit, the first ones drop.
- Until the read ends, the view shows `reading…` in the muted color on its first row. A read that fails shows its error on the key line in the error color, and the view is empty.
- The key line is `esc back`. `tab`, `enter`, the arrows, `t`, `o` and `n` do nothing. A digit that changes the project goes back to home.

## Source of a rule

`enter` on a rule, of the page or of the list of the rules, opens the view of its source: the message of its `source`. `esc` goes back to the page or to the list. The host has no request that finds a message, so Orda searches it on a thread of its own: it reads the threads of the store that have a last message, the newest first, one at a time with `thread read`, and stops at the first one that has the message. A read that fails ends the search with its error, which shows on the key line in the error color.

- The top line is `source` in bold `#ffffff`, two spaces and the name of the rule, with no right part.
- When the search found the message, the view shows it as the thread view shows a message (see [Thread](#thread)): a header with its author and its time, such as `Sam  12 Nov 08:30`, then the lines of its text, wrapped 2 columns in.
- While the search runs, the view shows `reading…` in the muted color on its first row. When no thread has the message, it shows the muted line `message <id> is in no thread`. A search that fails leaves the view empty.
- The key line is `esc back`. A digit that changes the project goes back to home.

## Library

`tab` on home opens the library, and `tab` in the library goes back to home. The library has one line for each run of the project that ended, except a run of a script from stdin (the workflow `stdin`): the newest run ID first. The first row of the view is the header `when`, `workflow`, `result`, `in` and `title`. A line has:

- `when`: the month, the day and the time of the run ID `YYYYMMDDTHHMMSS-<hex>`, as `MM-DD HH:MM`, or nothing for a run ID of another form.
- `workflow`: what ran it.
- `result`: its status.
- `in`: the name of the folder of its repository, or nothing for a run without one.
- `title`: its work item.

`when` has 11 columns. `workflow`, `result` and `in` each have the columns of their widest value in the library without the filter, or of their header word when it is wider. From 100 columns, 2 spaces follow each of these four fields. Below 100, 1 space follows each one. The title gets the rest of the line. A title that is wider keeps the start that fits before `…`, also its trailing spaces, and ends with `…`, as the title that ends with `turns …` on the library screen. So more columns give the title more room, not more columns.

From 20 columns, the line of each run fits in the view. When the rest of the line is narrower than the header word `title`, `workflow`, `result` and `in` get at most the same number of columns each: the largest number that leaves the title the columns of its header word. So the widest of these fields lose columns first, and a field that is cut ends with `…` as a title. At 40 columns, the data of the library screen gives fields of 6 columns, such as `shipp…`, and titles of 7 columns.

After the last line that shows, the line `and <n> runs of a script from stdin` (`1 run` for one) counts the runs of a script from stdin that ended. It keeps its row, so the lines scroll in the rows above it. It is not there when there are none. The right part of the top line is `library · <n> runs` (`1 run` for one), where `<n>` counts every run that ended, also those of a script from stdin. The filter changes neither count. Until the first read of the runs of the project ends, the view shows `reading…` in the muted color on its first row, in place of the header and the lines, and the right part of the top line is `library` alone.

The cursor is on one line, the first line when `tab` opens the library. `↑` and `↓` move it, and it stops at the first and the last line. It stays on its run after a read and after a change of the filter, and is on the first line while its run has no line. The lines scroll to keep the cursor in view.

`enter` opens the map of the run of the cursor. `esc` from the root level of the map goes back to the library, with its cursor and its filter.

`/` opens the filter line on the last row of the view: `/`, a space and the typed text. A line stays when it has each word of the text in its when, workflow, result, in or title, in any case. While the filter line is open, every character types in it, also `q` and the digits, and `backspace` erases the last character. `esc` clears the filter and closes its line. `tab` drops the filter: the library opens again with no filter.

The header, `when`, `in`, the stdin line and the count are in the muted color. `library` is bold `#ffffff`. The result has the color of its mark, as on home. The workflow and the title have the default color. The line of the cursor has `#ffffff` on the selected background `#54371d` across the width of the view, and no other color.

## Map

The map shows one level of a run at a time: the steps of the level as boxes in rows. It opens on the first box of the root level. Until its read ends, the view shows `reading…` in the muted color on its first row, 2 columns in from 60 columns, and at the first column below 60.

The steps come from the `steps` of the show. A step line is its indent of 2 spaces for each level, its mark and a space, then its text: `◉` at work, `✓` ended well, `✗` failed, and `·` stopped, in the muted color. When the text has two spaces and a duration after them, such as `12s`, `3m05s` or `1h02m`, the duration is not part of the text. Any other line is a log line. A log line at indent k belongs to the step above it at indent k - 1, and at indent 0 to the run. The steps under a step are the level under it.

- `item k/n: t` is the box `item k`. Its title is the text of the todo that the run of the level set to `doing` (the call `todo set <id> doing`) for the same item step, in order, else `t`.
- `round r/n: l` is the box `l` in the row of round r. The main row has the steps in no round and the steps of the lowest round. Each higher round has a row of its own. The round anchor is the first box of the lowest round in the main row.
- Any other step is the box of its text in the main row.

Each step is one try of its box, so a step that ran again adds a try. A box is at the place of its first try. A box shows its tries when it has more than one, or when a try has a level under it. The workflow of a level under a step comes from the agents: Orda pairs the steps, in the order of a walk of the tree, with the phase lines of the same text, in order, and the workflow is that of the first `run` line at the depth of the phase, before another line at that depth or less.

A step with no step under it has its sessions under it: the agent lines after its phase line, before a line at a lower depth or a phase line at the same depth, without the agents of the role `summarizer`, which compress the notes of the run memory. The role of an agent is the `profile` of the `session` call of its conversation, else `conversation <id>`. A step with one session has its agent under it (see [Agent](#agent)). A step with two or more sessions has the level of their boxes under it: one box for each session, in order, with its role as its label, and its mark, the duration from its start to its end, or to the read while it is at work, and the diff of the step as its facts.

A box has its mark (the mark of its last try) and its label, its title, then its facts when it shows no tries, from its last try: the verdict `SHIP` or `FIX` of its own log lines, else its judge score (`judge 1.00` gives `1.00`), else its duration; then its diff (`+i -d in n files` gives `+i −d`). A box at work has its duration first, then its diff. A step at work has no duration in `steps`, so its duration is the time from the first `startedAt` of the agent lines of its phase line to the read, and a step at work with no agent yet has none. Its tries, the outcome of the level under it and the agent under it show the same duration. A box that shows its tries has a blank line, then one line for each try: its mark, `try <n>`, the last judge score of the lines of its step and the steps under it, and its duration in short form. A duration has the long form `59s`, `5m 24s` or, from one hour, the minutes rounded half up, `2h 14m`. The short form of a try rounds to the minute below one hour, such as `30m`.

The top line is the workflow in bold `#ffffff`, two spaces and the title at the root level. On a level under it, it is the workflow, then for each level down `round <r>` when the box is in the row of a round, the label of the box, `try <n>`, and the workflow of the level under it, joined with a space, `›` in the muted color and a space. The right part of the top line is the outcome: at the root, the mark of the status of the run with its last judge score, how long the run took (from the first start to the last end of its calls, when it ended) and its last commit (`commit <sha>`). On a level under it, the same parts of the try above it. The first part has the color of its mark, and the others are muted. A part that does not fit drops from the end, and the left part is cut with `…`.

From 60 columns, the boxes of the main row start 2 columns into the view, with 3 columns between two boxes and `───` between them on the row of their labels. A box is 4 columns wider than its widest line, and than one more column than the widest first fact, with its two spaces, of the boxes of the level that show no tries. When the view is wider than 98 columns, each box gets `width × view / 98` columns while the main row fits. The row of a round has `round <r>` in the muted color, 2 columns after the left of the round anchor, on the row after the lowest bottom border above it, and its boxes from the left of the round anchor on the next row. The box of the cursor has thick borders, and the other boxes have round ones. The line of the selected try has `#ffffff` on the selected background inside its box. The boxes shift left and up to keep the box of the cursor in view.

Below 60 columns, the map is a list: one line for each box of the main row, with its mark and its label, and its first fact (or the title of a box that shows tries) at the end of the line. Each try of a box has a line under it, indented by 3, with its facts at the end. The boxes of the higher rounds come after the round anchor and its tries, indented by 3, with no `round` line. The top line has no right part. The line of the box of the cursor and the line of its selected try have the selected background. The lines scroll to keep the cursor in view.

- `←` and `→` move the cursor to the box before or after it in its row, and stop at the ends. They select the first try.
- `↓` selects the next try. From the last try of the round anchor or of a box in the row of a round, it goes to the first box of the next round row.
- `↑` selects the try before. From the first try, it goes to the last try of the first box of the round row above, or of the round anchor from the first round row.
- `enter` goes down to the level under the selected try, on its first box, or opens the agent under it. It does nothing when the try has neither.
- `esc` goes up a level, back to the box and the try that it went down from. From the root level, it goes back to home or to the library.
- `tab` does nothing on a map. A digit that changes the project goes back to home or to the library.

## Agent

The agent view shows one agent: the session of a step at the last level of a map, or khan from home. It shows what Orda read when it opened. It is not read again while it shows, but the map under it follows its run (see [Runs](#runs)).

- The top line of the agent of a map is the place of the level of its step, then the label of the box of the step, and `try <n>` when the box has more than one try, joined with `›`, with the workflow in bold. Its right part is the mark of the try with its duration, in the color of the mark, then its diff `+<i> −<d> in <n> files`, muted. Below 60 columns, it has no right part.
- The top line of khan is `khan` in bold, and its right part is its mark and its state, such as `◉ busy`.

The view has the name of the agent in bold `#ffffff`, with its model `<provider>/<model> · <thinking>` in the muted color at the end of the line when it fits after two spaces. A name that does not fit wraps, with no model. A blank line follows, then these lines, each after its label in the muted color in a column of 9 columns:

- `todos`: one line for each todo, with the mark of its state (`○` open, `◉` doing, `✓` done, `✗` dropped), its ID and its text. There is no line when it has no todo.
- `answer`: the whole answer: the result of the last `ask` of its conversation when it is a string, else the string `text` of the result, else the result as JSON fields. For khan, the last answer of the view of its `watch` (see [Host](#host)). There is no line when it has no answer. The blank lines at the end of the answer drop, so that `prompt` comes on the next row.
- `prompt`: the whole `prompt` of the last `ask` of the conversation of the agent that has one, in `workflows show <run> --json`, or the work item of khan. There is no line when no `ask` has a prompt: the text of the agent line is never the prompt.

An answer or a prompt that is a string shows as its lines. A JSON answer shows as fields:

- An object has one line `key: value` for each of its keys, in their order. When `key: ` takes more than half of the room after the column of the key, the value goes on the next line, 2 columns in.
- A list or an object that is not empty comes on the lines after `key:`, 2 columns in. A list has one line for each item, after `- `. An item that is an object or a list starts after `- `, and its next lines are 2 columns in.
- An empty list or object shows as `[]` or `{}`, and another value as JSON. A list at the top shows its items, and another value at the top that is not an object shows as JSON.

Each text wraps at the room of the view, and no text is cut. A line that wraps goes on at the column where its text started: after the mark and the ID of a todo, after `key: ` or `- ` of a field, and at the start of the line of a string, after its spaces. `↑` and `↓` scroll the view by a line, and stop when the first line or the last line shows.

When the view opens, Orda watches its target once on a thread: the conversation of the agent, or the handle of khan. The name is always the role of the agent (`khan` for khan), and the watch does not change it: the `name` of the child of a conversation is its key, such as `wf:<run>/<call key>`. The model is that of the child. The todos are those of the tree for khan, else those of the view. While the watch has not answered, or when it fails, the view has the model of the agent line, and no todo. The model of the agent lines of workflows is empty.

`esc` goes back to the map, on the box and the try that opened the agent, or to home. A digit that changes the project goes back to home or to the library. `tab`, `enter`, `←` and `→` do nothing on an agent.

## Parley

The parley view shows the last question of a parley agent and sends the keys that answer it, or reads the terms of its parley file back. When it opens, Orda watches the handle of the parley on a thread, and holds the watch until the view closes. The state of the view comes from the `state` of the child of the reply and of each event: `busy` is busy, `idle` and `error` wait for an answer, and `closed` or `{ stopped: true }` end the watch with `The parley stopped`. A watch that ends shows its error in the error color on the key line, and is not tried again: `esc` then `enter` opens it again.

The view reads the parley file of its slug, `$XDG_STATE_HOME/parley/<slug>.json` (see [Home](#home)), on a thread, when it opens and after each new answer that it takes. From the file, Orda uses `status`, `title`, and of each decision `n`, `title`, the `key` and the `label` of its `options`, `answer`, `label` and `words`. The view has three stages, which come from the file only:

- Question: a decision has no answer, or the file does not read or does not parse.
- Read-back: the status is `open`, and each decision has an answer. The file is read again only after an answer that the view took while the agent waits, so the agent waits on the read-back.
- Contract: the status is `contract`.

An answer is an entry of the kind `pi.assistant` whose first message has the role `assistant`, when its text is not empty. The view takes the answers of the reply, and after the reply, the answers of an event whose last answer has a new entry ID, only while the agent waits, so the text of a turn that runs does not show. The question is the last answer with options, else the last answer when no answer has options. A last answer after the question is the aside of the view, until the next answer: on a question it shows above the question, and on the read-back and the contract only when it answers a `?` or an `A` of the view. Nothing goes on the key line in its place. An entry ID is a number or a string. The answer, with no blank line at its ends, is parsed as follows: its last block of lines that are not blank are the options when each line is a letter from `a` to `z`, one or more spaces, and a label that is not empty. A label that ends with `my plan` after two or more spaces is the plan. When a line of that block is not an option, the answer has no options. The lines before the options, with no blank line at their end, are its text: the sketch and the question. The key of your own words is the letter after the last option, `a` with no options, and there is none after `z`.

- The top line is `parley` in bold `#ffffff`, two spaces and the work item of the view, cut with `…` so that its place fits after two spaces. The work item is the work item of its line of home when home opens it, and the title of the contract, the typed text or the text of the todo when the new screen starts it (see [New](#new)). Its right part on a question is the place of its line of home, `question <n> of <m>` (`<n> of <m>` below 60 columns) or the state, in the color of the mark of the agent. Orda takes the line again at each event of the tree. On the read-back, it is `read-back` in the color of the mark of the agent, and on the contract, `contract` in the color of the mark `✓`.
- The view, 2 columns in. While the agent works before its first answer, its first row is `working…` in the muted color. The aside first, then a blank line. On a question: the lines of the text, then a blank line, the lines of each option, `<key>  <label>`, with `my plan` in the muted color at the end of the first line of the plan, and the line `<key>  your own words`. A label that is wider than its room wraps: its next lines start at the column of the label, 3 columns after the key, and use the whole room. Only the first line of the plan leaves room for two spaces and `my plan`. No label is cut. When the lines do not fit, the first ones drop, so the options stay in view. On the read-back and the contract: the terms, one for each decision with an answer, with a blank line between two. A term is `<n>  <title>: <label>`, where the label is the label of the option of the answer, or the `label` of an answer `own`. Its words show under it in the muted color. The next lines of a term and its words start at the column of its title. The lines start at the scroll of the view, and `↑` and `↓` scroll them by a line, and stop when the first or the last line shows.
- Each line of the view wraps at the last space that fits, else at the last character that fits, and its next lines start at the column of its first character that is not a space. No text is cut.
- The key line: `<keys> answer · ? explain · A artifact · esc back` while the agent waits on a question, where `<keys>` are the keys of the options and of your own words, joined with a space. `enter ok · type to correct · ? explain · A artifact · ↑↓ scroll · esc back` while it waits on the read-back. `enter build · esc back` on the contract, in every state. `the parley works · esc back` while it is busy, and `esc back` before the reply and after the watch ended. While it is busy after an answer of the view, the key line is `sent <x> · the parley works · esc back`, where `<x>` is the key of the option, `?`, `A`, `your words` for a draft, or `ok`.
- The sent answer: from the send of the key of an option, the lines of that option have the selected background across the view. From the send of a draft, the row of your own words shows the sent text, wrapped, with the selected background, and on the read-back, the sent text shows under the terms, after a blank line, with that background. `?`, `A` and `ok` mark no line. The mark goes when the view takes a new last answer, or when a send to its agent fails. A turn that ends with no new answer keeps it.
- A send from the view (the key of an option, `?`, `A`, `ok` or a draft) makes the agent busy at once, before the watch tells it, and a send to its agent that fails makes it wait again. While the agent is busy, the lines of the view are in the muted color, and the lines of the sent answer keep the selected background. The top line and the key line keep their colors. When the agent waits again, the view has its own colors.

While the agent waits, the keys answer, sent with `input` (see [Answer](#answer)). Each send from the view, also a draft, ends with a line break and `view: <columns>x<rows>`: the room where the view draws the answer of the agent, which is the view after its 2 columns. The columns are the width of the terminal, less the margins and the 2 columns. The rows are the height of the terminal less 3: the top line, the blank row under it, and the key line. So 100x30 gives `view: 96x27`, 40x20 gives `view: 38x17` and 160x40 gives `view: 156x37`. Before the first draw, it is `view: 0x0`.

- On a question, the key of an option sends that key, then the `view:` line. The key of your own words opens an empty draft line with the prompt `your own words`. Another letter, except `A`, opens it with that letter typed. Another character does nothing.
- On the read-back, `enter` sends `ok`. A character other than `?`, `A` and the digits opens the draft line `your own words` with that character typed, and its text goes to the agent as a correction.
- `?` sends `?<n>` on a question, with the place `<n>` of `question <n> of <m>`, else `?`.
- `A` sends `A`, which asks for the page of the open questions. Its answer, the link of the page, is the aside of the view. When it has a link, the first word from `http://` or `https://`, Orda opens it in the default browser of its machine on a thread: `open` on macOS, `xdg-open` elsewhere, found on `PATH`. A machine with no such command opens nothing, and the link shows in full in the view.
- On the contract, no key sends to the agent. `enter` opens the new screen on the contract (see [New](#new)), with the focus on `with` and the first entry of `with` that is not `parley` selected.

When the view first sees the status `contract`, after a read of the file in another stage, Orda stops the parley on a thread, with a `stop` of its handle as the project agent, the caller of the spawns of Orda (see [Host](#host)). A stop that fails shows its error in the error color on the key line until the next key, as a send that fails. The end of the watch after the stop shows no error on the contract.

While the agent is busy, and before the reply, the keys do nothing. `esc` goes back to home, and ends the watch. A digit that changes the project goes back to home. `tab` does nothing on a parley, and the arrows only scroll the terms.

## Answer

The draft line takes an answer to send. It opens on the key line (see [Frame](#frame)) with `t` on home, on the line of a waiting run with its question as the prompt (`answer` when it has none), or on the line of an idle khan with the prompt `khan`, and in the parley view (see [Parley](#parley)). While it is open, every character types in it, also `q`, `o`, `t` and the digits, `backspace` erases, `esc` closes it, and the other keys do nothing. `enter` sends its text and closes it. A text that is empty or blank sends nothing, as an empty answer to a run stops the run. In the parley view, `enter` sends only while the agent waits. A digit that changes the project is a character on the draft line.

An answer to a waiting run resumes it with `workflows resume` (see [Runs](#runs)), and an answer to an agent goes with `input` as a follow-up (see [Host](#host)). Each send runs on a thread of its own, so it blocks no key and no draw. A send that succeeds shows nothing: the event of the tree brings the new state. A send that fails shows its error in the error color on the key line until the next key.

## New

The new screen takes a work item, and starts an agent on it. `n` on home opens it, on the typed line and `parley`, and `enter` on the contract of a parley view opens it on that contract, with the focus on `with` and its first entry that is not `parley` selected, or on the typed line when the parley files have no such contract (see [Parley](#parley)). `esc` goes back to home. It has two sections, and `tab` moves the focus between them:

- `work item`: the line of a new work item, `› `, the typed text and `▏`, then the list of the work items: the open todos of the list of the project in their order on home, with no repeat, then the contracts, the parley files with the status `contract`, in slug order. A todo line is `○  todo  <text>`, or `?` when the classifier said that it needs you, and a contract line is `✓  parley  <title>` (else its slug), with `contract` at the end of the line. A todo that has a parley is not in the list: the slug of its text is the slug of a parley file, in any status, or of a parley node of the tree, in any state. The data has no other link between a todo and a parley.
- `with`: `parley` (`the questions first`) and `khan` (`it picks the workflows, and it lands`), then the workflows of `workflows outline --json` (see [Runs](#runs)): `campaign` (`split it into items, and ship each one`), `ship` (`one item, onto a new branch`) and `thermoloop` (`review a change, and fix it in rounds`), each on a row of its own, then `custom` (`an empty map`) when `outline` gives a workflow, then one row of the other workflows in the order of `outline`, joined with a space, `·` and a space. Orda holds the descriptions, as `outline` gives none. A workflow that `outline` does not give is not there. A read of `outline` that fails shows its error on the key line, and `with` has no workflow.

The slug of a text is its lowercase words of the letters `a` to `z` and the digits, joined with `-`, with the whole words that fit in 40 characters. A first word that is longer is cut at 40 characters. Orda reads the parley files once, when `n` opens the screen. A file whose name is not a valid slug is not read.

Every character types on the typed line, also `q`, `n`, `o`, `t` and the digits, and `backspace` erases. A character or `backspace` selects the typed line. `↑` and `↓` select a row of the section of the focus, and stop at the first and the last row. On the row of the other workflows, `↑` and `↓` select its first workflow, and `←` and `→` select the workflow before or after it, and stop at the ends. The selected row of each section has the selected background across the view. The heading of the section of the focus is bold `#ffffff`, the other one is muted. On the selected row of the other workflows, the selected workflow is bold `#ffffff`, and the other names and the dots are muted. A row that does not fit is cut with `…`. `›`, `contract` and the descriptions are muted, and `▏` has the accent color. A typed text that does not fit shows its end after `…`. The lines of the work items have the columns of the lines of home, after 2 columns, and the names of `with` have a field as wide as the mark, the gap and the field of what runs it, so that the descriptions start with the work items. The heading, the typed line, a blank line, the heading of `with` and its entries keep their rows, and the work items scroll in the rows that are left, to keep the selected one in view.

`enter` on a workflow opens its map before the run on the selected work item, and `enter` on `custom` opens the map with an empty chain (see [Map before the run](#map-before-the-run)). `enter` on an agent starts it on the selected work item, whatever the focus, on a thread of its own:

- When no host listens at the socket, Orda starts it with `<harness> --project <project> tree --json`, which starts the host when none runs, and then connects again (see [Host](#host)).
- `parley` spawns the child `parley: <slug>`. Its work item is the slug, the question and the `view:` line of the parley view (see [Parley](#parley)): the slug of the typed text and the text, the slug of the text of a todo and the text, or the slug of a contract and the path of its file.
- `khan` spawns the child `khan`. Its work item is `todo <id>: <text>` for a todo, or the path of the file of a contract. A typed text first goes into the list of the project with a `todo` add, and khan gets the ID and the text of its reply. Khan gets no target branch.
- The prompt of the spawn is the text of the prompt files of the role, `.workflows/prompts/parley.md` then `.workflows/prompts/show-me.md` for a parley, and `.workflows/prompts/khan.md` for khan, of the checkout that built Orda, which the binary holds, as the `subagent` tool builds it: for each file, `<file name="<path>">`, a line break, the text of the file, a line break, `</file>` and a line break, then `Task:`, a line break and the work item. Its `cwd` is the directory of the project.
- The model and the thinking level of the spawn are those of the role `parley` or `khan` in the tables `agents.json` of the saved folder, `$XDG_STATE_HOME/orda/.workflows/agents.json`, then of the user, with the rule of the map before the run (see [Map before the run](#map-before-the-run)). A table model `<provider>/<id>` is split on its first `/` into the provider and the model. With no table model, the spawn takes the provider and the model of the project agent. With no table thinking level, the spawn sends no `thinking`. A table that does not parse fails the start with `<path>: <error>`, and a table model with no `/`, or with an empty provider or ID, fails it with `agents.json: <role>.model must be <provider>/<id>, not <model>`.
- A parley that starts opens its parley view (see [Parley](#parley)), with the title of the contract, the typed text or the text of the todo as its work item, at the state of the child of the reply. After khan, Orda goes back to home, where khan shows. A child that the reply gives closed is the error `The parley stopped` or `The khan stopped`.
- A start that succeeds while no watch of the tree runs starts the watch again at once.
- A start that fails shows its error in the error color on the key line until the next key, and the new screen stays: the error of the command, its stderr lines joined with a space, else `harness --project <project> tree --json exited with <code>`, or the error of a request.

`enter` does nothing while a start runs, for a typed text with no letter or digit, and for a parley whose work item has no slug. The end of a start, of any project, ends it.

## Map before the run

The map before a run shows a chain of workflows and their outlines, before their run, on the work item of the new screen: the typed text, the text of a todo, or a contract, as its title. `enter` on a workflow of the new screen opens it on a chain of that workflow, `enter` on `custom` opens it on an empty chain, and `esc` from its first level goes back to the new screen, as it was.

When it opens, Orda makes a new folder in the temporary directory of the system, on a thread of its own. When `$XDG_STATE_HOME/orda/.workflows` (default `~/.local/state/orda/.workflows`) exists, the folder starts with a copy of it as its `.workflows`. In that folder, Orda reads `workflows outline --json`, `workflows <workflow> --help` of the workflow that opened the map, and the meta of that workflow and of each workflow of `outline` (see [Runs](#runs)), so that a script of the folder wins over the script of the package. A meta that does not read keeps its error, which shows only when the chain needs that meta. The view shows nothing until the read ends, and a read that fails shows its error on the key line in the error color. Orda removes the folder when the map closes, after its start command returned: after `esc` from its first level, a run that started, a project change, or `q`. Each map that opens makes a new folder.

- The first level is the chain: one box for each workflow, in order, with its name, and the labels of the top-level steps of its outline joined with a space, `─` and a space. From 60 columns, `───+` in the muted color follows the last box, and an empty chain has `+` alone, 2 columns into the second row of the view. Its top line is `new` in bold `#ffffff`, two spaces and the work item, and its right part is the directory of the project, with `~` for the home directory, muted, when the run takes it: a chain of one workflow that takes `--repo`, or a chain of two or more workflows. A workflow takes `--repo` when its usage line has it, for the workflow that opened the map, else when its meta has `worktree` or `repo`. `main` has no right part.
- `+` on the chain opens the list of the workflows of `outline`, in its order, in place of the boxes at every width: one line for each workflow, with its name on the left and the labels of its top-level steps at the end of the line. `↑` and `↓` select a workflow, and stop at the ends. The line of the selected one has the selected background. `enter` adds the selected workflow after the box of the cursor, or first in an empty chain, puts the cursor on it, and closes the list. `esc` closes the list. While it is open, `+`, `-`, `R`, `←` and `→` do nothing.
- A workflow goes into the chain when its meta has one argument of the type `text` and one status that exits 0 (`exit`). With two or more workflows, each workflow of the chain needs them. Else the chain does not change, the list stays open, and the key line says why in the muted color: `<workflow> takes no work item`, `<workflow> takes <n> work items`, `<workflow> has no status that exits 0` or `<workflow> has <n> statuses that exit 0`. A meta that did not read shows its error in the error color.
- `-` on the chain removes the last workflow. The cursor stays at its place, or goes to the last box. `+` and `-` do nothing while the start of `R` runs.
- A chain of two or more workflows is the script `.workflows/scripts/chain.js` of the folder, which Orda writes at each change of the chain, and removes when the chain has fewer workflows. Its meta has the positional text argument `item` and `worktree: true`. Then it has one block for each workflow, which runs it as a child run on the work item and the start commit, `const step<n> = await run("<workflow>", { <argument>: item, start })`, with the name of the text argument of the workflow. A block stops the chain with `if (step<n>.status !== "<status>") return step<n>`, where `<status>` is the status that exits 0. The last block gives `return { ...step<n>, subject: subjectOf(item) }`. The names and the statuses are JSON strings. A write that fails shows its error on the key line in the error color.
- `enter` on a box goes down a level: the chain into its workflow, a `run` step into its workflow, and a loop whose only step is a `run` step into the workflow of that step, when `outline` gives the workflow. Each step of the workflow is a box. `enter` on another loop with steps goes down into the loop: each of its steps is a box, and `e` opens the script of the workflow that holds the loop. `enter` does nothing on an `agent` step. The top line is `new` in bold, then each level down to that level, joined with a space, `›` and a space: the workflow, or the label of the loop (`new › ship › review, in rounds`). It has no right part. `esc` goes up a level, back to the box that it went down from.
- An `agent` step shows its label, its role, and the model and the thinking level of its role. A `run` step shows its label, and the role, the model and the thinking level of the agent of its workflow when that outline has one `agent` step, at any depth. A loop shows its label.
- The model and the thinking level of a role come from the tables `agents.json` of the folder, `<folder>/.workflows/agents.json`, then of the user, `$XDG_CONFIG_HOME/workflows/agents.json` (default `~/.config/workflows/agents.json`), as workflows reads them: for each field, a table gives the field of the role, else the field of `"*"`, and the first table that gives the field wins. A missing file is an empty table, and a file that does not parse fails the read with `<path>: <error>`. The table of the package is not read. The box shows the model ID without its provider: the text after the last `/`. A field that no table gives has no line.
- From 60 columns, the boxes are in a row 2 columns into the view, with 3 columns and `───` between them, as on the map of a run. A box is 4 columns wider than its widest line, and than the widest role, model or thinking line of the boxes of the level. When the view is wider than 98 columns, each box gets `width × view / 98` columns while the row fits. The box of the cursor has thick borders, and the other boxes have round ones. The boxes shift left to keep the box of the cursor in view.
- Below 60 columns, the map is a list: one line for each box, with its first line on the left and its second line at the end of the line. The line of the cursor has the selected background, and the top line has no right part.
- `←` and `→` move the cursor to the box before or after it, and stop at the ends. `↑` and `↓` do nothing outside the list of `+`, and `tab` does nothing. `q` quits, and a digit that changes the project goes back to home.

`R` runs the chain on a thread of its own: `workflows <workflow> --background --json` for a chain of one workflow, else `workflows chain --background --json`, then `--repo <project directory>` when the run takes it, then the work item, in the folder, so that the run reads its `.workflows`, with `HARNESS_PROJECT=<project>`, as the folder is in no project. The work item is the typed text, the text of a todo, or the path of the file of a contract. It goes to the text argument of the workflow: as the positional argument, or as `--<name> <text>` for a text option. The text argument comes from the usage line for the workflow that opened the map, else from its meta: the positional text argument, else the option of the text argument. A chain of two or more workflows gets the work item as its positional argument.

- `R` puts the line of the run on home at once, with `starting…` (see [Home](#home)). A run that started (`status` `started`) goes back to home from the new screen and from the map before a run, where its line keeps `starting…` until a read of the runs has its `runId`.
- Another outcome shows its `error`, else `The run <id> is <status>`, and a command that fails shows its error, on the key line in the error color until the next key. The map stays, and the line of the run goes from home.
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

## Open in Pi

`o` opens an agent in Pi with the `harness` command: the words of `ORDA_HARNESS`, split on spaces, else `harness`. On an agent, it opens that agent. On home, it opens the agent of the line of the cursor: khan or a parley by its handle, or for a run, its last agent that works (the last `◉` in `workflows show <run> --agents --json`), else the agent that started last. On a run that ended (`ended` in that output), the agents of the role `summarizer` do not count: Orda reads their roles from `workflows show <run> --json`, as the map does. A run with no agent gives the error `The run <id> has no agent`. The command is `<harness> --project <project> attach <handle>` for a handle, and `<harness> --project <project> attach --conversation <id>` for a conversation.

- Outside an hc terminal (no `HC_TERMINAL_ID`), the key line shows `not in hc: run <command>` in the muted color.
- In an hc terminal, Orda watches the target for its child, and runs `hc get --json $HC_TERMINAL_ID` for the labels `herdr.space` and `herdr.tab` of its terminal. A label that the terminal does not have, or has empty, is the error `The hc terminal <id> has no <label> label`. Then it runs `hc run --bg --keep --no-parent --cwd <cwd> [--name <name>] --label herdr.space=<space> --label herdr.tab=<tab> -- [env XDG_STATE_HOME=<dir> XDG_CONFIG_HOME=<dir>] <command>`, so that herdr-app shows Pi in a new pane to the right of Orda. The cwd is that of the child, and the name is the name of the child, else its handle, in lowercase, with `-` in place of each character other than `a-z`, `0-9`, `-` and `_`, without the characters before the first letter or digit, and cut to 32 characters. There is no name when nothing is left or when it has the shape of an hc terminal ID, such as `t7`. When the watch fails, the cwd is the directory of the project and there is no name. The `env` part has the `XDG_STATE_HOME` and `XDG_CONFIG_HOME` of Orda that are set, and is not there when none is. A run that succeeds shows nothing.
- An `hc` command that fails gives its stderr lines joined with a space, else `hc <args> exited with <code>`. The error shows on the key line in the error color.

The note shows until the next key. `o` runs on a thread, so it blocks no key and no draw. Orda finds `hc` on its `PATH`.

## Keys

- `1` to `9` select the project at that place in the list of `harness projects`: the projects in creation order, then `main`. The top line and the view follow. A digit with no project does nothing.
- `q` quits.
- `tab` opens the library from home, and goes back to home from the library.
- On home and in the library: `↑` and `↓` move the cursor. On home, `enter` opens the line of the cursor: the map of a run, the agent of khan, a parley, or the thread of a wait. It does nothing on a todo or a held action. In the library, `enter` opens the map of the run of the cursor.
- In the library: `/` opens the filter line, and `esc` clears the filter.
- On a map: the arrows move the cursor, `enter` goes down a level or opens an agent, and `esc` goes up a level (see [Map](#map)).
- On home and on an agent: `o` opens an agent in Pi (see [Open in Pi](#open-in-pi)). On an agent, `esc` goes back to the view above it.
- On home: `t` answers the line of the cursor (see [Answer](#answer)), `n` opens the new screen (see [New](#new)), and `P` opens the page (see [Page](#page)). `y`, `x` and `u` act on a held action or a wait (see [Home](#home)), and `enter` on a wait opens its thread.
- On the page: `↑` and `↓` move the cursor, `y`, `x` and `u` act on a held action or a wait, `enter` opens a thread or the source of a rule, `r`, `g`, `c` and `v` open the lists of the rules, the terms, the threads and the parts, and `esc` goes back to home (see [Page](#page)). In a list, `↑` and `↓` move the cursor, `enter` opens a thread or the source of a rule, and `esc` goes back to the page (see [Lists](#lists)). On a thread and on a source, `esc` goes back.
- On the new screen: every character types on the typed line, also `q` and the digits, `backspace` erases, `↑` and `↓` select a row, `←` and `→` select one of the other workflows, `tab` moves the focus, `enter` starts and `esc` goes back to home.
- On a map before a run: `←` and `→` move the cursor, `enter` goes down a level, `esc` goes up a level, `+` opens the list of the workflows to add to the chain, where `↑` and `↓` select one, `enter` adds it and `esc` closes the list, `-` removes the last workflow from the chain, `R` runs the chain, `m` sets the model of a role, `p` and `e` open a prompt and a script in the editor, and `s` saves the changes (see [Map before the run](#map-before-the-run)).
- On a parley: every character other than a digit goes to the parley, also `q`, `o` and `t`, and `enter` and the arrows act on the read-back and the contract (see [Parley](#parley)). The digits still select a project, and `esc` goes back to home.
- While the draft line is open, a character types in it, `backspace` erases, `enter` sends it and `esc` closes it. The other keys do nothing.
- While the filter line is open, a character types in it, also `q` and the digits, and `backspace` erases. `tab`, `enter`, `esc` and the arrows keep their action.
- A key with `Ctrl` or `Alt` does nothing, so `Ctrl-C` does not quit. The other keys do nothing.

## Roles

Two prompt files in `.workflows/prompts/` give the roles that work under the project agent, and a third one gives the sketches of a parley agent:

- `khan.md`: khan, the chief of staff. It takes one work item, delegates it with the `workflow` tool to the workflow that fits its size (`ship`, `campaign` or `thermoloop`), answers the small questions of its runs, and lands them.
- `parley.md`: a parley agent. It asks the user what only he can decide, one question at a time, and keeps the decisions in `${XDG_STATE_HOME:-$HOME/.local/state}/parley/<slug>.json` until the contract. It draws the view of a decision one time, when it writes or changes the decision, into the folder `parley/<slug>.views/` beside that file: `<n>.txt` (a first line `view: <columns>x<rows>`, then the text view), `<n>.html` when a text view cannot explain the decision, and `today.html`. It asks each decision from `<n>.txt`, and the page of `A` uses these files (`<n>.txt` in `<pre>`). Orda reads none of these files.
- `show-me.md`: the plain-text views that a parley agent draws for the size of the parley view, `columns` and `rows`, which come as the line `view: <columns>x<rows>`.

The files start as copies of the chief-of-staff, parley and show-me skills, which stay in the skill repository.

An agent starts a role as a child, with a `subagent` spawn or `harness spawn --name <name> --cwd <dir> --file <path> --prompt <text>`:

- `name`: `khan`, or `parley: <slug>`.
- `files`: the absolute path of the prompt file in a checkout of Orda, and for a parley agent, then the path of `show-me.md`. A relative path resolves against the working directory of the caller.
- `prompts`: the work item.
  - For khan: the path of a contract (a parley file with `status: "contract"`), or the ID and the text of a todo of the project list, and the target branch when it is not `main`.
  - For a parley agent: the slug, the question and the size of the parley view, as three lines, `slug: <slug>`, `question: <text>` and `view: <columns>x<rows>`.
- `cwd`: the repository of the work item, because the `workflow` tool starts its runs in the working directory of the agent.

A `spawn` request of `host.sock` has only `prompt`, with no `files` or `prompts`. Build it as the tool does: the text of each prompt file in a `<file name="<path>">` block, then a line `Task:`, then the work item.

The roles need a harness with the `todo` tool and `harness page`.

A file in `.workflows/prompts/` with the name of a workflows prompt, such as `judge.md`, replaces that prompt in every workflows run of this repository. `khan`, `parley` and `show-me` are not names of workflows prompts, so they replace nothing.
