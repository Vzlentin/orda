use std::fs;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use orda::app::{App, Message};
use orda::day::Zone;
use orda::host::{self, Connection, Error};
use orda::model::agent::Note;
use orda::model::{HarnessHost, Model};
use orda::project::{
    self, AnswerAuthor, AskKind, AskState, Author, Decision, DegradedKind, Direction, Event,
    HeldState, ItemStage, ItemState, MessageMark, MessageState, ParleyStatus, Request, RuleChange,
    RuleKind, RuleStatus, Served, Store,
};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{
    Host, NOW, READ, Sandbox, fixture, fixtures_with, press, start, store_event, wait_until,
};

/// The recorded reply of `watch-project`.
fn recorded_reply() -> String {
    fs::read_to_string(fixture("project/watch-project.jsonl")).unwrap()
}

/// The store of the recorded reply of `watch-project`.
fn recorded() -> Store {
    let line: Value = serde_json::from_str(&recorded_reply()).unwrap();
    serde_json::from_value(line["value"].clone()).unwrap()
}

/// The fixtures of `host` in the sandbox, with the recorded reply of `watch-project`.
fn recorded_host(sandbox: &Sandbox) -> PathBuf {
    fixtures_with(sandbox, "watch-project", &recorded_reply())
}

/// The event of `value`, with each list that it does not give empty.
fn event(value: Value) -> Event {
    serde_json::from_value(store_event(value)).unwrap()
}

/// The store of the app, while it is watched.
fn watched(app: &App) -> Option<&Store> {
    match app.model().store() {
        Link::Watched(Served::Store(store)) => Some(store),
        _ => None,
    }
}

#[test]
fn the_reply_of_watch_project_fills_the_store() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &recorded_host(&sandbox));
    let mut app = start(&sandbox);
    wait_until(&mut app, "store", |model| {
        matches!(model.store(), Link::Watched(_))
    });

    let store = watched(&app).unwrap();
    assert_eq!(*store, recorded());
    assert_eq!(store.persons[0].name, "Sam");
    assert_eq!(store.rules[0].said_by, Author::User);
    assert_eq!(
        (store.rules[0].source, store.rules[0].thread),
        (Some(16), Some(8))
    );
    assert_eq!((store.rules[1].source, store.rules[1].thread), (None, None));
    assert_eq!(store.threads[0].thread.id, 8);
    assert_eq!(store.threads[0].thread.last, Some(1_794_575_549_013));
    assert_eq!(store.threads[0].waits[0].direction, Direction::Out);
    assert_eq!(store.threads[0].waits[0].state, MessageState::Sent);
    assert_eq!(store.held[0].state, HeldState::Held);
    assert_eq!(store.held[0].rule, Some(1));
    assert_eq!(store.parleys[0].status, ParleyStatus::Contract);
    assert_eq!(
        store.parleys[0].design_sense.as_deref(),
        Some("Fewer objects in the store.")
    );
    let answers: Vec<(Option<AskKind>, &AskState)> = store
        .asks
        .iter()
        .map(|ask| (ask.kind, &ask.state))
        .collect();
    assert_eq!(
        answers,
        [
            (
                Some(AskKind::YourCall),
                &AskState::Answered {
                    author: AnswerAuthor::User,
                    answer: "a".to_owned(),
                    label: None,
                    words: Some(vec!["they just exist in the vault".to_owned()]),
                }
            ),
            (
                Some(AskKind::MyCall),
                &AskState::Answered {
                    author: AnswerAuthor::Hosted { conversation: 42 },
                    answer: "own".to_owned(),
                    label: Some("the orda vault".to_owned()),
                    words: None,
                }
            ),
            (
                None,
                &AskState::Answered {
                    author: AnswerAuthor::Agent {
                        caller: "019a7f3a".to_owned()
                    },
                    answer: "ok".to_owned(),
                    label: None,
                    words: None,
                }
            ),
            (None, &AskState::Open),
            (None, &AskState::Dropped),
        ]
    );
    assert_eq!(store.asks[0].parley.map(|parley| parley.n), Some(1));
    assert_eq!(store.asks[3].note.as_deref(), Some("note-7"));
    assert_eq!(store.degraded[0].kind, DegradedKind::GateClassifier);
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
            "persons": [], "rules": [], "threads": [8], "held": [], "parleys": [], "asks": [], "items": []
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
        "removed": { "persons": [], "rules": [1], "threads": [], "held": [], "parleys": [], "asks": [], "items": [] }
    })));

    let expected = recorded();
    let rules: Vec<u64> = store.rules.iter().map(|rule| rule.id).collect();
    assert_eq!(rules, [2]);
    assert_eq!(store.persons, expected.persons);
    assert_eq!(store.held, expected.held);
    assert_eq!(store.parleys, expected.parleys);
    assert_eq!(store.asks, expected.asks);
}

#[test]
fn an_event_of_the_host_changes_the_store_of_the_app() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &recorded_host(&sandbox));
    let mut app = start(&sandbox);
    wait_until(&mut app, "store", |model| {
        matches!(model.store(), Link::Watched(_))
    });

    host.push(
        "watch-project", &json!({ "event": {
            "persons": [{ "id": 2, "name": "Bo" }], "rules": [], "threads": [], "held": [], "parleys": [], "asks": [], "items": [], "degraded": [],
            "removed": { "persons": [], "rules": [], "threads": [], "held": [], "parleys": [], "asks": [5], "items": [] }
        } })
        .to_string(),
    );
    wait_until(&mut app, "event", |model| match model.store() {
        Link::Watched(Served::Store(store)) => store.persons.len() == 2,
        _ => false,
    });

    let store = watched(&app).unwrap();
    assert_eq!(store.persons[1].name, "Bo");
    let asks: Vec<u64> = store.asks.iter().map(|ask| ask.id).collect();
    assert_eq!(asks, [1, 2, 3, 4]);
    // The event gives the whole list of the degraded states, here empty.
    assert!(store.degraded.is_empty());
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
        "{\"ok\":true,\"value\":{\"persons\":[{\"id\":5,\"name\":\"Lea\"}],\"rules\":[],\"threads\":[],\"held\":[],\"parleys\":[],\"asks\":[],\"items\":[],\"degraded\":[]}}\n",
    )
    .unwrap();
    let other_host = Host::serve(&sandbox, "other", &other);

    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    let other_repo = sandbox.dir("other");
    sandbox.repo(&other_repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo, "other": other_repo }).to_string());
    let mut app = App::start(sandbox.env(&repo), None).unwrap();
    wait_until(&mut app, "store", |model| {
        matches!(model.store(), Link::Watched(_))
    });

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().selected_host().name, "other");
    assert_eq!(*app.model().store(), Link::Absent);

    wait_until(&mut app, "store of other", |model| match model.store() {
        Link::Watched(Served::Store(store)) => {
            store.persons.first().is_some_and(|person| person.id == 5)
        }
        _ => false,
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
fn an_error_of_the_store_watch_shows_as_a_line_of_home_after_an_error_of_the_tree() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "watch-project",
        "{\"ok\":false,\"error\":\"A project watch needs a connection\"}\n",
    );
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "store error", |model| {
        matches!(model.store(), Link::Error(_)) && model.host().watched().is_some()
    });

    assert_eq!(
        titles(app.model())[0],
        "store watch: A project watch needs a connection"
    );
    assert_eq!(app.model().alert(), None);

    press(&mut app, KeyCode::Char('K'));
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

    assert_eq!(
        titles(app.model())[..2],
        ["tree watch: tree failed", "store watch: store failed"]
    );
    assert_eq!(app.model().alert(), None);
}

/// The titles of the lines of home of `model`, in order.
fn titles(model: &Model) -> Vec<String> {
    model
        .home()
        .iter()
        .map(|line| line.title().into_owned())
        .collect()
}

/// The connection and the store of the `watch-project` of the host `orda` of `sandbox`, which serves the store.
fn watch_store(sandbox: &Sandbox) -> (Connection, Store) {
    match host::watch_project(&sandbox.env(&sandbox.home), "orda").unwrap() {
        (connection, Served::Store(store)) => (connection, store),
        (_, served) => panic!("the host does not serve the store: {served:?}"),
    }
}

#[test]
fn a_host_of_protocol_15_gives_its_store() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "hello",
        "{\"ok\":true,\"value\":{\"version\":15,\"pid\":777,\"entries\":{\"projects\":1}}}\n",
    );
    fs::copy(
        fixture("project/watch-project.jsonl"),
        fixtures.join("watch-project.jsonl"),
    )
    .unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);

    let (connection, store) = watch_store(&sandbox);

    assert_eq!(connection.version(), 15);
    assert!(!store.rules.is_empty());
}

#[test]
fn each_request_sends_its_line_and_parses_its_reply() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);

    let held = host::store::held(&env, "orda", 1, Decision::Approve).unwrap();
    assert_eq!((held.id, held.state), (1, HeldState::Approved));
    host::store::held(&env, "orda", 1, Decision::Drop).unwrap();

    let message = host::store::mark(&env, "orda", 17, MessageMark::Sent).unwrap();
    assert_eq!((message.id, message.state), (17, MessageState::Sent));
    host::store::mark(&env, "orda", 17, MessageMark::Draft).unwrap();
    host::store::mark(&env, "orda", 17, MessageMark::Dropped).unwrap();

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
    fs::write(
        fixtures.join("rule.jsonl"),
        "{\"ok\":false,\"error\":\"Unknown rule: 42\"}\n",
    )
    .unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let env = sandbox.env(&sandbox.home);

    let failed = |error: &str| Error::Failed(error.to_owned());
    assert_eq!(
        host::store::held(&env, "orda", 1, Decision::Approve).unwrap_err(),
        failed("Unknown held action: 1")
    );
    assert_eq!(
        host::store::mark(&env, "orda", 16, MessageMark::Sent).unwrap_err(),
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
        (
            Request::Rule(RuleChange::Delete { id: 42 }),
            "Unknown rule: 42",
        ),
    ] {
        let (sender, messages) = mpsc::channel::<Message>();
        project::send(&env, "orda".to_owned(), request.clone(), &sender);

        match messages.recv_timeout(READ) {
            Ok(Message::Note(noted)) => {
                assert_eq!(noted.project, "orda");
                assert_eq!(noted.note, Note::Failed(error.to_owned()));
            }
            other => panic!("no failed note for {request:?}: {other:?}"),
        }
    }

    let (sender, messages) = mpsc::channel::<Message>();
    project::read(env, "orda".to_owned(), 999, sender);
    match messages.recv_timeout(READ) {
        Ok(Message::Thread(read)) => {
            assert_eq!((read.project.as_str(), read.thread), ("orda", 999));
            assert_eq!(read.read, Err("Unknown thread: 999".to_owned()));
        }
        other => panic!("no failed read: {other:?}"),
    }
}

#[test]
fn a_read_gives_the_thread_and_a_sent_mark_gives_nothing() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);
    let (sender, messages) = mpsc::channel::<Message>();

    project::read(env.clone(), "orda".to_owned(), 8, sender.clone());
    match messages.recv_timeout(READ) {
        Ok(Message::Thread(read)) => {
            assert_eq!((read.project.as_str(), read.thread), ("orda", 8));
            let read = read.read.unwrap();
            assert_eq!(read.thread.id, 8);
            assert_eq!(read.messages.len(), 2);
        }
        other => panic!("no thread: {other:?}"),
    }

    project::send(
        &env,
        "orda".to_owned(),
        Request::Mark(17, MessageMark::Sent),
        &sender,
    );
    drop(sender);
    assert!(matches!(
        messages.recv_timeout(READ),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn a_project_change_drops_the_store() {
    let projects = ["orda", "other"].map(|name| HarnessHost {
        name: name.to_owned(),
        dir: PathBuf::from("/tmp").join(name),
    });
    let mut model = Model::new(projects.to_vec(), 0, None, Zone::Fixed(0), NOW);

    model.set_store(Link::Watched(Served::Store(recorded())));
    assert!(model.select(1, None));
    assert_eq!(*model.store(), Link::Absent);
}

#[test]
fn a_state_a_status_a_kind_or_a_direction_that_orda_does_not_know_parses_in_the_reply_and_in_an_event()
 {
    let sandbox = Sandbox::new();
    let mut reply: Value = serde_json::from_str(&recorded_reply()).unwrap();
    let store = &mut reply["value"];
    store["rules"][0]["kind"] = json!("policy");
    store["rules"][0]["status"] = json!("draft");
    store["parleys"][0]["status"] = json!("paused");
    store["asks"][0]["kind"] = json!("their call");
    store["asks"][0]["author"] = json!({ "kind": "bot" });
    store["asks"][1]["state"] = json!("snoozed");
    store["degraded"][0]["kind"] = json!("disk-full");
    store["threads"][0]["waits"][0]["direction"] = json!("sideways");
    store["threads"][0]["waits"][0]["state"] = json!("queued");
    store["held"][0]["state"] = json!("expired");
    let mut changed = store["held"][0].clone();
    changed["id"] = json!(2);
    changed["state"] = json!("snoozed");
    let lines = format!(
        "{reply}\n{}\n",
        json!({ "event": store_event(json!({ "held": [changed], "degraded": store["degraded"] })) })
    );
    let fixtures = fixtures_with(&sandbox, "watch-project", &lines);
    let _host = Host::serve(&sandbox, "orda", &fixtures);

    let (mut connection, mut store) = watch_store(&sandbox);
    store.apply(connection.event::<Event>().unwrap());

    assert_eq!(store.rules[0].kind, RuleKind::Unknown);
    assert_eq!(store.rules[0].status, RuleStatus::Open);
    assert_eq!(store.parleys[0].status, ParleyStatus::Unknown);
    assert_eq!(store.asks[0].kind, Some(AskKind::Unknown));
    assert!(matches!(
        store.asks[0].state,
        AskState::Answered {
            author: AnswerAuthor::Unknown,
            ..
        }
    ));
    assert_eq!(store.asks[1].state, AskState::Unknown);
    assert_eq!(store.degraded[0].kind, DegradedKind::Unknown);
    assert_eq!(store.threads[0].waits[0].direction, Direction::In);
    assert_eq!(store.threads[0].waits[0].state, MessageState::Unknown);
    let held: Vec<(u64, HeldState)> = store
        .held
        .iter()
        .map(|held| (held.id, held.state))
        .collect();
    assert_eq!(held, [(1, HeldState::Unknown), (2, HeldState::Unknown)]);
}

/// The fixtures of `host` in the sandbox, with the recorded reply of `watch-project` that has an open item.
fn items_host(sandbox: &Sandbox) -> PathBuf {
    let reply = fs::read_to_string(fixture("items/watch-project.jsonl")).unwrap();
    fixtures_with(sandbox, "watch-project", &reply)
}

/// The recorded events of the items: a new item, a round that shapes item 1, its answer, and item 1 done.
fn item_events() -> Vec<String> {
    fs::read_to_string(fixture("items/events.jsonl"))
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The ID, the stage and `needs_you` of each item of `store`.
fn stages(store: &Store) -> Vec<(u64, ItemStage, bool)> {
    store
        .items
        .iter()
        .map(|item| (item.id, item.stage, item.needs_you))
        .collect()
}

#[test]
fn the_items_of_the_watch_follow_their_stage_and_an_item_that_is_done_leaves() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &items_host(&sandbox));

    let (mut connection, mut store) = watch_store(&sandbox);
    assert_eq!(stages(&store), [(1, ItemStage::Inbox, false)]);
    assert_eq!(store.items[0].title, "Show the items in Orda");
    assert_eq!(
        store.items[0].text.as_deref(),
        Some("A board of the work items.")
    );
    assert_eq!(store.items[0].state, ItemState::Open);

    let expected = [
        vec![(1, ItemStage::Inbox, false), (2, ItemStage::Inbox, false)],
        vec![(1, ItemStage::Shaping, true), (2, ItemStage::Inbox, false)],
        vec![(1, ItemStage::Shaping, false), (2, ItemStage::Inbox, false)],
        vec![(2, ItemStage::Inbox, false)],
    ];
    for (line, expected) in item_events().iter().zip(expected) {
        host.push("watch-project", line);
        store.apply(connection.event::<Event>().unwrap());
        assert_eq!(stages(&store), expected, "{line}");
    }
    assert_eq!(store.items[0].title, "Record the item fixtures");
    assert_eq!(store.items[0].text, None);
}

#[test]
fn a_state_or_a_stage_of_an_item_that_orda_does_not_know_parses_and_the_item_stays() {
    let mut store = Store::default();
    store.apply(event(json!({
        "items": [{
            "id": 4, "title": "Plan the board", "state": "paused", "edges": [], "at": 1, "by": "cli",
            "stage": "review", "needsYou": false
        }]
    })));

    assert_eq!(store.items.len(), 1);
    assert_eq!(store.items[0].state, ItemState::Unknown);
    assert_eq!(store.items[0].stage, ItemStage::Unknown);
}

#[test]
fn the_store_of_the_app_holds_the_open_items() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &items_host(&sandbox));
    let mut app = start(&sandbox);
    wait_until(&mut app, "the item of the reply", |model| {
        match model.store() {
            Link::Watched(Served::Store(store)) => stages(store) == [(1, ItemStage::Inbox, false)],
            _ => false,
        }
    });

    for line in item_events() {
        host.push("watch-project", &line);
    }
    wait_until(&mut app, "only the open item", |model| {
        match model.store() {
            Link::Watched(Served::Store(store)) => stages(store) == [(2, ItemStage::Inbox, false)],
            _ => false,
        }
    });
}
