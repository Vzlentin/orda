use std::collections::HashMap;
use std::time::{Duration, Instant};

use orda::agents::{self, Work};
use orda::app::App;
use orda::day::Zone;
use orda::host::{Node, Tree, TreeEvent, VERSION, View};
use orda::model::agent::{Pick, Target, Task};
use orda::model::map::Move;
use orda::model::reply::Submit;
use orda::model::store::StoreKey;
use orda::model::{
    Agent, AgentPlace, AgentState, ChildNode, HarnessHost, HomeLine, Host as HostState, Label,
    Mark, Mode, Model, Open, Place, Role, View as ModelView, Watch,
};
use orda::project::{ItemEnd, Request, Served, Store};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::json;

use crate::support::{
    Host, NOW, Sandbox, check_screens, copy, draw, first_read, fixture, fixtures_from, press,
    replace, rows, screen, screen_of, start, store_event, terminal, unstarted, until, wait_until,
};

/// The khan of the fixture tree, with `state` and `todos`.
fn khan_node(state: &str, todos: serde_json::Value) -> Node {
    serde_json::from_value(json!({
        "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "labels": ["item:9"], "state": state, "todos": todos
    }))
    .unwrap()
}

fn todos(states: &[&str]) -> serde_json::Value {
    states
        .iter()
        .enumerate()
        .map(|(index, state)| json!({ "id": index + 1, "text": format!("todo {}", index + 1), "state": state }))
        .collect()
}

#[test]
fn khan_has_its_task_else_its_first_todo_else_khan_and_is_at_its_doing_todo() {
    let node = khan_node("busy", todos(&["done", "doing", "open"]));

    assert_eq!(
        agents::khan(
            &node,
            Some(&Work {
                title: Some("orda: agents".to_owned()),
                since: Some(5),
                conversation: Some("31".to_owned()),
            }),
        ),
        Some(Agent {
            id: "7f3a9c01".to_owned(),
            role: Role::Khan,
            title: "orda: agents".to_owned(),
            state: AgentState::Busy,
            place: AgentPlace::Doing("todo 2".to_owned()),
            todos: vec![
                Task {
                    id: 1,
                    mark: Mark::EndedWell,
                    text: "todo 1".to_owned(),
                },
                Task {
                    id: 2,
                    mark: Mark::AtWork,
                    text: "todo 2".to_owned(),
                },
                Task {
                    id: 3,
                    mark: Mark::Open,
                    text: "todo 3".to_owned(),
                },
            ],
            since: Some(5),
            conversation: Some("31".to_owned()),
            labels: vec![Label::Item(9)],
        })
    );

    let line = agents::khan(&node, None).unwrap();
    assert_eq!(line.title, "todo 1");

    let line = agents::khan(&khan_node("error", todos(&[])), None).unwrap();
    assert_eq!(
        (line.title.as_str(), line.state, line.place),
        ("khan", AgentState::Error, AgentPlace::State)
    );
}

#[test]
fn an_idle_khan_needs_you_until_each_of_its_todos_is_done_or_dropped() {
    let line = agents::khan(&khan_node("idle", todos(&["done", "open"])), None).unwrap();
    assert_eq!(line.state, AgentState::Idle);
    assert_eq!(line.place, AgentPlace::State);

    let line = agents::khan(&khan_node("idle", todos(&[])), None).unwrap();
    assert_eq!(
        (line.title.as_str(), line.state, line.place),
        ("khan", AgentState::Idle, AgentPlace::State)
    );

    assert_eq!(
        agents::khan(&khan_node("idle", todos(&["done", "dropped"])), None),
        None
    );

    assert_eq!(
        agents::khan(&khan_node("ended", todos(&["open"])), None),
        None
    );
}

/// A model on the project `orda` whose tree has only khan, with `todos` of the states `states`, idle after its last
/// message, a question to the user in plain text.
fn khan_asks_in_text(states: &[&str]) -> Model {
    let mut tree = Tree::default();
    tree.apply(TreeEvent::Nodes {
        nodes: vec![khan_node("idle", todos(states))],
    });
    let question = json!({
        "id": 2, "kind": "pi.assistant",
        "model": [{ "role": "assistant", "content": "Which do you want, a or b?" }]
    });
    let tasks = HashMap::from([(
        "7f3a9c01".to_owned(),
        Work::of(&view(json!([user(json!("Task:\nShip")), question]), None)),
    )]);

    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/tmp/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let stops = model.set_host(HostState::Watched(Watch {
        agents: agents::lines(&tree, &tasks),
        children: agents::children(&tree),
        version: VERSION,
        live: 0,
        sessions: Vec::new(),
    }));
    assert!(stops.is_empty());
    model
}

/// The marks of the lines of khan on home.
fn khan_marks(model: &Model) -> Vec<Mark> {
    model
        .home()
        .into_iter()
        .filter(|line| matches!(line, HomeLine::Agent(agent) if agent.role == Role::Khan))
        .map(|line| line.mark())
        .collect()
}

#[test]
fn a_question_in_the_last_message_of_an_idle_khan_with_closed_todos_makes_no_line_of_home() {
    let model = khan_asks_in_text(&["done", "dropped"]);

    assert_eq!(model.agents(), []);
    assert_eq!(khan_marks(&model), []);
    assert!(
        model
            .home()
            .into_iter()
            .all(|line| line.mark() != Mark::NeedsYou)
    );

    let model = khan_asks_in_text(&["done", "open"]);
    assert_eq!(khan_marks(&model), [Mark::NeedsYou]);
}

#[test]
fn a_state_that_orda_does_not_know_reads_as_idle_or_open() {
    let line = agents::khan(&khan_node("paused", todos(&["held", "doing"])), None).unwrap();

    assert_eq!(line.state, AgentState::Idle);
    assert_eq!(
        line.todos.iter().map(|task| task.mark).collect::<Vec<_>>(),
        [Mark::Open, Mark::AtWork]
    );
}

fn envoy_node(state: &str) -> Node {
    serde_json::from_value(json!({
        "id": "c0ffee02", "parent": "agent", "name": "envoy: levels-and-shades", "kind": "agent", "labels": ["parley:levels-and-shades"], "state": state, "todos": []
    }))
    .unwrap()
}

/// The child nodes of a tree with `node`: every agent node under the host agent but khan.
fn child_nodes(node: Node) -> Vec<ChildNode> {
    let mut tree = Tree::default();
    tree.apply(TreeEvent::Nodes { nodes: vec![node] });
    agents::children(&tree)
}

#[test]
fn an_envoy_node_has_the_slug_of_its_parley_its_state_and_its_todos() {
    let mut node = envoy_node("error");
    node.todos = serde_json::from_value(json!([
        { "id": 1, "text": "Save to the vault: ask 1", "state": "done" },
        { "id": 2, "text": "Save to the vault: ask 2", "state": "doing" },
        { "id": 3, "text": "its own plan", "state": "open" }
    ]))
    .unwrap();
    let mut tree = Tree::default();
    tree.apply(TreeEvent::Nodes {
        nodes: vec![node, khan_node("idle", json!([]))],
    });

    assert_eq!(
        agents::lines(&tree, &HashMap::new())
            .iter()
            .map(|line| line.role)
            .collect::<Vec<_>>(),
        [Role::Khan]
    );
    let nodes = agents::children(&tree);
    assert_eq!(nodes.len(), 1);
    assert_eq!(
        (nodes[0].slug.as_deref(), nodes[0].state),
        (Some("levels-and-shades"), Some(AgentState::Error))
    );
    assert_eq!(
        nodes[0]
            .todos
            .iter()
            .map(|task| task.mark)
            .collect::<Vec<_>>(),
        [Mark::EndedWell, Mark::AtWork, Mark::Open]
    );
    assert!(!nodes[0].settled);
    assert_eq!(child_nodes(envoy_node("ended"))[0].state, None);

    let mut node = envoy_node("idle");
    node.todos = serde_json::from_value(json!([
        { "id": 1, "text": "Save to the vault: ask 1", "state": "done" },
        { "id": 2, "text": "Save to the vault: ask 2", "state": "dropped" }
    ]))
    .unwrap();
    assert!(child_nodes(node)[0].settled);
}

/// A model on the project `orda` with the envoy `c0ffee02` of the parley `levels-and-shades` idle on its tree, and
/// `todos` on its list.
fn envoy_model(todos: serde_json::Value) -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/tmp/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let stops = model.set_host(envoy_tree(todos));
    assert!(stops.is_empty());
    model
}

/// The watch of a tree with the envoy `c0ffee02` of the parley `levels-and-shades` idle, with `todos` on its list.
fn envoy_tree(todos: serde_json::Value) -> HostState {
    let mut node = envoy_node("idle");
    node.todos = serde_json::from_value(todos).unwrap();

    HostState::Watched(Watch {
        agents: Vec::new(),
        children: child_nodes(node),
        version: VERSION,
        live: 1,
        sessions: Vec::new(),
    })
}

/// The store of the parley `levels-and-shades` with the status `status`, and asks with options whose states are
/// `states`, then a read-back with no options when `read_back` is given in its state.
fn parley_store(status: &str, states: &[&str], read_back: Option<&str>) -> Store {
    let answered = |state: &str| match state {
        "answered" => json!({ "state": "answered", "author": { "kind": "user" }, "answer": "a" }),
        state => json!({ "state": state }),
    };
    let mut asks: Vec<serde_json::Value> = states
        .iter()
        .zip(1..)
        .map(|(state, n)| {
            let mut ask = json!({
                "id": n, "title": format!("ask {n}"), "options": [{ "key": "a", "label": "yes" }],
                "parley": { "id": 1, "n": n }, "asker": "c0ffee02", "at": 1, "by": "orda"
            });
            ask.as_object_mut()
                .unwrap()
                .extend(answered(state).as_object().unwrap().clone());
            ask
        })
        .collect();
    if let Some(state) = read_back {
        let n = asks.len() + 1;
        let mut ask = json!({
            "id": n, "title": "the terms", "parley": { "id": 1, "n": n }, "asker": "c0ffee02", "at": 1, "by": "orda"
        });
        ask.as_object_mut()
            .unwrap()
            .extend(answered(state).as_object().unwrap().clone());
        asks.push(ask);
    }
    let event = store_event(json!({
        "parleys": [{
            "id": 1, "slug": "levels-and-shades", "title": "Decide the levels and shades", "goal": "One shade a level",
            "status": status, "at": 1, "by": "orda"
        }],
        "asks": asks,
    }));
    serde_json::from_value(event).unwrap()
}

#[test]
fn an_envoy_has_the_title_of_its_parley_and_its_first_open_ask_with_options_or_the_read_back() {
    let mut model = envoy_model(json!([]));
    assert_eq!(model.agents()[0].title, "levels-and-shades");

    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["answered", "open", "dropped", "open"],
        None,
    ))));
    let line = &model.agents()[0];
    assert_eq!(line.title, "Decide the levels and shades");
    assert_eq!(line.place, AgentPlace::Question { n: 2, m: 4 });

    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["answered", "answered"],
        Some("open"),
    ))));
    assert_eq!(model.agents()[0].place, AgentPlace::ReadBack);

    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["answered"],
        None,
    ))));
    assert_eq!(model.agents()[0].place, AgentPlace::State);
}

#[test]
fn an_envoy_has_its_slug_and_its_state_until_the_store_has_its_parley() {
    let mut model = envoy_model(json!([]));
    let line = &model.agents()[0];

    assert_eq!(line.role, Role::Parley);
    assert_eq!(
        (line.title.as_str(), line.state, &line.place),
        ("levels-and-shades", AgentState::Idle, &AgentPlace::State)
    );

    let mut ended = envoy_tree(json!([]));
    if let HostState::Watched(watch) = &mut ended {
        watch.children = child_nodes(envoy_node("ended"));
    }
    model.set_host(ended);
    assert!(model.agents().is_empty());
}

/// The model of the project `orda` with the idle agent node `c0ffee02` named `name` under the host agent, with the
/// labels `labels`.
fn served_model(name: &str, labels: serde_json::Value) -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/tmp/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    let node: Node = serde_json::from_value(json!({
        "id": "c0ffee02", "parent": "agent", "name": name, "kind": "agent", "labels": labels, "state": "idle",
        "todos": []
    }))
    .unwrap();
    model.set_host(HostState::Watched(Watch {
        agents: Vec::new(),
        children: child_nodes(node),
        version: VERSION,
        live: 1,
        sessions: Vec::new(),
    }));
    model
}

/// The slugs of the open parleys of `model` that no envoy asks, which home shows at `no agent`.
fn unasked(model: &Model) -> Vec<&str> {
    model
        .unasked()
        .iter()
        .map(|parley| parley.slug.as_str())
        .collect()
}

#[test]
fn a_node_with_a_parley_label_is_its_envoy_whatever_its_name() {
    let mut model = served_model("council", json!(["parley:levels-and-shades"]));
    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["open"],
        None,
    ))));

    let line = &model.agents()[0];
    assert_eq!(
        (line.role, line.title.as_str()),
        (Role::Parley, "Decide the levels and shades")
    );
    assert_eq!(model.envoy_slug("c0ffee02"), Some("levels-and-shades"));
    assert!(unasked(&model).is_empty());
}

#[test]
fn an_envoy_name_on_a_node_with_no_parley_label_that_orda_did_not_start_finds_no_parley() {
    let mut model = served_model("envoy: levels-and-shades", json!(["item:4"]));
    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["open"],
        None,
    ))));

    assert!(model.agents().is_empty());
    assert_eq!(model.envoy_slug("c0ffee02"), None);
    assert_eq!(unasked(&model), ["levels-and-shades"]);
    // Its parley shows with no agent, and no stop goes to the node at the end of the parley.
    let ended = parley_store("done", &["answered"], None);
    assert!(
        model
            .set_store(Link::Watched(Served::Store(ended)))
            .is_empty()
    );
}

/// The todos of the envoy: the todo that saves the answer of the ask 1 of `parley_store`, in `state`. The host adds
/// no todo for the read-back.
fn saves(state: &str) -> serde_json::Value {
    json!([{ "id": 1, "text": "Save to the vault: ask 1", "state": state }])
}

#[test]
fn a_contract_takes_the_envoy_off_home_and_stops_it_once_when_its_todos_are_done() {
    let mut model = envoy_model(saves("done"));
    let contract = parley_store("contract", &["answered"], Some("answered"));

    assert_eq!(
        model.set_store(Link::Watched(Served::Store(contract.clone()))),
        ["c0ffee02"]
    );
    assert!(model.agents().is_empty());
    assert!(
        model
            .set_store(Link::Watched(Served::Store(contract)))
            .is_empty()
    );
    assert!(model.set_host(envoy_tree(saves("done"))).is_empty());
}

#[test]
fn a_contract_with_an_open_save_todo_stops_the_envoy_only_once_the_todo_is_done_or_dropped() {
    let mut model = envoy_model(saves("open"));
    let contract = parley_store("contract", &["answered"], Some("answered"));

    assert!(
        model
            .set_store(Link::Watched(Served::Store(contract)))
            .is_empty()
    );
    assert!(model.agents().is_empty());
    assert!(model.set_host(envoy_tree(saves("doing"))).is_empty());
    assert_eq!(model.set_host(envoy_tree(saves("dropped"))), ["c0ffee02"]);
    assert!(model.set_host(envoy_tree(saves("done"))).is_empty());
}

#[test]
fn an_open_todo_of_the_envoy_that_is_not_a_save_holds_its_stop_at_the_contract() {
    let todos = |state: &str| {
        json!([
            { "id": 1, "text": "Save to the vault: ask 1", "state": "done" },
            { "id": 2, "text": "Check the page of the parley", "state": state }
        ])
    };
    let mut model = envoy_model(todos("open"));
    let contract = parley_store("contract", &["answered"], Some("answered"));

    assert!(
        model
            .set_store(Link::Watched(Served::Store(contract)))
            .is_empty()
    );
    assert!(model.set_host(envoy_tree(todos("doing"))).is_empty());
    assert_eq!(model.set_host(envoy_tree(todos("done"))), ["c0ffee02"]);
}

#[test]
fn a_done_parley_stops_its_envoy_once_whatever_its_todos_and_gives_it_no_line() {
    let mut model = envoy_model(saves("open"));
    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["answered"],
        None,
    ))));
    assert_eq!(model.agents().len(), 1);

    let done = parley_store("done", &["answered"], Some("answered"));
    assert_eq!(
        model.set_store(Link::Watched(Served::Store(done.clone()))),
        ["c0ffee02"]
    );
    assert!(model.agents().is_empty());
    assert!(
        model
            .set_store(Link::Watched(Served::Store(done)))
            .is_empty()
    );
    assert!(model.set_host(envoy_tree(saves("open"))).is_empty());
    assert!(model.agents().is_empty());
}

#[test]
fn a_dropped_parley_gives_its_envoy_no_line_and_no_stop_as_the_host_stops_it() {
    let mut model = envoy_model(saves("done"));
    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["answered"],
        None,
    ))));
    assert_eq!(model.agents().len(), 1);

    let dropped = parley_store("dropped", &["answered"], Some("answered"));
    assert!(
        model
            .set_store(Link::Watched(Served::Store(dropped)))
            .is_empty()
    );
    assert!(model.agents().is_empty());
    assert!(model.set_host(envoy_tree(saves("done"))).is_empty());
    assert!(model.agents().is_empty());
}

#[test]
fn x_on_an_envoy_line_asks_to_drop_its_parley_once_the_store_has_it_and_y_gives_the_drop() {
    let mut model = envoy_model(saves("open"));
    assert_eq!(model.store_key(StoreKey::Drop), None);
    assert_eq!(model.mode(), Mode::Commands);

    model.set_store(Link::Watched(Served::Store(parley_store(
        "open",
        &["open"],
        None,
    ))));
    for yes in [false, true] {
        assert_eq!(model.store_key(StoreKey::Drop), None);
        assert_eq!(model.mode(), Mode::Confirm);
        assert_eq!(
            model
                .confirming()
                .map(|c| c.question().to_string())
                .as_deref(),
            Some("drop Decide the levels and shades? y/n")
        );
        let drop = Submit::Request(Request::DropParley {
            slug: "levels-and-shades".to_owned(),
        });
        assert_eq!(model.confirm(yes), yes.then_some(drop));
        assert_eq!(model.mode(), Mode::Commands);
    }
}

#[test]
fn x_on_an_envoy_line_whose_parley_shapes_an_open_item_asks_to_drop_both_and_y_gives_both_drops() {
    let mut model = envoy_model(saves("open"));
    let mut store = parley_store("open", &["open"], None);
    store.items.push(
        serde_json::from_value(json!({
            "id": 8, "title": "Decide the levels and shades", "state": "open", "stage": "shaping",
            "needsYou": false, "at": 1,
            "edges": [{ "from": "parley:levels-and-shades", "kind": "shapes", "to": "item:8", "at": 1, "by": "cli" }]
        }))
        .unwrap(),
    );
    model.set_store(Link::Watched(Served::Store(store)));

    assert_eq!(model.store_key(StoreKey::Drop), None);
    assert_eq!(
        model
            .confirming()
            .map(|c| c.question().to_string())
            .as_deref(),
        Some("drop Decide the levels and shades and its item? y/n")
    );
    assert_eq!(
        model.confirm(true),
        Some(Submit::Requests(vec![
            Request::DropParley {
                slug: "levels-and-shades".to_owned(),
            },
            Request::Item {
                id: 8,
                state: ItemEnd::Dropped,
            },
        ]))
    );
}

#[test]
fn home_shows_the_confirm_of_the_drop_of_the_parley_of_an_envoy() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_agents(&mut app, 2);

    press(&mut app, KeyCode::Char('x'));
    check_screens(&app, "Home with a parley to drop");
    assert_eq!(screen_of(&app, 25, 10)[9], "drop Decide the lev…? y/n");
}

#[test]
fn an_envoy_line_never_shows_the_slug_once_the_store_has_its_parley() {
    for status in ["open", "contract", "done", "dropped", "paused"] {
        let mut model = envoy_model(saves("open"));
        model.set_store(Link::Watched(Served::Store(parley_store(
            status,
            &["answered"],
            None,
        ))));

        assert!(
            model
                .agents()
                .iter()
                .all(|line| line.title == "Decide the levels and shades"),
            "{status}"
        );
        assert_eq!(
            model.agents().len(),
            usize::from(status == "open"),
            "{status}"
        );
    }
}

/// A view with `entries` and `before`.
fn view(entries: serde_json::Value, before: Option<serde_json::Value>) -> View {
    let mut view = json!({ "conversation": { "id": 1 }, "entries": entries, "docs": {} });

    if let Some(before) = before {
        view["before"] = before;
    }
    serde_json::from_value(view).unwrap()
}

fn user(content: serde_json::Value) -> serde_json::Value {
    json!({ "id": 1, "kind": "pi.user", "model": [{ "role": "user", "content": content }] })
}

#[test]
fn the_task_is_the_first_line_after_task_in_the_first_user_message() {
    let text =
        "<file name=\"khan.md\">\nTask: not this one\n</file>\nTask:\n\n  Ship the item  \nmore";
    let first = user(json!(text));
    let second = user(json!("Task:\nnot the first message"));

    assert_eq!(
        Work::of(&view(json!([first, second]), None))
            .title
            .as_deref(),
        Some("Ship the item")
    );

    let parts = user(json!([
        { "type": "text", "text": "Task:" },
        { "type": "image", "data": "", "mimeType": "image/png" },
        { "type": "text", "text": "From parts" }
    ]));
    assert_eq!(
        Work::of(&view(json!([parts]), None)).title.as_deref(),
        Some("From parts")
    );

    // A window that does not start the transcript gives no work item, but still its conversation.
    let late = Work::of(&view(json!([first]), Some(first)));
    assert_eq!(
        (late.title, late.conversation.as_deref()),
        (None, Some("1"))
    );
    assert_eq!(
        Work::of(&view(json!([user(json!("no task"))]), None)).title,
        None
    );
    assert_eq!(Work::of(&view(json!([]), None)).title, None);
}

#[test]
fn since_is_the_time_of_the_first_user_message_when_the_view_starts_the_transcript() {
    let mut first = user(json!("Task:\nShip"));
    first["model"][0]["timestamp"] = json!(1_794_571_200_000_u64);
    let mut second = user(json!("later"));
    second["model"][0]["timestamp"] = json!(1_794_571_260_000_u64);
    let assistant = json!({ "id": 2, "kind": "pi.assistant", "model": [{ "role": "assistant", "content": "hi", "timestamp": 5 }] });

    assert_eq!(
        Work::of(&view(json!([assistant, first, second]), None)).since,
        Some(1_794_571_200_000)
    );
    assert_eq!(
        Work::of(&view(json!([first]), Some(first.clone()))).since,
        None
    );
    assert_eq!(
        Work::of(&view(json!([user(json!("no time"))]), None)).since,
        None
    );
}

#[test]
fn the_live_agents_are_busy_anywhere_or_idle_under_the_host_agent() {
    let nodes: Vec<Node> = ["busy", "idle", "paused", "error", "ended"]
        .iter()
        .enumerate()
        .map(|(index, state)| {
            serde_json::from_value(json!({
                "id": format!("n{index}"), "parent": "agent", "name": "helper", "kind": "agent", "labels": [], "state": state, "todos": []
            }))
            .unwrap()
        })
        .chain([serde_json::from_value(json!({
            "id": "task:wf:20261110T100001-a1b2c301#1", "name": "wf", "kind": "run", "state": "running", "todos": []
        }))
        .unwrap()])
        .collect();
    let project: Node = serde_json::from_value(json!({
        "id": "agent", "name": "orda agent", "kind": "agent", "state": "idle", "todos": []
    }))
    .unwrap();

    assert_eq!(agents::live(&nodes), 3);
    assert_eq!(agents::live(&nodes[3..]), 0);
    assert_eq!(agents::live(&[project]), 0);
}

#[test]
fn the_idle_stage_conversations_of_a_run_are_not_live_agents() {
    let nodes: Vec<Node> = serde_json::from_value(json!([
        { "id": "agent", "name": "orda agent", "kind": "agent", "state": "idle", "todos": [] },
        { "id": "task:wf:20261110T100001-a1b2c301#1", "parent": "agent", "name": "wf", "kind": "run", "state": "running", "todos": [] },
        { "id": "conversation:41", "parent": "task:wf:20261110T100001-a1b2c301#1", "name": "wf:20261110T100001-a1b2c301/plan", "kind": "agent", "state": "idle", "todos": [] },
        { "id": "conversation:42", "parent": "task:wf:20261110T100001-a1b2c301#1", "name": "wf:20261110T100001-a1b2c301/implement", "kind": "agent", "state": "busy", "todos": [] },
        { "id": "c0ffee02", "parent": "agent", "name": "envoy: header", "kind": "agent", "labels": ["parley:header"], "state": "idle", "todos": [] }
    ]))
    .unwrap();

    assert_eq!(agents::live(&nodes), 2);
}

#[test]
fn the_top_line_counts_the_live_agents_in_the_text_color() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_agents(&mut app, 2);
    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);
    let top = &rows(&terminal)[0];
    let at = top[..top.find("2 live agents").unwrap()].chars().count() as u16;

    assert_eq!(app.model().live(), 2);
    assert_eq!(
        terminal.backend().buffer()[(at, 0)].fg,
        Color::Rgb(0xff, 0xff, 0xff)
    );
}

/// Waits until the app watches the tree with `count` agents, and the store.
fn wait_agents(app: &mut App, count: usize) {
    wait_until(
        app,
        "watch of the tree and the store, and read of the runs",
        |model| {
            !model.reading()
                && matches!(model.store(), Link::Watched(_))
                && matches!(model.host(), HostState::Watched(_))
                && model.agents().len() == count
        },
    );
}

/// The rows 0 and 1, and the lines of the parley and khan, of the home screen of `width` columns while it reads, with
/// the counts and the ages of the fixtures, then the key line.
fn expected(width: usize) -> Vec<String> {
    let screen = screen(&format!("Home while it reads ({width} columns)"));
    let mut rows = vec![screen[0].clone(), screen[1].clone()];
    rows.extend(screen[3..5].iter().cloned());
    rows.extend([" ".repeat(width), " ".repeat(width), " ".repeat(width)]);
    rows.push(format!(
        "{:width$}",
        " enter open · n new · b board · K knowledge · t answer · o in Pi · x drop · tab library · q quit"
    ));
    rows
}

#[test]
fn home_shows_the_parley_and_khan_of_the_host_at_100_columns() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_agents(&mut app, 2);

    assert_eq!(screen_of(&app, 100, 8), expected(100));
}

#[test]
fn home_shows_the_parley_and_khan_of_the_host_at_160_columns() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_agents(&mut app, 2);

    assert_eq!(screen_of(&app, 160, 8), expected(160));
}

#[test]
fn home_shows_the_parley_and_khan_of_the_host_at_40_columns() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_agents(&mut app, 2);

    let expected: Vec<String> = [
        "Orda  orda  main             1 needs you",
        "",
        "? parley  Decide the levels and…  3 of 4",
        "◉ khan    orda: agents…  campaign · ite…",
        "",
        "enter open · x drop · tab library",
    ]
    .iter()
    .map(|row| format!("{row:40}"))
    .collect();

    assert_eq!(screen_of(&app, 40, 6), expected);
}

#[test]
fn tree_events_add_change_and_remove_the_lines_and_khan_is_watched_once() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(&sandbox);
    wait_agents(&mut app, 2);

    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "0dd5e1f3", "parent": "agent", "name": "envoy: no-file", "kind": "agent", "labels": ["parley:no-file"], "state": "busy", "todos": [] },
            { "id": "0dd5e1f4", "parent": "agent", "name": "helper", "kind": "agent", "labels": [], "state": "busy", "todos": [] }
        ] } })
        .to_string(),
    );
    wait_agents(&mut app, 3);
    assert_eq!(app.model().agents()[2].title, "no-file");
    assert_eq!(app.model().agents()[2].state, AgentState::Busy);

    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "labels": [], "state": "idle", "todos": [
                { "id": 1, "text": "campaign · item 1 of 2", "state": "done" },
                { "id": 2, "text": "campaign · item 2 of 2", "state": "open" }
            ] }
        ] } })
        .to_string(),
    );
    wait_until(&mut app, "idle khan", |model| {
        model.agents()[0].state == AgentState::Idle
    });
    let khan = &app.model().agents()[0];
    assert_eq!(khan.title, "orda: agents, a todo and a view");
    assert_eq!(khan.place, AgentPlace::State);
    let top = &screen_of(&app, 100, 8)[0];
    assert!(
        top.ends_with("  2 needs you · 1 at work · 4 live agents "),
        "{top}"
    );

    host.push(
        "watch-tree",
        &json!({ "event": { "removed": ["0dd5e1f3", "0dd5e1f4"] } }).to_string(),
    );
    wait_agents(&mut app, 2);

    let khan_watches = host
        .requests()
        .iter()
        .filter(|request| request["type"] == "watch")
        .count();
    assert_eq!(khan_watches, 1);
}

/// The number of `workflows list` calls in the log of the fake `workflows`.
fn lists(sandbox: &Sandbox) -> usize {
    sandbox
        .log()
        .iter()
        .filter(|line| line.ends_with(" list --json"))
        .count()
}

#[test]
fn while_the_watch_runs_the_runs_are_read_after_an_event_of_a_run_node_and_not_on_the_timer() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    wait_until(&mut app, "runs and agents", |model| {
        model.runs().len() == 4 && model.agents().len() == 2
    });

    let before = lists(&sandbox);
    let end = Instant::now() + Duration::from_millis(6500);
    while Instant::now() < end {
        app.receive(Duration::from_millis(100));
    }
    assert_eq!(lists(&sandbox), before);

    // A change of khan is not a run node.
    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "labels": [], "state": "busy", "todos": [] }
        ] } })
        .to_string(),
    );
    wait_until(&mut app, "khan with no todo", |model| {
        model.agents()[0].place == AgentPlace::State
    });

    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "task:wf:20261110T100001-a1b2c301#1", "name": "wf 20261110T100001-a1b2c301#1", "kind": "run", "state": "completed", "todos": [] }
        ] } })
        .to_string(),
    );
    until(
        || {
            if lists(&sandbox) != before {
                return Some(());
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || "no read after the run node".to_owned(),
    );
    assert_eq!(lists(&sandbox), before + 1);
}

#[test]
fn a_change_of_a_node_under_a_run_node_reads_the_runs_and_home_takes_the_new_step() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "home");
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    let running = |model: &Model| {
        model
            .runs()
            .iter()
            .find(|run| run.id == "20261110T100003-a1b2c303")
            .map(|run| run.place.clone())
    };
    wait_until(&mut app, "runs and agents", |model| {
        model.runs().len() == 4 && model.agents().len() == 2
    });
    assert_eq!(
        running(app.model()),
        Some(Place::Steps(vec!["research".to_owned()]))
    );

    replace(
        &fixtures.join("list.json"),
        r#""steps":["◉ research"]"#,
        r#""steps":["✓ research  2m","◉ plan"]"#,
    );
    let before = lists(&sandbox);

    // A conversation of a step is a node under the run node, which does not change.
    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "conversation:42", "parent": "task:wf:20261110T100001-a1b2c301#1", "name": "wf:20261110T100001-a1b2c301/plan", "kind": "agent", "state": "busy", "todos": [] }
        ] } })
        .to_string(),
    );
    wait_until(&mut app, "the new step", |model| {
        running(model) == Some(Place::Steps(vec!["plan".to_owned()]))
    });
    assert_eq!(lists(&sandbox), before + 1);

    host.push(
        "watch-tree",
        &json!({ "event": { "removed": ["conversation:42"] } }).to_string(),
    );
    until(
        || {
            if lists(&sandbox) != before + 1 {
                return Some(());
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || "no read after the removal of the conversation".to_owned(),
    );
}

#[test]
fn the_removal_of_the_children_of_a_run_node_that_just_changed_reads_the_runs_once() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "home");
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    wait_until(&mut app, "runs and agents", |model| {
        model.runs().len() == 4 && model.agents().len() == 2
    });
    let before = lists(&sandbox);
    let read = |app: &mut App, count: usize, what: &str| {
        until(
            || {
                if lists(&sandbox) == count {
                    return Some(());
                }
                app.receive(Duration::from_millis(50));
                None
            },
            || format!("no read after {what}"),
        );
    };

    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "conversation:42", "parent": "task:wf:20261110T100001-a1b2c301#1", "name": "wf:20261110T100001-a1b2c301/plan", "kind": "agent", "state": "busy", "todos": [] }
        ] } })
        .to_string(),
    );
    read(&mut app, before + 1, "the conversation");
    wait_until(&mut app, "the live conversation", |model| model.live() == 3);

    // The run ends: the host sends its run node, then the removal of its children, from one pass.
    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "task:wf:20261110T100001-a1b2c301#1", "name": "wf 20261110T100001-a1b2c301#1", "kind": "run", "state": "completed", "todos": [] }
        ] } })
        .to_string(),
    );
    read(&mut app, before + 2, "the run node");
    host.push(
        "watch-tree",
        &json!({ "event": { "removed": ["conversation:42"] } }).to_string(),
    );
    wait_until(&mut app, "the removal", |model| model.live() == 2);

    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        app.receive(Duration::from_millis(50));
    }
    assert_eq!(lists(&sandbox), before + 2);
}

#[test]
fn a_host_that_did_not_start_shows_as_the_first_line_of_home_and_orda_tries_again() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    first_read(&mut app);

    assert_eq!(
        *app.model().host(),
        HostState::Unstarted("no harness".to_owned())
    );
    let failed = screen("Home with a host that did not start (100 columns)");
    let rows = screen_of(&app, 100, 8);
    assert_eq!(rows[2], failed[2]);
    assert_eq!(
        rows[7],
        format!(
            "{:100}",
            " n new · b board · K knowledge · tab library · q quit"
        )
    );

    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    wait_agents(&mut app, 2);
    assert_eq!(screen_of(&app, 100, 8)[7], expected(100)[7]);

    // The host goes, and the watch starts it again, with the `harness` that fails.
    drop(host);
    unstarted(&mut app);
    assert!(app.model().agents().is_empty());
    assert_eq!(screen_of(&app, 100, 8)[2], failed[2]);
}

#[test]
fn an_error_of_the_host_shows_as_a_line_of_home() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    std::fs::write(
        fixtures.join("watch-tree.jsonl"),
        "{\"ok\":true,\"value\":{\"nodes\":1}}\n",
    )
    .unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "host error and the first read", |model| {
        matches!(model.host(), HostState::Error(_)) && !model.reading()
    });

    let mut terminal = terminal(160, 8);
    draw(&mut terminal, &app);
    let rows = rows(&terminal);
    assert_eq!(
        rows[2],
        format!(
            "{:160}",
            " ?  host      tree watch: The harness host sent an invalid reply: {\"ok\":true,\"value\":{\"nodes\":1}}"
        )
    );
    assert_eq!(
        rows[7],
        format!(
            "{:160}",
            " n new · b board · K knowledge · tab library · q quit"
        )
    );
    assert_eq!(
        terminal.backend().buffer()[(1, 7)].fg,
        Color::Rgb(0xb2, 0xa4, 0x92)
    );
}

#[test]
fn an_event_of_the_store_that_makes_a_contract_takes_it_and_does_not_read_the_runs() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    wait_agents(&mut app, 2);
    assert!(!app.model().parleys().iter().any(|parley| parley.contract));

    let before = lists(&sandbox);
    host.push("watch-tree", r#"{"event":{"removed":["c0ffee02"]}}"#);
    host.push(
        "watch-project",
        &json!({ "event": store_event(json!({ "parleys": [{
            "id": 1, "slug": "levels-and-shades", "title": "Decide the levels and shades",
            "goal": "One shade a level", "status": "contract", "design_sense": "none", "at": 2, "by": "orda"
        }] })) })
        .to_string(),
    );
    wait_until(&mut app, "the contract", |model| {
        model.parleys().iter().any(|parley| parley.contract)
    });

    assert_eq!(lists(&sandbox), before);
}

/// The app on the project `orda` whose tree has the Pi sessions of the fixtures of `sessions`, once its tree, its
/// store and its runs came.
fn sessions_app(sandbox: &Sandbox) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixtures_from(sandbox, "sessions"));
    let mut app = start(sandbox);
    wait_until(&mut app, "the line of the Pi session", |model| {
        home_titles(model).contains(&"orda part 2".to_owned())
    });
    wait_agents(&mut app, 2);

    (host, app)
}

/// The titles of the lines of home of `model`.
fn home_titles(model: &Model) -> Vec<String> {
    model
        .home()
        .iter()
        .map(|line| line.title().into_owned())
        .collect()
}

#[test]
fn home_shows_each_pi_session_with_the_agents_under_it() {
    let sandbox = Sandbox::new();
    let (_host, app) = sessions_app(&sandbox);

    check_screens(&app, "Home with a Pi session");
}

#[test]
fn a_pi_session_with_the_default_name_shows_its_folder() {
    let sandbox = Sandbox::new();
    let (_host, app) = sessions_app(&sandbox);
    let screen = screen_of(&app, 100, 12);

    assert!(
        screen
            .iter()
            .any(|row| row.contains("session   /tmp/orda-session")),
        "{screen:#?}"
    );
    assert!(
        !screen.iter().any(|row| row.contains("Pi session")),
        "{screen:#?}"
    );
}

#[test]
fn a_removed_session_takes_its_lines_off_home() {
    let sandbox = Sandbox::new();
    let (host, mut app) = sessions_app(&sandbox);

    host.push("watch-tree", r#"{"event":{"removed":["session:019a"]}}"#);
    wait_until(&mut app, "the removal of the Pi session", |model| {
        !home_titles(model).contains(&"orda part 2".to_owned())
    });

    let titles = home_titles(app.model());
    assert!(
        !titles
            .iter()
            .any(|title| ["scout", "reviewer"].contains(&title.trim())),
        "{titles:?}"
    );
    assert!(
        titles.contains(&"/tmp/orda-session".to_owned()),
        "{titles:?}"
    );
}

/// The model of the project `orda` with the watch of the tree of the fixtures of `sessions`.
fn sessions_model() -> Model {
    let reply: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(fixture("sessions").join("watch-tree.jsonl")).unwrap(),
    )
    .unwrap();
    let mut tree = Tree::default();
    tree.apply(TreeEvent::Nodes {
        nodes: serde_json::from_value(reply["value"]["nodes"].clone()).unwrap(),
    });
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/tmp/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.set_host(HostState::Watched(Watch {
        agents: agents::lines(&tree, &HashMap::new()),
        children: agents::children(&tree),
        version: VERSION,
        live: agents::live(tree.nodes()),
        sessions: agents::sessions(&tree),
    }));
    model
}

/// `model` with the cursor of home on the line whose title is `title`.
fn select_title(model: &mut Model, title: &str) {
    for _ in 0..model.home().len() {
        if model.home()[model.home_cursor()].title() == title {
            return;
        }
        model.move_cursor(Move::Down);
    }
    panic!("no line {title}: {:?}", home_titles(model));
}

#[test]
fn no_key_acts_on_a_pi_session_and_an_idle_agent_under_it_takes_the_keys_of_khan() {
    let mut model = sessions_model();
    select_title(&mut model, "orda part 2");
    assert_eq!(model.pi(), None);
    assert_eq!(model.answer(), None);
    assert!(model.draft().is_none());
    assert_eq!(model.open(), None);
    assert!(matches!(model.view(), ModelView::Home));

    select_title(&mut model, "    reviewer");
    assert_eq!(
        model.pi(),
        Some(Pick::Agent(Target::Handle("d00d0002".to_owned())))
    );
    assert_eq!(model.answer(), None);
    assert_eq!(
        model.draft().map(|draft| draft.prompt.as_str()),
        Some("agent")
    );

    let mut model = sessions_model();
    select_title(&mut model, "    reviewer");
    assert_eq!(
        model.open(),
        Some(Open::Agent(Target::Handle("d00d0002".to_owned())))
    );
    let ModelView::Agent(view) = model.view() else {
        panic!("no agent view: {:?}", model.view());
    };
    assert_eq!(
        (view.name.as_str(), view.prompt.as_deref()),
        ("reviewer", None)
    );
}
