use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use orda::app::App;
use orda::day::Zone;
use orda::env::{Env, Program};
use orda::host::VERSION;
use orda::model::agent::Note;
use orda::model::new::{Item, Section};
use orda::model::todo::{Classifier, Todo};
use orda::model::{HomeLine, Host, Model, Place, Project, Run, Runs, Serves, State, View, Watch};
use orda::project::{ParleyStatus, Store};
use orda::runs;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::preview::{pick, start_args, start_with as start_preview};
use crate::support::{
    Host as Served, NOW, Sandbox, fixture, fixtures_from, press, presses, screen, screen_of,
    status, store_event, wait_until,
};

/// The app on the project `orda`, with a host whose store has the parleys of the fixtures of `contract`: the contracts
/// `levels-and-shades`, `orda-agents-a-todo-and-a-view`, whose slug the running khan of the runs of `contract` serves,
/// and `the-map-of-a-run`, whose slug its done ship serves, and the open parley `fix-the-map` with no kurultai. Its
/// runs are those of the fixtures of `workflows`. It waits until the store and the runs came.
fn start_with(sandbox: &Sandbox, workflows: &str) -> (Served, App) {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
    let host = Served::serve(sandbox, "orda", &fixtures_from(sandbox, "contract"));
    let mut app = App::start(sandbox.fake(&repo, &fixture(workflows)), None).unwrap();
    wait_until(&mut app, "the store, the tree and the runs", |model| {
        !model.parleys().is_empty() && matches!(model.host(), Host::Watched(_)) && !model.reading()
    });

    (host, app)
}

/// The app of `start_with` with the runs of the fixtures of `contract`.
fn start(sandbox: &Sandbox) -> (Served, App) {
    start_with(sandbox, "contract")
}

/// The slugs of the contracts of `model`.
fn slugs(model: &Model) -> Vec<&str> {
    model
        .contracts()
        .into_iter()
        .map(|contract| contract.slug.as_str())
        .collect()
}

/// The store of the fixtures of `contract`.
fn contract_store() -> Store {
    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("contract/watch-project.jsonl")).unwrap())
            .unwrap();
    serde_json::from_value(line["value"].clone()).unwrap()
}

/// Sends the event of the store with the lists of `value`, and the other lists empty.
fn push(host: &Served, value: Value) {
    host.push(
        "watch-project",
        &json!({ "event": store_event(value) }).to_string(),
    );
}

#[test]
fn home_shows_each_contract_that_no_run_serves_and_an_open_parley_with_no_agent() {
    let sandbox = Sandbox::new();
    let (_host, app) = start(&sandbox);

    assert_eq!(slugs(app.model()), ["levels-and-shades"]);
    for width in [40, 100, 160] {
        let heading = format!("Home with a contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn home_shows_the_contracts_while_the_first_read_of_the_runs_runs() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
    let _host = Served::serve(&sandbox, "orda", &fixtures_from(&sandbox, "contract"));
    let wait = sandbox.home.join("workflows.wait");
    fs::write(&wait, "").unwrap();
    let mut app = App::start(sandbox.fake(&repo, &fixture("contract")), None).unwrap();

    wait_until(&mut app, "the contracts", |model| {
        !model.contracts().is_empty()
    });
    assert!(app.model().reading());
    assert_eq!(
        slugs(app.model()),
        [
            "levels-and-shades",
            "orda-agents-a-todo-and-a-view",
            "the-map-of-a-run"
        ]
    );

    // The read of the runs takes off each contract whose slug a run serves.
    fs::remove_file(&wait).unwrap();
    wait_until(&mut app, "the runs", |model| !model.reading());
    assert_eq!(slugs(app.model()), ["levels-and-shades"]);
}

#[test]
fn a_contract_that_ends_leaves_home() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);

    push(
        &host,
        json!({ "parleys": [{
            "id": 1, "slug": "levels-and-shades", "title": "Decide the levels and shades",
            "goal": "One shade a level", "status": "done", "design_sense": "none", "at": 2, "by": "orda"
        }] }),
    );
    wait_until(&mut app, "no contract", |model| {
        model.contracts().is_empty()
    });
}

#[test]
fn with_no_store_home_shows_no_parley_and_no_contract() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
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
fn the_new_screen_lists_the_same_contracts() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);
    press(&mut app, KeyCode::Char('n'));
    wait_until(&mut app, "the work items", |model| {
        !model.items().is_empty()
    });

    let items: Vec<&str> = app
        .model()
        .items()
        .into_iter()
        .map(|item| match item {
            Item::Contract(contract) => contract.slug.as_str(),
            Item::Todo(todo) => todo.text.as_str(),
        })
        .collect();
    assert_eq!(items, ["levels-and-shades"]);
}

#[test]
fn enter_opens_the_contract_screen_from_the_store() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);
    press(&mut app, KeyCode::Enter);

    let View::Parley(view) = app.model().view() else {
        panic!("no contract screen");
    };
    assert_eq!(view.kurultai, None);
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

    // enter there opens the new screen on the contract.
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let View::New(view) = app.model().view() else {
        panic!("no new screen");
    };
    assert_eq!(view.focus, Section::With);
    let items = app.model().items();
    let item = view.cursor(&items).map(|index| items[index]);
    assert!(
        matches!(item, Some(Item::Contract(contract)) if contract.slug == "levels-and-shades"),
        "{item:?}"
    );
}

#[test]
fn a_run_that_serves_a_parley_has_the_title_of_the_parley_and_builds_its_contract() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    let env = sandbox.fake(&repo, &fixture("contract"));
    let project = Project {
        name: "orda".to_owned(),
        dir: repo,
    };
    let mut model = Model::new(vec![project.clone()], 0, None, Zone::Fixed(0), NOW);

    let runs = runs::read(&env, &project).unwrap();
    let serves = |slug: &str| Some(Serves::Parley(slug.to_owned()));
    assert_eq!(runs.home[0].serves, serves("orda-agents-a-todo-and-a-view"));
    assert_eq!(runs.ended[0].serves, serves("the-map-of-a-run"));
    model.set_store(Link::Watched(contract_store()));
    model.read("orda", Ok(runs.clone()));

    assert_eq!(model.runs()[0].title, "orda: agents, a todo and a view");
    assert_eq!(model.ended()[0].title, "orda: the map of a run");
    assert_eq!(slugs(&model), ["levels-and-shades"]);

    // With no parley of its slug in the store, a run keeps the title of workflows.
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.read("orda", Ok(runs));
    assert_eq!(model.runs()[0].title, "Build the agents of orda");

    // A store that comes after the read gives the titles, also of a parley that is done or dropped.
    let mut store = contract_store();
    for parley in &mut store.parleys {
        parley.status = ParleyStatus::Done;
        parley.title.push_str(" (done)");
    }
    model.set_store(Link::Watched(store));
    assert_eq!(
        model.runs()[0].title,
        "orda: agents, a todo and a view (done)"
    );
    assert_eq!(model.ended()[0].title, "orda: the map of a run (done)");
    assert!(model.parleys().is_empty());
}

#[test]
fn a_run_that_serves_a_todo_has_the_text_of_the_open_todo_else_its_title() {
    let project = Project {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let run = |id: &str, todo: u64| Run {
        id: id.to_owned(),
        workflow: "ship".to_owned(),
        title: "the title of workflows".to_owned(),
        status: status(State::Running),
        place: Place::Status,
        started: None,
        serves: Some(Serves::Todo(todo)),
    };

    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("2", 7), run("1", 8)],
            ended: Vec::new(),
        }),
    );

    // The tree comes after the read of the runs.
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        todos: vec![Todo {
            id: 7,
            text: "Rename the todo states".to_owned(),
            answer: None,
        }],
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    }));

    let titles: Vec<&str> = model.runs().iter().map(|run| run.title.as_str()).collect();
    assert_eq!(titles, ["Rename the todo states", "the title of workflows"]);
}

#[test]
fn a_contract_comes_before_the_other_lines_that_need_you() {
    let project = Project {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.set_store(Link::Watched(contract_store()));
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        todos: Vec::new(),
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    }));

    // The contracts show while the first read of the runs runs, and after it, before the open parley with no agent.
    assert!(model.reading());
    let home = model.home();
    assert!(
        matches!(home[0], HomeLine::Parley(parley) if parley.slug == "levels-and-shades" && parley.contract)
    );
    assert!(
        matches!(home[3], HomeLine::Parley(parley) if parley.slug == "fix-the-map" && !parley.contract)
    );
    model.read("orda", Ok(Runs::default()));

    let home = model.home();
    assert!(matches!(home[0], HomeLine::Parley(parley) if parley.slug == "levels-and-shades"));
    assert!(matches!(home[3], HomeLine::Parley(parley) if parley.slug == "fix-the-map"));
}

#[test]
fn enter_on_an_open_parley_with_no_agent_takes_it_and_spawns_a_kurultai_that_serves_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);

    wait_until(
        &mut app,
        "the parley view",
        |model| matches!(model.view(), View::Parley(view) if view.slug == "fix-the-map"),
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
    assert_eq!(requests[1]["name"], "kurultai: fix-the-map");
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

/// The app of `start_with` with the runs of the fixtures of `built`, which serve the three contracts, and with no open
/// parley in the store, once the store had the event.
fn start_built(sandbox: &Sandbox) -> (Served, App) {
    let (host, mut app) = start_with(sandbox, "built");
    push(
        &host,
        json!({ "removed": {
            "persons": [], "rules": [], "threads": [], "held": [], "parleys": [4], "asks": []
        } }),
    );
    wait_until(&mut app, "no open parley", |model| {
        model.parleys().iter().all(|parley| parley.contract)
    });

    (host, app)
}

#[test]
fn a_run_that_serves_a_contract_has_its_title_and_the_contract_leaves_home_and_new() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);

    assert!(app.model().contracts().is_empty());
    let served: Vec<_> = app
        .model()
        .runs()
        .iter()
        .filter_map(|run| run.serves.clone())
        .collect();
    assert_eq!(
        served,
        [
            Serves::Parley(BUILT[0].to_owned()),
            Serves::Parley(BUILT[1].to_owned())
        ]
    );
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
    for width in [40, 100, 160] {
        let heading = format!("Home with a built contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    press(&mut app, KeyCode::Char('n'));
    app.receive(Duration::from_millis(300));
    assert!(
        !app.model()
            .items()
            .iter()
            .any(|item| matches!(item, Item::Contract(_))),
        "{:?}",
        app.model().items()
    );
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
    presses(&mut app, &[KeyCode::Down, KeyCode::Down, KeyCode::Enter]);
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

/// The environment of `env` with the fake `harness` of the fixtures.
fn fake_harness(env: Env) -> Env {
    Env {
        harness: Program {
            name: "sh".to_owned(),
            args: vec![fixture("bin/harness").display().to_string()],
        },
        ..env
    }
}

#[test]
fn r_on_a_contract_serves_its_slug_with_the_text_of_parley_show_and_a_show_that_fails_starts_no_run()
 {
    let sandbox = Sandbox::new();
    fs::write(
        sandbox.home.join("harness.out"),
        "# orda: agents, a todo and a view\n\nThe goal.\n",
    )
    .unwrap();
    let mut app = start_preview(&sandbox, &fixture("new"), fake_harness);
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
            "orda-agents-a-todo-and-a-view",
            "--repo",
            &repo,
            "--item",
            "# orda: agents, a todo and a view",
            "",
            "The goal.",
        ]
    );
    assert!(
        fs::read_to_string(sandbox.home.join("harness.log"))
            .unwrap()
            .contains("--project\norda\nparley\nshow\norda-agents-a-todo-and-a-view\n"),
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
