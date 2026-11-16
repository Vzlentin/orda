use std::fs;

use orda::host::VERSION;
use orda::model::map::Move;
use orda::model::page::{ListAbove, ListKind, ListLine};
use orda::model::todo::Classifier;
use orda::model::{HomeKey, Host, Model, Runs, View, Watch};
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{
    Sandbox, fixture, model_screen, page_app, page_model, press, presses, screen, shown_page,
    store_event, wait_until,
};

/// The model of `page_model` with a watched tree of the protocol of Orda and no agent, and the first read of the runs,
/// with no run.
fn watched_model() -> Model {
    let mut model = page_model();
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        todos: Vec::new(),
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    }));
    model.read(
        "orda",
        Ok(Runs {
            home: Vec::new(),
            ended: Vec::new(),
        }),
    );
    model
}

/// The keys of the lines of home.
fn keys(model: &Model) -> Vec<HomeKey> {
    model.home().iter().map(|line| line.key()).collect()
}

/// Moves the cursor of home of `model` down `count` lines.
fn down(model: &mut Model, count: usize) {
    for _ in 0..count {
        model.move_cursor(Move::Down);
    }
}

#[test]
fn each_open_rule_has_a_line_of_home_after_the_held_actions() {
    let model = watched_model();

    // Rules 5 and 6 are open. Rules 1, 2, 3 and 7 are decided, and rule 4 is retired.
    assert_eq!(
        keys(&model),
        [
            HomeKey::Held(1),
            HomeKey::Rule(5),
            HomeKey::Rule(6),
            HomeKey::Message(19),
            HomeKey::Message(17),
        ]
    );
    assert!(model_screen(&model, 100, 9)[0].contains("4 needs you"));
}

#[test]
fn draws_home_with_an_open_rule_at_40_100_and_160_columns() {
    let mut model = watched_model();
    down(&mut model, 1);

    for width in [40, 100, 160] {
        let heading = format!("Home with an open rule ({width} columns)");
        let expected = screen(&heading);

        assert_eq!(
            model_screen(&model, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

#[test]
fn enter_on_an_open_rule_opens_the_list_of_the_rules_on_it_and_esc_goes_back_to_home() {
    let mut model = watched_model();
    down(&mut model, 2);

    assert_eq!(model.open(), None);
    let list = shown_page(&model)
        .and_then(|page| page.list())
        .expect("a list")
        .clone();
    assert_eq!(list.kind, ListKind::Rules);
    assert_eq!(list.above(), ListAbove::Home);
    assert!(matches!(
        model.list_line(&list),
        Some(ListLine::Rule(rule)) if rule.id == 6
    ));
    assert_eq!(
        model_screen(&model, 100, 13)[12].trim_end(),
        " enter source · esc home"
    );

    model.back();
    assert_eq!(*model.view(), View::Home);
    assert_eq!(model.home()[model.home_cursor()].key(), HomeKey::Rule(6));
}

#[test]
fn a_rule_that_is_decided_leaves_home_and_the_cursor_keeps_its_line() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);
    presses(&mut app, &[KeyCode::Down; 2]);
    let at = |model: &Model| model.home()[model.home_cursor()].key();
    assert_eq!(at(app.model()), HomeKey::Rule(6));

    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("page/watch-project.jsonl")).unwrap())
            .unwrap();
    let mut rule = line["value"]["rules"][4].clone();
    assert_eq!(rule["id"], 5);
    rule["status"] = json!("decided");
    host.push(
        "watch-project",
        &json!({ "event": store_event(json!({ "rules": [rule] })) }).to_string(),
    );

    wait_until(&mut app, "rule 5 decided", |model| {
        !keys(model).contains(&HomeKey::Rule(5))
    });
    assert_eq!(at(app.model()), HomeKey::Rule(6));
}

#[test]
fn the_keys_of_the_store_t_and_o_do_nothing_on_an_open_rule() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);
    press(&mut app, KeyCode::Down);
    assert!(app.model().pi().is_none());

    presses(
        &mut app,
        &[
            KeyCode::Char('y'),
            KeyCode::Char('x'),
            KeyCode::Char('u'),
            KeyCode::Char('t'),
        ],
    );
    assert_eq!(app.model().draft(), None);
    assert_eq!(*app.model().view(), View::Home);

    // The held action above it takes `y`, and its request is the only one.
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Char('y'));
    host.requests_of("held", &mut app, 1);
    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "held" || request["type"] == "message")
        .collect();
    assert_eq!(
        requests,
        [json!({ "type": "held", "action": "approve", "caller": "orda", "id": 1 })]
    );
}
