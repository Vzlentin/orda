use std::fs;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use orda::agents::{self, Work};
use orda::host::{self, AnswerPick, AskAnswer, AskRef, Connection, Error, Spawn, Tree, TreeEvent};
use orda::model::Serves;
use orda::model::agent::Target;
use orda::project::{ItemEnd, ItemStage, ItemState, ParleyStatus};
use serde_json::{Value, json};

use crate::support::{Host, READ, Sandbox, fake_projects, fixture, fixtures_from, fixtures_with};

/// Opens a connection to the host of `orda` in `sandbox`, and sends a `watch` of `handle`.
fn watch(sandbox: &Sandbox, handle: &str) -> Result<host::View, Error> {
    host::watch(
        &sandbox.env(&sandbox.home),
        "orda",
        &Target::Handle(handle.to_owned()),
    )
    .map(|watched| watched.view)
}

#[test]
fn a_request_sends_hello_then_the_request_and_gives_the_typed_reply() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));

    let view = watch(&sandbox, "7f3a9c01").unwrap();

    assert_eq!(view.entries.len(), 2);
    assert_eq!(view.before, None);
    assert!(view.docs.contains_key("harness.todos"));
    assert_eq!(
        Work::of(&view).title.as_deref(),
        Some("orda: agents, a todo and a view")
    );
    assert_eq!(Work::of(&view).conversation.as_deref(), Some("31"));
    assert_eq!(
        host.requests(),
        [
            json!({ "type": "hello", "version": 50, "external": true }),
            json!({ "type": "watch", "handle": "7f3a9c01" }),
        ]
    );
}

#[test]
fn a_request_skips_the_events_before_its_reply() {
    let sandbox = Sandbox::new();
    let reply = fs::read_to_string(fixture("host/watch-7f3a9c01.jsonl")).unwrap();
    let lines = format!("{{\"event\":{{\"change\":{{}}}}}}\n{reply}");
    let _host = Host::serve(
        &sandbox,
        "orda",
        &fixtures_with(&sandbox, "watch-7f3a9c01", &lines),
    );

    assert_eq!(watch(&sandbox, "7f3a9c01").unwrap().entries.len(), 2);
}

#[test]
fn an_error_reply_gives_its_error() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "watch-gone",
        "{\"ok\":false,\"error\":\"Unknown subagent: gone\"}\n",
    );
    let _host = Host::serve(&sandbox, "orda", &fixtures);

    assert_eq!(
        watch(&sandbox, "gone"),
        Err(Error::Failed("Unknown subagent: gone".to_owned()))
    );
}

#[test]
fn a_host_of_another_version_serves_the_requests_and_keeps_its_number() {
    for version in [12, 30] {
        let sandbox = Sandbox::new();
        let hello = json!({ "ok": true, "value": { "version": version, "pid": 777 } });
        let fixtures = fixtures_with(&sandbox, "hello", &format!("{hello}\n"));
        let host = Host::serve(&sandbox, "orda", &fixtures);

        let (connection, tree) = host::watch_tree(&sandbox.env(&sandbox.home), "orda").unwrap();

        assert_eq!(connection.version(), version);
        assert!(!tree.nodes().is_empty());
        assert_eq!(
            host.requests(),
            [
                json!({ "type": "hello", "version": 50, "external": true }),
                json!({ "type": "watch-tree" }),
            ]
        );
    }
}

#[test]
fn a_host_that_refuses_hello_gives_its_error() {
    let refused = "The harness host refused the client";
    let sandbox = Sandbox::new();
    let hello = json!({ "ok": false, "error": refused });
    let fixtures = fixtures_with(&sandbox, "hello", &format!("{hello}\n"));
    let host = Host::serve(&sandbox, "orda", &fixtures);

    assert_eq!(
        watch(&sandbox, "7f3a9c01"),
        Err(Error::Failed(refused.to_owned()))
    );
    assert_eq!(host.requests().len(), 1);
}

#[test]
fn an_invalid_line_ends_the_connection_with_its_text() {
    for line in [
        "not json",
        "{\"ok\":false}",
        "[1]",
        "{\"ok\":true,\"value\":{\"view\":1}}",
    ] {
        let sandbox = Sandbox::new();
        let fixtures = fixtures_with(&sandbox, "watch-7f3a9c01", &format!("{line}\n"));
        let _host = Host::serve(&sandbox, "orda", &fixtures);

        assert_eq!(
            watch(&sandbox, "7f3a9c01"),
            Err(Error::Failed(format!(
                "The harness host sent an invalid reply: {line}"
            ))),
            "{line}"
        );
    }
}

#[test]
fn no_socket_and_a_socket_with_no_listener_give_no_host() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);

    assert_eq!(Connection::open(&env, "orda").unwrap_err(), Error::Absent);

    let socket = host::socket(&env, "orda");
    assert_eq!(
        socket,
        sandbox.state.join("harness").join("orda").join("host.sock")
    );
    fs::create_dir_all(socket.parent().unwrap()).unwrap();
    drop(UnixListener::bind(&socket).unwrap());

    assert!(socket.exists());
    // On macOS, a child process of another test can inherit the listener before it is close-on-exec, and keep it
    // open until that child ends.
    let deadline = Instant::now() + READ;
    loop {
        match Connection::open(&env, "orda").unwrap_err() {
            Error::Absent => break,
            error => assert!(Instant::now() < deadline, "{error:?}"),
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_socket_is_in_the_state_folder_of_the_home_without_xdg_state_home() {
    let sandbox = Sandbox::new();
    let env = orda::env::Env {
        state_home: None,
        ..sandbox.env(&sandbox.home)
    };

    assert_eq!(
        host::socket(&env, "main"),
        sandbox.home.join(".local/state/harness/main/host.sock")
    );
}

/// A node of the tree, as the host writes it.
fn node(id: &str, parent: Option<&str>, state: &str) -> serde_json::Value {
    let mut node = json!({ "id": id, "name": id, "kind": "agent", "state": state, "todos": [] });

    if let Some(parent) = parent {
        node["parent"] = json!(parent);
    }
    node
}

fn nodes(nodes: &[serde_json::Value]) -> TreeEvent {
    serde_json::from_value(json!({ "nodes": nodes })).unwrap()
}

fn ids(tree: &Tree) -> Vec<&str> {
    tree.nodes().iter().map(|node| node.id.as_str()).collect()
}

#[test]
fn events_add_change_and_remove_nodes_in_tree_order() {
    let mut tree = Tree::default();

    tree.apply(nodes(&[
        node("agent", None, "idle"),
        node("b", Some("agent"), "busy"),
        node("b1", Some("b"), "busy"),
        node("a", Some("agent"), "idle"),
        node("task:wf:1#1", None, "idle"),
    ]));
    assert_eq!(ids(&tree), ["agent", "b", "b1", "a", "task:wf:1#1"]);

    // A new node goes at the end of the subtree of its parent: the host orders the siblings by creation, not by ID.
    let changed = tree.apply(nodes(&[
        node("c", Some("agent"), "busy"),
        node("b2", Some("b"), "busy"),
        node("root", None, "idle"),
        node("orphan", Some("gone"), "idle"),
    ]));
    assert_eq!(changed, ["c", "b2", "root", "orphan"]);
    assert_eq!(
        ids(&tree),
        [
            "agent",
            "b",
            "b1",
            "b2",
            "a",
            "c",
            "task:wf:1#1",
            "root",
            "orphan"
        ]
    );

    // A changed node keeps its place.
    let changed = tree.apply(nodes(&[node("b", Some("agent"), "error")]));
    assert_eq!(changed, ["b"]);
    assert_eq!(ids(&tree)[1], "b");
    assert_eq!(
        tree.nodes()[1].kind,
        host::Kind::Agent {
            state: host::ChildState::Error
        }
    );

    let removed: TreeEvent = serde_json::from_value(json!({ "removed": ["b1", "root"] })).unwrap();
    assert_eq!(tree.apply(removed), ["b1", "root"]);
    assert_eq!(
        ids(&tree),
        ["agent", "b", "b2", "a", "c", "task:wf:1#1", "orphan"]
    );
}

#[test]
fn a_todo_has_the_mark_of_harness_for_its_state() {
    let symbols: Vec<&str> = ["open", "doing", "done", "dropped"]
        .iter()
        .map(|state| {
            let todo: host::Todo =
                serde_json::from_value(json!({ "id": 1, "text": "t", "state": state })).unwrap();
            todo.state.mark().symbol()
        })
        .collect();

    assert_eq!(symbols, ["○", "◉", "✓", "✗"]);
}

#[test]
fn a_node_of_a_kind_that_orda_does_not_know_parses_in_the_reply_and_in_an_event_and_is_no_agent() {
    let sandbox = Sandbox::new();
    let tool = |id: &str| json!({ "id": id, "parent": "agent", "name": id, "kind": "tool", "state": "calling", "todos": [] });
    let lines = format!(
        "{}\n{}\n",
        json!({ "ok": true, "value": { "nodes": [node("agent", None, "idle"), tool("t1")] } }),
        json!({ "event": { "nodes": [tool("t2"), node("b", Some("agent"), "busy")] } }),
    );
    let fixtures = fixtures_with(&sandbox, "watch-tree", &lines);
    let _host = Host::serve(&sandbox, "orda", &fixtures);

    let (mut connection, mut tree) = host::watch_tree(&sandbox.env(&sandbox.home), "orda").unwrap();
    tree.apply(connection.event::<TreeEvent>().unwrap());

    assert_eq!(ids(&tree), ["agent", "t1", "t2", "b"]);
    assert_eq!(tree.nodes()[1].kind, host::Kind::Run);
    assert_eq!(tree.nodes()[2].kind, host::Kind::Run);
    // It reads as a run node: it has no line of an agent.
    assert_eq!(agents::khan(&tree.nodes()[1], None), None);
    assert!(agents::khan(&tree.nodes()[3], None).is_some());
}

#[test]
fn a_session_node_parses_with_its_state_and_folder_and_is_no_agent_of_home() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixtures_from(&sandbox, "session"));
    let event = fs::read_to_string(fixture("session").join("tree-event.jsonl")).unwrap();

    let (mut connection, mut tree) = host::watch_tree(&sandbox.env(&sandbox.home), "orda").unwrap();

    assert_eq!(ids(&tree), ["agent", "session:019a", "d00d0001"]);
    assert_eq!(
        tree.nodes()[1].kind,
        host::Kind::Session {
            state: host::SessionState::Busy,
            cwd: "/tmp/orda-session".to_owned(),
        }
    );
    assert_eq!(tree.nodes()[1].parent, None);
    assert_eq!(tree.nodes()[2].parent.as_deref(), Some("session:019a"));
    assert_eq!(agents::khan(&tree.nodes()[1], None), None);
    assert!(agents::children(&tree).is_empty());
    // Only the busy child of the session is live.
    assert_eq!(agents::live(tree.nodes()), 1);

    host.push("watch-tree", event.trim_end());
    tree.apply(connection.event::<TreeEvent>().unwrap());

    assert_eq!(
        tree.nodes()[1].kind,
        host::Kind::Session {
            state: host::SessionState::Idle,
            cwd: "/tmp/orda-session".to_owned(),
        }
    );
    assert_eq!(agents::live(tree.nodes()), 1);
}

#[test]
fn the_requests_of_asks_and_parleys_send_their_lines_and_parse_their_replies() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);
    let answers = [
        AskAnswer {
            ask: AskRef::Numbered {
                slug: "store-and-vault".to_owned(),
                n: 1,
            },
            pick: AnswerPick::Key {
                key: 'a',
                label: None,
            },
            words: vec!["they just exist in the vault".to_owned()],
        },
        AskAnswer {
            ask: AskRef::Id(2),
            pick: AnswerPick::Own {
                label: "the orda vault".to_owned(),
            },
            words: Vec::new(),
        },
        AskAnswer {
            ask: AskRef::Id(3),
            pick: AnswerPick::Ok { label: None },
            words: Vec::new(),
        },
    ];

    let write = host::answer_asks(&env, "orda", &answers).unwrap();
    assert_eq!(write.asks, []);
    assert_eq!(write.parleys.len(), 1);
    assert_eq!(write.parleys[0].parley.slug, "store-and-vault");
    let ids: Vec<u64> = write.parleys[0].asks.iter().map(|ask| ask.id).collect();
    assert_eq!(ids, [1, 2, 3]);

    let taken = host::take_parley(&env, "orda", "019a7f3a", "store-and-vault").unwrap();
    assert_eq!(taken.parley.status, ParleyStatus::Contract);
    assert_eq!(taken.asks.len(), 3);

    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] != "hello")
        .collect();
    assert_eq!(
        requests,
        [
            json!({
                "type": "ask",
                "action": "answer",
                "caller": "orda",
                "user": true,
                "answers": [
                    { "slug": "store-and-vault", "n": 1, "answer": "a", "words": ["they just exist in the vault"] },
                    { "id": 2, "answer": "own", "label": "the orda vault" },
                    { "id": 3, "answer": "ok" },
                ],
            }),
            json!({ "type": "parley", "action": "take", "caller": "019a7f3a", "slug": "store-and-vault" }),
        ]
    );
}

#[test]
fn parley_drop_sends_an_end_with_the_status_dropped_as_orda_and_gives_the_parley() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);

    let dropped = host::store::drop_parley(&env, "orda", "levels-and-shades").unwrap();
    assert_eq!(
        (dropped.slug.as_str(), dropped.status),
        ("levels-and-shades", ParleyStatus::Dropped)
    );
    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] != "hello")
        .collect();
    assert_eq!(
        requests,
        [
            json!({ "type": "parley", "action": "end", "caller": "orda", "slug": "levels-and-shades", "status": "dropped" })
        ]
    );
}

#[test]
fn item_add_sends_the_title_as_orda_and_gives_the_new_work_item_in_the_inbox() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);

    let item =
        host::store::add_item(&env, "orda", "Decide the levels and shades of the map").unwrap();
    assert_eq!(
        (item.id, item.title.as_str(), item.stage, item.edges.len()),
        (
            7,
            "Decide the levels and shades of the map",
            ItemStage::Inbox,
            0
        )
    );
    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] != "hello")
        .collect();
    assert_eq!(
        requests,
        [
            json!({ "type": "item", "action": "add", "caller": "orda", "title": "Decide the levels and shades of the map" })
        ]
    );
}

#[test]
fn item_set_sends_the_state_as_orda_and_item_list_gives_the_done_items() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixtures_from(&sandbox, "board"));
    let env = sandbox.env(&sandbox.home);

    host::store::set_item(&env, "orda", 11, ItemEnd::Dropped).unwrap();
    let done = host::store::done_items(&env, "orda").unwrap();
    let ids: Vec<(u64, ItemState)> = done.iter().map(|item| (item.id, item.state)).collect();
    assert_eq!(ids, [(7, ItemState::Done), (8, ItemState::Done)]);
    assert_eq!(
        done[1].landed(),
        Some("9e034231c5d7e8f90a1b2c3d4e5f60718293a4b5")
    );
    assert_eq!(done[0].landed(), None);

    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] != "hello")
        .collect();
    assert_eq!(
        requests,
        [
            json!({ "type": "item", "action": "set", "caller": "orda", "id": 11, "state": "dropped" }),
            json!({ "type": "item", "action": "list", "caller": "orda", "state": "done" }),
        ]
    );
}

#[test]
fn an_item_set_that_the_host_refuses_gives_its_error() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "item-set",
        "{\"ok\":false,\"error\":\"Item 10 cannot be done: run run:x serves it and is live\"}\n",
    );
    let _host = Host::serve(&sandbox, "orda", &fixtures);

    assert_eq!(
        host::store::set_item(&sandbox.env(&sandbox.home), "orda", 10, ItemEnd::Done),
        Err(Error::Failed(
            "Item 10 cannot be done: run run:x serves it and is live".to_owned()
        ))
    );
}

/// The caller and the engine of the spawns of the tests.
fn spawner() -> (host::Caller, host::Engine) {
    let caller = host::Caller {
        id: "019a7f3a".to_owned(),
        provider: "anthropic".to_owned(),
        model: "claude-opus-4-5".to_owned(),
        thinking: "high".to_owned(),
    };
    let engine = host::Engine {
        provider: "openai".to_owned(),
        model: "gpt-5".to_owned(),
        thinking: None,
    };

    (caller, engine)
}

#[test]
fn a_spawn_sends_what_its_child_serves_only_when_it_serves_something() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let env = sandbox.env(&sandbox.home);
    let (caller, engine) = spawner();
    let parley = Serves::Parley("store-and-vault".to_owned());
    let item = Serves::Item(7);
    let spawn = |serves| Spawn {
        name: "parley: store",
        cwd: Path::new("/home/vzl/Dev/orda"),
        prompt: "Go.",
        serves,
    };

    for serves in [None, Some(&parley), Some(&item)] {
        let child = host::spawn(&env, "orda", &caller, &engine, &spawn(serves)).unwrap();
        assert_eq!(child.handle, "c0ffee02");
    }

    let mut spawns: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "spawn")
        .collect();
    for spawn in &mut spawns {
        assert!(spawn["requestId"].as_str().unwrap().starts_with("orda-"));
        spawn.as_object_mut().unwrap().remove("requestId");
    }
    let line = json!({
        "type": "spawn",
        "caller": "019a7f3a",
        "notify": false,
        "name": "parley: store",
        "provider": "openai",
        "model": "gpt-5",
        "callerThinking": "high",
        "cwd": "/home/vzl/Dev/orda",
        "prompt": "Go.",
    });
    let mut with_parley = line.clone();
    with_parley["serves"] = json!({ "parley": "store-and-vault" });
    let mut with_item = line.clone();
    with_item["serves"] = json!({ "item": 7 });
    assert_eq!(spawns, [line, with_parley, with_item]);
}

#[test]
fn parley_show_gives_the_markdown_of_projects_or_its_error_line() {
    let sandbox = Sandbox::new();
    let env = fake_projects(sandbox.env(&sandbox.home));
    fs::write(sandbox.home.join("harness.out"), "# Store and vault\n").unwrap();

    assert_eq!(
        host::parley_show(&env, "orda", "store-and-vault"),
        Ok("# Store and vault\n".to_owned())
    );
    assert_eq!(
        fs::read_to_string(sandbox.home.join("harness.log")).unwrap(),
        "--host\norda\nparley\nshow\nstore-and-vault\n\n"
    );

    fs::write(sandbox.home.join("harness.fail"), "Unknown parley: gone\n").unwrap();
    assert_eq!(
        host::parley_show(&env, "orda", "gone"),
        Err("Unknown parley: gone".to_owned())
    );

    fs::write(sandbox.home.join("harness.fail"), "").unwrap();
    assert_eq!(
        host::parley_show(&env, "orda", "gone"),
        Err("projects --host orda parley show gone exited with 1".to_owned())
    );
}
