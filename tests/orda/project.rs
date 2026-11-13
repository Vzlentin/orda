use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use orda::app::{App, Message};
use orda::host::{self, Error};
use orda::model::agent::Note;
use orda::model::{Model, Project};
use orda::project::{
    self, Author, Decision, Direction, Event, HeldState, MessageMark, MessageState, Request, Store,
};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{Host, READ, Sandbox, copy, fixture, press, start, wait_until};

/// The fixtures of `host` in the sandbox, with the file `<name>.jsonl` that has `lines`.
fn fixtures_with(sandbox: &Sandbox, name: &str, lines: &str) -> PathBuf {
    let fixtures = copy(sandbox, "host");
    fs::write(fixtures.join(format!("{name}.jsonl")), lines).unwrap();
    fixtures
}

/// The store of the recorded reply of `watch-project` in the fixtures.
fn recorded() -> Store {
    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("host/watch-project.jsonl")).unwrap())
            .unwrap();
    serde_json::from_value(line["value"].clone()).unwrap()
}

/// The event of `value`, with each list that it does not give empty.
fn event(value: Value) -> Event {
    let mut line = json!({
        "persons": [], "rules": [], "terms": [], "threads": [], "parts": [], "held": [],
        "removed": { "persons": [], "rules": [], "terms": [], "threads": [], "parts": [], "held": [] }
    });
    for (key, value) in value.as_object().unwrap() {
        line[key] = value.clone();
    }
    serde_json::from_value(line).unwrap()
}

/// The store of the app, while it is watched.
fn watched(app: &App) -> Option<&Store> {
    match app.model().store() {
        Link::Watched(store) => Some(store),
        Link::Absent | Link::Error(_) => None,
    }
}

#[test]
fn the_reply_of_watch_project_fills_the_store() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_until(&mut app, "store", |model| {
        matches!(model.store(), Link::Watched(_))
    });

    let store = watched(&app).unwrap();
    assert_eq!(*store, recorded());
    assert_eq!(store.persons[0].name, "Sam");
    assert_eq!(store.rules[0].said_by, Author::User);
    assert_eq!(store.terms[0].said_by, Author::Person(1));
    assert_eq!(store.threads[0].thread.id, 8);
    assert_eq!(store.threads[0].thread.last, Some(1_794_575_549_013));
    assert_eq!(store.threads[0].waits[0].direction, Direction::Out);
    assert_eq!(store.threads[0].waits[0].state, MessageState::Sent);
    assert_eq!(store.parts[0].rules, [1]);
    assert_eq!(store.held[0].state, HeldState::Held);
    assert_eq!(store.held[0].rule, Some(1));
    assert!(
        host.requests()
            .contains(&json!({ "type": "watch-project" }))
    );
    assert_eq!(app.model().alert(), None);
}

#[test]
fn the_recorded_events_build_the_store_of_the_recorded_reply() {
    let mut store = Store::default();

    for line in fs::read_to_string(fixture("project/events.jsonl"))
        .unwrap()
        .lines()
    {
        let line: Value = serde_json::from_str(line).unwrap();
        store.apply(serde_json::from_value(line["event"].clone()).unwrap());
    }

    let mut expected = recorded();
    expected.held.clear();
    assert_eq!(store, expected);
}

#[test]
fn an_event_replaces_changed_objects_inserts_new_ones_in_id_order_and_removes_ids() {
    let mut store = recorded();
    store.apply(event(json!({
        "persons": [
            { "id": 3, "name": "Ana" },
            { "id": 1, "name": "Samuel" },
            { "id": 2, "name": "Bo" }
        ],
        "held": [{
            "id": 1, "requestId": "req-1", "agent": "7f3a9c01", "tool": "bash", "command": "git push origin main",
            "reason": "No classifier: log in to openrouter or set gateClassifier", "state": "approved",
            "ran": { "requestId": "req-1", "at": 1_794_575_580_000_u64 }, "at": 1_794_575_570_000_u64, "by": "orda"
        }],
        "removed": {
            "persons": [], "rules": [], "terms": [], "threads": [8], "parts": [], "held": []
        }
    })));

    let names: Vec<&str> = store
        .persons
        .iter()
        .map(|person| person.name.as_str())
        .collect();
    assert_eq!(names, ["Samuel", "Bo", "Ana"]);
    assert!(store.threads.is_empty());
    assert_eq!(store.held.len(), 1);
    assert_eq!(store.held[0].state, HeldState::Approved);
    assert_eq!(store.held[0].rule, None);
    assert_eq!(store.rules, recorded().rules);
}

#[test]
fn a_removed_id_of_one_kind_keeps_the_objects_of_the_other_kinds_with_that_id() {
    let mut store = recorded();
    store.apply(event(json!({
        "removed": { "persons": [], "rules": [1], "terms": [], "threads": [], "parts": [], "held": [] }
    })));

    let expected = recorded();
    assert!(store.rules.is_empty());
    assert_eq!(store.persons, expected.persons);
    assert_eq!(store.terms, expected.terms);
    assert_eq!(store.parts, expected.parts);
    assert_eq!(store.held, expected.held);
}

#[test]
fn an_event_of_the_host_changes_the_store_of_the_app() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_until(&mut app, "store", |model| {
        matches!(model.store(), Link::Watched(_))
    });

    host.push(
        "watch-project", &json!({ "event": {
            "persons": [{ "id": 2, "name": "Bo" }], "rules": [], "terms": [], "threads": [], "parts": [], "held": [],
            "removed": { "persons": [], "rules": [], "terms": [1], "threads": [], "parts": [], "held": [] }
        } })
        .to_string(),
    );
    wait_until(&mut app, "event", |model| match model.store() {
        Link::Watched(store) => store.persons.len() == 2,
        Link::Absent | Link::Error(_) => false,
    });

    let store = watched(&app).unwrap();
    assert_eq!(store.persons[1].name, "Bo");
    assert!(store.terms.is_empty());
    assert_eq!(store.rules, recorded().rules);
}

#[test]
fn a_project_change_starts_a_new_watch_and_drops_the_old_store() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let other = sandbox.dir("other-host");
    for name in ["hello.jsonl", "watch-tree.jsonl"] {
        fs::copy(fixture(&format!("host/{name}")), other.join(name)).unwrap();
    }
    fs::write(
        other.join("watch-project.jsonl"),
        "{\"ok\":true,\"value\":{\"persons\":[{\"id\":5,\"name\":\"Lea\"}],\"rules\":[],\"terms\":[],\"threads\":[],\"parts\":[],\"held\":[]}}\n",
    )
    .unwrap();
    let other_host = Host::serve(&sandbox, "other", &other);

    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    let other_repo = sandbox.dir("other");
    sandbox.repo(&other_repo, "main");
    sandbox.write_projects(&json!({ "orda": repo, "other": other_repo }).to_string());
    let mut app = App::start(sandbox.env(&repo), None).unwrap();
    wait_until(&mut app, "store", |model| {
        matches!(model.store(), Link::Watched(_))
    });

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().project().name, "other");
    assert_eq!(*app.model().store(), Link::Absent);

    wait_until(&mut app, "store of other", |model| match model.store() {
        Link::Watched(store) => store.persons.first().is_some_and(|person| person.id == 5),
        Link::Absent | Link::Error(_) => false,
    });
    assert!(
        other_host
            .requests()
            .contains(&json!({ "type": "watch-project" }))
    );
}

#[test]
fn no_socket_gives_no_store_and_no_alert() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    assert_eq!(
        host::watch_project(&env, "orda").unwrap_err(),
        Error::Absent
    );

    let mut app = start(&sandbox);
    assert!(app.receive(READ));
    app.receive(Duration::from_millis(200));

    assert_eq!(*app.model().store(), Link::Absent);
    assert_eq!(app.model().alert(), None);
}

#[test]
fn an_error_of_the_store_watch_shows_on_home_after_an_error_of_the_tree() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "watch-project",
        "{\"ok\":false,\"error\":\"A project watch needs a connection\"}\n",
    );
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "store error", |model| {
        matches!(model.store(), Link::Error(_))
    });

    assert_eq!(
        app.model().alert(),
        Some("A project watch needs a connection")
    );

    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "watch-tree",
        "{\"ok\":false,\"error\":\"tree failed\"}\n",
    );
    fs::write(
        fixtures.join("watch-project.jsonl"),
        "{\"ok\":false,\"error\":\"store failed\"}\n",
    )
    .unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "both errors", |model| {
        matches!(model.store(), Link::Error(_))
            && matches!(model.host(), orda::model::Host::Error(_))
    });

    assert_eq!(app.model().alert(), Some("tree failed"));
}

#[test]
fn a_host_of_protocol_15_gives_the_mismatch() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "hello",
        "{\"ok\":true,\"value\":{\"version\":15,\"pid\":777}}\n",
    );
    let _host = Host::serve(&sandbox, "orda", &fixtures);

    assert_eq!(
        host::watch_project(&sandbox.env(&sandbox.home), "orda").unwrap_err(),
        Error::Failed(
            "The harness host (pid 777) uses protocol 15, not 21. The host is older: stop it with kill 777 and run the command again"
                .to_owned()
        )
    );
}

#[test]
fn each_request_sends_its_line_and_parses_its_reply() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);

    let held = host::held(&env, "orda", 1, Decision::Approve).unwrap();
    assert_eq!((held.id, held.state), (1, HeldState::Approved));
    host::held(&env, "orda", 1, Decision::Drop).unwrap();

    let message = host::mark(&env, "orda", 17, MessageMark::Sent).unwrap();
    assert_eq!((message.id, message.state), (17, MessageState::Sent));
    host::mark(&env, "orda", 17, MessageMark::Draft).unwrap();
    host::mark(&env, "orda", 17, MessageMark::Dropped).unwrap();

    let read = host::read_thread(&env, "orda", 8).unwrap();
    assert_eq!(read.thread.topic, "brand");
    let states: Vec<MessageState> = read.messages.iter().map(|message| message.state).collect();
    assert_eq!(states, [MessageState::Received, MessageState::Draft]);
    assert_eq!(read.messages[0].from, Author::Person(1));

    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] != "hello")
        .collect();
    assert_eq!(
        requests,
        [
            json!({ "type": "held", "action": "approve", "caller": "orda", "id": 1 }),
            json!({ "type": "held", "action": "drop", "caller": "orda", "id": 1 }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "sent" }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "draft" }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "dropped" }),
            json!({ "type": "thread", "action": "read", "id": 8 }),
        ]
    );
}

#[test]
fn each_request_gives_its_error_reply() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "held",
        "{\"ok\":false,\"error\":\"Unknown held action: 1\"}\n",
    );
    fs::write(
        fixtures.join("message.jsonl"),
        "{\"ok\":false,\"error\":\"Message 16 is a message in: only a message out has a mark\"}\n",
    )
    .unwrap();
    fs::write(
        fixtures.join("thread.jsonl"),
        "{\"ok\":false,\"error\":\"Unknown thread: 999\"}\n",
    )
    .unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let env = sandbox.env(&sandbox.home);

    let failed = |error: &str| Error::Failed(error.to_owned());
    assert_eq!(
        host::held(&env, "orda", 1, Decision::Approve).unwrap_err(),
        failed("Unknown held action: 1")
    );
    assert_eq!(
        host::mark(&env, "orda", 16, MessageMark::Sent).unwrap_err(),
        failed("Message 16 is a message in: only a message out has a mark")
    );
    assert_eq!(
        host::read_thread(&env, "orda", 999).unwrap_err(),
        failed("Unknown thread: 999")
    );

    for (request, error) in [
        (Request::Held(1, Decision::Drop), "Unknown held action: 1"),
        (
            Request::Mark(16, MessageMark::Sent),
            "Message 16 is a message in: only a message out has a mark",
        ),
        (Request::Read(999), "Unknown thread: 999"),
    ] {
        let (sender, messages) = mpsc::channel::<Message>();
        project::send(env.clone(), "orda".to_owned(), request, sender);

        match messages.recv_timeout(READ) {
            Ok(Message::Note(noted)) => {
                assert_eq!(noted.project, "orda");
                assert_eq!(noted.note, Note::Failed(error.to_owned()));
            }
            other => panic!("no failed note for {request:?}: {other:?}"),
        }
    }
}

#[test]
fn a_sent_read_gives_the_thread_and_a_sent_mark_gives_nothing() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);
    let (sender, messages) = mpsc::channel::<Message>();

    project::send(
        env.clone(),
        "orda".to_owned(),
        Request::Read(8),
        sender.clone(),
    );
    match messages.recv_timeout(READ) {
        Ok(Message::Thread(read)) => {
            assert_eq!(read.project, "orda");
            assert_eq!(read.read.thread.id, 8);
            assert_eq!(read.read.messages.len(), 2);
        }
        other => panic!("no thread: {other:?}"),
    }

    project::send(
        env,
        "orda".to_owned(),
        Request::Mark(17, MessageMark::Sent),
        sender,
    );
    assert!(matches!(
        messages.recv_timeout(READ),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn the_model_keeps_the_read_thread_of_its_project_until_a_project_change() {
    let projects = ["orda", "other"].map(|name| Project {
        name: name.to_owned(),
        dir: PathBuf::from("/tmp").join(name),
    });
    let mut model = Model::new(projects.to_vec(), 0, None);
    let read: project::ThreadMessages = serde_json::from_value(
        serde_json::from_str::<Value>(&fs::read_to_string(fixture("host/thread.jsonl")).unwrap())
            .unwrap()["value"]
            .clone(),
    )
    .unwrap();

    assert!(!model.read_thread("other", read.clone()));
    assert_eq!(model.thread(), None);
    assert!(model.read_thread("orda", read.clone()));
    assert_eq!(model.thread(), Some(&read));

    model.set_store(Link::Watched(recorded()));
    assert!(model.select(1, None));
    assert_eq!(model.thread(), None);
    assert_eq!(*model.store(), Link::Absent);
}
