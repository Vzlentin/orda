use std::path::{Path, PathBuf};

use orda::app::App;
use orda::model::todo::{Answer, Classifier, Todo, sort};
use orda::model::{HomeLine, Host as HostState, Mark};
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::support::{
    Host, Sandbox, copy, draw, press, replace, rows, screen, screen_of, start, terminal, wait_until,
};

fn todo(id: u64, answer: Option<(bool, Option<u64>)>) -> Todo {
    Todo {
        id,
        text: format!("todo {id}"),
        answer: answer.map(|(needs_you, repeats)| Answer { needs_you, repeats }),
    }
}

#[test]
fn the_sort_hides_repeats_and_puts_what_needs_you_first_in_id_order() {
    let todos = [
        todo(1, None),
        todo(2, Some((false, None))),
        todo(3, Some((true, None))),
        todo(4, Some((false, Some(2)))),
        todo(5, Some((true, Some(3)))),
        todo(6, Some((true, None))),
    ];

    let ids: Vec<u64> = sort(&todos).iter().map(|todo| todo.id).collect();
    assert_eq!(ids, [3, 6, 1, 2]);
    assert_eq!(todos[0].mark(), Mark::Open);
    assert_eq!(todos[2].mark(), Mark::NeedsYou);
}

/// The fixtures of the host, with the open todos 1 to 3 and the done todo 4 in the list of the project, and the
/// answers of the classifier `answers`, or no classifier.
fn fixtures(sandbox: &Sandbox, answers: Option<Value>) -> PathBuf {
    let fixtures = copy(sandbox, "host");
    let todos = json!([
        { "id": 1, "text": "Give workflows the todo verbs", "state": "open" },
        { "id": 2, "text": "Archive librlm and pi-rlm", "state": "open" },
        { "id": 3, "text": "Add the todo verbs to workflows", "state": "open" },
        { "id": 4, "text": "Move the config to vite.config.ts", "state": "done" }
    ]);
    replace(
        &fixtures.join("watch-tree.jsonl"),
        "\"state\":\"idle\",\"todos\":[]},{\"id\":\"7f3a9c01\"",
        &format!("\"state\":\"idle\",\"todos\":{todos}}},{{\"id\":\"7f3a9c01\""),
    );

    if let Some(answers) = answers {
        write_answers(&fixtures, &answers);
    }

    fixtures
}

fn write_answers(fixtures: &Path, answers: &Value) {
    std::fs::write(
        fixtures.join("classify-todos.jsonl"),
        format!(
            "{}\n",
            json!({ "ok": true, "value": { "answers": answers } })
        ),
    )
    .unwrap();
}

/// The answers to the todos 1 to 3: 2 needs you, and 3 repeats 1.
fn answers() -> Value {
    json!([
        { "id": 1, "needsYou": false },
        { "id": 2, "needsYou": true },
        { "id": 3, "needsYou": false, "repeats": 1 }
    ])
}

/// The `classify-todos` requests that `host` got.
fn classifies(host: &Host) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "classify-todos")
        .collect()
}

/// Waits until the open todos of the model, by ID, have the answers `answered`.
fn wait_todos(app: &mut App, answered: &[(u64, bool)]) {
    wait_until(app, "todos and read of the runs", |model| {
        if model.reading() {
            return false;
        }
        let todos: Vec<(u64, bool)> = model
            .todos()
            .iter()
            .map(|todo| (todo.id, todo.answer.is_some()))
            .collect();
        todos == answered
    });
}

/// Pushes khan with the state `state` and no todo, and waits until the model has it.
fn push_khan(host: &Host, app: &mut App, state: &str) {
    host.push(
        "watch-tree", &json!({ "event": { "nodes": [
            { "id": "7f3a9c01", "parent": "agent", "name": "khan", "kind": "agent", "serves": { "kind": "spawner" }, "state": state, "todos": [] }
        ] } })
        .to_string(),
    );
    wait_until(app, "khan", |model| {
        model
            .agents()
            .iter()
            .any(|agent| agent.state.as_str() == state)
    });
}

/// The row of `line` at `width` columns, with the margin from 100 columns.
fn row(line: &str, width: usize) -> String {
    if width >= 100 {
        format!(" {:1$}", line, width - 1)
    } else {
        format!("{line:width$}")
    }
}

#[test]
fn home_shows_the_open_todos_sorted_by_the_classifier_at_100_columns() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixtures(&sandbox, Some(answers())));
    let mut app = start(&sandbox);
    wait_todos(&mut app, &[(1, true), (2, true), (3, true)]);

    let design = screen("Home while it reads (100 columns)");
    let top = &design[0];
    let left = &top[..top.find("main").unwrap() + "main".len()];
    let right = "2 needs you · 1 at work · 2 live agents ";
    let expected = vec![
        format!(
            "{left}{}{right}",
            " ".repeat(100 - left.chars().count() - right.chars().count())
        ),
        design[1].clone(),
        design[3].clone(),
        row("?  todo      Archive librlm and pi-rlm", 100),
        design[4].clone(),
        row("○  todo      Give workflows the todo verbs", 100),
        row("", 100),
        row("", 100),
        row(
            "enter open · n new · K knowledge · t answer · o in Pi · tab library · q quit",
            100,
        ),
    ];

    let mut terminal = terminal(100, 9);
    draw(&mut terminal, &app);
    assert_eq!(rows(&terminal), expected);
    assert_eq!(
        terminal.backend().buffer()[(1, 3)].fg,
        Color::Rgb(0xb3, 0xa9, 0x50)
    );
    assert_eq!(
        terminal.backend().buffer()[(1, 5)].fg,
        Color::Rgb(0xb2, 0xa4, 0x92)
    );

    let requests = classifies(&host);
    assert_eq!(
        requests,
        [json!({ "type": "classify-todos", "ids": [1, 2, 3] })]
    );
}

#[test]
fn the_key_line_of_a_todo_has_no_key_that_opens_or_answers() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixtures(&sandbox, Some(answers())));
    let mut app = start(&sandbox);
    wait_todos(&mut app, &[(1, true), (2, true), (3, true)]);
    press(&mut app, KeyCode::Down);

    let model = app.model();
    assert!(matches!(
        model.home()[model.home_cursor()],
        HomeLine::Todo(_)
    ));
    assert_eq!(
        screen_of(&app, 100, 7)[6],
        row("n new · K knowledge · tab library · q quit", 100)
    );
    assert_eq!(screen_of(&app, 40, 7)[6], row("n new · tab library", 40));
}

#[test]
fn home_shows_the_open_todos_at_40_and_160_columns() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixtures(&sandbox, Some(answers())));
    let mut app = start(&sandbox);
    wait_todos(&mut app, &[(1, true), (2, true), (3, true)]);

    let narrow: Vec<String> = [
        "Orda  orda  main             2 needs you",
        "",
        "? parley  Decide the levels and…  3 of 4",
        "? todo    Archive librlm and pi-rlm",
        "◉ khan    orda: agents…  campaign · ite…",
        "○ todo    Give workflows the todo verbs",
        "enter open · n new · tab library        ",
    ]
    .iter()
    .map(|line| row(line, 40))
    .collect();
    assert_eq!(screen_of(&app, 40, 7), narrow);

    let wide = screen_of(&app, 160, 7);
    assert_eq!(wide[3], row("?  todo      Archive librlm and pi-rlm", 160));
    assert_eq!(
        wide[5],
        row("○  todo      Give workflows the todo verbs", 160)
    );
}

#[test]
fn with_no_classifier_the_todos_stay_in_id_order_and_orda_asks_again_only_for_new_todos() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox, None);
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_until(&mut app, "no classifier", |model| {
        !model.reading()
            && matches!(model.host(), HostState::Watched(watch) if watch.classifier == Classifier::Missing)
    });

    let screen = screen_of(&app, 100, 9);
    let texts: Vec<&str> = sort(app.model().todos())
        .iter()
        .map(|todo| todo.text.as_str())
        .collect();
    assert_eq!(
        texts,
        [
            "Give workflows the todo verbs",
            "Archive librlm and pi-rlm",
            "Add the todo verbs to workflows"
        ]
    );
    assert_eq!(
        screen[4],
        row("○  todo      Give workflows the todo verbs", 100)
    );
    assert_eq!(
        screen[8],
        row(
            "enter open · n new · K knowledge · t answer · o in Pi · tab library · q quit · no classifier",
            100
        )
    );

    push_khan(&host, &mut app, "error");
    push_khan(&host, &mut app, "busy");
    assert_eq!(classifies(&host).len(), 1);

    write_answers(&fixtures, &answers());
    host.push(
        "watch-tree",
        &json!({ "event": { "nodes": [
            { "id": "agent", "name": "orda agent", "kind": "agent", "serves": { "kind": "project" }, "state": "idle", "todos": [
                { "id": 1, "text": "Give workflows the todo verbs", "state": "open" },
                { "id": 2, "text": "Archive librlm and pi-rlm", "state": "open" },
                { "id": 3, "text": "Add the todo verbs to workflows", "state": "dropped" }
            ] }
        ] } })
        .to_string(),
    );
    wait_todos(&mut app, &[(1, true), (2, true)]);

    let requests = classifies(&host);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1]["ids"], json!([1, 2]));
    assert_eq!(
        screen_of(&app, 100, 9)[8],
        row(
            "enter open · n new · K knowledge · t answer · o in Pi · tab library · q quit",
            100
        )
    );
}

#[test]
fn a_todo_whose_text_changes_is_asked_about_again() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox, Some(answers()));
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(&sandbox);
    wait_todos(&mut app, &[(1, true), (2, true), (3, true)]);

    write_answers(&fixtures, &json!([{ "id": 2, "needsYou": false }]));
    host.push(
        "watch-tree",
        &json!({ "event": { "nodes": [
            { "id": "agent", "name": "orda agent", "kind": "agent", "serves": { "kind": "project" }, "state": "idle", "todos": [
                { "id": 1, "text": "Give workflows the todo verbs", "state": "open" },
                { "id": 2, "text": "Archive librlm", "state": "open" },
                { "id": 3, "text": "Add the todo verbs to workflows", "state": "open" }
            ] }
        ] } })
        .to_string(),
    );
    wait_until(&mut app, "the new answer of todo 2", |model| {
        model.todos().get(1).is_some_and(|todo| {
            todo.text == "Archive librlm" && todo.answer.is_some_and(|answer| !answer.needs_you)
        })
    });

    let requests = classifies(&host);
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1]["ids"], json!([2]));
    assert_eq!(
        app.model()
            .home()
            .iter()
            .filter(|line| line.mark() == Mark::NeedsYou)
            .count(),
        1
    );
}
