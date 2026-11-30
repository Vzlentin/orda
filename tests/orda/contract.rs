use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;
use orda::day::Zone;
use orda::model::agent::Note;
use orda::model::new::Section;
use orda::model::{
    Ended, HarnessHost, HomeKey, HomeLine, Host, Label, Mode, Model, Place, Run, Runs, State, View,
};
use orda::project::{Event, ItemStage, ItemState, ParleyStatus, Removed, Served, Store, StoreItem};
use orda::runs;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::preview::{CONTRACT_ITEM, pick, start_args, start_with as start_preview};
use crate::support::{
    Host as FakeHost, NOW, Sandbox, fake_projects, fixture, fixtures_from, press, presses, screen,
    screen_of, select, status, store_event, until, wait_until,
};

/// The app on the project `orda`, with a host whose store has the parleys of the fixtures of `contract`: the contracts
/// `levels-and-shades`, `orda-agents-a-todo-and-a-view`, whose slug the running khan of the runs of `contract` serves,
/// and `the-map-of-a-run`, whose slug its done ship serves, and the open parley `fix-the-map` with no envoy. Its
/// runs are those of the fixtures of `workflows`. It waits until the store and the runs came.
fn start_with(sandbox: &Sandbox, workflows: &str) -> (FakeHost, App) {
    start_on(sandbox, &fixtures_from(sandbox, "contract"), workflows)
}

/// The app of `start_with`, with a host that serves the fixtures in `fixtures`.
fn start_on(sandbox: &Sandbox, fixtures: &Path, workflows: &str) -> (FakeHost, App) {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let host = FakeHost::serve(sandbox, "orda", fixtures);
    let mut app = App::start(sandbox.fake(&repo, &fixture(workflows)), None).unwrap();
    wait_until(&mut app, "the store, the tree and the runs", |model| {
        !model.parleys().is_empty() && matches!(model.host(), Host::Watched(_)) && !model.reading()
    });

    (host, app)
}

/// The app of `start_with` with the runs of the fixtures of `contract`.
fn start(sandbox: &Sandbox) -> (FakeHost, App) {
    start_with(sandbox, "contract")
}

/// The store of the fixtures of `contract`.
fn contract_store() -> Store {
    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("contract/watch-project.jsonl")).unwrap())
            .unwrap();
    serde_json::from_value(line["value"].clone()).unwrap()
}

/// Sends the event of the store with the lists of `value`, and the other lists empty.
pub fn push(host: &FakeHost, value: Value) {
    host.push(
        "watch-project",
        &json!({ "event": store_event(value) }).to_string(),
    );
}

#[test]
fn home_shows_an_open_parley_with_no_agent_and_no_line_for_a_contract() {
    let sandbox = Sandbox::new();
    let (_host, app) = start(&sandbox);

    let parleys: Vec<&str> = app
        .model()
        .home()
        .iter()
        .filter_map(|line| match line {
            HomeLine::Parley(parley) => Some(parley.slug.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(parleys, ["fix-the-map"]);
    assert_eq!(
        app.model()
            .parleys()
            .iter()
            .filter(|parley| parley.contract)
            .count(),
        3
    );
}

#[test]
fn a_contract_that_is_done_or_dropped_leaves_the_parleys() {
    for status in ["done", "dropped"] {
        let sandbox = Sandbox::new();
        let (host, mut app) = start(&sandbox);

        push(
            &host,
            json!({ "parleys": [{
                "id": 1, "slug": "levels-and-shades", "title": "Decide the levels and shades",
                "goal": "One shade a level", "status": status, "design_sense": "none", "at": 2, "by": "orda"
            }] }),
        );
        wait_until(&mut app, "no contract levels-and-shades", |model| {
            model.parley("levels-and-shades").is_none()
        });
    }
}

/// The key line of `app` at 100 columns.
fn key_line(app: &App) -> String {
    screen_of(app, 100, 10)[9].trim().to_owned()
}

#[test]
fn d_on_an_open_parley_of_home_sends_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));

    presses(&mut app, &[KeyCode::Char('d'), KeyCode::Char('y')]);
    assert_eq!(app.model().mode(), Mode::Commands);
    app.receive(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "parley" && request["type"] != "item")
    );
}

#[test]
fn x_then_y_on_an_open_parley_of_home_sends_one_drop_and_another_key_cancels_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));
    assert_eq!(
        key_line(&app),
        "enter open · n new · b board · K knowledge · t answer · x drop · tab library · q quit"
    );
    assert_eq!(
        screen_of(&app, 40, 10)[9].trim_end(),
        "enter open · x drop · tab library"
    );

    for cancel in [KeyCode::Char('n'), KeyCode::Esc, KeyCode::Down] {
        select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));
        press(&mut app, KeyCode::Char('x'));
        assert_eq!(app.model().mode(), Mode::Confirm, "{cancel:?}");
        assert_eq!(key_line(&app), "drop Fix the map? y/n", "{cancel:?}");
        press(&mut app, cancel);
        assert_eq!(app.model().mode(), Mode::Commands, "{cancel:?}");
    }
    app.receive(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "parley")
    );

    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    let first = host.requests_of("parley", &mut app, 1);
    app.receive(Duration::from_millis(100));
    let sent: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "parley")
        .collect();
    assert_eq!(sent, first);
    assert_eq!(
        sent,
        [
            json!({ "type": "parley", "action": "end", "caller": "orda", "slug": "fix-the-map", "status": "dropped" })
        ]
    );
}

/// Sends the event of the store with the work item 21 in `state`, which the parleys `slugs` shape, and waits until the
/// store has it. A done item comes open first, so that its leave of the open items shows that the event came.
fn push_item(host: &FakeHost, app: &mut App, state: &str, slugs: &[&str]) {
    let edges: Vec<Value> = slugs
        .iter()
        .map(|slug| {
            json!({ "from": format!("parley:{slug}"), "kind": "shapes", "to": "item:21", "at": 1, "by": "cli" })
        })
        .collect();
    let item = |state: &str, stage: &str| {
        json!({ "items": [{
            "id": 21, "title": "Fix the map", "state": state, "edges": edges, "at": 1, "stage": stage,
            "needsYou": false
        }] })
    };
    push(host, item("open", "shaping"));
    wait_until(app, "the work item", |model| {
        model.store_items().iter().any(|item| item.id == 21)
    });
    if state != "open" {
        push(host, item(state, state));
        wait_until(app, "the end of the work item", |model| {
            model.store_items().iter().all(|item| item.id != 21)
        });
    }
}

/// The drops of parleys and the sets of work items that `host` got, in order.
fn drops(host: &FakeHost) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| {
            request["type"] == "parley" || (request["type"] == "item" && request["action"] == "set")
        })
        .collect()
}

#[test]
fn x_then_y_on_a_parley_that_alone_shapes_an_open_item_drops_the_parley_then_the_item() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    push_item(&host, &mut app, "open", &["fix-the-map", "gone"]);
    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));

    press(&mut app, KeyCode::Char('x'));
    assert_eq!(key_line(&app), "drop Fix the map and its item? y/n");
    assert_eq!(
        screen_of(&app, 30, 10)[9].trim_end(),
        "drop Fix th… and its item? y/n"
    );
    press(&mut app, KeyCode::Char('n'));
    app.receive(Duration::from_millis(100));
    assert_eq!(drops(&host), Vec::<Value>::new());

    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    until_drops(&host, &mut app, 2);
    app.receive(Duration::from_millis(100));
    assert_eq!(
        drops(&host),
        [
            json!({ "type": "parley", "action": "end", "caller": "orda", "slug": "fix-the-map", "status": "dropped" }),
            json!({ "type": "item", "action": "set", "caller": "orda", "id": 21, "state": "dropped" }),
        ]
    );
}

/// Waits until `host` got `count` drops.
fn until_drops(host: &FakeHost, app: &mut App, count: usize) {
    until(
        || {
            if drops(host).len() >= count {
                return Some(());
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no {count} drops: {:?}", drops(host)),
    );
}

#[test]
fn x_on_a_parley_whose_item_another_parley_shapes_or_is_done_drops_only_the_parley() {
    for (state, slugs) in [
        ("open", &["fix-the-map", "levels-and-shades"][..]),
        ("done", &["fix-the-map"][..]),
    ] {
        let sandbox = Sandbox::new();
        let (host, mut app) = start(&sandbox);
        push_item(&host, &mut app, state, slugs);
        select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));

        press(&mut app, KeyCode::Char('x'));
        assert_eq!(key_line(&app), "drop Fix the map? y/n", "{state}");
        press(&mut app, KeyCode::Char('y'));
        until_drops(&host, &mut app, 1);
        app.receive(Duration::from_millis(100));
        assert_eq!(
            drops(&host),
            [
                json!({ "type": "parley", "action": "end", "caller": "orda", "slug": "fix-the-map", "status": "dropped" })
            ],
            "{state}"
        );
    }
}

#[test]
fn a_drop_that_the_host_refuses_shows_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_from(&sandbox, "contract");
    let refusal = "Parley fix-the-map is dropped: only an open parley or a contract ends";
    fs::write(
        fixtures.join("parley-end.jsonl"),
        format!("{}\n", json!({ "ok": false, "error": refusal })),
    )
    .unwrap();
    let (host, mut app) = start_on(&sandbox, &fixtures, "contract");
    push_item(&host, &mut app, "open", &["fix-the-map"]);
    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));

    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    wait_until(&mut app, "the refusal", |model| model.note().is_some());
    assert_eq!(key_line(&app), refusal);
    app.receive(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "item" || request["action"] != "set")
    );
}

#[test]
fn with_no_store_home_shows_no_parley_and_no_contract() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let mut app = App::start(sandbox.fake(&repo, &fixture("contract")), None).unwrap();
    wait_until(&mut app, "the runs", |model| !model.reading());

    assert!(app.model().parleys().is_empty());
    assert!(
        !app.model()
            .home()
            .iter()
            .any(|line| matches!(line, HomeLine::Parley(_))),
    );
}

#[test]
fn the_new_screen_lists_each_open_work_item_that_is_not_building_once() {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("stages/watch-project.jsonl")).unwrap())
            .unwrap();
    model.set_store(Link::Watched(Served::Store(
        serde_json::from_value(line["value"].clone()).unwrap(),
    )));
    model.read("orda", Ok(Runs::default()));
    model.open_new();

    // Item 2, which the contract `export-the-board` shapes, shows once, and needs you; item 4, which an agent builds,
    // does not show.
    let items: Vec<(u64, &str, bool)> = model
        .items()
        .into_iter()
        .map(|item| {
            (
                item.item.id,
                item.item.stage.as_str(),
                item.parley.is_some(),
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            (1, "inbox", false),
            (2, "ready", true),
            (3, "shaping", true)
        ]
    );
    assert_eq!(
        HomeLine::Item(model.items()[1].item).mark(),
        orda::model::Mark::NeedsYou
    );
}

#[test]
fn enter_on_a_ready_card_of_the_board_opens_the_contract_screen_from_the_store() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    push(
        &host,
        json!({ "items": [{
            "id": 8, "title": "Decide the levels and shades", "state": "open", "stage": "ready", "needsYou": false,
            "at": 1, "by": "cli",
            "edges": [{ "from": "parley:levels-and-shades", "kind": "shapes", "to": "item:8", "at": 1, "by": "cli" }]
        }] }),
    );
    wait_until(&mut app, "the work item", |model| {
        !model.store_items().is_empty()
    });
    presses(&mut app, &[KeyCode::Char('b'), KeyCode::Enter]);

    let View::Parley(view) = app.model().view() else {
        panic!("no contract screen");
    };
    assert_eq!(view.agent, None);
    for width in [40, 100, 160] {
        let heading = format!("Parley contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    // No key sends, and esc goes back to home.
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(app.model().draft(), None);
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);

    // Enter on the contract screen opens the new screen on its work item.
    presses(
        &mut app,
        &[KeyCode::Char('b'), KeyCode::Enter, KeyCode::Enter],
    );
    let View::New(view) = app.model().view() else {
        panic!("no new screen");
    };
    assert_eq!(view.focus, Section::With);
    let items = app.model().items();
    let item = view.cursor(&items).map(|index| items[index].item.id);
    assert_eq!(item, Some(8));
}

#[test]
fn a_run_with_a_parley_label_has_the_title_of_the_parley_also_when_it_is_done_and_with_no_store() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    let env = sandbox.fake(&repo, &fixture("contract"));
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: repo,
    };
    let mut model = Model::new(vec![project.clone()], 0, None, Zone::Fixed(0), NOW);

    let runs = runs::read(&env, &project).unwrap();
    let parley = |slug: &str| [Label::Parley(slug.to_owned())];
    assert_eq!(runs.home[0].labels, parley("orda-agents-a-todo-and-a-view"));
    assert_eq!(runs.ended[0].labels, parley("the-map-of-a-run"));
    model.set_store(Link::Watched(Served::Store(contract_store())));
    model.read("orda", Ok(runs.clone()));

    assert_eq!(model.runs()[0].title, "orda: agents, a todo and a view");
    assert_eq!(model.ended()[0].title, "orda: the map of a run");

    // With no parley of its slug in the store, a run keeps the title of workflows.
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.read("orda", Ok(runs));
    assert_eq!(model.runs()[0].title, "Build the agents of orda");

    // A store that comes after the read gives the titles, also of a parley that is done or dropped.
    let mut store = contract_store();
    for (parley, status) in store
        .parleys
        .iter_mut()
        .zip([ParleyStatus::Done, ParleyStatus::Dropped].iter().cycle())
    {
        parley.status = *status;
        parley.title.push_str(" (ended)");
    }
    model.set_store(Link::Watched(Served::Store(store)));
    assert_eq!(
        model.runs()[0].title,
        "orda: agents, a todo and a view (ended)"
    );
    assert_eq!(model.ended()[0].title, "orda: the map of a run (ended)");
    assert!(model.parleys().is_empty());

    // The titles stay after the store goes.
    model.set_store(Link::Absent);
    assert_eq!(
        model.runs()[0].title,
        "orda: agents, a todo and a view (ended)"
    );
}

#[test]
fn a_run_has_the_title_of_its_first_known_work_item_else_its_first_text_label_else_its_title() {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let run = |id: &str, labels: &[&str]| Run {
        id: id.to_owned(),
        workflow: "ship".to_owned(),
        title: "the title of workflows".to_owned(),
        status: status(State::Running),
        place: Place::Status,
        started: None,
        labels: labels.iter().copied().map(Label::from).collect(),
        branch: None,
    };

    model.read(
        "orda",
        Ok(Runs {
            home: vec![
                run("6", &["item:7"]),
                run("5", &["item:8"]),
                run("4", &["7"]),
                run("3", &["review", "item:8", "item:7"]),
                run("2", &["review"]),
                run("1", &[]),
                run("0", &["parley:not-in-the-store", "item:8"]),
            ],
            ended: Vec::new(),
        }),
    );

    // The store comes after the read of the runs.
    model.set_store(Link::Watched(Served::Store(Store {
        items: vec![StoreItem {
            id: 7,
            title: "Rename the todo states".to_owned(),
            text: None,
            state: ItemState::Open,
            edges: vec![],
            at: 1,
            stage: ItemStage::Ready,
            needs_you: false,
        }],
        ..Store::default()
    })));

    let titles: Vec<&str> = model.runs().iter().map(|run| run.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Rename the todo states",
            "the title of workflows",
            "Rename the todo states",
            "Rename the todo states",
            "review",
            "the title of workflows",
            "the title of workflows",
        ]
    );
}

#[test]
fn a_run_of_home_whose_title_is_its_workflow_has_no_title_unless_a_label_gives_one() {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let run = |id: &str, title: &str, labels: &[&str]| Run {
        id: id.to_owned(),
        workflow: "ship".to_owned(),
        title: title.to_owned(),
        status: status(State::EarlierVersion),
        place: Place::Status,
        started: None,
        labels: labels.iter().copied().map(Label::from).collect(),
        branch: None,
    };
    let ended = Ended {
        id: "0".to_owned(),
        when: None,
        workflow: "ship".to_owned(),
        title: "ship".to_owned(),
        status: status(State::Done),
        folder: None,
        labels: Vec::new(),
    };

    model.read(
        "orda",
        Ok(Runs {
            home: vec![
                run("3", "ship", &[]),
                run("2", "ship", &["item:7"]),
                run("1", "Add the todo verbs", &[]),
            ],
            ended: vec![ended],
        }),
    );
    model.set_store(Link::Watched(Served::Store(Store {
        items: vec![StoreItem {
            id: 7,
            title: "Rename the todo states".to_owned(),
            text: None,
            state: ItemState::Open,
            edges: vec![],
            at: 1,
            stage: ItemStage::Ready,
            needs_you: false,
        }],
        ..Store::default()
    })));

    let titles: Vec<&str> = model.runs().iter().map(|run| run.title.as_str()).collect();
    assert_eq!(titles, ["", "Rename the todo states", "Add the todo verbs"]);
    // The library keeps the title that workflows gives.
    assert_eq!(model.ended()[0].title, "ship");
}

#[test]
fn a_run_with_an_item_label_keeps_its_title_when_it_is_done_and_with_no_store() {
    let projects = ["orda", "other"].map(|name| HarnessHost {
        name: name.to_owned(),
        dir: PathBuf::from("/").join(name),
    });
    let mut model = Model::new(projects.to_vec(), 0, None, Zone::Fixed(0), NOW);
    let runs = || Runs {
        home: vec![Run {
            id: "1".to_owned(),
            workflow: "ship".to_owned(),
            title: "the title of workflows".to_owned(),
            status: status(State::Done),
            place: Place::Status,
            started: None,
            labels: vec![Label::Item(7)],
            branch: None,
        }],
        ended: Vec::new(),
    };
    let item = |state: ItemState| StoreItem {
        id: 7,
        title: "Rename the todo states".to_owned(),
        text: None,
        state,
        edges: vec![],
        at: 1,
        stage: ItemStage::Ready,
        needs_you: false,
    };
    model.read("orda", Ok(runs()));
    let mut store = Store {
        items: vec![item(ItemState::Open)],
        ..Store::default()
    };
    model.set_store(Link::Watched(Served::Store(store.clone())));
    assert_eq!(model.runs()[0].title, "Rename the todo states");

    // An event makes the item done: it leaves the open items, and the run keeps its title.
    store.apply(Event {
        changed: Store {
            items: vec![item(ItemState::Done)],
            ..Store::default()
        },
        removed: Removed::default(),
    });
    assert!(store.items.is_empty());
    model.set_store(Link::Watched(Served::Store(store)));
    assert_eq!(model.runs()[0].title, "Rename the todo states");

    // With no store, the run keeps the last title of the store.
    model.set_store(Link::Absent);
    model.read("orda", Ok(runs()));
    assert_eq!(model.runs()[0].title, "Rename the todo states");

    // A new store with no item 7, such as after a restart of the host, keeps it too.
    model.set_store(Link::Watched(Served::Store(Store::default())));
    assert_eq!(model.runs()[0].title, "Rename the todo states");

    // A project change forgets the titles of the project that the app left.
    assert!(model.select(1, None));
    assert!(model.select(0, None));
    model.read("orda", Ok(runs()));
    assert_eq!(model.runs()[0].title, "the title of workflows");
}

#[test]
fn enter_on_an_open_parley_with_no_agent_takes_it_and_spawns_an_envoy_that_serves_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    select(&mut app, HomeKey::Parley("fix-the-map".to_owned()));
    press(&mut app, KeyCode::Enter);

    wait_until(
        &mut app,
        "the parley view",
        |model| matches!(model.view(), View::Parley(view) if view.slug() == Some("fix-the-map")),
    );
    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| matches!(request["type"].as_str(), Some("parley" | "spawn")))
        .collect();
    assert_eq!(requests[0]["action"], "take");
    assert_eq!(requests[0]["caller"], "orda");
    assert_eq!(requests[0]["slug"], "fix-the-map");
    assert_eq!(requests[1]["type"], "spawn");
    assert_eq!(requests[1]["name"], "envoy: fix-the-map");
    assert_eq!(requests[1]["serves"], json!({ "parley": "fix-the-map" }));
    // The task has the slug and the room of the view, and no question.
    let prompt = requests[1]["prompt"].as_str().unwrap();
    assert_eq!(
        prompt.rsplit("</file>\nTask:\n").next(),
        Some("slug: fix-the-map\nview: 0x0")
    );
    assert_eq!(requests.len(), 2);
}

/// The slugs of the contracts that the runs of the fixtures of `built` serve.
const BUILT: [&str; 3] = [
    "levels-and-shades",
    "orda-agents-a-todo-and-a-view",
    "the-map-of-a-run",
];

/// The run of the fixtures of `built` that serves `orda-agents-a-todo-and-a-view`, at `not on main`, with the branch
/// `ship/orda-agents`.
pub const BUILT_RUN: &str = "20261113T130002-b0b0b002";

/// The app of `start_with` with the runs of the fixtures of `built`, which serve the three contracts, and with no open
/// parley in the store, once the store had the event.
pub fn start_built(sandbox: &Sandbox) -> (FakeHost, App) {
    let (host, mut app) = start_with(sandbox, "built");
    push(
        &host,
        json!({ "removed": {
            "persons": [], "rules": [], "threads": [], "parleys": [4], "asks": [], "items": []
        } }),
    );
    wait_until(&mut app, "no open parley", |model| {
        model.parleys().iter().all(|parley| parley.contract)
    });

    (host, app)
}

#[test]
fn a_run_that_serves_a_contract_has_its_title_and_its_work_item_leaves_new() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start_built(&sandbox);

    let served: Vec<_> = app
        .model()
        .runs()
        .iter()
        .flat_map(|run| run.labels.clone())
        .collect();
    assert_eq!(served, [Label::Item(8), Label::Item(9)]);
    let titles: Vec<&str> = app
        .model()
        .runs()
        .iter()
        .map(|run| run.title.as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Add a name option to hello.py",
            "Decide the levels and shades",
            "orda: agents, a todo and a view",
        ]
    );

    // The work item of a contract that a run serves is building, and leaves new.
    push(
        &host,
        json!({ "items": [{
            "id": 8, "title": "Decide the levels and shades", "state": "open", "stage": "building", "needsYou": false,
            "at": 1, "by": "cli",
            "edges": [{ "from": format!("parley:{}", BUILT[0]), "kind": "shapes", "to": "item:8", "at": 1, "by": "cli" }]
        }] }),
    );
    wait_until(&mut app, "the work item", |model| {
        !model.store_items().is_empty()
    });
    press(&mut app, KeyCode::Char('n'));
    assert!(matches!(app.model().view(), View::New(_)));
    assert_eq!(app.model().items(), []);
}

#[test]
fn the_library_has_the_title_of_the_contract_also_for_a_swept_run() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);
    press(&mut app, KeyCode::Tab);

    let titles: Vec<&str> = app
        .model()
        .ended()
        .iter()
        .map(|run| run.title.as_str())
        .collect();
    assert_eq!(
        titles,
        ["orda: agents, a todo and a view", "orda: the map of a run"]
    );
    for width in [40, 100, 160] {
        let heading = format!("Library with a built contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_map_of_a_run_from_a_contract_has_the_title_of_the_contract() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);
    select(&mut app, HomeKey::Run(BUILT_RUN.to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the map",
        |model| matches!(model.view(), View::Map(map) if map.walk.state.ready().is_some()),
    );

    for width in [40, 100, 160] {
        let heading = format!("Map of a run from a contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn r_on_the_item_of_a_contract_serves_the_item_with_the_text_of_parley_show_and_a_show_that_fails_starts_no_run()
 {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("harness.out"),
        "# orda: agents, a todo and a view\n\nThe goal.\n",
    )
    .unwrap();
    let mut app = start_preview(&sandbox, &fixture("new"), fake_projects);
    press(&mut app, KeyCode::Down);
    pick(&mut app, 4);
    press(&mut app, KeyCode::Char('R'));

    let repo = sandbox.home.join("orda").display().to_string();
    assert_eq!(
        start_args(&sandbox, &mut app),
        [
            "thermoloop",
            "--background",
            "--json",
            "--serves",
            &format!("item:{CONTRACT_ITEM}"),
            "--repo",
            &repo
        ]
    );
    // The text of the contract goes on stdin, with no `--item`: workflows gives it to the text argument.
    assert_eq!(
        crate::preview::start_stdin(&sandbox),
        "# orda: agents, a todo and a view\n\nThe goal."
    );
    assert!(
        fs::read_to_string(sandbox.home.join("harness.log"))
            .unwrap()
            .contains("--host\norda\nparley\nshow\norda-agents-a-todo-and-a-view\n"),
    );

    // A show that fails ends the start with its error, with no call of workflows.
    fs::remove_file(sandbox.home.join("start.args")).unwrap();
    fs::write(sandbox.home.join("harness.fail"), "Unknown parley\n").unwrap();
    crate::preview::open_new(&mut app);
    press(&mut app, KeyCode::Down);
    pick(&mut app, 4);
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("Unknown parley".to_owned()))
    );
    assert!(matches!(app.model().view(), View::Preview(_)));
    assert!(!sandbox.home.join("start.args").exists());
}
