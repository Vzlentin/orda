# Drive

The path of a drive: the steps that a tester does in Orda, as a user does, and what each step must show. The tester drives Orda in a terminal of `tools/term.py`, and reads the screen with `screen`. The screen gives the text and the `«»` marks around the cells with a background, so a step checks only text and these marks. `spec.md` is the behaviour, and `screens.md` has the exact screens.

The placeholders: `<project>` is the harness project of the drive, `<repo>` its repository, `<sock>` the socket of `term.py`, and `$XDG_STATE_HOME` the state folder of the drive. `<title>` is the `title` of the parley file of step 1, and `<slug>` is the slug of that file. `<link>` is the link of the aside after `A` in step 2. The drive gives the environment file and the log of the fake `open`.

A step passes only when each *See* holds. *Fail when* names the fails that the screen of *See* cannot show.

1. Start a parley on a typed text.
   - *Do*: the drive has already started `orda <project>` at `<sock>`, at 120 columns. Before you press `n`, read home. Then resize to 50 columns, read home, and resize back to 120 columns. Press `n`, type a short work item for `<repo>`, read the key line, and press `enter` with `parley` selected.
   - *See*: before `n`, the empty home shows `Nothing needs you here.`. Its key line is `n new · P page · tab library · q quit` at 120 columns, and `n new · tab library` at 50 columns. Before the first connection to the host, home can show `?  host  no host: start an agent with n` in place of `Nothing needs you here.`, with the same key lines. With a harness of another protocol number first on `PATH`, home first shows `?  host  protocol: Orda 34, host <n>` in place of `Nothing needs you here.`. Harness `main` speaks 34, so the drive shows no such line. After the typed work item, the key line of new is `type, or ↑↓ · tab · enter start on text · esc back`. After `enter`, the parley view opens. Its top line shows `parley` and the typed text until the parley file has a title, then the `title` of the file. Home shows the same title. Before the first answer, the view shows `working…`, and the key line is `the parley works · esc back`.
   - *Fail when*: Orda quits, or the top line or home shows a slug.
2. Answer the questions.
   - *Do*: answer one question with the key of an option, and one with your own words. With one question, answer it with the key of an option: the correction of step 3 covers your own words. Press `?` on a question, and `A` on a question.
   - *See*: after the key of an option, its lines have the `«»` background. When the parley asked a second question, after your own words, the row of your own words shows the sent text with the `«»` background, and the key line is `sent your words · the parley works · esc back`. After `?`, the key line `sent ?` and, between the question and the options, the muted label `answer to ?` and `working…` show at once, and stay until the answer. After `A`, the muted label `answer to A` between the question and the options, or the link in the aside, proves that `A` was sent. The step does not require the key line `sent A`. The answer then shows under the same label. After `?`, a wrapped line of the explanation goes on at the column after its list marker, and no `**` shows. After `A`, the answer of the agent is the aside of the view: its text shows on its own lines under `answer to A`, between the question and its options, with no box of its own, and the link of the page is in that text, in full, such as `The page: http://…`. Only one `A` reaches the agent. The log of the fake `open` has the link once, and `curl -s -o /dev/null -w '%{http_code}' <link>` gives `200`.
   - *Fail when*: an answer does not reach the agent, the key line drops `sent ?` before the answer, a `**` shows in the explanation, a second `A` reaches the agent, the log of the fake `open` has the link more than once, or curl does not give `200`.
3. Correct the read-back.
   - *Do*: answer the last question. On the read-back, press `t`, type one correction that names the title of a decision and asks for another of its options, and send it. Then press `enter`.
   - *See*: one term for each decision, `<n>  <title>: <label>`, and no question from before. Your own words show under their term after `you said`. When the parley file has a goal, the read-back shows it first, after `goal`. No `**` shows. The right part of the top line and the place of the line of home are `read-back`. The key line is `enter ok · t correct · ? explain · A artifact · ↑↓ scroll · esc back`. After `t`, the draft line `your own words` opens empty. After the answer to the correction, the term of that decision or the goal changes. `enter` sends `ok`, and the key line shows `sent ok · the parley works · esc back`.
   - *Fail when*: the correction or `ok` does not reach the agent, a `**` shows, or no term and no goal changes.
4. See the contract.
   - *Do*: wait until the view shows the contract. Press `x`, `q`, `?` and `A`. Run `harness --project <project> tree`, and read `$XDG_STATE_HOME/parley/<slug>.json`.
   - *See*: the right part of the top line is `contract`, and the key line is `enter build · esc back`. The keys change nothing, and Orda does not quit. The `parley: <slug>` node of the tree is ended: its line has the mark `✓` and the state `ended`. The file has `"project": "<project>"` and `"status": "contract"`. The `harness inspect` that `A` started is stopped.
   - *Fail when*: a key reaches the agent, Orda quits, the parley node is not ended, or the `harness inspect` of `A` still runs.
5. Open the contract from home.
   - *Do*: press `esc`, and press no other key for 10 s. Then press `enter` on the contract line, and `enter` again.
   - *See*: within 10 s, home shows `✓  parley  <title>  contract · not built`. The first `enter` opens the contract screen. The second `enter` opens new with the focus on `with` and `khan` selected: `«khan»` is the only `«»` row. The key line starts with `↑↓ · `, and can end with `enter start on contract · esc back`. The work items of new list only the contracts of `<project>`, each with `contract` at the end of its line.
   - *Fail when*: the contract line needs a key to come, or new lists a contract of another project.
6. Ship the contract.
   - *Do*: on new, wait until `with` lists `ship`, press `↓` until `«ship»` is the selected row, and press `enter`. Name the row to reach, not a count of keys: until `with` lists the workflows, `↓` stops at `khan`. On the map before the run, press `R`. Then open the map of the run from home, and press no key for some minutes. Then go back to home, and read it every few seconds until the run ends.
   - *See*: with `ship` selected, the key line says `enter map of ship on contract`. `enter` opens the map before the run, and `R` starts the run. Home shows the line of the run, `◉  ship` and the title of the contract as its work item, not a path or `{`. The contract line `contract · not built` goes at the first read of the runs that has the run. `○  ship  …  starting…` can show first, also beside the contract line, but the step does not require it. `$XDG_STATE_HOME/orda/items/<slug>.md` is a symbolic link to `$XDG_STATE_HOME/parley/<slug>.json`. The place of the run is its status chain, such as `round 1/3: review`, and it never shows a bare `running` after the first step. The boxes of the map change with no key, and a box at work shows a duration that grows.
   - *Fail when*: the run does not start, its line shows a path or `{` as its work item, the contract line stays after the run line has its steps, or the map or home needs a key to change.
7. Read the ended ship.
   - *Do*: when the run ended, look at home and new. Open the map, then the judge agent and the implement agent, and scroll with `↑` and `↓`.
   - *See*: home shows the line of the run, `✓  ship`, the title of the contract and `judge … · not on main  <age>`. The map of the run has the title of the contract on its top line. Home has no line of the contract, and the work items of new do not list it. The key line of an agent starts with `↑↓ scroll`. An agent view shows the whole answer, then the whole prompt, wrapped, and `↑↓` scrolls to their ends. A JSON answer shows as fields. A wrapped list item goes on at the column after its `- `.
   - *Fail when*: the contract shows on home or in new, a title of the run is a path or `{`, a text is cut, or the scroll stops before the end.
8. Validate a rule.
   - *Do*: go back to home with `esc`. Press `n`, type a work item that asks khan to propose one named rule with the `rule` tool and stop, press `↓` until `«khan»` is the selected row, read the screen, and press `enter`. Wait for the `?  rule` line on home, put the cursor on it, read the key line, and press `enter`. Read the list and its key line, press `y`, and read the list again. Press `esc`, and read home. Then press `n`, type a work item that asks khan to quote the `project_rules` section of its system prompt, press `↓` until `«khan»` is the selected row, read the screen, and press `enter`. Open the agent view of this khan when it answered.
   - *See*: on new, for both khans, the first `↓` from the typed text moves the focus to `with`, and the next `↓` selects `khan`: `«khan»` is the only `«»` row, no work item has `▸`, and the key line is `↑↓ · tab · enter start on text · esc back`. Home shows `?  rule  <name> · <value>`, with an age, and counts it in `needs you`. Its key line is `enter rules · n new · P page · tab library · q quit`. `enter` opens the rules screen, with `rules` on the top line, the open rules first, the `«»` background on the line of that rule, and the key line `y validate · x retire · t edit · d delete · enter source · c new · esc back`, with no `enter source` when the rule has no source. After `y`, the rule has the mark `✓` and comes after the open rules, with the `«»` background still on it. `esc` goes back to home, where the line of the rule is gone, and `needs you` counts one less. The answer of the second khan has the rule.
   - *Fail when*: a `↓` from the typed text selects a work item, the rule is not on home, `y` on the rules screen does not decide it, the second agent does not have the rule, `y` or `x` on the line of the rule on home sends anything, or `esc` goes to the page in place of home.
9. Bring the host back while a ship works.
   - *Do*: while the ship of step 6 works, or a second small ship, find the process that listens at `$XDG_STATE_HOME/harness/<project>/host.sock`, and end it with `kill -9`.
   - *See*: within about 5 s, home shows `?  host  no host: start an agent with n` as its first line, and the line of the run stays.
   - *Do*: on home, open the map of the run of the ship with `enter`, and press `R`. Only when the key line then shows an error, in a shell in `<repo>` that sources the environment file, run `workflows list --json` and take the ID of the run of the ship, and in the same kind of shell, run `workflows resume <run-id> --background`, with a timeout. Then press `esc` to go back to home, read home every few seconds, and press no key.
   - *See*: the key line of the map ends with `R resume`. On home, the line `no host: start an agent with n` goes away. The place of the run changes with no key. The run ends with `✓  ship`, its work item and `judge … · not on main  <age>`.
   - *Fail when*: `R` shows an error or the map has no `R resume` (report the error, then resume from the shell), the resume fails, the run does not go on, home needs a key to follow it, or the run ends with `✗` (failed, orphaned or aborted).
10. Check the small things.
   - *Do*: run `orda --help`, `orda -h` and `orda -x`, and read their output and exit codes. Resize to 50 columns, open a map and a level of a map before a run, and press `↓` and `↑` on each. Press `esc` until home shows, press `n`, read new, and press `esc`. Resize to 100 columns, press `n`, and read new. With the typed line empty, press `↓` until the focus leaves the work items, then `↑`. Open the library with `tab`, press `/` and one letter, then `esc` twice. Last, press `Ctrl-C` in a view. It ends Orda, so it is the last act of the path.
   - *See*: `--help` and `-h` print the usage on stdout, and exit 0. `-x` prints `Unknown option: -x` and the usage on stderr, and exits 2. At 50 columns, the map and the map before a run are lists, and `↓` and `↑` move line by line. After `↓` to the last line of the list, the first `↑` selects the line before. New that `n` opens has the typed line selected and `▸` on `parley`. Its key line is `type, or ↑↓ · tab · enter start · esc back` at 100 columns, and `tab · enter start · esc back` at 50 columns. A map before a run goes back to new with its row of `with` still selected, so read these key lines only on new that `n` opens. At 100 columns, each `↓` from the typed line selects the next work item: its row is the only `«»` row, and `parley` keeps `▸`. The `↓` after the last work item moves the focus to `with`: the row of `parley`, `« parley  the questions first … »`, is the only `«»` row, the last work item has `▸`, and the key line starts with `↑↓ · `. When new lists no work item, the first `↓` does this, and no row has `▸`. Then `↑` selects the last work item, or the typed line when new lists none, and the key line starts with `type, or ↑↓ · ` again. At 50 columns, the description of `thermoloop` lines up with the other descriptions of `with`. The library shows each run at its local time, `MM-DD HH:MM`. The first `esc` clears the filter and keeps the library, and the second `esc` goes to home. `Ctrl-C` gives `ended 0`.
   - *Fail when*: the library time is not local, or Orda crashes or hangs on a key.

## Start a drive

Start a drive from the main checkout of Orda:

```
workflows drive [--repo <worktree>] [--harness <checkout>] [--workflows <checkout>] [--contract <file>] [--budget 30]
```

`.workflows/scripts/drive.js` builds Orda in release mode from `--repo` (default: the checkout of the start), and builds each checkout of `--harness` and `--workflows`. Without one of these checkouts, the command on `PATH` is used. `--repo` is a plain argument, not `meta.repo`: the run does not change to the checkout of `--repo`. So the script, the tester prompt, this path and `tools/term.py` always come from the checkout where the command starts. The drive starts `orda qa` in `tools/term.py` at 120x34, then one tester session does the path. With `--contract`, the same session then tries the drive contract. The tester has `--budget` minutes. The drive passes only when each step passes. The findings do not change the status. The tester answers in a fixed form: its sections, and one line for each step of the path. The drive refuses an answer in another form, and fails with the line `the answer of the tester does not follow the form: <why>`. It keeps each answer in `answer-<turn>.md` of the state folder. The result field `answers` and the report name the answer files that the end of the drive keeps. A failure of the contract turn does not change the steps: the report gives it as a finding.

## Environment

The environment file `env.sh` is for the programs under test: Orda, the harness host and its sessions. The tester session keeps the Pi of the user. With or without `--harness` and `--workflows`, the file isolates them from the installed stack of the user:

- `PI_CODING_AGENT_DIR` is the folder `pi-agent/` of the state folder, which `tools/pi-agent.sh` makes. Its `settings.json` is the settings of the user with no packages, so Pi and the host load no installed harness or workflows package.
- `XDG_CONFIG_HOME` holds the drive's `entries.json`, with the entry of the `--workflows` checkout when there is one, and `XDG_STATE_HOME` the drive's state.
- `PATH` starts with the wrappers of `bin/`.

The drive still takes from the user, as links and never as copies: the credentials `auth.json`, the models (`models.json`, `models-store.json`), the Pi extensions (`extensions/`, which give providers such as `claude-pool`), and the Git config. A link to a file that the user does not have stays, and the drive does not fail on it. The drive prints no credential to the report, the logs or the answers.

## Stack check

Before it starts Orda, the drive checks the stack. In a shell that sources `env.sh`, it starts the host of `qa` with `harness --project qa tree`. Then `tools/stack-check.mjs` asks that host for the version of its `workflows.run` task, with a `start` of the version -1 that creates no task, and compares it with the version of the workflows of the drive: the `--workflows` checkout, or the package of the `workflows` command on `PATH`. When the check fails, the drive ends in seconds, with no tester, and with the line `the stack check failed: <first line>`, such as `the stack check failed: This host has version 22 of workflows.run, not 23`. The report then gives the lines of `check.log`. Because the host already runs, home has no line `no host: start an agent with n` once Orda is connected.

## Cost

A drive costs up to the budget of the tester, plus the real parley and ship that the path starts. All of them run on Sonnet.

## State folder

`tools/drive-folder.sh` makes and removes the folders of a drive. The state of a drive is in `S`, the folder `drive` of the folder of the run: `${XDG_STATE_HOME:-~/.local/state}/workflows/runs/<run>/drive`. `workflows sweep` keeps it. `S` holds the environment file `env.sh`, the wrappers and the fake `open` in `bin/`, the Pi agent folder `pi-agent/`, the `config/` and `state/` folders of the project `qa`, the log of the stack check `check.log`, its repository `repo/`, the log of the fake `open`, the answers of the tester `answer-<turn>.md`, and the build logs.

A socket path has at most 104 bytes on macOS, and `S` can be long. So the sockets go through `T`, `/tmp/drive-<run>`: it holds the socket of `term.py`, and `T/state` is a link to `S/state`. `T/state` is the `XDG_STATE_HOME` of the programs under test, so the socket of the harness host is also short.

At the end, the drive stops each process that runs in `S` or in `T`. It always removes `T`. When the drive passes, it keeps only the answers of the tester in `S`. When the drive fails, it keeps all of `S`. The result field `answers` and the `answer <file>` lines of the report name the answer files that are left.

## Limits

- The project agent, and a spawn with no model, use the Pi settings of the user, with no packages.
- The drive does not reach the Pi tools and widgets, the Pi gate, or the commands that Orda does not call.
- With both `--harness` and `--workflows`, a host that workflows starts uses the harness in the `node_modules` of the workflows checkout.
- With `--harness` and no `--workflows`, the resume of step 9, by `R` or by the shell, starts the host with the harness in the `workflows` package on `PATH`, not with the `harness` under test. So the host of step 9 does not run the harness under test.
- The drive needs `cargo`, `npm`, `node`, `uv` and `lsof` on the `PATH` of the host.

## Proof

The drive is proved before its branch lands. The chief of staff runs the drive on `origin/main`, and step 5 must pass. Then the chief of staff runs it on a throwaway checkout with `17c74f1` reverted, and step 5 must fail. The branch lands only after both. The proof runs again at each change of the model of the tester.
