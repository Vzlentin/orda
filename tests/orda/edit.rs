use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::{App, Flow};
use orda::edit;
use orda::env::{Env, Program};
use orda::model::agent::Note;
use orda::model::edit::Part;
use orda::model::preview::Chain;
use orda::model::read::Read;
use orda::model::{Model, View};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::preview::{
    add, folder, pick, ship_fixtures, start, start_with, type_text, write_scripts, write_tables,
};
use crate::support::{
    Sandbox, copy, draw, fake_calls, finished_calls, fixture, placed, press, presses, rows,
    screen_of, terminal, wait_until, with_multiplexer,
};

/// The colour of an error.
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);

/// The typed work item.
const TYPED: &str = "Decide the levels and shades of the map";

/// The mark of a map with changes.
const CHANGED: &str = "● changed, for this run";

/// The levels of the map before the run that shows.
fn chain(app: &App) -> &Chain {
    let View::Preview(preview) = app.model().view() else {
        panic!("{:?}", app.model().view())
    };
    let Read::Ready(chain) = &preview.state else {
        panic!("{:?}", preview.state)
    };
    chain
}

/// Whether the map before the run that shows has changes.
fn changed(model: &Model) -> bool {
    matches!(model.view(), View::Preview(preview) if !preview.changes.is_empty())
}

/// The labels of the boxes of the level that shows.
fn labels(app: &App) -> Vec<String> {
    chain(app)
        .level()
        .into_iter()
        .map(|node| node.label)
        .collect()
}

/// The app on the map of ship, which opens down into ship, with the cursor on the box `column`.
fn ship(app: &mut App, column: usize) {
    type_text(app, TYPED);
    pick(app, 3);
    presses(app, &vec![KeyCode::Right; column]);
}

/// The JSON of the file `path`.
fn json_of(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

/// The saved folder of the sandbox.
fn saved(sandbox: &Sandbox) -> PathBuf {
    sandbox.state.join("orda/.workflows")
}

/// The prompt `review.md` in the package of the fake `workflows` of `fixtures`, a copy of the fixtures in the sandbox.
fn package_prompt(sandbox: &Sandbox, fixtures: &Path) -> PathBuf {
    let package = edit::package(&sandbox.fake(&sandbox.home, fixtures)).unwrap();
    assert!(package.starts_with(sandbox.home.parent().unwrap()));
    let prompts = package.join("workflows/prompts");
    fs::create_dir_all(&prompts).unwrap();
    let path = prompts.join("review.md");
    fs::write(&path, "Review the change.\n").unwrap();
    path
}

/// The lines of the log of the fake editor.
fn editor_log(sandbox: &Sandbox) -> Vec<String> {
    fs::read_to_string(sandbox.home.join("editor.log"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

#[test]
fn m_sets_the_model_of_the_role_in_the_folder_table_only() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let fixtures = ship_fixtures(&sandbox);
    let mut app = start(&sandbox, &fixtures);
    ship(&mut app, 1);
    let user = fs::read_to_string(sandbox.config.join("workflows/agents.json")).unwrap();
    let kept = fs::read_to_string(saved(&sandbox).join("agents.json")).unwrap();

    // The draft line has the role as its prompt, and the model and the thinking level of the tables.
    press(&mut app, KeyCode::Char('m'));
    let draft = app.model().draft().unwrap();
    assert_eq!(
        (draft.prompt.as_str(), draft.text.as_str()),
        ("planner", "anthropic/opus-5-5:high")
    );
    presses(&mut app, &[KeyCode::Backspace; 23]);
    type_text(&mut app, "openai/fable-5-2:low");
    press(&mut app, KeyCode::Enter);

    let table = folder(&sandbox).join(".workflows/agents.json");
    assert_eq!(
        json_of(&table),
        json!({
            "reviewer": { "model": "openai/fable-5-2", "thinking": "xhigh" },
            "planner": { "model": "openai/fable-5-2", "thinking": "low" }
        })
    );
    let rows = screen_of(&app, 100, 10);
    assert!(rows[0].trim_end().ends_with(CHANGED), "{rows:#?}");
    assert!(rows[5].contains("┃ fable-5-2   ┃"), "{rows:#?}");
    assert!(rows[6].contains("┃ low         ┃"), "{rows:#?}");

    // A line that does not parse closes the draft line, writes nothing, and says how to write it.
    let written = fs::read_to_string(&table).unwrap();
    press(&mut app, KeyCode::Char('m'));
    presses(&mut app, &[KeyCode::Backspace; 20]);
    type_text(&mut app, "fable-5-2:low");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint(
            "write the model as <provider>/<id>:<thinking>".to_owned()
        ))
    );
    assert_eq!(fs::read_to_string(&table).unwrap(), written);

    // The saved table and the user table do not change.
    assert_eq!(
        fs::read_to_string(sandbox.config.join("workflows/agents.json")).unwrap(),
        user
    );
    assert_eq!(
        fs::read_to_string(saved(&sandbox).join("agents.json")).unwrap(),
        kept
    );
}

#[test]
fn a_loop_has_no_role_and_no_prompt_and_a_run_has_the_role_of_its_one_agent() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox, &fixture("new"));
    ship(&mut app, 3);

    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("review, in rounds has no role".to_owned()))
    );
    press(&mut app, KeyCode::Char('p'));
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("no prompt review, in rounds.md".to_owned()))
    );

    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Char('m'));
    assert_eq!(app.model().draft().unwrap().prompt, "implementer");
}

#[test]
fn enter_on_a_loop_of_two_steps_shows_its_steps_and_m_sets_the_model_of_its_agent() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let mut app = start(&sandbox, &fixture("new"));
    ship(&mut app, 3);

    press(&mut app, KeyCode::Enter);
    assert_eq!(labels(&app), ["review", "fix"]);
    assert_eq!(chain(&app).path(), ["ship", "review, in rounds"]);
    assert_eq!(chain(&app).cursor(), 0);

    press(&mut app, KeyCode::Char('m'));
    let draft = app.model().draft().unwrap();
    assert_eq!(
        (draft.prompt.as_str(), draft.text.as_str()),
        ("reviewer", "openai/fable-5-2:xhigh")
    );
    presses(&mut app, &[KeyCode::Backspace; 5]);
    type_text(&mut app, "low");
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        json_of(&folder(&sandbox).join(".workflows/agents.json")),
        json!({ "reviewer": { "model": "openai/fable-5-2", "thinking": "low" } })
    );
    assert_eq!(
        chain(&app).level()[0].role,
        ["reviewer", "fable-5-2", "low"]
    );

    // `esc` goes back to ship, on the loop.
    press(&mut app, KeyCode::Esc);
    assert_eq!(chain(&app).path(), ["ship"]);
    assert_eq!(chain(&app).cursor(), 3);
}

#[test]
fn p_opens_a_copy_of_the_package_prompt_in_the_editor_in_the_folder() {
    let sandbox = Sandbox::new();
    let fixtures = ship_fixtures(&sandbox);
    let package = package_prompt(&sandbox, &fixtures);
    let mut app = start(&sandbox, &fixtures);
    ship(&mut app, 3);

    assert_eq!(press(&mut app, KeyCode::Char('p')), Flow::Edit);
    app.edit();

    let folder = folder(&sandbox);
    assert_eq!(
        fs::read_to_string(folder.join(".workflows/prompts/review.md")).unwrap(),
        "Review the change.\n// edited\n"
    );
    assert_eq!(
        fs::read_to_string(&package).unwrap(),
        "Review the change.\n"
    );
    assert_eq!(
        editor_log(&sandbox),
        [format!(
            "{} {}",
            folder.display(),
            folder.join(".workflows/prompts/review.md").display()
        )]
    );
    wait_until(&mut app, "the change", changed);
    assert!(screen_of(&app, 100, 10)[0].trim_end().ends_with(CHANGED));
}

#[test]
fn e_opens_the_script_and_the_map_takes_its_new_outline() {
    let sandbox = Sandbox::new();
    write_scripts(&sandbox);
    let fixtures = copy(&sandbox, "new");
    let mut app = start(&sandbox, &fixtures);
    ship(&mut app, 0);

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Edit);
    app.edit();
    wait_until(&mut app, "the commit step", changed);

    assert_eq!(labels(&app).last().unwrap(), "commit");
    let folder = folder(&sandbox);
    let script = fs::read_to_string(folder.join(".workflows/scripts/ship.js")).unwrap();
    assert!(script.ends_with("\n// edited\n"), "{script}");
    let saved = fs::read_to_string(saved(&sandbox).join("scripts/ship.js")).unwrap();
    assert!(!saved.contains("// edited"), "{saved}");
    assert!(
        sandbox
            .log()
            .iter()
            .any(|line| line.starts_with(&folder.display().to_string())
                && line.ends_with(" outline ship --json")),
        "{:#?}",
        sandbox.log()
    );
    assert!(screen_of(&app, 100, 10)[0].trim_end().ends_with(CHANGED));

    // A script whose meta turns bad gives its error, and the map has no step of it.
    let error = "ship: meta.outline/0/kind must be agent, run or loop";
    fs::write(
        fixtures.join("outline-ship.json"),
        json!({ "workflow": "ship", "error": error }).to_string(),
    )
    .unwrap();
    press(&mut app, KeyCode::Char('e'));
    app.edit();
    wait_until(&mut app, "the error of the meta", |model| {
        model.note().is_some()
    });
    assert_eq!(app.model().note(), Some(&Note::Failed(error.to_owned())));
    assert!(labels(&app).is_empty());
    press(&mut app, KeyCode::Esc);

    // A read that fails shows its error.
    fs::write(sandbox.home.join("workflows.fail"), "No outline").unwrap();
    press(&mut app, KeyCode::Char('e'));
    app.edit();
    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("No outline".to_owned()))
    );
    assert_eq!(screen_of(&app, 100, 10)[9].trim_end(), " No outline");
}

#[test]
fn e_with_no_editor_says_so() {
    let sandbox = Sandbox::new();
    write_scripts(&sandbox);
    let mut app = start_with(&sandbox, &fixture("new"), |env| Env {
        editor: None,
        ..env
    });
    ship(&mut app, 0);

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Continue);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("EDITOR is not set".to_owned()))
    );
}

#[test]
fn e_on_a_chain_of_two_workflows_opens_chain_js_which_is_no_change() {
    let sandbox = Sandbox::new();
    write_scripts(&sandbox);
    let fixtures = copy(&sandbox, "new");
    fs::write(
        fixtures.join("outline-chain.json"),
        json!({
            "workflow": "chain",
            "description": "",
            "args": { "item": { "type": "text", "positional": true } },
            "placement": "worktree",
            "exit": {},
            "outline": [],
            "usage": "workflows chain [--repo <repository>] [--base <branch>] [--branch <name>] [--prompts <folder>] [--agents <name>=<provider/id>:<thinking>,...] [--serves <todo-id | parley-slug>] [<item.md> | <text>] [--background] [--json]"
        })
        .to_string(),
    )
    .unwrap();
    let mut app = start(&sandbox, &fixtures);
    type_text(&mut app, TYPED);
    pick(&mut app, 5);
    add(&mut app, "ship");
    add(&mut app, "thermoloop");

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Edit);
    app.edit();
    let chain = folder(&sandbox).join(".workflows/scripts/chain.js");
    assert!(
        fs::read_to_string(&chain)
            .unwrap()
            .ends_with("\n// edited\n")
    );
    wait_until(&mut app, "the check of chain.js", |_| {
        sandbox
            .log()
            .iter()
            .any(|line| line.ends_with(" outline chain --json"))
    });
    app.receive(Duration::from_millis(500));

    assert!(!changed(app.model()));
    assert_eq!(app.model().note(), None);
    assert!(!screen_of(&app, 100, 8)[0].contains(CHANGED));
}

#[test]
fn s_saves_the_changes_and_keeps_the_other_saved_roles() {
    let sandbox = Sandbox::new();
    write_tables(&sandbox);
    let fixtures = ship_fixtures(&sandbox);
    package_prompt(&sandbox, &fixtures);
    let mut app = start(&sandbox, &fixtures);
    ship(&mut app, 3);

    press(&mut app, KeyCode::Char('m'));
    presses(&mut app, &[KeyCode::Backspace; 22]);
    type_text(&mut app, "anthropic/opus-5-6:max");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('p'));
    app.edit();
    wait_until(
        &mut app,
        "the prompt change",
        |model| matches!(model.view(), View::Preview(preview) if preview.changes.parts.contains(&Part::Prompt("review".to_owned()))),
    );

    // Another map saved the judge in the meantime.
    let table = saved(&sandbox).join("agents.json");
    fs::write(
        &table,
        json!({
            "reviewer": { "model": "openai/fable-5-2", "thinking": "xhigh" },
            "judge": { "model": "openai/fable-5-2" }
        })
        .to_string(),
    )
    .unwrap();
    press(&mut app, KeyCode::Char('s'));

    assert_eq!(
        json_of(&table),
        json!({
            "reviewer": { "model": "anthropic/opus-5-6", "thinking": "max" },
            "judge": { "model": "openai/fable-5-2" }
        })
    );
    assert_eq!(
        fs::read_to_string(saved(&sandbox).join("prompts/review.md")).unwrap(),
        "Review the change.\n// edited\n"
    );
    assert!(!changed(app.model()));
    assert!(!screen_of(&app, 100, 10)[0].contains(CHANGED));

    // The next map starts with the saved changes.
    presses(&mut app, &[KeyCode::Esc, KeyCode::Esc, KeyCode::Enter]);
    wait_until(
        &mut app,
        "the next map",
        |model| matches!(model.view(), View::Preview(preview) if matches!(preview.state, Read::Ready(_))),
    );
    let files = fs::read_to_string(sandbox.home.join("outline.files")).unwrap();
    assert!(
        files.contains(".workflows/prompts/review.md\nReview the change.\n// edited\n"),
        "{files}"
    );
    assert!(files.contains("opus-5-6"), "{files}");
}

#[test]
fn with_a_multiplexer_e_opens_the_editor_beside_orda_and_the_map_follows_the_file() {
    let sandbox = Sandbox::new();
    write_scripts(&sandbox);
    let mut app = start_with(&sandbox, &fixture("new"), with_multiplexer);
    ship(&mut app, 0);

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Continue);
    let folder = folder(&sandbox);
    let script = folder.join(".workflows/scripts/ship.js");
    let (call, cwd) = placed(&sandbox, &mut app);
    assert_eq!(
        call,
        [
            "place",
            "side",
            "--",
            "sh",
            &fixture("editor.sh").display().to_string(),
            &script.display().to_string(),
        ]
    );
    assert_eq!(
        cwd,
        format!("{}\n", fs::canonicalize(&folder).unwrap().display())
    );
    assert!(!changed(app.model()));

    // The editor saves the file: the map reads the outline again.
    let mut text = fs::read_to_string(&script).unwrap();
    text.push_str("// edited\n");
    fs::write(&script, text).unwrap();
    wait_until(&mut app, "the change", changed);
    assert_eq!(labels(&app).last().unwrap(), "commit");
}

#[test]
fn with_a_multiplexer_the_map_follows_the_file_after_a_failed_start_of_the_editor() {
    let sandbox = Sandbox::new();
    write_scripts(&sandbox);
    let mut app = start_with(&sandbox, &fixture("new"), with_multiplexer);
    ship(&mut app, 0);

    // harness fails: the editor does not start, and Orda says so.
    let fail = sandbox.home.join("harness.fail");
    fs::write(&fail, "").unwrap();
    let before = fs::read_to_string(sandbox.home.join("harness.log")).unwrap_or_default();
    let count = before.split_terminator("\n\n").count();
    press(&mut app, KeyCode::Char('e'));
    fake_calls(&sandbox, &mut app, "harness", count + 1);
    wait_until(&mut app, "the error", |model| {
        matches!(model.note(), Some(Note::Failed(_)))
    });
    fs::remove_file(&fail).unwrap();

    // The second e starts the editor, and the map follows the file.
    press(&mut app, KeyCode::Char('e'));
    fake_calls(&sandbox, &mut app, "harness", count + 2);
    let script = folder(&sandbox).join(".workflows/scripts/ship.js");
    let mut text = fs::read_to_string(&script).unwrap();
    text.push_str("// edited\n");
    fs::write(&script, text).unwrap();
    wait_until(&mut app, "the change", changed);
    assert_eq!(labels(&app).last().unwrap(), "commit");
}

/// The `place side` call of the fake `harness` that opens the editor on `path`.
fn place_side(path: &Path) -> Vec<String> {
    ["place", "side", "--", "sh"]
        .into_iter()
        .map(String::from)
        .chain([
            fixture("editor.sh").display().to_string(),
            path.display().to_string(),
        ])
        .collect()
}

#[test]
fn with_a_multiplexer_p_opens_the_prompt_beside_orda() {
    let sandbox = Sandbox::new();
    let fixtures = ship_fixtures(&sandbox);
    package_prompt(&sandbox, &fixtures);
    let mut app = start_with(&sandbox, &fixtures, with_multiplexer);
    ship(&mut app, 3);

    assert_eq!(press(&mut app, KeyCode::Char('p')), Flow::Continue);
    let folder = folder(&sandbox);
    let prompt = folder.join(".workflows/prompts/review.md");
    let (call, cwd) = placed(&sandbox, &mut app);
    assert_eq!(call, place_side(&prompt));
    assert_eq!(
        cwd,
        format!("{}\n", fs::canonicalize(&folder).unwrap().display())
    );
    assert_eq!(fs::read_to_string(&prompt).unwrap(), "Review the change.\n");
}

#[test]
fn with_no_multiplexer_p_opens_the_prompt_in_the_terminal_of_orda() {
    let sandbox = Sandbox::new();
    let fixtures = ship_fixtures(&sandbox);
    package_prompt(&sandbox, &fixtures);
    let mut app = start(&sandbox, &fixtures);
    ship(&mut app, 3);

    assert_eq!(press(&mut app, KeyCode::Char('p')), Flow::Edit);
    app.edit();

    let prompt = folder(&sandbox).join(".workflows/prompts/review.md");
    assert_eq!(
        fs::read_to_string(&prompt).unwrap(),
        "Review the change.\n// edited\n"
    );
    let log = fs::read_to_string(sandbox.home.join("harness.log")).unwrap_or_default();
    let places: Vec<_> = finished_calls(&log)
        .into_iter()
        .filter(|call| call.first().is_some_and(|word| word == "place"))
        .filter(|call| call.get(1).is_some_and(|word| word == "side"))
        .collect();
    assert!(places.is_empty(), "{places:#?}");
}

#[test]
fn a_failed_place_side_on_p_shows_its_error_and_the_next_p_opens_the_editor() {
    let sandbox = Sandbox::new();
    let fixtures = ship_fixtures(&sandbox);
    package_prompt(&sandbox, &fixtures);
    let mut app = start_with(&sandbox, &fixtures, with_multiplexer);
    ship(&mut app, 3);
    let prompt = folder(&sandbox).join(".workflows/prompts/review.md");

    // harness fails: the editor does not start, and Orda shows the error on the key line.
    let fail = sandbox.home.join("harness.fail");
    fs::write(&fail, "harness: the window did not open\n").unwrap();
    let before = fs::read_to_string(sandbox.home.join("harness.log")).unwrap_or_default();
    let count = before.split_terminator("\n\n").count();
    assert_eq!(press(&mut app, KeyCode::Char('p')), Flow::Continue);
    let calls = fake_calls(&sandbox, &mut app, "harness", count + 1);
    assert_eq!(calls[count], place_side(&prompt));
    wait_until(&mut app, "the error", |model| {
        matches!(model.note(), Some(Note::Failed(_)))
    });
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("harness: the window did not open".to_owned()))
    );
    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    assert_eq!(
        rows(&terminal)[14].trim_end(),
        " harness: the window did not open"
    );
    assert_eq!(terminal.backend().buffer()[(1, 14)].fg, ERROR);
    fs::remove_file(&fail).unwrap();

    // The second p starts the editor beside Orda.
    assert_eq!(press(&mut app, KeyCode::Char('p')), Flow::Continue);
    let calls = fake_calls(&sandbox, &mut app, "harness", count + 2);
    assert_eq!(calls[count + 1], place_side(&prompt));
}

#[test]
fn the_package_is_the_parent_of_the_parent_of_the_real_path_of_the_last_word() {
    let sandbox = Sandbox::new();
    let package = sandbox.home.join("workflows");
    fs::create_dir_all(package.join("src")).unwrap();
    fs::create_dir_all(package.join("dist")).unwrap();
    fs::write(package.join("src/cli.ts"), "").unwrap();
    fs::write(package.join("dist/cli.js"), "").unwrap();
    let mut env = sandbox.env(&sandbox.home);

    // A checkout: node <package>/src/cli.ts.
    env.workflows = Program {
        name: "node".to_owned(),
        args: vec![package.join("src/cli.ts").display().to_string()],
    };
    assert_eq!(edit::package(&env), Some(package.clone()));

    // An install: the link bin/workflows on PATH to <package>/dist/cli.js.
    let bin = sandbox.home.join("bin");
    fs::create_dir(&bin).unwrap();
    symlink(package.join("dist/cli.js"), bin.join("workflows")).unwrap();
    env.workflows = Program::parse(None, "workflows");
    env.path = Some(sandbox.temp.clone().into());
    assert_eq!(edit::package(&env), None);
    env.path = Some(format!("{}:{}", sandbox.temp.display(), bin.display()).into());
    assert_eq!(edit::package(&env), Some(package));
}
