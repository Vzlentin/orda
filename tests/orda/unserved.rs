use std::fs;
use std::path::PathBuf;

use orda::app::App;
use orda::day::Zone;
use orda::host::{self, Error, Unserved, VERSION};
use orda::model::{AgentState, ChildNode, HarnessHost, HomeKey, Host as Tree, Model, View, Watch};
use orda::project::Served;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::support::{
    Host, NOW, Sandbox, check_screens, fixture, fixtures_with, knowledge_app_with, model_screen,
    press, screen, wait_until,
};

/// The types of the requests to the store of the projects entry.
const STORE_REQUESTS: [&str; 8] = [
    "watch-project",
    "message",
    "rule",
    "item",
    "person",
    "thread",
    "ask",
    "parley",
];

/// The fixtures of the host with the hello of `tests/fixtures/hello/<hello>.jsonl`, a tree with only the host agent and
/// a store with nothing in it.
fn fixtures_of(sandbox: &Sandbox, hello: &str) -> PathBuf {
    let fixtures = fixtures_with(
        sandbox,
        "hello",
        &fs::read_to_string(fixture(&format!("hello/{hello}.jsonl"))).unwrap(),
    );
    fs::copy(
        fixture("store/watch-tree.jsonl"),
        fixtures.join("watch-tree.jsonl"),
    )
    .unwrap();
    fs::write(fixtures.join("watch-project.jsonl"), "{\"ok\":true,\"value\":{\"persons\":[],\"rules\":[],\"threads\":[],\"parleys\":[],\"asks\":[],\"items\":[],\"degraded\":[]}}\n").unwrap();
    fixtures
}

/// The app on a host with the hello `hello`, once its store and its tree came, and the first read.
fn app_of(sandbox: &Sandbox, hello: &str) -> (Host, App) {
    let (host, mut app) = knowledge_app_with(sandbox, fixtures_of(sandbox, hello));
    wait_until(&mut app, "first read", |model| !model.reading());
    (host, app)
}

/// The types of the requests that `host` got to the store.
fn store_requests(host: &Host) -> Vec<String> {
    host.requests()
        .iter()
        .filter_map(|request| request["type"].as_str())
        .filter(|kind| STORE_REQUESTS.contains(kind))
        .map(str::to_owned)
        .collect()
}

/// The number of `hello` requests that `host` got: one for each connection.
fn hellos(host: &Host) -> usize {
    host.requests()
        .iter()
        .filter(|request| request["type"] == "hello")
        .count()
}

/// Opens the board, the rules of the knowledge screen and the new screen of `app` on `host`, each from home, once the
/// read of the done items of the board opened its connection. With `screens`, checks each view against the screens of
/// its name `with <screens>`.
fn open_store_views(host: &Host, app: &mut App, screens: Option<&str>) {
    let check = |app: &App, view: &str| {
        if let Some(screens) = screens {
            check_screens(app, &format!("{view} with {screens}"));
        }
    };

    let before = hellos(host);
    press(app, KeyCode::Char('b'));
    assert!(matches!(app.model().view(), View::Board(_)));
    wait_until(app, "the read of the done items", |_| hellos(host) > before);
    check(app, "Board");
    press(app, KeyCode::Esc);
    press(app, KeyCode::Char('K'));
    press(app, KeyCode::Tab);
    assert!(matches!(app.model().view(), View::Store(_)));
    check(app, "Knowledge rules");
    press(app, KeyCode::Esc);
    press(app, KeyCode::Char('n'));
    check(app, "New");
    press(app, KeyCode::Esc);
}

#[test]
fn a_host_with_no_projects_entry_shows_its_line_and_gets_no_store_request() {
    let sandbox = Sandbox::new();
    let (host, mut app) = app_of(&sandbox, "no-projects");

    assert_eq!(app.model().unserved(), Some(Unserved::Unloaded));
    assert_eq!(app.model().home()[0].key(), HomeKey::NoProjects);
    check_screens(&app, "Home with no projects entry");

    open_store_views(&host, &mut app, Some("no projects entry"));

    assert_eq!(store_requests(&host), Vec::<String>::new());
}

#[test]
fn a_host_with_another_projects_protocol_shows_its_line_and_gets_no_store_request() {
    let sandbox = Sandbox::new();
    let (host, mut app) = app_of(&sandbox, "other-projects");

    assert_eq!(app.model().unserved(), Some(Unserved::Projects(2)));
    assert_eq!(app.model().home()[0].key(), HomeKey::ProjectsProtocol);
    check_screens(&app, "Home with another projects protocol");

    open_store_views(&host, &mut app, None);

    assert_eq!(store_requests(&host), Vec::<String>::new());
}

#[test]
fn a_host_with_the_projects_protocol_of_orda_serves_the_store() {
    let sandbox = Sandbox::new();
    let (host, mut app) = app_of(&sandbox, "../host/hello");

    assert_eq!(app.model().unserved(), None);
    assert!(app.model().watched_store().is_some());
    assert!(
        app.model()
            .home()
            .iter()
            .all(|line| !matches!(line.key(), HomeKey::NoProjects | HomeKey::ProjectsProtocol))
    );

    open_store_views(&host, &mut app, None);

    assert!(store_requests(&host).contains(&"watch-project".to_owned()));
}

#[test]
fn a_write_to_a_host_with_no_projects_entry_gives_its_text_and_sends_only_hello() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixtures_of(&sandbox, "no-projects"));

    let added = host::store::add_item(&sandbox.env(&sandbox.home), "orda", "A work item");

    assert_eq!(added, Err(Error::Unserved(Unserved::Unloaded)));
    assert_eq!(added.unwrap_err().to_string(), "projects entry: not loaded");
    assert_eq!(
        host.requests(),
        [json!({ "type": "hello", "version": VERSION, "external": true })]
    );
}

/// A model of the host `orda` whose host has no projects entry, with the idle envoy `c0ffee02` of the parley
/// `levels-and-shades` in its tree.
fn unserved_model() -> Model {
    let host = HarnessHost {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(vec![host], 0, None, Zone::Fixed(0), NOW);
    model.set_store(Link::Watched(Served::Unserved(Unserved::Unloaded)));
    model.set_host(Tree::Watched(Watch {
        agents: Vec::new(),
        children: vec![ChildNode {
            id: "c0ffee02".to_owned(),
            slug: Some("levels-and-shades".to_owned()),
            state: Some(AgentState::Idle),
            settled: true,
            todos: Vec::new(),
        }],
        version: VERSION,
        live: 1,
        sessions: Vec::new(),
    }));
    model
}

/// Checks the screens `<name> (40|100|160 columns)` against `model`.
fn check_model_screens(model: &Model, name: &str) {
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let expected = screen(&heading);

        assert_eq!(
            model_screen(model, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

#[test]
fn the_parley_of_a_host_with_no_projects_entry_shows_its_text() {
    let mut model = unserved_model();
    model.open();
    assert!(matches!(model.view(), View::Parley(_)));

    check_model_screens(&model, "Parley with no projects entry");
}
