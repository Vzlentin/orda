use std::fs;
use std::os::unix::net::UnixListener;
use std::thread;
use std::time::{Duration, Instant};

use orda::agents::{self, Work};
use orda::host::{self, Connection, Error, Tree, TreeEvent};
use orda::model::agent::Target;
use serde_json::json;

use crate::support::{Host, READ, Sandbox, fixture, fixtures_with};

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
    assert_eq!(
        host.requests(),
        [
            json!({ "type": "hello", "version": 34, "external": true }),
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
                json!({ "type": "hello", "version": 34, "external": true }),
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
fn a_todo_has_the_ask_whose_answer_added_it_when_it_names_one() {
    let todo: host::Todo = serde_json::from_value(
        json!({ "id": 2, "text": "Save to the vault: Which shade?", "state": "open", "ask": 12 }),
    )
    .unwrap();
    let plain: host::Todo =
        serde_json::from_value(json!({ "id": 1, "text": "t", "state": "open" })).unwrap();

    assert_eq!((todo.ask, plain.ask), (Some(12), None));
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
