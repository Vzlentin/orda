use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;
use orda::day::Zone;
use orda::env::{Env, Program};
use orda::model::agent::Note;
use orda::model::map::Move;
use orda::model::new::{self, Begun, Item, Khan, Row, Section, Start, With};
use orda::model::parley::ParleyState;
use orda::model::{AgentState, HarnessHost, HomeLine, Model, Open, Role, Runs, Turn, View};
use orda::project::{Served, Store};
use orda::views;
use orda::watch::Link;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Color, Modifier};
use serde_json::{Value, json};

use crate::preview::{add, pick, start_args, start_stdin};
use crate::support::{
    BAD, Host, NOW, Sandbox, bad_fixtures, copy, draw, fake_calls, fixture, item_sets, press,
    presses, rows, screen, screen_of, scripts, shift_tab, store_event, terminal, until, wait_until,
};

const TEXT: Color = Color::Rgb(0xff, 0xff, 0xff);
const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const ACCENT: Color = Color::Rgb(0xc0, 0xa1, 0x72);
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);
const BACKGROUND: Color = Color::Rgb(0x54, 0x37, 0x1d);

/// The typed work item of the new screen of `docs/screens.md`.
const TYPED: &str = "Decide the levels and shades of the map";

/// The fixtures of the host with a tree of the host agent and an ended envoy of the parley `fix-the-map`, and a
/// store with the open parley `levels-and-shades` of the fixtures of `host` and the contract
/// `orda-agents-a-todo-and-a-view` of the fixtures of `preview`. The store has four open work items: two in the inbox,
/// one that an agent builds, and the item of the contract, which is ready.
fn fixtures(sandbox: &Sandbox) -> PathBuf {
    let fixtures = copy(sandbox, "host");
    let item = |id: u64, title: &str, stage: &str, edge: Option<(&str, &str)>| {
        let edges: Vec<Value> = edge
            .map(|(from, kind)| json!({ "from": from, "kind": kind, "to": format!("item:{id}"), "at": 1, "by": "cli" }))
            .into_iter()
            .collect();
        json!({ "id": id, "title": title, "state": "open", "edges": edges, "at": 1, "by": "cli", "stage": stage, "needsYou": false })
    };
    let items = json!([
        item(1, "Give workflows the todo verbs", "inbox", None),
        item(2, "Fix the map!", "building", None),
        item(3, "Archive librlm and pi-rlm", "inbox", None),
        item(
            4,
            "orda: agents, a todo and a view",
            "ready",
            Some(("parley:orda-agents-a-todo-and-a-view", "shapes"))
        )
    ]);
    let tree = json!({
        "ok": true,
        "value": {
            "nodes": [
                { "id": "agent", "name": "orda agent", "kind": "agent", "state": "idle", "todos": [] },
                { "id": "0dd0dd01", "parent": "agent", "name": "envoy: fix-the-map", "kind": "agent", "labels": ["parley:fix-the-map"], "state": "ended", "todos": [] }
            ]
        }
    });
    fs::write(fixtures.join("watch-tree.jsonl"), format!("{tree}\n")).unwrap();
    let read = |path: PathBuf| -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };
    let mut store = read(fixtures.join("watch-project.jsonl"));
    let contract = read(fixture("preview/watch-project.jsonl"));
    for list in ["parleys", "asks"] {
        let values = contract["value"][list].as_array().unwrap().clone();
        store["value"][list].as_array_mut().unwrap().extend(values);
    }
    store["value"]["items"] = items;
    fs::write(fixtures.join("watch-project.jsonl"), format!("{store}\n")).unwrap();

    fixtures
}

/// The app on the project `orda`, with the fake `harness`. Its `workflows` prints `[]`, or with `outline`, the fixtures of that folder.
fn start_on(sandbox: &Sandbox, outline: Option<&Path>) -> App {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let env = match outline {
        Some(fixtures) => sandbox.fake(&repo, fixtures),
        None => sandbox.env(&repo),
    };
    let env = Env {
        harness: Program {
            name: "sh".to_owned(),
            args: vec![fixture("bin/harness").display().to_string()],
        },
        ..env
    };

    App::start(env, None).unwrap()
}

/// The app of `start_on` with no workflow.
fn start(sandbox: &Sandbox) -> App {
    start_on(sandbox, None)
}

/// The app of `start_on` with the fake host of `fixtures`, its work items taken, and `n` pressed.
fn open_on(sandbox: &Sandbox, outline: Option<&Path>) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixtures(sandbox));
    let mut app = start_on(sandbox, outline);
    wait_until(&mut app, "the work items", |model| {
        model
            .watched_store()
            .is_some_and(|store| store.items.len() == 4)
    });
    press(&mut app, KeyCode::Char('n'));
    wait_until(&mut app, "the item of the contract", |model| {
        model.items().iter().any(|item| item.item.id == 4)
    });

    (host, app)
}

/// The app of `open_on` with no workflow.
fn open(sandbox: &Sandbox) -> (Host, App) {
    open_on(sandbox, None)
}

/// Types `text` in `app`.
fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

/// The requests of `types` that the host got, in order.
fn requests(host: &Host, types: &[&str]) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| types.contains(&request["type"].as_str().unwrap_or_default()))
        .collect()
}

/// The spawn request that the host got, once it came.
fn spawned(host: &Host, app: &mut App) -> Value {
    until(
        || {
            let spawn = requests(host, &["spawn"]).pop();
            if spawn.is_none() {
                app.receive(Duration::from_millis(50));
            }
            spawn
        },
        || "no spawn".to_owned(),
    )
}

/// Checks the fields of `spawn` that come from the host agent and the project, and that its prompt is each prompt
/// file of `prompts`, in order, in a `<file>` block, then `Task:` and `item`.
fn check_spawn(spawn: &Value, sandbox: &Sandbox, name: &str, prompts: &[&str], item: &str) {
    let mut files = String::new();

    for prompt in prompts {
        let path = format!(
            "{}/.workflows/prompts/{prompt}.md",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = fs::read_to_string(&path).unwrap();
        files.push_str(&format!("<file name=\"{path}\">\n{text}\n</file>\n"));
    }

    assert_eq!(spawn["name"], name);
    assert_eq!(spawn["caller"], "512");
    assert_eq!(spawn["notify"], false);
    assert_eq!(spawn["provider"], "anthropic");
    assert_eq!(spawn["model"], "claude-opus-4-5");
    assert_eq!(spawn["callerThinking"], "high");
    assert_eq!(spawn.get("thinking"), None);
    assert_eq!(
        spawn["cwd"],
        sandbox.home.join("orda").display().to_string()
    );
    assert!(spawn["requestId"].as_str().unwrap().starts_with("orda-"));
    assert_eq!(spawn["prompt"], format!("{files}Task:\n{item}"));
}

#[test]
fn the_slug_is_the_lowercase_words_with_the_whole_words_that_fit_in_40_characters() {
    assert_eq!(new::slug(TYPED), "decide-the-levels-and-shades-of-the-map");
    assert_eq!(
        new::slug("  Fix: the MAP's 2 bugs! "),
        "fix-the-map-s-2-bugs"
    );
    assert_eq!(new::slug("Écrire l'été"), "crire-l-t");
    assert_eq!(new::slug("!?"), "");
    assert_eq!(new::slug(&"a".repeat(50)), "a".repeat(40));
    assert_eq!(
        new::slug("one two three four five six seven eight nine"),
        "one-two-three-four-five-six-seven-eight"
    );
}

/// Types `TYPED` on the new screen and waits for the 7 rows. Gives the screen at 100 columns, and the
/// rows of `docs/screens.md` that it must show.
fn typed_at_100(app: &mut App) -> (Vec<String>, Vec<String>) {
    type_text(app, TYPED);
    wait_until(
        app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() == 7),
    );

    // The other workflows are in the order of `outline`.
    let mut rows = screen("New (100 columns)");
    rows[15] = format!("{:100}", "   fix · implement · judge · optimize · rpi");

    (screen_of(app, 100, 18), rows)
}

#[test]
fn n_opens_the_new_screen_at_100_columns() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));

    let (shown, expected) = typed_at_100(&mut app);
    assert_eq!(shown, expected);
}

#[test]
fn a_script_with_a_bad_meta_shows_its_error_last_in_with_and_takes_no_selection() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&bad_fixtures(&sandbox)));
    type_text(&mut app, TYPED);
    wait_until(
        &mut app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() == 8),
    );

    assert_eq!(
        screen_of(&app, 100, 19),
        screen("New, a script with a bad meta (100 columns)")
    );
    let mut terminal = terminal(100, 19);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(16, 16)].fg, ERROR);
    let View::New(view) = app.model().view() else {
        unreachable!()
    };
    assert_eq!(
        view.rows().last(),
        Some(&Row::Bad {
            workflow: "bad".to_owned(),
            error: BAD.to_owned()
        })
    );

    // `↓` stops at the row of the other workflows, and `enter` there opens no map of `bad`.
    press(&mut app, KeyCode::Tab);
    presses(&mut app, &[KeyCode::Down; 8]);
    assert!(
        matches!(app.model().view(), View::New(view) if view.with == With::Workflow("fix".to_owned()))
    );
    presses(&mut app, &[KeyCode::Right; 6]);
    assert!(
        matches!(app.model().view(), View::New(view) if view.with == With::Workflow("rpi".to_owned()))
    );
}

#[test]
fn shift_tab_moves_the_focus_between_the_work_item_and_with_as_tab_does() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open(&sandbox);
    let focus = |app: &App| match app.model().view() {
        View::New(view) => view.focus,
        _ => panic!("not on the new screen"),
    };
    assert_eq!(focus(&app), Section::Item);

    shift_tab(&mut app);
    assert_eq!(focus(&app), Section::With);
    shift_tab(&mut app);
    assert_eq!(focus(&app), Section::Item);
}

#[test]
fn the_descriptions_of_with_start_at_one_column_at_50_columns() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    typed_at_100(&mut app);

    let rows = screen_of(&app, 50, 18);
    assert_eq!(rows, screen("New (50 columns)"));
    let start = rows[13].find("review").unwrap();
    for row in &rows[9..15] {
        let row = row.replace('▸', " ");
        assert!(
            row[..start].ends_with("  ") && !row[start..].starts_with(' '),
            "{row}"
        );
    }
}

#[test]
fn the_new_screen_at_40_and_160_columns() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(screen_of(&app, 40, 14), screen("New (40 columns)"));

    let sandbox = Sandbox::new();
    let (_host, mut app) = open(&sandbox);
    presses(&mut app, &[KeyCode::Down, KeyCode::Tab, KeyCode::Down]);
    assert_eq!(screen_of(&app, 160, 13), screen("New (160 columns)"));
}

#[test]
fn the_key_line_of_the_new_screen_says_what_enter_does_with_the_selection() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    wait_until(
        &mut app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() == 7),
    );
    let keys = |app: &App, width: u16| screen_of(app, width, 14)[13].trim().to_owned();

    // With the focus on the work item, the key line says that typing writes it.
    assert_eq!(
        keys(&app, 100),
        "type, or ↑↓ · tab · enter start · esc back"
    );
    assert_eq!(keys(&app, 40), "tab · enter start · esc back");

    // A selected work item names its kind.
    press(&mut app, KeyCode::Down);
    assert_eq!(
        keys(&app, 100),
        "type, or ↑↓ · tab · enter start on item · esc back"
    );
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    // `parley` on the item of a contract starts nothing, so the line has no `enter`.
    assert_eq!(keys(&app, 40), "tab · esc back");
    assert_eq!(keys(&app, 100), "type, or ↑↓ · tab · esc back");
    assert_eq!(keys(&app, 160), "type, or ↑↓ · tab · esc back");
    presses(&mut app, &[KeyCode::Up, KeyCode::Up, KeyCode::Up]);

    press(&mut app, KeyCode::Tab);
    assert_eq!(keys(&app, 100), "↑↓ · tab · enter start · esc back");
    assert_eq!(keys(&app, 40), "tab · enter start · esc back");

    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert!(
        matches!(app.model().view(), View::New(view) if view.with == With::Workflow("campaign".to_owned()))
    );
    assert_eq!(
        keys(&app, 100),
        "↑↓ · tab · enter map of campaign · esc back"
    );
    assert_eq!(keys(&app, 40), "tab · enter map of campaign · esc back");

    presses(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Down]);
    assert!(matches!(app.model().view(), View::New(view) if view.with == With::Custom));
    assert_eq!(keys(&app, 100), "↑↓ · tab · enter empty map · esc back");
    assert_eq!(keys(&app, 40), "tab · enter empty map · esc back");
}

/// The selected row of `with` on the new screen of `app`.
fn with_of(app: &App) -> With {
    match app.model().view() {
        View::New(view) => view.with.clone(),
        view => panic!("not on the new screen: {view:?}"),
    }
}

#[test]
fn the_same_keys_select_the_same_row_of_with_at_any_width_and_the_map_before_a_run_keeps_it() {
    let keys = |app: &App, width: u16| screen_of(app, width, 18)[17].trim().to_owned();
    for width in [100, 50] {
        let sandbox = Sandbox::new();
        let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
        app.update(&Event::Resize(width, 18));
        typed_at_100(&mut app);
        assert_eq!(with_of(&app), With::Parley);
        assert!(keys(&app, width).ends_with("tab · enter start on text · esc back"));

        presses(
            &mut app,
            &[KeyCode::Tab, KeyCode::Down, KeyCode::Down, KeyCode::Down],
        );
        assert_eq!(with_of(&app), With::Workflow("ship".to_owned()));

        // The map before a run goes back to new with its row still selected; only `n` from home selects `parley`.
        press(&mut app, KeyCode::Enter);
        assert!(matches!(app.model().view(), View::Preview(_)));
        press(&mut app, KeyCode::Esc);
        assert_eq!(with_of(&app), With::Workflow("ship".to_owned()));
        presses(&mut app, &[KeyCode::Esc, KeyCode::Char('n')]);
        assert_eq!(with_of(&app), With::Parley);
        assert_eq!(keys(&app, 50), "tab · enter start · esc back");
    }
}

#[test]
fn down_from_a_typed_line_goes_to_with_and_never_to_a_work_item() {
    let keys = |app: &App, width: u16| screen_of(app, width, 18)[17].trim().to_owned();
    for (width, x) in [(100, 1), (50, 0)] {
        let sandbox = Sandbox::new();
        let (host, mut app) = open_on(&sandbox, Some(&fixture("new")));
        app.update(&Event::Resize(width, 18));
        typed_at_100(&mut app);

        press(&mut app, KeyCode::Down);
        let View::New(view) = app.model().view() else {
            panic!("not on the new screen: {:?}", app.model().view())
        };
        assert_eq!(
            (view.focus, &view.with, view.cursor(&app.model().items())),
            (Section::With, &With::Parley, None)
        );
        if width == 100 {
            assert_eq!(
                screen_of(&app, 100, 18),
                screen("New, a typed text with the focus on with (100 columns)")
            );
        }
        let mut terminal = terminal(width, 18);
        draw(&mut terminal, &app);
        assert_eq!(backgrounds(&terminal), [9]);
        assert!((4..7).all(|y| !picked(&terminal, x, y)));
        let short = if width < 60 { "" } else { "↑↓ · " };
        assert_eq!(
            keys(&app, width),
            format!("{short}tab · enter start on text · esc back")
        );

        // `↑` on the first row of `with` goes back to the typed line.
        press(&mut app, KeyCode::Up);
        assert!(
            matches!(app.model().view(), View::New(view) if view.focus == Section::Item && view.text == TYPED)
        );
        let short = if width < 60 {
            ""
        } else {
            "type, or ↑↓ · "
        };
        assert_eq!(
            keys(&app, width),
            format!("{short}tab · enter start on text · esc back")
        );

        // `enter` on khan adds the typed text to the store, then spawns khan on it.
        presses(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
        check_spawn(
            &spawned(&host, &mut app),
            &sandbox,
            "khan",
            &["khan"],
            &format!("item 7: {TYPED}"),
        );
        let sent = requests(&host, &["item"]);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["title"], TYPED);
    }

    // From an empty line, `↓` selects the first work item.
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    app.update(&Event::Resize(100, 18));
    press(&mut app, KeyCode::Down);
    assert!(
        matches!(app.model().view(), View::New(view) if view.cursor(&app.model().items()) == Some(0))
    );
    assert_eq!(
        keys(&app, 100),
        "type, or ↑↓ · tab · enter start on item · esc back"
    );
}

#[test]
fn the_entries_scroll_and_with_keeps_its_rows() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open(&sandbox);
    presses(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Down]);

    // Two rows for the entries: the last work item and the one above it.
    let rows = screen_of(&app, 40, 11);
    assert_eq!(rows[3].trim_end(), "› ▏");
    assert_eq!(
        rows[4].trim_end(),
        "  ○ item    3 · Archive librlm a…  inbox"
    );
    assert_eq!(
        rows[5].trim_end(),
        "  ○ item    4 · orda: agents, a…   ready"
    );
    assert_eq!(rows[7].trim_end(), "with");

    assert_eq!(rows[8].trim_end(), "▸ parley    the questions first");

    // `↓` past the last work item moves the focus to `with`, and `▸` to the last work item; a typed character selects
    // the typed line again.
    press(&mut app, KeyCode::Down);
    assert!(matches!(app.model().view(), View::New(view) if view.focus == Section::With));
    let mut moved = rows.clone();
    moved[5] = format!("▸{}", &rows[5][1..]);
    moved[8] = format!(" {}", &rows[8][3..]);
    assert_eq!(screen_of(&app, 40, 11), moved);
    press(&mut app, KeyCode::Char('q'));
    assert_eq!(screen_of(&app, 40, 11)[3].trim_end(), "› q▏");
    assert_eq!(
        screen_of(&app, 40, 11)[4].trim_end(),
        "  ○ item    1 · Give workflows t…  inbox"
    );

    // Every character types, and esc goes back to home.
    presses(&mut app, &[KeyCode::Char('1'), KeyCode::Char('t')]);
    assert!(matches!(app.model().view(), View::New(view) if view.text == "q1t"));
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn enter_with_parley_spawns_it_and_opens_its_parley_view() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox);
    app.update(&Event::Resize(160, 40));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    let spawn = spawned(&host, &mut app);
    check_spawn(
        &spawn,
        &sandbox,
        "envoy: decide-the-levels-and-shades-of-the-map",
        &["envoy", "show-me"],
        &format!(
            "slug: decide-the-levels-and-shades-of-the-map\nitem: 7\nquestion: {TYPED}\nview: 156x37"
        ),
    );
    // The typed text goes into the store first, then the host agent creates the parley that shapes its work item, and
    // the envoy serves that parley.
    let sent = requests(&host, &["item", "ask", "spawn"]);
    assert_eq!(
        sent[0],
        json!({ "type": "item", "action": "add", "caller": "orda", "title": TYPED })
    );
    assert_eq!(
        sent[1],
        json!({
            "type": "ask",
            "action": "round",
            "caller": "512",
            "parley": {
                "slug": "decide-the-levels-and-shades-of-the-map",
                "title": TYPED,
                "goal": TYPED,
            },
            "item": 7,
            "asks": [],
        })
    );
    assert_eq!(sent[2]["type"], "spawn");
    assert_eq!(sent.len(), 3);
    assert_eq!(
        spawn["serves"],
        json!({ "parley": "decide-the-levels-and-shades-of-the-map" })
    );

    wait_until(
        &mut app,
        "the parley view",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle),
    );
    let View::Parley(view) = app.model().view() else {
        unreachable!()
    };
    assert_eq!(view.agent.as_deref(), Some("c0ffee02"));
}

#[test]
fn after_a_restart_of_orda_the_envoy_of_a_new_parley_is_an_envoy_of_its_parley() {
    let slug = "decide-the-levels-and-shades-of-the-map";
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);
    let spawn = spawned(&host, &mut app);
    let round = requests(&host, &["ask"]).remove(0);
    drop(app);
    drop(host);

    // The new Orda reads the tree and the store that the start left: the envoy node with the label of its serves, and
    // the parley of the round.
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox);
    let read = |path: PathBuf| -> Value {
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
    };
    let mut tree = read(fixtures.join("watch-tree.jsonl"));
    tree["value"]["nodes"].as_array_mut().unwrap().push(json!({
        "id": "c0ffee02", "parent": "agent", "name": spawn["name"], "kind": "agent",
        "labels": [format!("parley:{}", spawn["serves"]["parley"].as_str().unwrap())],
        "state": "idle", "todos": []
    }));
    fs::write(fixtures.join("watch-tree.jsonl"), format!("{tree}\n")).unwrap();
    let mut store = read(fixtures.join("watch-project.jsonl"));
    store["value"]["parleys"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "id": 9, "slug": round["parley"]["slug"], "title": round["parley"]["title"],
            "goal": round["parley"]["goal"], "status": "open", "at": 1, "by": round["caller"]
        }));
    fs::write(fixtures.join("watch-project.jsonl"), format!("{store}\n")).unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);

    wait_until(&mut app, "the envoy and its parley on home", |model| {
        model.parley(slug).is_some()
            && model
                .home()
                .iter()
                .any(|line| matches!(line, HomeLine::Agent(agent) if agent.id == "c0ffee02"))
    });
    assert_eq!(app.model().envoy_slug("c0ffee02"), Some(slug));
    let home = app.model().home();
    let envoy = home
        .iter()
        .find_map(|line| match line {
            HomeLine::Agent(agent) if agent.id == "c0ffee02" => Some(agent),
            _ => None,
        })
        .unwrap();
    assert_eq!(envoy.role, Role::Parley);
    assert_eq!(envoy.title, TYPED);
    assert!(
        !home
            .iter()
            .any(|line| matches!(line, HomeLine::Parley(parley) if parley.slug == slug)),
        "the parley shows with no agent"
    );
}

#[test]
fn a_parley_on_a_work_item_has_its_slug_its_id_and_its_title_and_adds_no_work_item() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox);
    app.update(&Event::Resize(160, 40));
    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);

    check_spawn(
        &spawned(&host, &mut app),
        &sandbox,
        "envoy: give-workflows-the-todo-verbs",
        &["envoy", "show-me"],
        "slug: give-workflows-the-todo-verbs\nitem: 1\nquestion: Give workflows the todo verbs\nview: 156x37",
    );
    assert_eq!(requests(&host, &["item"]), Vec::<Value>::new());
    let round = &requests(&host, &["ask"])[0];
    assert_eq!(round["parley"]["slug"], "give-workflows-the-todo-verbs");
    assert_eq!(round["parley"]["title"], "Give workflows the todo verbs");
    assert_eq!(round["item"], 1);
}

#[test]
fn a_new_parley_takes_the_first_slug_that_no_parley_of_the_store_has_in_any_status() {
    let base = "decide-the-levels-and-shades-of-the-map";
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox);
    let path = fixtures.join("watch-project.jsonl");
    let mut store: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let parleys = store["value"]["parleys"].as_array_mut().unwrap();
    for (id, slug, status) in [
        (20, base.to_owned(), "done"),
        (21, format!("{base}-2"), "dropped"),
    ] {
        parleys.push(json!({
            "id": id, "slug": slug, "title": TYPED, "goal": TYPED, "status": status, "at": 1, "by": "512"
        }));
    }
    fs::write(&path, format!("{store}\n")).unwrap();
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "the work items and the parleys", |model| {
        model
            .watched_store()
            .is_some_and(|store| store.items.len() == 4 && store.parleys.len() >= 3)
    });
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    let slug = format!("{base}-3");
    let spawn = spawned(&host, &mut app);
    assert_eq!(requests(&host, &["ask"])[0]["parley"]["slug"], slug);
    assert_eq!(spawn["name"], format!("envoy: {slug}"));
    assert_eq!(spawn["serves"], json!({ "parley": slug }));
    assert!(
        spawn["prompt"]
            .as_str()
            .unwrap()
            .contains(&format!("Task:\nslug: {slug}\n")),
        "the prompt has no line slug: {slug}"
    );
}

/// The app on the fake host whose `ask round` fails, and whose `item set` replies `item_set` when it is given, with
/// the new screen open.
fn open_with_a_failing_create(sandbox: &Sandbox, item_set: Option<&str>) -> (Host, App) {
    let fixtures = fixtures(sandbox);
    fs::write(
        fixtures.join("ask-round.jsonl"),
        "{\"ok\":false,\"error\":\"The parley decide-the-levels-and-shades-of-the-map exists\"}\n",
    )
    .unwrap();
    if let Some(item_set) = item_set {
        fs::write(fixtures.join("item-set.jsonl"), item_set).unwrap();
    }
    let host = Host::serve(sandbox, "orda", &fixtures);
    let mut app = start(sandbox);
    wait_until(&mut app, "the work items", |model| {
        model
            .watched_store()
            .is_some_and(|store| store.items.len() == 4)
    });
    press(&mut app, KeyCode::Char('n'));

    (host, app)
}

#[test]
fn a_parley_whose_create_fails_shows_its_error_spawns_nothing_and_drops_its_typed_work_item() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_with_a_failing_create(&sandbox, None);
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(
            "The parley decide-the-levels-and-shades-of-the-map exists".to_owned()
        ))
    );
    assert!(matches!(app.model().view(), View::New(_)));
    assert!(!app.model().starting());
    assert_eq!(requests(&host, &["ask"]).len(), 1);
    assert_eq!(requests(&host, &["spawn"]), Vec::<Value>::new());
    assert_eq!(
        item_sets(&host),
        [json!({ "type": "item", "action": "set", "caller": "orda", "id": 7, "state": "dropped" })]
    );
}

#[test]
fn a_drop_that_fails_after_a_failed_create_shows_after_the_error_of_the_create() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_with_a_failing_create(
        &sandbox,
        Some("{\"ok\":false,\"error\":\"The store is locked\"}\n"),
    );
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(
            "The parley decide-the-levels-and-shades-of-the-map exists; The store is locked"
                .to_owned()
        ))
    );
    assert_eq!(item_sets(&host).len(), 1);
}

#[test]
fn a_parley_on_a_work_item_of_the_store_whose_create_fails_drops_no_work_item() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_with_a_failing_create(&sandbox, None);
    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(requests(&host, &["ask"])[0]["item"], 1);
    assert_eq!(requests(&host, &["spawn"]), Vec::<Value>::new());
    assert_eq!(requests(&host, &["item"]), Vec::<Value>::new());
}

#[test]
fn enter_with_khan_adds_a_typed_work_item_to_the_store_then_spawns_khan_that_serves_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox);
    // Khan takes no room of the parley view.
    app.update(&Event::Resize(160, 40));
    type_text(&mut app, &format!("  {TYPED} "));
    presses(&mut app, &[KeyCode::Tab, KeyCode::Down, KeyCode::Enter]);

    let spawn = spawned(&host, &mut app);
    check_spawn(
        &spawn,
        &sandbox,
        "khan",
        &["khan"],
        &format!("item 7: {TYPED}"),
    );
    assert_eq!(spawn["serves"], json!({ "item": 7 }));

    let sent = requests(&host, &["item", "spawn"]);
    assert_eq!(sent.len(), 2);
    assert_eq!(
        sent[0],
        json!({ "type": "item", "action": "add", "caller": "orda", "title": TYPED })
    );

    wait_until(&mut app, "home", |model| *model.view() == View::Home);
}

#[test]
fn enter_on_khan_starts_on_the_work_item_that_the_key_line_names_at_50_columns() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox);
    // With an empty typed line, `↓` selects a work item, and the focus then goes to `khan`: the work item keeps `▸`.
    presses(
        &mut app,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Tab, KeyCode::Down],
    );
    let rows = screen_of(&app, 50, 14);
    assert_eq!(
        rows[5].trim_end(),
        "▸ ○ item    3 · Archive librlm and pi-rlm    inbox"
    );
    assert_eq!(rows[13].trim_end(), "tab · enter start on item · esc back");

    press(&mut app, KeyCode::Enter);
    check_spawn(
        &spawned(&host, &mut app),
        &sandbox,
        "khan",
        &["khan"],
        "item 3: Archive librlm and pi-rlm",
    );
    assert_eq!(spawned(&host, &mut app)["serves"], json!({ "item": 3 }));
    assert_eq!(requests(&host, &["item"]), Vec::<Value>::new());
}

#[test]
fn khan_on_the_item_of_a_contract_gets_its_id_and_its_title_and_serves_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox);
    presses(
        &mut app,
        &[
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Down,
            KeyCode::Tab,
            KeyCode::Down,
            KeyCode::Enter,
        ],
    );

    check_spawn(
        &spawned(&host, &mut app),
        &sandbox,
        "khan",
        &["khan"],
        "item 4: orda: agents, a todo and a view",
    );
    assert_eq!(spawned(&host, &mut app)["serves"], json!({ "item": 4 }));
    assert_eq!(requests(&host, &["item"]), Vec::<Value>::new());
}

/// Writes `table` as the user table of the models of the roles of `sandbox`.
fn write_user_table(sandbox: &Sandbox, table: &Value) {
    let dir = sandbox.config.join("workflows");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("agents.json"), table.to_string()).unwrap();
}

/// Writes `table` as the saved table of the models of the roles of `sandbox`.
fn write_saved_table(sandbox: &Sandbox, table: &Value) {
    let dir = sandbox.state.join("orda").join(".workflows");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("agents.json"), table.to_string()).unwrap();
}

/// The provider, the model and the thinking level of `spawn`.
fn engine(spawn: &Value) -> (&str, &str, Option<&str>) {
    (
        spawn["provider"].as_str().unwrap(),
        spawn["model"].as_str().unwrap(),
        spawn
            .get("thinking")
            .map(|thinking| thinking.as_str().unwrap()),
    )
}

#[test]
fn an_envoy_takes_the_model_and_the_thinking_of_its_role_in_the_user_table() {
    let sandbox = Sandbox::new();
    write_user_table(
        &sandbox,
        &json!({
            "*": { "model": "openai/gpt-5", "thinking": "low" },
            "envoy": { "model": "claude-pool/claude-fable-5-2", "thinking": "high" }
        }),
    );
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    let spawn = spawned(&host, &mut app);
    assert_eq!(
        engine(&spawn),
        ("claude-pool", "claude-fable-5-2", Some("high"))
    );
    assert_eq!(spawn["callerThinking"], "high");
}

#[test]
fn khan_takes_the_fields_of_every_role_and_splits_the_model_on_its_first_slash() {
    let sandbox = Sandbox::new();
    write_user_table(
        &sandbox,
        &json!({ "*": { "model": "openrouter/qwen/qwen-3", "thinking": "medium" } }),
    );
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Down, KeyCode::Enter]);

    assert_eq!(
        engine(&spawned(&host, &mut app)),
        ("openrouter", "qwen/qwen-3", Some("medium"))
    );
}

#[test]
fn the_saved_table_wins_over_the_user_table_field_by_field() {
    let sandbox = Sandbox::new();
    write_saved_table(
        &sandbox,
        &json!({ "envoy": { "model": "openai/fable-5-2" } }),
    );
    write_user_table(
        &sandbox,
        &json!({ "envoy": { "model": "anthropic/opus-5-5", "thinking": "xhigh" } }),
    );
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        engine(&spawned(&host, &mut app)),
        ("openai", "fable-5-2", Some("xhigh"))
    );
}

#[test]
fn a_table_thinking_level_with_no_table_model_keeps_the_model_of_the_host_agent() {
    let sandbox = Sandbox::new();
    write_user_table(&sandbox, &json!({ "khan": { "thinking": "low" } }));
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Down, KeyCode::Enter]);

    assert_eq!(
        engine(&spawned(&host, &mut app)),
        ("anthropic", "claude-opus-4-5", Some("low"))
    );
}

#[test]
fn a_table_model_with_no_provider_fails_the_start() {
    let sandbox = Sandbox::new();
    write_user_table(&sandbox, &json!({ "envoy": { "model": "fable-5-2" } }));
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(
            "agents.json: envoy.model must be <provider>/<id>, not fable-5-2".to_owned()
        ))
    );
    assert!(matches!(app.model().view(), View::New(_)));
    assert_eq!(requests(&host, &["spawn"]), Vec::<Value>::new());
}

#[test]
fn a_table_that_does_not_parse_fails_the_start_with_its_path() {
    let sandbox = Sandbox::new();
    let dir = sandbox.config.join("workflows");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("agents.json"), "{").unwrap();
    let (host, mut app) = open(&sandbox);
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    wait_until(&mut app, "the error", |model| model.note().is_some());
    let Some(Note::Failed(error)) = app.model().note() else {
        panic!("no error: {:?}", app.model().note());
    };
    assert!(
        error.starts_with(&format!("{}: ", dir.join("agents.json").display())),
        "{error}"
    );
    assert_eq!(requests(&host, &["spawn"]), Vec::<Value>::new());
}

#[test]
fn with_no_host_enter_and_the_watch_start_the_host_once_with_harness_tree() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        fake_calls(&sandbox, &mut app, "harness", 1),
        [["--host", "orda", "tree", "--json"]]
    );
    let host = Host::serve(&sandbox, "orda", &fixtures(&sandbox));

    assert_eq!(
        spawned(&host, &mut app)["name"],
        "envoy: decide-the-levels-and-shades-of-the-map"
    );
    wait_until(&mut app, "the parley view", |model| {
        matches!(model.view(), View::Parley(_))
    });
    // The start of the watch and the start of `enter` waited for one another: the second found the host.
    assert_eq!(fake_calls(&sandbox, &mut app, "harness", 1).len(), 1);
}

#[test]
fn a_start_that_fails_shows_its_error_and_stays_on_the_new_screen() {
    let sandbox = Sandbox::new();
    fs::write(sandbox.home.join("harness.fail"), "no harness here\n").unwrap();
    let mut app = start(&sandbox);
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("no harness here".to_owned()))
    );
    assert!(matches!(app.model().view(), View::New(_)));
    assert!(!app.model().starting());
    assert_eq!(
        screen_of(&app, 40, 14)[13],
        format!("{:40}", "no harness here")
    );
}

#[test]
fn a_long_start_error_shows_its_start_on_the_key_line() {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("harness.fail"),
        "The harness host of orda runs version 0.5.0, but version 0.6.1 is installed.\n\
         Stop the host so it starts again with the installed version: harness --host orda stop\n",
    )
    .unwrap();
    let mut app = start(&sandbox);
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, TYPED);
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(
        screen_of(&app, 40, 14),
        screen("New, a start that fails (40 columns)")
    );
    assert_eq!(
        screen_of(&app, 100, 18),
        screen("New, a start that fails (100 columns)")
    );

    // The error wraps on two rows at 160 columns, and both rows have the color of an error.
    let mut wide = terminal(160, 13);
    draw(&mut wide, &app);
    let rows = rows(&wide);
    assert!(
        rows[11].starts_with(" The harness host of orda runs version 0.5.0"),
        "{rows:#?}"
    );
    assert!(
        rows[11].trim_end().ends_with("harness --host orda") && rows[12].trim_end() == " stop",
        "{rows:#?}"
    );
    assert_eq!(wide.backend().buffer()[(1, 11)].fg, ERROR);
    assert_eq!(wide.backend().buffer()[(1, 12)].fg, ERROR);

    // With fewer rows than the error needs, its last row ends in `…`, and its start shows.
    let mut low = terminal(40, 8);
    draw(&mut low, &app);
    let rows = crate::support::rows(&low);
    assert!(
        rows[5].starts_with("The harness host of orda runs version"),
        "{rows:#?}"
    );
    assert!(rows[7].trim_end().ends_with('…'), "{rows:#?}");
}

/// A model on the project `orda` with an empty read and no store.
fn bare() -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.read("orda", Ok(Runs::default()));
    model
}

/// The store with the parley `slug` titled `title` in `status`, with no ask, and the open work item 5 that it shapes, at
/// `ready` for a contract, else at `shaping`.
fn store(slug: &str, title: &str, status: &str) -> Store {
    let stage = if status == "contract" {
        "ready"
    } else {
        "shaping"
    };

    serde_json::from_value(store_event(json!({
        "parleys": [{
            "id": 1, "slug": slug, "title": title, "goal": "A goal", "status": status, "at": 1, "by": "orda"
        }],
        "items": [{
            "id": 5, "title": title, "state": "open", "stage": stage, "needsYou": false, "at": 1, "by": "orda",
            "edges": [{ "from": format!("parley:{slug}"), "kind": "shapes", "to": "item:5", "at": 1, "by": "orda" }]
        }]
    })))
    .unwrap()
}

/// A model on the project `orda` with the new screen open, and the contract `c` with its work item 5.
fn model() -> Model {
    let mut model = bare();
    model.set_store(Link::Watched(Served::Store(store(
        "c", "The c", "contract",
    ))));
    model.open_new();
    model
}

/// The focus of the new screen of `model`, its selected `with`, and the index of its selected work item.
fn selection(model: &Model) -> (Section, With, Option<usize>) {
    let View::New(view) = model.view() else {
        panic!("not on the new screen")
    };

    (view.focus, view.with.clone(), view.cursor(&model.items()))
}

#[test]
fn down_past_the_last_work_item_moves_to_with_and_up_moves_back() {
    let mut model = model();
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::Item, With::Parley, Some(0)));
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Parley, Some(0)));

    // `↓` on the last row of `with` does nothing.
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Khan, Some(0)));
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Khan, Some(0)));

    model.move_cursor(Move::Up);
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::Item, With::Parley, Some(0)));

    // `↑` on the typed line does nothing.
    model.move_cursor(Move::Up);
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::Item, With::Parley, None));
}

#[test]
fn down_into_with_selects_parley_whatever_was_selected() {
    let mut model = model();
    model.tab(Turn::Next);
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Khan, None));

    // After `tab` back to the work item, the arrows move in the work items.
    model.tab(Turn::Next);
    assert_eq!(selection(&model), (Section::Item, With::Khan, None));
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::Item, With::Khan, Some(0)));
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::Item, With::Khan, None));

    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Parley, Some(0)));
}

/// `model` with the workflows `ship` and `fix` from `outline`: the rows of `with` are `parley`, `khan`, `ship`,
/// `custom` and the row of `fix`.
fn outlined(mut model: Model) -> Model {
    assert!(model.outlined("orda", Ok(scripts(&["ship", "fix"]))));
    model
}

#[test]
fn after_tab_the_arrows_move_in_with_and_up_from_its_first_row_leaves_it() {
    let mut model = outlined(model());
    model.tab(Turn::Next);
    assert_eq!(selection(&model), (Section::With, With::Parley, None));

    // The first row: `↓` moves to the next row.
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Khan, None));

    // A middle row: `↓` and `↑` stay in `with`.
    model.move_cursor(Move::Down);
    let ship = With::Workflow("ship".to_owned());
    assert_eq!(selection(&model), (Section::With, ship.clone(), None));
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::With, ship, None));

    // The last row: `↓` stays, and `↑` moves up.
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    let fix = With::Workflow("fix".to_owned());
    assert_eq!(selection(&model), (Section::With, fix.clone(), None));
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, fix, None));
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::With, With::Custom, None));

    // `↑` on the first row selects the last work item.
    for _ in 0..3 {
        model.move_cursor(Move::Up);
    }
    assert_eq!(selection(&model), (Section::With, With::Parley, None));
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::Item, With::Parley, Some(0)));
}

#[test]
fn with_no_work_item_the_arrows_move_between_the_typed_line_and_with() {
    let mut model = bare();
    model.open_new();
    assert!(model.items().is_empty());

    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Parley, None));
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::Item, With::Parley, None));

    // After `tab`, `↑` from the first row of `with` selects the typed line.
    model.tab(Turn::Next);
    model.move_cursor(Move::Down);
    assert_eq!(selection(&model), (Section::With, With::Khan, None));
    model.move_cursor(Move::Up);
    model.move_cursor(Move::Up);
    assert_eq!(selection(&model), (Section::Item, With::Parley, None));
}

#[test]
fn enter_starts_once_until_the_start_ends() {
    let mut model = model();
    // A typed text with no letter or digit starts nothing.
    model.edit(orda::model::Edit::Type('-'));
    assert_eq!(model.open(), None);

    model.edit(orda::model::Edit::Type('x'));
    let start = Start::Parley {
        slug: "x".to_owned(),
        question: "-x".to_owned(),
        title: "-x".to_owned(),
        item: None,
    };
    assert_eq!(model.open(), Some(Open::Start(start)));
    assert!(model.starting());
    assert_eq!(model.open(), None);

    // The end of a start of another project ends the start too.
    assert_eq!(model.started("other", Err("no".to_owned())), None);
    assert!(!model.starting());
    assert_eq!(model.note(), None);

    model.tab(Turn::Next);
    model.move_cursor(orda::model::map::Move::Down);
    assert_eq!(
        model.open(),
        Some(Open::Start(Start::Khan(Khan::Typed("-x".to_owned()))))
    );
    let begun = Begun {
        handle: "k".to_owned(),
        state: AgentState::Busy,
    };
    assert_eq!(model.started("orda", Ok(begun)), None);
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn a_parley_on_a_work_item_that_a_parley_shapes_starts_nothing() {
    for status in ["contract", "open"] {
        let mut model = bare();
        model.set_store(Link::Watched(Served::Store(store("c", "The c", status))));
        model.open_new();
        model.move_cursor(orda::model::map::Move::Down);
        assert_eq!(selection(&model), (Section::Item, With::Parley, Some(0)));

        assert_eq!(model.open(), None, "{status}");
        assert!(!model.starting());
    }

    // A work item that no parley of the store shapes takes a parley.
    let mut model = bare();
    let mut lone = store("c", "The c", "contract");
    lone.parleys.clear();
    model.set_store(Link::Watched(Served::Store(lone)));
    model.open_new();
    model.move_cursor(orda::model::map::Move::Down);
    assert!(matches!(
        model.open(),
        Some(Open::Start(Start::Parley { slug, .. })) if slug == "the-c"
    ));
}

#[test]
fn the_new_screen_lists_the_open_work_items_that_are_not_building_in_id_order() {
    let mut model = bare();
    let item = |id: u64, stage: &str, needs_you: bool| json!({ "id": id, "title": format!("item {id}"), "state": "open", "edges": [], "at": 1, "by": "cli", "stage": stage, "needsYou": needs_you });
    model.set_store(Link::Watched(Served::Store(
        serde_json::from_value(store_event(json!({ "items": [
            item(1, "inbox", false),
            item(2, "building", false),
            item(3, "shaping", false),
            item(4, "ready", true),
            item(5, "unknown", false)
        ] })))
        .unwrap(),
    )));
    model.open_new();

    let listed: Vec<(u64, &str, String)> = model
        .items()
        .into_iter()
        .map(|item| {
            let title = HomeLine::Item(item.item).title().into_owned();
            (item.item.id, item.item.stage.as_str(), title)
        })
        .collect();
    assert_eq!(
        listed,
        [
            (1, "inbox", "1 · item 1".to_owned()),
            (3, "shaping", "3 · item 3".to_owned()),
            (4, "ready", "4 · item 4".to_owned()),
            (5, "unknown", "5 · item 5".to_owned()),
        ]
    );
}

#[test]
fn enter_on_the_contract_of_a_ready_card_opens_the_new_screen_on_its_work_item() {
    let mut model = bare();
    model.set_store(Link::Watched(Served::Store(store(
        "c", "The c", "contract",
    ))));
    model.set_host(orda::model::Host::Watched(orda::model::Watch {
        agents: Vec::new(),
        children: Vec::new(),
        version: orda::host::VERSION,
        live: 0,
        sessions: Vec::new(),
    }));
    assert!(model.toggle_board());
    assert_eq!(model.open(), None);
    assert!(matches!(model.view(), View::Parley(_)));
    model.open_contract("c");

    let View::New(view) = model.view() else {
        panic!("no new screen: {:?}", model.view())
    };
    assert_eq!(view.focus, Section::With);
    let items = model.items();
    let item = view.cursor(&items).map(|index| items[index].item.id);
    assert_eq!(item, Some(5));
}

#[test]
fn a_parley_from_typed_text_shows_the_title_of_its_parley_once_the_store_has_it() {
    let mut model = model();
    for char in "levels".chars() {
        model.edit(orda::model::Edit::Type(char));
    }
    assert!(matches!(model.open(), Some(Open::Start(_))));
    let begun = Begun {
        handle: "p".to_owned(),
        state: AgentState::Busy,
    };
    assert_eq!(
        model.started("orda", Ok(begun)),
        Some(Open::Parley("p".to_owned()))
    );
    let top = |model: &Model| {
        let View::Parley(view) = model.view() else {
            panic!("no parley view")
        };
        let (left, _) = views::parley::top(view, None, 100, false);
        left.to_string()
    };
    assert_eq!(top(&model), "parley  levels");

    model.set_store(Link::Watched(Served::Store(store(
        "levels",
        "The levels of the map",
        "open",
    ))));
    assert_eq!(top(&model), "parley  The levels of the map");

    model.set_store(Link::Watched(Served::Store(Store::default())));
    assert_eq!(top(&model), "parley  levels");
}

/// The rows of the body of `terminal` that have the selected background.
fn backgrounds(terminal: &ratatui::Terminal<ratatui::backend::TestBackend>) -> Vec<u16> {
    let buffer = terminal.backend().buffer();
    (1..buffer.area.height - 1)
        .filter(|&y| buffer[(1, y)].bg == BACKGROUND)
        .collect()
}

/// Whether the cell at `x`, `y` of `terminal` is `▸` in the accent color, with no background.
fn picked(terminal: &ratatui::Terminal<ratatui::backend::TestBackend>, x: u16, y: u16) -> bool {
    let cell = &terminal.backend().buffer()[(x, y)];
    cell.symbol() == "▸" && cell.fg == ACCENT && cell.bg == Color::Reset
}

#[test]
fn draws_the_styles_of_the_new_screen() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open(&sandbox);
    type_text(&mut app, "ab");
    let mut terminal = terminal(100, 18);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    let bold = |x: u16, y: u16| buffer[(x, y)].modifier.contains(Modifier::BOLD);

    // The top line and the heading of the focus are bold white; the other heading is muted.
    assert!(bold(1, 0) && buffer[(1, 0)].fg == TEXT);
    assert!(bold(1, 2) && buffer[(1, 2)].fg == TEXT);
    assert_eq!(buffer[(1, 8)].fg, MUTED);

    // Only the typed line is selected across the view; `parley` has `▸`. `›` is muted and the caret has the accent
    // color.
    assert_eq!(buffer[(98, 3)].bg, BACKGROUND);
    assert_eq!(backgrounds(&terminal), [3]);
    assert!(picked(&terminal, 1, 9));
    assert_eq!(buffer[(1, 3)].fg, MUTED);
    assert_eq!(buffer[(5, 3)].symbol(), "▏");
    assert_eq!(buffer[(5, 3)].fg, ACCENT);

    // The open mark of a work item and its stage have the color of the mark, and the descriptions are muted.
    assert_eq!(buffer[(3, 6)].symbol(), "○");
    assert_eq!(buffer[(3, 6)].fg, MUTED);
    assert_eq!(buffer[(94, 6)].symbol(), "r");
    assert_eq!(buffer[(94, 6)].fg, MUTED);
    assert_eq!(buffer[(16, 9)].fg, MUTED);

    // `↓` from the typed text moves the focus to `with`: the heading of `with` is bold white, `parley` has the
    // background, and no work item has `▸`.
    press(&mut app, KeyCode::Down);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(1, 2)].fg, MUTED);
    assert_eq!(buffer[(1, 8)].fg, TEXT);
    assert_eq!(backgrounds(&terminal), [9]);
    assert!((3..8).all(|y| !picked(&terminal, 1, y)));
    assert_eq!(buffer[(1, 9)].symbol(), " ");

    // From an empty line, `↓` selects the first work item, and after tab it has `▸`.
    presses(
        &mut app,
        &[KeyCode::Up, KeyCode::Backspace, KeyCode::Backspace],
    );
    presses(&mut app, &[KeyCode::Down, KeyCode::Tab]);
    draw(&mut terminal, &app);
    assert_eq!(backgrounds(&terminal), [9]);
    assert!(picked(&terminal, 1, 4));
}

#[test]
fn alt_n_on_the_new_screen_is_esc_then_n() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    wait_until(
        &mut app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() == 7),
    );
    presses(&mut app, &[KeyCode::Down, KeyCode::Tab]);
    for _ in 0..5 {
        press(&mut app, KeyCode::Down);
    }
    assert!(
        matches!(app.model().view(), View::New(view) if view.with == With::Custom && view.cursor(&app.model().items()).is_some())
    );
    type_text(&mut app, TYPED);

    app.update(&Event::Key(KeyEvent::new(
        KeyCode::Char('n'),
        KeyModifiers::ALT,
    )));
    let View::New(view) = app.model().view() else {
        panic!("not on the new screen: {:?}", app.model().view())
    };
    assert_eq!(
        (
            view.text.as_str(),
            view.cursor(&app.model().items()),
            &view.with,
            view.focus
        ),
        ("", None, &With::Parley, Section::Item)
    );
}

#[test]
fn one_other_workflow_draws_as_the_row_of_the_other_workflows() {
    let mut model = model();
    assert!(model.outlined("orda", Ok(scripts(&["fix"]))));
    model.tab(Turn::Next);
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Right);
    let View::New(view) = model.view() else {
        unreachable!()
    };
    assert_eq!(view.with, With::Workflow("fix".to_owned()));

    let mut terminal = terminal(100, 18);
    let Ok(_) = terminal.draw(|frame| views::draw(frame, &model));
    let rows = rows(&terminal);
    let y = rows.iter().position(|row| row.trim() == "fix").unwrap();
    let cell = &terminal.backend().buffer()[(3, u16::try_from(y).unwrap())];
    assert_eq!(cell.symbol(), "f");
    assert!(cell.modifier.contains(Modifier::BOLD) && cell.fg == TEXT);
}

/// The ID and the title of the selected work item, item 1, after the workflows and `↓` on the new screen of `open_on`.
fn select_todo(app: &mut App) -> (String, String) {
    wait_until(
        app,
        "the workflows",
        |model| matches!(model.view(), View::New(view) if view.rows().len() >= 7),
    );
    press(app, KeyCode::Down);
    let model = app.model();
    let View::New(view) = model.view() else {
        panic!("{:?}", model.view())
    };
    let items = model.items();
    let Some(Item { item, .. }) = view.cursor(&items).map(|index| items[index]) else {
        panic!("{items:?}")
    };
    assert_eq!(item.id, 1);

    (item.id.to_string(), item.title.clone())
}

#[test]
fn r_runs_ship_on_a_work_item_with_its_item_label_as_what_it_serves() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    let (id, text) = select_todo(&mut app);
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
            &format!("item:{id}"),
            "--repo",
            &repo
        ]
    );
    // The work item goes on stdin, and no argument holds it.
    assert_eq!(start_stdin(&sandbox), text);
}

#[test]
fn a_start_on_a_work_item_that_fails_keeps_the_work_item() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    select_todo(&mut app);
    pick(&mut app, 3);
    fs::write(sandbox.home.join("workflows.fail"), "No such workflow\n").unwrap();
    press(&mut app, KeyCode::Char('R'));

    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("No such workflow".to_owned()))
    );
    assert!(
        !host
            .requests()
            .iter()
            .any(|request| request["type"] == "item" && request["action"] == "set"),
        "{:?}",
        host.requests()
    );
}

#[test]
fn r_runs_the_chain_of_custom_on_a_work_item_with_its_item_label_as_what_it_serves() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_on(&sandbox, Some(&fixture("new")));
    let (id, text) = select_todo(&mut app);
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
            &format!("item:{id}"),
            "--repo",
            &repo
        ]
    );
    // The work item goes on stdin, and no argument holds it.
    assert_eq!(start_stdin(&sandbox), text);
}
