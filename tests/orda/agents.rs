use std::time::{Duration, Instant};

use orda::agents::{self, Work};
use orda::app::App;
use orda::host::{Node, View};
use orda::model::agent::Task;
use orda::model::{Agent, AgentPlace, AgentState, Host as HostState, Mark, Model, Place, Role};
use orda::parley::File;
use ratatui::style::Color;
use serde_json::json;

use crate::support::{
    Host, READ, Sandbox, copy, draw, fixture, replace, rows, screen, screen_of, start, terminal,
    until, wait_until, write_parley, write_parley_as, write_views,
};

/// The khan of the fixture tree, with `state` and `todos`.
fn khan_node(state: &str, todos: serde_json::Value) -> Node {
    serde_json::from_value(json!({
        "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "serves": { "kind": "spawner" }, "state": state, "todos": todos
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

#[test]
fn a_state_that_orda_does_not_know_reads_as_idle_or_open() {
    let line = agents::khan(&khan_node("paused", todos(&["held", "doing"])), None).unwrap();

    assert_eq!(line.state, AgentState::Idle);
    assert_eq!(
        line.todos.iter().map(|task| task.mark).collect::<Vec<_>>(),
        [Mark::Open, Mark::AtWork]
    );
}

fn parley_node(state: &str) -> Node {
    serde_json::from_value(json!({
        "id": "c0ffee02", "parent": "agent", "name": "parley: levels-and-shades", "kind": "agent", "serves": { "kind": "spawner" }, "state": state, "todos": []
    }))
    .unwrap()
}

fn parley_file(status: &str, answers: &[Option<&str>]) -> File {
    serde_json::from_value(json!({
        "slug": "levels-and-shades",
        "status": status,
        "title": "Decide the levels and shades",
        "decisions": answers.iter().map(|answer| match answer {
            Some(answer) => json!({ "n": 1, "answer": answer }),
            None => json!({ "n": 1 }),
        }).collect::<Vec<_>>(),
    }))
    .unwrap()
}

#[test]
fn a_parley_has_the_title_of_its_file_and_its_first_question_with_no_answer_or_the_read_back() {
    let file = parley_file("open", &[Some("a"), None, Some("b"), None]);
    let line = agents::parley(&parley_node("idle"), "levels-and-shades", Some(&file)).unwrap();

    assert_eq!(line.role, Role::Parley);
    assert_eq!(line.title, "Decide the levels and shades");
    assert_eq!(line.state, AgentState::Idle);
    assert_eq!(line.place, AgentPlace::Question { n: 2, m: 4 });

    // An open file whose decisions all have an answer reads the terms back.
    let answered = parley_file("open", &[Some("a"), Some("own")]);
    let line = agents::parley(&parley_node("busy"), "levels-and-shades", Some(&answered)).unwrap();
    assert_eq!(line.place, AgentPlace::ReadBack);
    assert_eq!(line.state, AgentState::Busy);

    let line = agents::parley(&parley_node("error"), "levels-and-shades", None).unwrap();
    assert_eq!(
        (line.title.as_str(), line.state, line.place),
        ("levels-and-shades", AgentState::Error, AgentPlace::State)
    );
}

#[test]
fn a_parley_with_its_contract_and_an_ended_parley_are_not_on_home() {
    let contract = parley_file("contract", &[Some("a")]);

    assert_eq!(
        agents::parley(&parley_node("idle"), "levels-and-shades", Some(&contract)),
        None
    );
    assert_eq!(
        agents::parley(&parley_node("ended"), "levels-and-shades", None),
        None
    );
}

#[test]
fn a_parley_file_that_does_not_parse_or_has_an_invalid_slug_counts_as_missing() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    write_parley(&sandbox, "levels-and-shades");
    assert!(orda::parley::read(&env, "levels-and-shades").is_some());

    std::fs::write(
        sandbox.state.join("parley/levels-and-shades.json"),
        "{\"decisions\": 1}",
    )
    .unwrap();
    assert_eq!(orda::parley::read(&env, "levels-and-shades"), None);

    for slug in [
        "../levels-and-shades",
        "Levels",
        "levels--shades",
        "-levels",
        "",
    ] {
        assert_eq!(orda::parley::path(&env, slug), None, "{slug}");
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

    assert_eq!(Work::of(&view(json!([first]), Some(first))).title, None);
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
fn the_live_agents_are_busy_anywhere_or_idle_under_the_project_agent() {
    let nodes: Vec<Node> = ["busy", "idle", "paused", "error", "ended"]
        .iter()
        .enumerate()
        .map(|(index, state)| {
            serde_json::from_value(json!({
                "id": format!("n{index}"), "parent": "agent", "name": "helper", "kind": "agent", "serves": { "kind": "spawner" }, "state": state, "todos": []
            }))
            .unwrap()
        })
        .chain([serde_json::from_value(json!({
            "id": "task:wf:20261110T100001-a1b2c301#1", "name": "wf", "kind": "run", "state": "running", "todos": []
        }))
        .unwrap()])
        .collect();
    let project: Node = serde_json::from_value(json!({
        "id": "agent", "name": "orda agent", "kind": "agent", "serves": { "kind": "project" }, "state": "idle", "todos": []
    }))
    .unwrap();

    assert_eq!(agents::live(&nodes), 3);
    assert_eq!(agents::live(&nodes[3..]), 0);
    assert_eq!(agents::live(&[project]), 0);
}

#[test]
fn the_idle_stage_conversations_of_a_run_are_not_live_agents() {
    let nodes: Vec<Node> = serde_json::from_value(json!([
        { "id": "agent", "name": "orda agent", "kind": "agent", "serves": { "kind": "project" }, "state": "idle", "todos": [] },
        { "id": "task:wf:20261110T100001-a1b2c301#1", "parent": "agent", "name": "wf", "kind": "run", "state": "running", "todos": [] },
        { "id": "conversation:41", "parent": "task:wf:20261110T100001-a1b2c301#1", "name": "wf:20261110T100001-a1b2c301/plan", "kind": "agent", "state": "idle", "todos": [] },
        { "id": "conversation:42", "parent": "task:wf:20261110T100001-a1b2c301#1", "name": "wf:20261110T100001-a1b2c301/implement", "kind": "agent", "state": "busy", "todos": [] },
        { "id": "c0ffee02", "parent": "agent", "name": "parley: header", "kind": "agent", "serves": { "kind": "spawner" }, "state": "idle", "todos": [] }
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

/// Waits until the app watches the tree with `count` agents.
fn wait_agents(app: &mut App, count: usize) {
    wait_until(app, "watch of the tree and read of the runs", |model| {
        !model.reading()
            && matches!(model.host(), HostState::Watched(watch) if watch.agents.len() == count)
    });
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
        " enter open · n new · P page · t answer · o in Pi · tab library · q quit"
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
fn home_shows_no_line_for_the_views_folder_of_a_parley() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    write_views(&sandbox, "levels-and-shades");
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
        "enter open · n new · tab library        ",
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
            { "id": "0dd5e1f3", "parent": "agent", "name": "parley: no-file", "kind": "agent", "serves": { "kind": "spawner" }, "state": "busy", "todos": [] },
            { "id": "0dd5e1f4", "parent": "agent", "name": "helper", "kind": "agent", "serves": { "kind": "spawner" }, "state": "busy", "todos": [] }
        ] } })
        .to_string(),
    );
    wait_agents(&mut app, 3);
    assert_eq!(app.model().agents()[2].title, "no-file");
    assert_eq!(app.model().agents()[2].state, AgentState::Busy);

    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "serves": { "kind": "spawner" }, "state": "idle", "todos": [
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
    let repo = sandbox.home_project();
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
            { "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "serves": { "kind": "spawner" }, "state": "busy", "todos": [] }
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
    let repo = sandbox.home_project();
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
    let repo = sandbox.home_project();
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
fn no_host_shows_as_the_first_line_of_home_and_orda_tries_again() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    assert!(app.receive(READ));

    assert_eq!(*app.model().host(), HostState::Absent);
    let rows = screen_of(&app, 100, 8);
    assert_eq!(rows[2], screen("Home with no host (100 columns)")[2]);
    assert_eq!(
        rows[7],
        format!("{:100}", " n new · P page · tab library · q quit")
    );

    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    wait_agents(&mut app, 2);
    assert_eq!(screen_of(&app, 100, 8)[7], expected(100)[7]);

    host.close("watch-tree");
    wait_until(&mut app, "no host", |model| {
        *model.host() == HostState::Absent
    });
    assert!(app.model().agents().is_empty());
    assert_eq!(
        screen_of(&app, 100, 8)[2],
        screen("Home with no host (100 columns)")[2]
    );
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
        format!("{:160}", " n new · P page · tab library · q quit")
    );
    assert_eq!(
        terminal.backend().buffer()[(1, 7)].fg,
        Color::Rgb(0xb2, 0xa4, 0x92)
    );
}

#[test]
fn an_event_of_a_parley_node_reads_the_parley_folder_and_not_the_runs() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();
    wait_until(&mut app, "runs and agents", |model| {
        !model.reading() && model.agents().len() == 2
    });
    assert!(app.model().contracts().is_empty());

    let before = lists(&sandbox);
    write_parley_as(&sandbox, "levels-and-shades-contract", "levels-and-shades");
    host.push("watch-tree", r#"{"event":{"removed":["c0ffee02"]}}"#);
    wait_until(&mut app, "the contract", |model| {
        !model.contracts().is_empty()
    });

    assert_eq!(lists(&sandbox), before);
}
