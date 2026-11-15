use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use orda::app::App;
use orda::day::Zone;
use orda::host::VERSION;
use orda::model::contract::{Parleys, Shelved};
use orda::model::new::{Item, Section};
use orda::model::todo::Classifier;
use orda::model::{
    Agent, AgentPlace, AgentState, HomeLine, Host, Model, Project, Role, Runs, View, Watch,
};
use orda::parley::{self, File};
use orda::runs::{self, Cache};
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::support::{
    Host as Served, NOW, Sandbox, fixture, fixtures_with, press, presses, screen, screen_of,
    wait_until, write_parley, write_parley_as,
};

/// The parley folder of the sandbox: the contract `levels-and-shades` of `orda`, the contract
/// `orda-agents-a-todo-and-a-view` of `orda`, which a run of the fixtures of `contract` has as its work item, a contract
/// of `harness`, and a contract with no project.
fn write_contracts(sandbox: &Sandbox) {
    write_parley_as(sandbox, "levels-and-shades-contract", "levels-and-shades");
    write_parley(sandbox, "orda-agents-a-todo-and-a-view");
    write_parley(sandbox, "harness-contract");
    write_parley(sandbox, "no-project-contract");
}

/// The app on the project `orda`, with the parley files of `write_contracts`, the runs of the fixtures of `contract`,
/// and no host, once its first read came.
fn start(sandbox: &Sandbox) -> App {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
    write_contracts(sandbox);
    let mut app = App::start(sandbox.fake(&repo, &fixture("contract")), None).unwrap();
    wait_until(&mut app, "the contract", |model| {
        !model.contracts().is_empty()
    });

    app
}

/// The slugs of the contracts of `model`.
fn slugs(model: &Model) -> Vec<&str> {
    model
        .contracts()
        .into_iter()
        .map(|contract| contract.slug.as_str())
        .collect()
}

#[test]
fn home_shows_the_contracts_of_the_project_that_no_run_built() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    assert_eq!(slugs(app.model()), ["levels-and-shades"]);
    for width in [40, 100, 160] {
        let heading = format!("Home with a contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_close_of_the_contract_screen_reads_the_parley_folder() {
    let sandbox = Sandbox::new();
    // A host with no agent stops the timer of the runs, so that only the close reads the parley folder.
    let tree = json!({
        "ok": true,
        "value": {
            "nodes": [
                { "id": "agent", "name": "orda agent", "kind": "agent", "serves": { "kind": "project" }, "state": "idle", "todos": [] }
            ]
        }
    });
    let fixtures = fixtures_with(&sandbox, "watch-tree", &format!("{tree}\n"));
    let _host = Served::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "the watch of the tree", |model| {
        matches!(model.host(), Host::Watched(_))
    });
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Parley(_)));
    app.receive(Duration::from_millis(300));

    fs::remove_file(sandbox.state.join("parley/levels-and-shades.json")).unwrap();
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    wait_until(&mut app, "no contract", |model| {
        model.contracts().is_empty()
    });
}

#[test]
fn the_new_screen_lists_the_same_contracts() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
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
fn enter_opens_the_contract_screen_with_no_host() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);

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
fn a_run_on_a_parley_file_has_the_title_of_the_file_else_its_slug() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    write_contracts(&sandbox);
    let env = sandbox.fake(&repo, &fixture("contract"));
    let project = Project {
        name: "orda".to_owned(),
        dir: repo,
    };

    let runs = runs::read(&env, &project, &parley::shelf(&env), &mut Cache::default()).unwrap();

    let titles: Vec<&str> = runs.ended.iter().map(|run| run.title.as_str()).collect();
    assert_eq!(titles, ["fix-the-map", "orda: agents, a todo and a view"]);
    let path = |slug: &str| {
        sandbox
            .state
            .join(format!("parley/{slug}.json"))
            .display()
            .to_string()
    };
    assert_eq!(
        runs.works,
        [
            path("orda-agents-a-todo-and-a-view"),
            path("fix-the-map"),
            path("orda-agents-a-todo-and-a-view"),
        ]
    );
}

#[test]
fn a_contract_comes_before_the_other_lines_that_need_you() {
    let project = Project {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.shelve(Parleys {
        started: Instant::now(),
        dir: PathBuf::from("/state/parley"),
        files: vec![Shelved {
            slug: "c".to_owned(),
            path: PathBuf::from("/state/parley/c.json"),
            file: Some(File {
                status: Some("contract".to_owned()),
                title: Some("The c".to_owned()),
                project: Some("orda".to_owned()),
                decisions: Vec::new(),
            }),
        }],
    });
    model.set_host(Host::Watched(Watch {
        agents: vec![Agent {
            id: "p".to_owned(),
            role: Role::Parley,
            title: "A question".to_owned(),
            state: AgentState::Idle,
            place: AgentPlace::State,
            todos: Vec::new(),
            since: None,
        }],
        todos: Vec::new(),
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    }));

    // No contract until the first read of the runs ends.
    assert_eq!(model.home().len(), 1);
    model.read("orda", Ok(Runs::default()));

    let home = model.home();
    assert!(matches!(home[0], HomeLine::Contract(contract) if contract.slug == "c"));
    assert!(matches!(home[1], HomeLine::Agent(_)));
}

#[test]
fn a_read_of_the_parley_folder_that_started_earlier_does_not_replace_a_later_one() {
    let project = Project {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let t0 = Instant::now();
    let read = |millis: u64, slug: &str| Parleys {
        started: t0 + Duration::from_millis(millis),
        dir: PathBuf::from("/state/parley"),
        files: vec![Shelved {
            slug: slug.to_owned(),
            path: PathBuf::from(format!("/state/parley/{slug}.json")),
            file: None,
        }],
    };

    model.shelve(read(2, "later"));
    model.shelve(read(1, "earlier"));
    assert_eq!(model.parleys().files[0].slug, "later");
    model.shelve(read(3, "last"));
    assert_eq!(model.parleys().files[0].slug, "last");
}
