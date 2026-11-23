use std::fs;
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;
use orda::env::Env;
use orda::model::View;
use orda::model::agent::Note;
use orda::model::new::{Row, With};
use orda::model::read::Read;
use ratatui::crossterm::event::{Event, KeyCode};
use serde_json::{Value, json};

use crate::chain::node_check;
use crate::support::{
    BAD, Host, Sandbox, bad_fixtures, copy, fake_projects, fixture, fixtures_from, press, presses,
    replace, screen, screen_of, store_event, wait_until,
};

/// The typed work item.
const TYPED: &str = "Decide the levels and shades of the map";

/// The run of the outcome line of the fake `workflows`.
const RUN: &str = "20261111T120000-0a1b2c3d";

/// The fixtures of `new` with the loop of the review of `ship` as one agent step, as the design draws it.
pub fn ship_fixtures(sandbox: &Sandbox) -> PathBuf {
    let fixtures = copy(sandbox, "new");
    replace(
        &fixtures.join("outline.json"),
        r#"{"kind":"loop","label":"review, in rounds","steps":[{"kind":"agent","role":"reviewer","label":"review"},{"kind":"run","workflow":"implement","label":"fix"}]}"#,
        r#"{"kind":"agent","role":"reviewer","label":"review"}"#,
    );
    fixtures
}

/// The tables of the models of the roles: every role in the user table, and the reviewer in the saved folder, which
/// the temporary folder copies.
pub fn write_tables(sandbox: &Sandbox) {
    let user = sandbox.config.join("workflows");
    let saved = sandbox.state.join("orda").join(".workflows");
    fs::create_dir_all(&user).unwrap();
    fs::create_dir_all(&saved).unwrap();
    fs::write(
        user.join("agents.json"),
        json!({
            "*": { "model": "anthropic/opus-5-5", "thinking": "high" },
            "reviewer": { "model": "anthropic/opus-5-5" }
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        saved.join("agents.json"),
        json!({ "reviewer": { "model": "openai/fable-5-2", "thinking": "xhigh" } }).to_string(),
    )
    .unwrap();
}

/// The recorded scripts of the package, in the saved folder, which the temporary folder copies, so that the editor
/// opens them.
pub fn write_scripts(sandbox: &Sandbox) {
    let scripts = sandbox
        .state
        .join("orda")
        .join(".workflows")
        .join("scripts");
    fs::create_dir_all(&scripts).unwrap();

    for entry in fs::read_dir(fixture("scripts")).unwrap() {
        let path = entry.unwrap().path();
        fs::copy(&path, scripts.join(path.file_name().unwrap())).unwrap();
    }
}

/// Presses `+`, selects `workflow` in the list of the workflows of `outline`, and presses `enter`.
pub fn add(app: &mut App, workflow: &str) {
    press(app, KeyCode::Char('+'));
    let View::Preview(preview) = app.model().view() else {
        panic!("{:?}", app.model().view())
    };
    let Read::Ready(chain) = &preview.state else {
        panic!("{:?}", preview.state)
    };
    let index = chain
        .plan
        .scripts
        .iter()
        .position(|script| script.workflow() == workflow)
        .unwrap();
    presses(app, &vec![KeyCode::Down; index]);
    press(app, KeyCode::Enter);
}

/// The app of `start`, with the fake host that it watches, whose store has the contract.
pub struct Started {
    pub host: Host,
    app: App,
}

impl Deref for Started {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl DerefMut for Started {
    fn deref_mut(&mut self) -> &mut App {
        &mut self.app
    }
}

/// The app on the project `orda`, with a host whose store has the contract `orda-agents-a-todo-and-a-view` of the
/// fixtures of `preview`, and the fake `workflows` of `fixtures`, on the new screen once its workflows and its contract
/// came.
pub fn start(sandbox: &Sandbox, fixtures: &Path) -> Started {
    start_with(sandbox, fixtures, |env| env)
}

/// The app of `start`, with the environment that `change` gives.
pub fn start_with(sandbox: &Sandbox, fixtures: &Path, change: impl FnOnce(Env) -> Env) -> Started {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let host = Host::serve(sandbox, "orda", &with_contract_item(sandbox));
    let mut app = App::start(change(sandbox.fake(&repo, fixtures)), None).unwrap();
    wait_until(&mut app, "the contract and its work item", |model| {
        model.parleys().iter().any(|parley| parley.contract) && !model.store_items().is_empty()
    });
    open_new(&mut app);

    Started { host, app }
}

/// The ID of the work item of the contract `orda-agents-a-todo-and-a-view`.
pub const CONTRACT_ITEM: u64 = 4;

/// The fixtures of `preview`, whose store also has the work item of its contract, ready.
fn with_contract_item(sandbox: &Sandbox) -> PathBuf {
    let fixtures = fixtures_from(sandbox, "preview");
    let path = fixtures.join("watch-project.jsonl");
    let mut store: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    store["value"]["items"] = json!([{
        "id": CONTRACT_ITEM, "title": "orda: agents, a todo and a view", "state": "open", "stage": "ready",
        "needsYou": false, "at": 1, "by": "cli",
        "edges": [{
            "from": "parley:orda-agents-a-todo-and-a-view", "kind": "shapes", "to": format!("item:{CONTRACT_ITEM}"),
            "at": 1, "by": "cli"
        }]
    }]);
    fs::write(&path, format!("{store}\n")).unwrap();

    fixtures
}

/// Presses `n`, and waits for the workflows of the new screen.
pub fn open_new(app: &mut App) {
    press(app, KeyCode::Char('n'));
    wait_until(
        app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() >= 7),
    );
}

/// Types `text`.
pub fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

/// Selects the row of `with` that `downs` presses of `↓` reach, presses `enter`, and waits for the read of the map.
pub fn pick(app: &mut App, downs: usize) {
    press(app, KeyCode::Tab);
    for _ in 0..downs {
        press(app, KeyCode::Down);
    }
    press(app, KeyCode::Enter);
    wait_until(
        app,
        "the map",
        |model| matches!(model.view(), View::Preview(preview) if preview.state != Read::Reading),
    );
    assert!(
        matches!(app.model().view(), View::Preview(preview) if matches!(preview.state, Read::Ready(_))),
        "{:?}",
        app.model().view()
    );
}

/// The arguments of the start of the fake `workflows`, once it came.
pub fn start_args(sandbox: &Sandbox, app: &mut App) -> Vec<String> {
    wait_until(app, "home", |model| *model.view() == View::Home);
    fs::read_to_string(sandbox.home.join("start.args"))
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
}

/// The stdin of the start of the fake `workflows`, the work item, once it came.
pub fn start_stdin(sandbox: &Sandbox) -> String {
    fs::read_to_string(sandbox.home.join("start.stdin")).unwrap()
}

/// The folders in the temporary directory.
fn folders(sandbox: &Sandbox) -> usize {
    fs::read_dir(&sandbox.temp).unwrap().count()
}

#[test]
fn the_with_list_has_the_workflows_of_outline_and_the_arrows_pick_one_of_the_others() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    let View::New(view) = app.model().view() else {
        unreachable!()
    };
    let one = |with: With, about: &'static str| Row::One { with, about };
    let workflow = |name: &str| With::Workflow(name.to_owned());
    assert_eq!(
        view.rows(),
        [
            one(With::Parley, "the questions first"),
            one(With::Khan, "it picks the workflows, and it lands"),
            one(
                workflow("campaign"),
                "split it into items, and ship each one"
            ),
            one(workflow("ship"), "one item, onto a new branch"),
            one(
                workflow("thermoloop"),
                "review a change, and fix it in rounds"
            ),
            one(With::Custom, "an empty map"),
            Row::Others(
                ["fix", "implement", "judge", "optimize", "rpi"]
                    .map(String::from)
                    .to_vec()
            ),
        ]
    );

    presses(
        &mut app,
        &[KeyCode::Tab, KeyCode::Down, KeyCode::Down, KeyCode::Down],
    );
    let rows = screen_of(&app, 40, 16);
    assert_eq!(rows[7].trim_end(), "  parley      the questions first");
    assert_eq!(
        rows[9].trim_end(),
        "  campaign    split it into items, and…"
    );
    assert_eq!(rows[12].trim_end(), "  custom      an empty map");
    assert_eq!(
        rows[13].trim_end(),
        "  fix · implement · judge · optimize · …"
    );

    // ↓ onto the row of the others picks its first workflow, → and ← pick another one, and stop at the ends.
    presses(&mut app, &[KeyCode::Down; 4]);
    let picked = |app: &App| match app.model().view() {
        View::New(view) => view.with.clone(),
        view => panic!("{view:?}"),
    };
    assert_eq!(picked(&app), workflow("fix"));
    presses(&mut app, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);
    assert_eq!(picked(&app), workflow("optimize"));
    presses(&mut app, &[KeyCode::Right, KeyCode::Right]);
    assert_eq!(picked(&app), workflow("rpi"));
    presses(&mut app, &[KeyCode::Up, KeyCode::Left]);
    assert_eq!(picked(&app), With::Custom);
}

#[test]
fn the_chain_map_before_the_run_at_100_columns() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    press(&mut app, KeyCode::Down);
    pick(&mut app, 2);
    press(&mut app, KeyCode::Esc);
    add(&mut app, "thermoloop");

    // The design has another repository and the rounds, which a later item adds.
    let mut rows = screen("Chain map before the run (100 columns)");
    let title = " new  orda: agents, a todo and a view";
    rows[0] = format!(
        "{title}{:>width$} ",
        "~/orda",
        width = 99 - title.chars().count()
    );

    assert_eq!(screen_of(&app, 100, 8), rows);
}

#[test]
fn the_ship_map_before_the_run_at_100_columns_has_the_models_of_both_tables() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    // The saved reviewer has no field, so the folder gives the model of the design only after `m`.
    fs::write(
        sandbox.state.join("orda/.workflows/agents.json"),
        json!({ "reviewer": {} }).to_string(),
    )
    .unwrap();
    let fixtures = ship_fixtures(&sandbox);
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 2);

    // The map opens in campaign, its one workflow. Down into its loop of ship.
    presses(&mut app, &[KeyCode::Right, KeyCode::Enter]);
    presses(&mut app, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);

    // `m` on the review sets the model of the reviewer, which marks the map as changed.
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(
        screen_of(&app, 100, 10)[9].trim_end(),
        " reviewer  anthropic/opus-5-5:high"
    );
    presses(&mut app, &[KeyCode::Backspace; 23]);
    type_text(&mut app, "openai/fable-5-2:xhigh");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        screen_of(&app, 100, 10),
        screen("Ship map before the run (100 columns)")
    );

    // The saved folder is in the folder where outline ran.
    let files = fs::read_to_string(sandbox.home.join("outline.files")).unwrap();
    assert!(files.starts_with(".workflows/agents.json\n"), "{files}");
    assert!(files.contains(r#"{"reviewer":{}}"#), "{files}");
}

#[test]
fn the_map_before_the_run_at_40_and_160_columns() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let fixtures = ship_fixtures(&sandbox);
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 3);

    // The chain has one box, ship, so the map opens on the 5 steps of ship.
    for width in [40, 100, 160] {
        assert_eq!(
            screen_of(&app, width, 10),
            screen(&format!(
                "Map before the run of one workflow ({width} columns)"
            ))
        );
    }

    // esc goes up to the chain, on the box of ship.
    press(&mut app, KeyCode::Esc);
    assert_eq!(chain_of(&app), (vec!["ship".to_owned()], 0));
    let rows = screen_of(&app, 40, 5);
    assert_eq!(
        rows,
        [
            "new  Decide the levels and shades of th…",
            "",
            "ship research ─ plan ─ implement ─ revi…",
            "",
            "+ add · - remove · R run · s save",
        ]
        .map(|row| format!("{row:40}"))
    );

    press(&mut app, KeyCode::Enter);
    presses(&mut app, &[KeyCode::Right, KeyCode::Right]);
    let rows = screen_of(&app, 40, 10);
    assert_eq!(
        rows,
        [
            "new › ship",
            "",
            "research                      researcher",
            "plan                             planner",
            "implement                    implementer",
            "review                          reviewer",
            "judge                              judge",
            "",
            "",
            "m model · p prompt · e editor · s save",
        ]
        .map(|row| format!("{row:40}"))
    );

    let rows = screen_of(&app, 160, 10);
    let top = |left: &str, right: &str| -> String {
        format!(
            " {left}{right:>width$} ",
            width = 158 - left.chars().count()
        )
    };
    assert_eq!(rows[0], top("new › ship", ""));
    // Each box is 15 columns at 98, so 15 × 158 / 98 = 24 here.
    assert_eq!(
        rows[2],
        format!(
            "   ╭{h}╮   ╭{h}╮   ┏{t}┓   ╭{h}╮   ╭{h}╮{:25}",
            "",
            h = "─".repeat(22),
            t = "━".repeat(22)
        )
    );
    assert_eq!(
        rows[3].trim_end(),
        format!(
            "   │ research{0}│───│ plan{1}│───┃ implement{2}┃───│ review{3}│───│ judge{4}│",
            " ".repeat(13),
            " ".repeat(17),
            " ".repeat(12),
            " ".repeat(15),
            " ".repeat(16)
        )
    );
    assert_eq!(
        rows[9],
        top(
            "m model · p prompt · e editor · esc up · R run · s save",
            ""
        )
    );

    // esc goes up a level, then from the chain back to the new screen with its work item, and the folder goes.
    assert_eq!(folders(&sandbox), 1);
    presses(&mut app, &[KeyCode::Esc, KeyCode::Esc]);
    assert!(matches!(app.model().view(), View::New(view) if view.text == TYPED));
    assert_eq!(folders(&sandbox), 0);
}

/// The box of the cursor on the level of the map before a run that shows.
fn preview_cursor(app: &App) -> usize {
    let View::Preview(preview) = app.model().view() else {
        panic!("{:?}", app.model().view())
    };
    let Read::Ready(chain) = &preview.state else {
        panic!("{:?}", preview.state)
    };
    chain.cursor()
}

#[test]
fn below_60_columns_up_and_down_move_on_the_list_of_the_map_before_the_run() {
    let sandbox = Sandbox::new();
    let fixtures = ship_fixtures(&sandbox);
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 3);

    app.update(&Event::Resize(100, 20));
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(preview_cursor(&app), 0);

    app.update(&Event::Resize(50, 20));
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(preview_cursor(&app), 2);
    assert!(screen_of(&app, 50, 10)[4].starts_with("implement"));
    presses(&mut app, &[KeyCode::Down; 5]);
    assert_eq!(preview_cursor(&app), 4);
    presses(&mut app, &[KeyCode::Up]);
    assert_eq!(preview_cursor(&app), 3);
}

#[test]
fn r_runs_ship_with_the_repository_and_the_positional_work_item_in_the_folder() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));

    let repo = sandbox.home.join("orda").display().to_string();
    assert_eq!(
        start_args(&sandbox, &mut app),
        [
            "ship",
            "--background",
            "--json",
            "--serves",
            "item:7",
            "--repo",
            &repo
        ]
    );
    assert_eq!(start_stdin(&sandbox), TYPED);
    // The typed text went into the store first, and the run serves its work item.
    let added: Vec<Value> = app
        .host
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "item")
        .collect();
    assert_eq!(
        added,
        [json!({ "type": "item", "action": "add", "caller": "orda", "title": TYPED })]
    );
    assert!(
        !sandbox.log().iter().any(|line| line.contains("--help")),
        "{:?}",
        sandbox.log()
    );

    // It ran in the temporary folder, with the project, and the folder had the saved folder.
    let log = sandbox.log();
    let line = log
        .iter()
        .find(|line| line.contains(" ship --background"))
        .unwrap();
    assert!(
        line.starts_with(&format!("{}/orda-", sandbox.temp.display())),
        "{line}"
    );
    assert!(line.contains(" orda "), "{line}");
    let files = fs::read_to_string(sandbox.home.join("start.files")).unwrap();
    assert!(files.contains("fable-5-2"), "{files}");

    // The run is on home, and the folder went.
    assert_eq!(folders(&sandbox), 0);
}

#[test]
fn r_gives_a_title_with_spaces_that_ends_in_md_on_stdin_and_in_no_argument() {
    let title = "Add a line second to SECOND.md";
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, title);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));

    let args = start_args(&sandbox, &mut app);
    assert_eq!(app.model().starts()[0].run.as_deref(), Some(RUN));
    assert_eq!(start_stdin(&sandbox), title);
    assert!(
        !args.iter().any(|arg| arg.contains("SECOND.md")),
        "{args:?}"
    );
    assert!(args.contains(&"item:7".to_owned()), "{args:?}");
}

#[test]
fn r_runs_the_chain_of_custom_on_the_item_of_a_contract_with_its_id_and_the_text_of_parley_show() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("harness.out"),
        "# orda: agents, a todo and a view\n",
    )
    .unwrap();
    let mut app = start_with(&sandbox, &fixture("new"), fake_projects);
    press(&mut app, KeyCode::Down);
    pick(&mut app, 5);
    add(&mut app, "ship");
    add(&mut app, "thermoloop");
    press(&mut app, KeyCode::Char('R'));

    let repo = sandbox.home.join("orda").display().to_string();
    assert_eq!(
        start_args(&sandbox, &mut app),
        [
            "chain",
            "--background",
            "--json",
            "--serves",
            &format!("item:{CONTRACT_ITEM}"),
            "--repo",
            &repo
        ]
    );
    assert_eq!(start_stdin(&sandbox), "# orda: agents, a todo and a view");
    assert!(
        !sandbox.log().iter().any(|line| line.contains("--help")),
        "{:?}",
        sandbox.log()
    );
}

#[test]
fn a_run_that_did_not_start_shows_its_error_and_the_map_stays() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("start.json"),
        json!({ "runId": RUN, "state": "failed", "error": "No such branch" }).to_string(),
    )
    .unwrap();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("No such branch".to_owned()))
    );
    assert!(matches!(app.model().view(), View::Preview(_)));
    assert!(app.model().starts().is_empty());

    // An outcome with no error names the run and its state.
    fs::write(
        sandbox.home.join("start.json"),
        json!({ "runId": RUN, "state": "aborted" }).to_string(),
    )
    .unwrap();
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(format!("The run {RUN} is aborted")))
    );
}

#[test]
fn a_typed_work_item_that_the_store_does_not_take_runs_nothing() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    fs::write(
        sandbox.dir("fixtures-host").join("item-add.jsonl"),
        format!(
            "{}\n",
            json!({ "ok": false, "error": "The store is locked" })
        ),
    )
    .unwrap();
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("The store is locked".to_owned()))
    );
    assert!(matches!(app.model().view(), View::Preview(_)));
    assert!(!fs::exists(sandbox.home.join("start.args")).unwrap());
}

/// The `item set` requests that the host got.
fn item_sets(app: &Started) -> Vec<Value> {
    app.host
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "item" && request["action"] == "set")
        .collect()
}

#[test]
fn a_start_that_fails_drops_the_typed_work_item() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    fs::write(sandbox.home.join("workflows.fail"), "No such workflow\n").unwrap();
    press(&mut app, KeyCode::Char('R'));

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("No such workflow".to_owned()))
    );
    assert_eq!(
        item_sets(&app),
        [json!({ "type": "item", "action": "set", "caller": "orda", "id": 7, "state": "dropped" })]
    );
}

#[test]
fn a_run_that_did_not_start_drops_the_typed_work_item_and_a_drop_that_fails_shows_after_the_error()
{
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("start.json"),
        json!({ "runId": RUN, "state": "failed", "error": "No such branch" }).to_string(),
    )
    .unwrap();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        item_sets(&app),
        [json!({ "type": "item", "action": "set", "caller": "orda", "id": 7, "state": "dropped" })]
    );

    // A drop that fails adds its error after the error of the start.
    fs::write(
        sandbox.dir("fixtures-host").join("item-set.jsonl"),
        format!(
            "{}\n",
            json!({ "ok": false, "error": "The store is locked" })
        ),
    )
    .unwrap();
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the joined error", |model| {
        model.note() != Some(&Note::Failed("No such branch".to_owned())) && model.note().is_some()
    });
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(
            "No such branch; The store is locked".to_owned()
        ))
    );
}

#[test]
fn r_does_not_run_a_workflow_with_no_work_item_argument_nor_in_main() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Tab);
    presses(&mut app, &[KeyCode::Down; 6]);
    presses(&mut app, &[KeyCode::Right; 3]);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the map",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Ready(_))),
    );
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("optimize takes no work item".to_owned()))
    );

    // In main, R does not run, and the top line has no repository.
    let sandbox = Sandbox::new();
    let mut app = App::start(sandbox.fake(&sandbox.home, &fixture("new")), None).unwrap();
    open_new(&mut app);
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("select a host".to_owned()))
    );
    assert_eq!(screen_of(&app, 100, 8)[0].trim_end(), " new › ship");
    assert_eq!(screen_of(&app, 100, 8)[7].trim_end(), " select a host");
    assert!(!fs::exists(sandbox.home.join("start.args")).unwrap());
}

#[test]
fn a_map_that_does_not_read_shows_its_error_and_removes_its_folder() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "new");
    let mut app = start(&sandbox, &fixtures);
    let error = "ship: meta.outline/0/kind must be agent, run or loop";
    let outline = fixtures.join("outline.json");
    let mut entries: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(&outline).unwrap()).unwrap();
    for entry in &mut entries {
        if entry["workflow"] == "ship" {
            *entry = json!({ "workflow": "ship", "error": error });
        }
    }
    fs::write(&outline, Value::from(entries).to_string()).unwrap();
    press(&mut app, KeyCode::Tab);
    presses(&mut app, &[KeyCode::Down; 3]);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the error",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Failed(_))),
    );

    assert_eq!(app.model().alert(), Some(error));
    assert_eq!(folders(&sandbox), 0);

    // A workflow that `outline` no longer gives does not read either.
    fs::write(&outline, "[]").unwrap();
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the error",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Failed(_))),
    );
    assert_eq!(app.model().alert(), Some("ship: not in workflows outline"));
    assert_eq!(folders(&sandbox), 0);
}

/// The temporary folder of the map that shows.
pub fn folder(sandbox: &Sandbox) -> PathBuf {
    let mut folders: Vec<PathBuf> = fs::read_dir(&sandbox.temp)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(folders.len(), 1, "{folders:?}");
    folders.remove(0)
}

/// The note of the key line.
fn hint(app: &App) -> Option<&Note> {
    app.model().note()
}

#[test]
fn custom_opens_an_empty_chain_that_plus_and_minus_change_and_r_runs_its_script() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    pick(&mut app, 5);

    // An empty chain is a lone `+` from 60 columns, and has no repository.
    let rows = screen_of(&app, 100, 8);
    assert_eq!(
        rows[0].trim_end(),
        " new  Decide the levels and shades of the map"
    );
    assert_eq!(rows[3].trim_end(), "   +");
    assert_eq!(
        rows[7].trim_end(),
        " + add · - remove · enter down · R run · s save"
    );
    assert_eq!(screen_of(&app, 40, 8)[3].trim_end(), "");
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(
        hint(&app),
        Some(&Note::Hint("add a workflow with +".to_owned()))
    );

    // `+` lists the workflows of outline, with their steps.
    press(&mut app, KeyCode::Char('+'));
    let rows = screen_of(&app, 40, 12);
    assert_eq!(rows[2], "campaign split ─ each item: ship ─ judge");
    assert_eq!(rows[3], "fix                          fix ─ judge");
    assert_eq!(rows[11].trim_end(), "↑↓ select · enter add · esc back");

    // A workflow with no work item is not added, and the list stays open; esc closes it.
    press(&mut app, KeyCode::Esc);
    add(&mut app, "optimize");
    assert_eq!(
        hint(&app),
        Some(&Note::Hint("optimize takes no work item".to_owned()))
    );
    assert_eq!(
        screen_of(&app, 40, 12)[11].trim_end(),
        "optimize takes no work item"
    );
    assert_eq!(
        screen_of(&app, 40, 12)[6].trim_end(),
        "optimize each item: baseline ─ inv ─ do…"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        screen_of(&app, 40, 12)[11].trim_end(),
        "+ add · - remove · R run · s save"
    );

    // One workflow runs itself, so the folder has no chain.js, and its meta gives the repository.
    add(&mut app, "ship");
    let chain = folder(&sandbox).join(".workflows/scripts/chain.js");
    assert!(!fs::exists(&chain).unwrap());
    assert!(screen_of(&app, 100, 8)[0].ends_with("~/orda "));

    // Two workflows run as chain.js, and `-` removes the last workflow.
    add(&mut app, "thermoloop");
    let script = r#"export const meta = {
  args: { item: { type: "text", positional: true } },
  worktree: true,
}

log("chain [\"ship\",\"thermoloop\"]")

const { item, start } = args

const step1 = await run("ship", { item, start })
if (step1.status !== "shipped") return step1

const step2 = await run("thermoloop", { item, start })
return { ...step2, subject: subjectOf(item) }
"#;
    assert_eq!(fs::read_to_string(&chain).unwrap(), script);
    press(&mut app, KeyCode::Char('-'));
    assert!(!fs::exists(&chain).unwrap());
    let rows = screen_of(&app, 100, 8);
    assert!(rows[3].starts_with("   ┃ ship "), "{rows:#?}");
    assert!(rows[3].trim_end().ends_with("┃───+"), "{rows:#?}");

    add(&mut app, "thermoloop");
    press(&mut app, KeyCode::Char('R'));
    let repo = sandbox.home.join("orda").display().to_string();
    assert_eq!(
        start_args(&sandbox, &mut app),
        [
            "chain",
            "--background",
            "--json",
            "--serves",
            "item:7",
            "--repo",
            &repo
        ]
    );
    assert_eq!(start_stdin(&sandbox), TYPED);
    let files = fs::read_to_string(sandbox.home.join("start.files")).unwrap();
    assert!(
        files.contains(&format!(".workflows/scripts/chain.js\n{script}")),
        "{files}"
    );
    node_check(script, &sandbox.temp);
}

#[test]
fn a_script_with_a_bad_meta_shows_its_error_in_the_plus_list_and_enter_shows_it_on_the_key_line() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &bad_fixtures(&sandbox));
    type_text(&mut app, TYPED);
    pick(&mut app, 5);

    press(&mut app, KeyCode::Char('+'));
    let rows = screen_of(&app, 100, 14);
    assert_eq!(rows[10].trim_end(), format!(" bad{BAD:>95}"));

    // `enter` on it adds nothing, shows its error, and the list stays open.
    press(&mut app, KeyCode::Esc);
    add(&mut app, "bad");
    assert_eq!(hint(&app), Some(&Note::Failed(BAD.to_owned())));
    let View::Preview(preview) = app.model().view() else {
        panic!("{:?}", app.model().view())
    };
    let Read::Ready(chain) = &preview.state else {
        panic!("{:?}", preview.state)
    };
    assert_eq!(chain.adding(), Some(8));
    assert!(chain.level().is_empty());
}

#[test]
fn a_chain_needs_every_workflow_to_take_one_work_item() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Tab);
    presses(&mut app, &[KeyCode::Down; 6]);
    presses(&mut app, &[KeyCode::Right; 3]);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the map",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Ready(_))),
    );

    press(&mut app, KeyCode::Esc);
    add(&mut app, "campaign");
    assert_eq!(
        hint(&app),
        Some(&Note::Hint("optimize takes no work item".to_owned()))
    );

    // `-` on optimize leaves campaign, which runs itself with the usage of its meta.
    presses(&mut app, &[KeyCode::Esc, KeyCode::Char('-')]);
    add(&mut app, "campaign");
    press(&mut app, KeyCode::Char('R'));
    let repo = sandbox.home.join("orda").display().to_string();
    assert_eq!(
        start_args(&sandbox, &mut app),
        [
            "campaign",
            "--background",
            "--json",
            "--serves",
            "item:7",
            "--repo",
            &repo
        ]
    );
    assert_eq!(start_stdin(&sandbox), TYPED);
}

/// The workflows of the chain, and the box of the cursor.
fn chain_of(app: &App) -> (Vec<String>, usize) {
    let View::Preview(preview) = app.model().view() else {
        panic!("{:?}", app.model().view())
    };
    let Read::Ready(chain) = &preview.state else {
        panic!("{:?}", preview.state)
    };
    let labels = chain.level().into_iter().map(|node| node.label).collect();

    (labels, chain.cursor())
}

#[test]
fn plus_adds_after_the_box_of_the_cursor_and_minus_removes_the_last_workflow() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    pick(&mut app, 5);

    add(&mut app, "ship");
    add(&mut app, "thermoloop");
    press(&mut app, KeyCode::Left);
    add(&mut app, "campaign");
    assert_eq!(
        chain_of(&app),
        (
            ["ship", "campaign", "thermoloop"]
                .map(String::from)
                .to_vec(),
            1
        )
    );
    let script = fs::read_to_string(folder(&sandbox).join(".workflows/scripts/chain.js")).unwrap();
    let ship = script.find(r#"run("ship""#).unwrap();
    let campaign = script.find(r#"run("campaign""#).unwrap();
    let thermoloop = script.find(r#"run("thermoloop""#).unwrap();
    assert!(ship < campaign && campaign < thermoloop, "{script}");
    node_check(&script, &sandbox.temp);

    // On the first box, `-` keeps it and removes the last workflow.
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('-'));
    assert_eq!(
        chain_of(&app),
        (["ship", "campaign"].map(String::from).to_vec(), 0)
    );

    // On the last box, the cursor goes to the new last box.
    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Char('-'));
    assert_eq!(chain_of(&app), (vec!["ship".to_owned()], 0));
}

/// The app on home after `R` started a ship on the typed work item, with the fixtures of `new` that it gives, once a
/// read after the start came, which does not have the run yet.
pub fn starting(sandbox: &Sandbox) -> (PathBuf, Started) {
    let fixtures = copy(sandbox, "new");
    let mut app = start(sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));
    assert_eq!(app.model().starts().len(), 1);
    // Home shows no contract and no work item.
    app.host.push(
        "watch-project",
        &json!({ "event": store_event(json!({ "removed": {
            "persons": [], "rules": [], "threads": [], "held": [], "parleys": [2], "asks": [], "items": [CONTRACT_ITEM]
        } })) })
        .to_string(),
    );

    let lists = |sandbox: &Sandbox| {
        sandbox
            .log()
            .iter()
            .filter(|line| line.ends_with(" list --json"))
            .count()
    };
    let before = lists(sandbox);
    wait_until(&mut app, "home and a read", |model| {
        *model.view() == View::Home
            && lists(sandbox) > before
            && !model.parleys().iter().any(|parley| parley.contract)
            && model.store_items().is_empty()
    });
    app.receive(Duration::from_millis(200));

    (fixtures, app)
}

#[test]
fn r_puts_a_starting_line_on_home_at_once_until_a_read_has_its_run() {
    let sandbox = Sandbox::new();
    let (fixtures, mut app) = starting(&sandbox);
    assert_eq!(app.model().starts()[0].run.as_deref(), Some(RUN));

    for width in [40, 100, 160] {
        let heading = format!("Home with a run that starts ({width} columns)");
        let screen = screen(&heading);
        assert_eq!(
            screen_of(&app, width, screen.len() as u16),
            screen,
            "{heading}"
        );
    }

    // enter, t and o do nothing on it.
    assert_eq!(app.model().home_cursor(), 0);
    for key in ['\n', 't', 'o'] {
        let code = if key == '\n' {
            KeyCode::Enter
        } else {
            KeyCode::Char(key)
        };
        press(&mut app, code);
        assert_eq!(*app.model().view(), View::Home);
        assert_eq!(app.model().draft(), None);
        assert_eq!(app.model().note(), None);
    }

    fs::write(
        fixtures.join("list.json"),
        json!([{ "runId": RUN, "workflow": "ship", "title": TYPED, "state": "running", "startedAt": "2026-11-11T12:00:00Z", "repository": null, "steps": ["◉ research"] }])
            .to_string(),
    )
    .unwrap();
    fs::write(
        fixtures.join(format!("show-{RUN}.json")),
        json!({ "state": "running", "steps": ["◉ research"] }).to_string(),
    )
    .unwrap();
    // While the tree is watched, the node of the run reads the runs.
    app.host.push(
        "watch-tree",
        &json!({ "event": { "nodes": [
            { "id": format!("task:wf:{RUN}#1"), "name": "wf", "kind": "run", "state": "running", "todos": [] }
        ] } })
        .to_string(),
    );
    wait_until(&mut app, "the run", |model| model.runs().len() == 1);
    assert!(app.model().starts().is_empty());
    assert_eq!(app.model().home().len(), 1);
}

#[test]
fn r_puts_no_starting_line_when_the_last_read_already_has_its_run() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "new");
    fs::write(
        fixtures.join("list.json"),
        json!([{ "runId": RUN, "workflow": "ship", "title": TYPED, "state": "running", "startedAt": "2026-11-11T12:00:00Z", "repository": null, "steps": ["◉ research"] }])
            .to_string(),
    )
    .unwrap();
    fs::write(
        fixtures.join(format!("show-{RUN}.json")),
        json!({ "state": "running", "steps": ["◉ research"] }).to_string(),
    )
    .unwrap();
    let mut app = start(&sandbox, &fixtures);
    wait_until(&mut app, "the run", |model| model.runs().len() == 1);

    type_text(&mut app, TYPED);
    pick(&mut app, 3);
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "home", |model| *model.view() == View::Home);

    assert!(app.model().starts().is_empty());
    let rows = screen_of(&app, 100, 10);
    assert!(
        rows.iter()
            .any(|row| row.trim_end().ends_with("research  2d")),
        "{rows:#?}"
    );
    assert!(
        !rows.iter().any(|row| row.contains("starting…")),
        "{rows:#?}"
    );
}

/// The names of the levels under the chain of the map before a run, and the labels of the boxes of the level that shows.
fn levels(app: &App) -> (Vec<String>, Vec<String>) {
    let View::Preview(preview) = app.model().view() else {
        panic!("{:?}", app.model().view())
    };
    let Read::Ready(chain) = &preview.state else {
        panic!("{:?}", preview.state)
    };
    let labels = chain.level().into_iter().map(|node| node.label).collect();

    (chain.path(), labels)
}

#[test]
fn a_map_before_the_run_opens_down_while_its_level_has_one_box() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "new");
    // An implement that runs itself.
    replace(
        &fixtures.join("outline.json"),
        r#"{"kind":"agent","role":"implementer","label":"implement"}"#,
        r#"{"kind":"run","workflow":"implement","label":"implement"}"#,
    );
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);

    // thermoloop has one loop, so the map opens 2 levels down, on the steps of the loop.
    pick(&mut app, 4);
    assert_eq!(
        levels(&app),
        (
            ["thermoloop", "review ─ fix, in rounds"]
                .map(String::from)
                .to_vec(),
            ["review", "fix"].map(String::from).to_vec()
        )
    );
    presses(&mut app, &[KeyCode::Esc, KeyCode::Esc]);
    assert_eq!(chain_of(&app), (vec!["thermoloop".to_owned()], 0));
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.model().view(), View::New(_)));

    // judge has one agent box, with no level under it, so the map stops on it. The new screen keeps its focus on the
    // list, on thermoloop.
    presses(
        &mut app,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Right, KeyCode::Right],
    );
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the map",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Ready(_))),
    );
    assert_eq!(
        levels(&app),
        (vec!["judge".to_owned()], vec!["judge".to_owned()])
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.model().view(), View::New(_)));

    // The map does not go down into implement again under implement, so it opens.
    presses(&mut app, &[KeyCode::Left, KeyCode::Enter]);
    wait_until(
        &mut app,
        "the map",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Ready(_))),
    );
    assert_eq!(
        levels(&app),
        (vec!["implement".to_owned()], vec!["implement".to_owned()])
    );
}
