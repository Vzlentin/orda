use std::fs;
use std::time::Duration;

use orda::app::App;

use orda::host::VERSION;
use orda::model::agent::Note;
use orda::model::map::Move;
use orda::model::page::{ListAbove, ListKind, ListLine};
use orda::model::rules::RuleKey;
use orda::model::store::StoreKey;
use orda::model::todo::Classifier;
use orda::model::{HomeKey, Host, Mode, Model, Runs, View, Watch};
use orda::project::RuleKind;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{
    Host as FakeHost, Sandbox, fixture, fixtures_from, model_screen, page_app, page_app_with,
    page_model, page_store, press, presses, screen, screen_of, shown_page, store_event, wait_until,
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
        " y validate · x retire · t edit · d delete · enter source · c new · esc back"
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

/// The app of `page_app` on the list of the rules, with its cursor on the first line, the open rule 5.
fn rules_app(sandbox: &Sandbox) -> (FakeHost, App) {
    let (host, mut app) = page_app(sandbox);
    presses(&mut app, &[KeyCode::Char('P'), KeyCode::Char('r')]);
    (host, app)
}

/// Types `text` on the open line of `app`.
fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

/// The `rule` requests that the host got, once `count` came, after a wait for a late one.
fn rule_requests(host: &FakeHost, app: &mut App, count: usize) -> Vec<Value> {
    host.requests_of("rule", app, count);
    app.receive(Duration::from_millis(100));
    host.requests_of("rule", app, count)
}

/// The key line of `app` at 100 columns, with no margin.
fn key_line(app: &App) -> String {
    screen_of(app, 100, 10)[9].trim().to_owned()
}

#[test]
fn y_decides_an_open_rule_and_x_retires_a_rule_on_the_rules_screen() {
    let sandbox = Sandbox::new();
    let (host, mut app) = rules_app(&sandbox);
    host.hold_next("rule");
    assert_eq!(app.model().mode(), Mode::Rules);

    press(&mut app, KeyCode::Char('y'));
    // Rule 1, below the open rules 5 and 6, is decided: `y` does nothing on it, and `u` nothing on a rule.
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(
        key_line(&app),
        "x retire · t edit · d delete · enter source · c new · esc back"
    );
    presses(
        &mut app,
        &[KeyCode::Char('y'), KeyCode::Char('u'), KeyCode::Char('x')],
    );

    assert_eq!(
        ordered_rule_requests(&host, &mut app, 2),
        [
            json!({ "type": "rule", "action": "decide", "caller": "orda", "id": 5 }),
            json!({ "type": "rule", "action": "retire", "caller": "orda", "id": 1 }),
        ]
    );
}

/// The `count` `rule` requests that `host` got, after it held the reply to the first one for a second one, which a
/// client that sends in order never sends in that time.
fn ordered_rule_requests(host: &FakeHost, app: &mut App, count: usize) -> Vec<Value> {
    let requests = rule_requests(host, app, count);
    assert_eq!(
        host.overtakers(),
        Vec::<Value>::new(),
        "a rule request came before the reply to the one before it"
    );
    requests
}

#[test]
fn an_edit_then_a_retire_of_the_same_rule_reach_the_host_in_that_order() {
    let sandbox = Sandbox::new();
    let (host, mut app) = rules_app(&sandbox);
    host.hold_next("rule");

    presses(
        &mut app,
        &[KeyCode::Down, KeyCode::Down, KeyCode::Char('t')],
    );
    type_text(&mut app, " Ask.");
    presses(&mut app, &[KeyCode::Enter, KeyCode::Char('x')]);

    assert_eq!(
        ordered_rule_requests(&host, &mut app, 2),
        [
            json!({
                "type": "rule", "action": "edit", "caller": "orda", "id": 1,
                "name": "no-push", "kind": "conduct", "value": "Do not push without asking. Ask."
            }),
            json!({ "type": "rule", "action": "retire", "caller": "orda", "id": 1 }),
        ]
    );
}

#[test]
fn t_edits_a_rule_in_one_field_where_tab_sets_its_kind() {
    let sandbox = Sandbox::new();
    let (host, mut app) = rules_app(&sandbox);

    press(&mut app, KeyCode::Char('t'));
    let draft = app.model().draft().expect("an edit field").clone();
    assert_eq!(draft.prompt, "conduct");
    assert_eq!(
        draft.text,
        "go-for-shared: Get the go of the user before a write that another person sees."
    );
    for width in [40, 100, 160] {
        let heading = format!("Rules edit ({width} columns)");
        let expected = screen(&heading);
        assert_eq!(
            screen_of(&app, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }

    press(&mut app, KeyCode::Tab);
    assert_eq!(app.model().draft().unwrap().prompt, "domain");
    press(&mut app, KeyCode::Tab);
    assert_eq!(app.model().draft().unwrap().prompt, "conduct");
    press(&mut app, KeyCode::Tab);
    for _ in 0..draft.text.chars().count() {
        press(&mut app, KeyCode::Backspace);
    }
    type_text(&mut app, "shared-go : Ask before a shared write. ");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.model().draft(), None);

    assert_eq!(
        rule_requests(&host, &mut app, 1),
        [json!({
            "type": "rule", "action": "edit", "caller": "orda", "id": 5,
            "name": "shared-go", "kind": "domain", "value": "Ask before a shared write."
        })]
    );
}

#[test]
fn c_creates_a_rule_from_its_name_and_its_value() {
    let sandbox = Sandbox::new();
    let (host, mut app) = rules_app(&sandbox);

    press(&mut app, KeyCode::Char('c'));
    let draft = app.model().draft().expect("an edit field");
    assert_eq!(
        (draft.prompt.as_str(), draft.text.as_str()),
        ("conduct", "")
    );
    type_text(&mut app, "no-force: Do not force a push: ask.");
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        rule_requests(&host, &mut app, 1),
        [json!({
            "type": "rule", "action": "create", "caller": "orda",
            "name": "no-force", "kind": "conduct", "value": "Do not force a push: ask."
        })]
    );
    assert!(
        shown_page(app.model())
            .and_then(|page| page.list())
            .is_some()
    );
}

#[test]
fn a_text_with_no_name_or_no_value_sends_nothing_and_says_how_a_rule_is_written() {
    let sandbox = Sandbox::new();
    let (host, mut app) = rules_app(&sandbox);

    for text in ["no colon", ": a value", "a-name:   ", "a-name:value"] {
        press(&mut app, KeyCode::Char('c'));
        type_text(&mut app, text);
        press(&mut app, KeyCode::Enter);

        assert_eq!(app.model().draft(), None, "{text}");
        assert_eq!(
            app.model().note(),
            Some(&Note::Failed("a rule is <name>: <value>".to_owned())),
            "{text}"
        );
        assert_eq!(key_line(&app), "a rule is <name>: <value>");
    }

    app.receive(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "rule")
    );
}

#[test]
fn d_deletes_a_rule_only_after_y() {
    let sandbox = Sandbox::new();
    let (host, mut app) = rules_app(&sandbox);

    // `n`, `esc` and an arrow each cancel the delete, and the arrow does not move the cursor.
    for cancel in [KeyCode::Char('n'), KeyCode::Esc, KeyCode::Down] {
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(app.model().mode(), Mode::Confirm);
        assert_eq!(key_line(&app), "delete go-for-shared? y/n");

        press(&mut app, cancel);
        assert_eq!(app.model().mode(), Mode::Rules, "{cancel:?}");
        let list = shown_page(app.model())
            .and_then(|page| page.list())
            .expect("the list of the rules")
            .clone();
        assert!(matches!(
            app.model().list_line(&list),
            Some(ListLine::Rule(rule)) if rule.id == 5
        ));
    }
    app.receive(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "rule")
    );

    presses(&mut app, &[KeyCode::Char('d'), KeyCode::Char('y')]);
    assert_eq!(app.model().mode(), Mode::Rules);
    assert_eq!(
        rule_requests(&host, &mut app, 1),
        [json!({ "type": "rule", "action": "delete", "caller": "orda", "id": 5 })]
    );
}

#[test]
fn the_error_of_a_rule_request_is_a_failed_note() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_from(&sandbox, "page");
    fs::write(
        fixtures.join("rule.jsonl"),
        "{\"ok\":false,\"error\":\"Rule 5 is decided, not open\"}\n",
    )
    .unwrap();
    let (_host, mut app) = page_app_with(&sandbox, fixtures);
    presses(
        &mut app,
        &[KeyCode::Char('P'), KeyCode::Char('r'), KeyCode::Char('y')],
    );

    wait_until(&mut app, "failed note", |model| {
        model.note() == Some(&Note::Failed("Rule 5 is decided, not open".to_owned()))
    });
}

#[test]
fn the_edit_of_a_rule_of_a_kind_that_orda_does_not_know_starts_as_conduct() {
    let mut model = page_model();
    let mut store = page_store();
    store.rules[4].kind = RuleKind::Unknown;
    model.set_store(Link::Watched(store));
    model.open_page();
    model.open_list(ListKind::Rules);

    model.rule_key(RuleKey::Edit);
    let draft = model.draft().expect("an edit field");
    assert_eq!(draft.prompt, "conduct");
    assert!(draft.text.starts_with("go-for-shared: "));
}

#[test]
fn the_keys_of_the_rules_screen_do_nothing_on_the_page_and_on_the_threads() {
    let mut model = page_model();
    model.open_page();
    model.rule_key(RuleKey::Edit);
    model.rule_key(RuleKey::New);
    model.rule_key(RuleKey::Delete);
    assert_eq!(model.draft(), None);
    assert_eq!(model.mode(), Mode::Commands);

    model.open_list(ListKind::Threads);
    model.rule_key(RuleKey::Edit);
    model.rule_key(RuleKey::New);
    model.rule_key(RuleKey::Delete);
    assert_eq!(model.draft(), None);
    assert_eq!(model.mode(), Mode::Commands);
    for key in [RuleKey::Decide, RuleKey::Retire] {
        assert_eq!(model.rule_key(key), None);
    }
    assert_eq!(model.confirm(true), None);
    for key in [
        StoreKey::Yes,
        StoreKey::Done,
        StoreKey::Drop,
        StoreKey::Undo,
    ] {
        assert_eq!(model.store_key(key), None);
    }
}
