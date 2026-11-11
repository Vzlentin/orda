use std::fs;
use std::path::{Path, PathBuf};

use orda::app::App;
use orda::model::View;
use orda::model::agent::Note;
use orda::model::new::{Row, With};
use orda::model::read::Read;
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::support::{
    Sandbox, copy, fixture, press, presses, replace, screen, screen_of, wait_until, write_parley,
};

/// The typed work item.
const TYPED: &str = "Decide the levels and shades of the map";

/// The run of the outcome line of the fake `workflows`.
const RUN: &str = "20261111T120000-0a1b2c3d";

/// The fixtures of `new` with the loop of the review of `ship` as one agent step, as the design draws it.
fn ship_fixtures(sandbox: &Sandbox) -> PathBuf {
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
fn write_tables(sandbox: &Sandbox) {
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

/// The app on the project `orda`, with the contract of the fixtures and the fake `workflows` of `fixtures`, on the new
/// screen once its workflows came.
fn start(sandbox: &Sandbox, fixtures: &Path) -> App {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
    write_parley(sandbox, "orda-agents-a-todo-and-a-view");
    let mut app = App::start(sandbox.fake(&repo, fixtures), None).unwrap();
    open_new(&mut app);

    app
}

/// Presses `n`, and waits for the workflows of the new screen.
fn open_new(app: &mut App) {
    press(app, KeyCode::Char('n'));
    wait_until(
        app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() == 6),
    );
}

/// Types `text`.
fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

/// Selects the row of `with` that `downs` presses of `↓` reach, presses `enter`, and waits for the read of the map.
fn pick(app: &mut App, downs: usize) {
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
fn start_args(sandbox: &Sandbox, app: &mut App) -> Vec<String> {
    wait_until(app, "home", |model| *model.view() == View::Home);
    fs::read_to_string(sandbox.home.join("start.args"))
        .unwrap()
        .lines()
        .map(String::from)
        .collect()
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
    assert_eq!(rows[7].trim_end(), "  parley    the questions first");
    assert_eq!(
        rows[9].trim_end(),
        "  campaign  split it into items, and sh…"
    );
    assert_eq!(
        rows[12].trim_end(),
        "  fix · implement · judge · optimize · …"
    );

    // ↓ onto the row of the others picks its first workflow, → and ← pick another one, and stop at the ends.
    presses(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Down]);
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
    assert_eq!(picked(&app), workflow("thermoloop"));
}

#[test]
fn the_chain_map_before_the_run_at_100_columns() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    press(&mut app, KeyCode::Down);
    pick(&mut app, 4);

    // The design has campaign before thermoloop, `+`, and the rounds, which later items add.
    let design = screen("Chain map before the run (100 columns)");
    let mut rows = design.clone();
    let title = " new  orda: agents, a todo and a view";
    rows[0] = format!(
        "{title}{:>width$} ",
        "~/orda",
        width = 99 - title.chars().count()
    );
    for row in &mut rows[2..6] {
        let thermoloop: String = row.chars().skip(41).take(27).collect();
        *row = format!("   {thermoloop:97}");
    }
    rows[7] = format!("{:100}", " enter down · esc up · R run");

    assert_eq!(screen_of(&app, 100, 8), rows);
    assert!(design[2].contains("┏━━━━━━━━━━━━━━━━━━━━━━━━━┓"));
}

#[test]
fn the_ship_map_before_the_run_at_100_columns_has_the_models_of_both_tables() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let fixtures = ship_fixtures(&sandbox);
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 2);

    // Down into campaign, then into its loop of ship.
    presses(&mut app, &[KeyCode::Enter, KeyCode::Right, KeyCode::Enter]);
    presses(&mut app, &[KeyCode::Right, KeyCode::Right, KeyCode::Right]);

    // The design marks a changed map, and has the keys that later items add.
    let mut rows = screen("Ship map before the run (100 columns)");
    rows[0] = format!("{:100}", " new › campaign › ship");
    rows[9] = format!("{:100}", " enter down · esc up · R run");
    assert_eq!(screen_of(&app, 100, 10), rows);

    // The saved folder is in the folder where outline ran.
    let files = fs::read_to_string(sandbox.home.join("outline.files")).unwrap();
    assert!(files.starts_with(".workflows/agents.json\n"), "{files}");
    assert!(files.contains("fable-5-2"), "{files}");
}

#[test]
fn the_map_before_the_run_at_40_and_160_columns() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let fixtures = ship_fixtures(&sandbox);
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 3);

    let rows = screen_of(&app, 40, 5);
    assert_eq!(
        rows,
        [
            "new  Decide the levels and shades of th…",
            "",
            "ship research ─ plan ─ implement ─ revi…",
            "",
            "enter down · esc up · R run",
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
            "enter down · esc up · R run",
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
    assert_eq!(rows[9], top("enter down · esc up · R run", ""));

    // esc goes up a level, then from the chain back to the new screen with its work item, and the folder goes.
    assert_eq!(folders(&sandbox), 1);
    presses(&mut app, &[KeyCode::Esc, KeyCode::Esc]);
    assert!(matches!(app.model().view(), View::New(view) if view.text == TYPED));
    assert_eq!(folders(&sandbox), 0);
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
        ["ship", "--background", "--json", "--repo", &repo, TYPED]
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
fn r_runs_thermoloop_with_the_work_item_as_its_item_option() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    press(&mut app, KeyCode::Down);
    pick(&mut app, 4);
    press(&mut app, KeyCode::Char('R'));

    let repo = sandbox.home.join("orda").display().to_string();
    let path = sandbox
        .state
        .join("parley/orda-agents-a-todo-and-a-view.json");
    assert_eq!(
        start_args(&sandbox, &mut app),
        [
            "thermoloop",
            "--background",
            "--json",
            "--repo",
            &repo,
            "--item",
            &path.display().to_string()
        ]
    );
}

#[test]
fn a_run_that_did_not_start_shows_its_error_and_the_map_stays() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("start.json"),
        json!({ "runId": RUN, "status": "failed", "error": "No such branch" }).to_string(),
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

    // An outcome with no error names the run and its status.
    fs::write(
        sandbox.home.join("start.json"),
        json!({ "runId": RUN, "status": "aborted" }).to_string(),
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
fn r_does_not_run_a_workflow_with_no_work_item_argument_nor_in_main() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Tab);
    presses(&mut app, &[KeyCode::Down; 5]);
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
        Some(&Note::Hint("select a project".to_owned()))
    );
    assert_eq!(
        screen_of(&app, 100, 8)[0].trim_end(),
        " new  Decide the levels and shades of the map"
    );
    assert_eq!(screen_of(&app, 100, 8)[7].trim_end(), " select a project");
    assert!(!fs::exists(sandbox.home.join("start.args")).unwrap());
}

#[test]
fn a_map_that_does_not_read_shows_its_error_and_removes_its_folder() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "new");
    let mut app = start(&sandbox, &fixtures);
    fs::remove_file(fixtures.join("help-ship.txt")).unwrap();
    press(&mut app, KeyCode::Tab);
    presses(&mut app, &[KeyCode::Down; 3]);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the error",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Failed(_))),
    );

    assert_eq!(app.model().alert(), Some("workflows: no run --help"));
    assert_eq!(folders(&sandbox), 0);
}
