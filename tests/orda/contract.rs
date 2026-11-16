use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use orda::app::App;
use orda::day::Zone;
use orda::host::VERSION;
use orda::model::agent::Note;
use orda::model::contract::{Parleys, Shelved};
use orda::model::new::{Item, Section};
use orda::model::todo::{Classifier, Todo};
use orda::model::{
    Agent, AgentPlace, AgentState, HomeLine, Host, Model, Place, Project, Role, Run, Runs, Serves,
    State, View, Watch,
};
use orda::parley::{self, File};
use orda::runs;
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::preview::{open_new, pick, start as start_preview, start_args};
use crate::support::{
    Host as Served, NOW, Sandbox, fixture, fixtures_with, press, presses, screen, screen_of,
    status, wait_until, write_parley, write_parley_as,
};

/// The parley folder of the sandbox: the contract `levels-and-shades` of `orda`, the contract
/// `orda-agents-a-todo-and-a-view` of `orda`, whose slug the running run of the fixtures of `contract` serves, a
/// contract of `harness`, and a contract with no project.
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
    wait_until(&mut app, "the contract and the runs", |model| {
        !model.contracts().is_empty() && !model.reading()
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
fn home_shows_each_contract_of_the_project_and_the_run_that_serves_its_slug() {
    let sandbox = Sandbox::new();
    let app = start(&sandbox);

    assert_eq!(
        slugs(app.model()),
        ["levels-and-shades", "orda-agents-a-todo-and-a-view"]
    );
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
    write_contracts(&sandbox);
    let wait = sandbox.home.join("workflows.wait");
    fs::write(&wait, "").unwrap();
    let mut app = App::start(sandbox.fake(&repo, &fixture("contract")), None).unwrap();

    wait_until(&mut app, "the contracts", |model| {
        !model.contracts().is_empty()
    });
    assert!(app.model().reading());
    assert_eq!(
        slugs(app.model()),
        ["levels-and-shades", "orda-agents-a-todo-and-a-view"]
    );

    // The read of the runs keeps each contract, also the one whose slug a run serves.
    fs::remove_file(&wait).unwrap();
    wait_until(&mut app, "the runs", |model| !model.reading());
    assert_eq!(
        slugs(app.model()),
        ["levels-and-shades", "orda-agents-a-todo-and-a-view"]
    );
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
    wait_until(&mut app, "one contract less", |model| {
        slugs(model) == ["orda-agents-a-todo-and-a-view"]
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
    assert_eq!(
        items,
        ["levels-and-shades", "orda-agents-a-todo-and-a-view"]
    );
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
fn a_run_that_serves_a_parley_keeps_its_title_and_its_contract() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    write_contracts(&sandbox);
    let env = sandbox.fake(&repo, &fixture("contract"));
    let project = Project {
        name: "orda".to_owned(),
        dir: repo,
    };
    let mut model = Model::new(vec![project.clone()], 0, None, Zone::Fixed(0), NOW);

    let runs = runs::read(&env, &project).unwrap();
    let serves = |slug: &str| Some(Serves::Parley(slug.to_owned()));
    assert_eq!(runs.home[0].serves, serves("orda-agents-a-todo-and-a-view"));
    assert_eq!(runs.ended[0].serves, serves("fix-the-map"));
    model.shelve(parley::shelf(&env));
    model.read("orda", Ok(runs));

    // Each run keeps the title of workflows, and no parley file gives it one.
    let fix = sandbox.state.join("parley/fix-the-map.json");
    assert_eq!(model.runs()[0].title, "Build the agents of orda");
    assert_eq!(model.ended()[0].title, fix.display().to_string());
    assert_eq!(
        slugs(&model),
        ["levels-and-shades", "orda-agents-a-todo-and-a-view"]
    );
}

#[test]
fn a_run_that_serves_a_todo_has_the_text_of_the_open_todo_else_its_title() {
    let project = Project {
        name: "orda".to_owned(),
        dir: PathBuf::from("/orda"),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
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
    let run = |id: &str, todo: u64| Run {
        id: id.to_owned(),
        workflow: "ship".to_owned(),
        title: "the title of workflows".to_owned(),
        status: status(State::Running),
        place: Place::Status,
        started: None,
        serves: Some(Serves::Todo(todo)),
        item: None,
    };

    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("2", 7), run("1", 8)],
            ended: Vec::new(),
        }),
    );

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
    model.shelve(Parleys {
        started: Instant::now(),
        dir: PathBuf::from("/state/parley"),
        items: PathBuf::from("/state/orda/items"),
        files: vec![Shelved {
            slug: "c".to_owned(),
            path: PathBuf::from("/state/parley/c.json"),
            real: None,
            file: Some(File {
                status: Some("contract".to_owned()),
                title: Some("The c".to_owned()),
                goal: None,
                project: Some("orda".to_owned()),
                asks: Vec::new(),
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

    // The contract shows while the first read of the runs runs, and after it.
    assert!(model.reading());
    let home = model.home();
    assert!(matches!(home[0], HomeLine::Contract(contract) if contract.slug == "c"));
    assert!(matches!(home[1], HomeLine::Agent(_)));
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
        items: PathBuf::from("/state/orda/items"),
        files: vec![Shelved {
            slug: slug.to_owned(),
            path: PathBuf::from(format!("/state/parley/{slug}.json")),
            real: None,
            file: None,
        }],
    };

    model.shelve(read(2, "later"));
    model.shelve(read(1, "earlier"));
    assert_eq!(model.parleys().files[0].slug, "later");
    model.shelve(read(3, "last"));
    assert_eq!(model.parleys().files[0].slug, "last");
}

/// The slugs of the contracts that the runs of the fixtures of `built` build, each with its link in
/// `<state>/orda/items/`.
const BUILT: [&str; 3] = [
    "levels-and-shades",
    "orda-agents-a-todo-and-a-view",
    "the-map-of-a-run",
];

/// The app on the project `orda`, with the parley files of `write_contracts` and `the-map-of-a-run`, the runs of the
/// fixtures of `built`, the links that their starts made, and the item file of the run that builds no contract, once
/// its first read came.
fn start_built(sandbox: &Sandbox) -> App {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
    write_contracts(sandbox);
    write_parley(sandbox, "the-map-of-a-run");
    let items = sandbox.state.join("orda/items");
    fs::create_dir_all(&items).unwrap();
    for slug in BUILT {
        symlink(
            sandbox.state.join(format!("parley/{slug}.json")),
            items.join(format!("{slug}.md")),
        )
        .unwrap();
    }
    fs::write(
        sandbox.dir("items").join("add-a-name-option.md"),
        "Add a name option\n",
    )
    .unwrap();
    let mut app = App::start(sandbox.fake(&repo, &fixture("built")), None).unwrap();
    wait_until(&mut app, "the parley files and the runs", |model| {
        !model.parleys().files.is_empty() && !model.reading()
    });

    app
}

#[test]
fn a_run_whose_item_links_a_contract_has_its_title_and_the_contract_leaves_home_and_new() {
    let sandbox = Sandbox::new();
    let mut app = start_built(&sandbox);

    assert!(app.model().contracts().is_empty());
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
    let mut app = start_built(&sandbox);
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
    let mut app = start_built(&sandbox);
    presses(
        &mut app,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Down, KeyCode::Enter],
    );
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
fn the_read_of_the_runs_gives_the_canonical_path_of_an_item_and_nothing_for_a_link_that_does_not_resolve()
 {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    write_contracts(&sandbox);
    write_parley(&sandbox, "the-map-of-a-run");
    let items = sandbox.state.join("orda/items");
    fs::create_dir_all(&items).unwrap();
    symlink(
        sandbox.state.join("parley/levels-and-shades.json"),
        items.join("levels-and-shades.md"),
    )
    .unwrap();
    // The link of this contract points to a file that is gone.
    symlink(
        sandbox.state.join("parley/gone.json"),
        items.join("orda-agents-a-todo-and-a-view.md"),
    )
    .unwrap();
    let env = sandbox.fake(&repo, &fixture("built"));
    let project = Project {
        name: "orda".to_owned(),
        dir: repo,
    };

    let runs = runs::read(&env, &project).unwrap();
    let item = |id: &str| {
        runs.home
            .iter()
            .find(|run| run.id == id)
            .map(|run| run.item.clone())
            .unwrap()
    };
    assert_eq!(
        item("20261113T130003-b0b0b003"),
        Some(sandbox.state.join("parley/levels-and-shades.json"))
    );
    assert_eq!(item("20261113T130002-b0b0b002"), None);
    // No item file, and no link.
    assert_eq!(item("20261113T130004-b0b0b004"), None);
    assert_eq!(runs.ended[1].item, None);

    // A run with no item links no contract, so its contract stays.
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.shelve(parley::shelf(&env));
    model.read("orda", Ok(runs));
    assert_eq!(
        slugs(&model),
        ["orda-agents-a-todo-and-a-view", "the-map-of-a-run"]
    );
}

#[test]
fn r_on_a_contract_replaces_an_old_link_and_a_link_that_fails_starts_no_run() {
    let sandbox = Sandbox::new();
    let items = sandbox.state.join("orda/items");
    fs::create_dir_all(&items).unwrap();
    let link = items.join("orda-agents-a-todo-and-a-view.md");
    fs::write(&link, "an old file").unwrap();
    let mut app = start_preview(&sandbox, &fixture("new"));
    press(&mut app, KeyCode::Down);
    pick(&mut app, 4);
    press(&mut app, KeyCode::Char('R'));

    assert!(start_args(&sandbox, &mut app).contains(&link.display().to_string()));
    assert_eq!(
        fs::canonicalize(&link).unwrap(),
        sandbox
            .state
            .join("parley/orda-agents-a-todo-and-a-view.json")
    );

    // A file in place of the folder of the links fails the start, with no call of workflows.
    fs::remove_file(sandbox.home.join("start.args")).unwrap();
    fs::remove_dir_all(&items).unwrap();
    fs::write(&items, "").unwrap();
    open_new(&mut app);
    press(&mut app, KeyCode::Down);
    pick(&mut app, 4);
    press(&mut app, KeyCode::Char('R'));
    wait_until(&mut app, "the error", |model| model.note().is_some());
    assert!(
        matches!(app.model().note(), Some(Note::Failed(error)) if error.starts_with(&format!("{}: ", link.display()))),
        "{:?}",
        app.model().note()
    );
    assert!(matches!(app.model().view(), View::Preview(_)));
    // Only the first start stays, until a read of the runs has its run.
    assert_eq!(app.model().starts().len(), 1);
    assert!(!sandbox.home.join("start.args").exists());
}
