use std::fs;

use orda::app::App;
use orda::model::HomeKey;
use orda::model::View;
use orda::model::map::Move;
use orda::model::page::{ListKind, PageKey};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::support::{
    Sandbox, fixture, fixtures_from, model_screen, page_app, page_app_with, page_model, page_store,
    press, presses, screen, screen_of, shown_page, store_event, terminal,
};

/// Checks the screens `<name> (40|100|160 columns)` against the app.
fn check_screens(app: &App, name: &str) {
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let expected = screen(&heading);

        assert_eq!(
            screen_of(app, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

#[test]
fn draws_the_page_and_its_lists_at_40_100_and_160_columns() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = page_app(&sandbox);

    press(&mut app, KeyCode::Char('P'));
    check_screens(&app, "Page");

    for (key, name) in [
        ('r', "Rules"),
        ('g', "Terms"),
        ('c', "Threads"),
        ('v', "Parts"),
    ] {
        press(&mut app, KeyCode::Char(key));
        check_screens(&app, name);
        press(&mut app, KeyCode::Esc);
    }
}

#[test]
fn draws_the_empty_page_at_40_100_and_160_columns() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_from(&sandbox, "store");
    fs::copy(
        fixture("host/watch-project.jsonl"),
        fixtures.join("watch-project.jsonl"),
    )
    .unwrap();
    let (_host, mut app) = page_app_with(&sandbox, fixtures);

    press(&mut app, KeyCode::Char('P'));
    check_screens(&app, "Empty page");
}

#[test]
fn the_page_shows_the_five_rules_that_changed_last_and_no_retired_rule() {
    let model = page_model();
    let keys: Vec<PageKey> = model.page().iter().map(|line| line.key()).collect();

    assert_eq!(
        keys,
        [
            PageKey::Store(HomeKey::Held(1)),
            PageKey::Store(HomeKey::Message(19)),
            PageKey::Store(HomeKey::Message(17)),
            PageKey::Rule(7),
            PageKey::Rule(6),
            PageKey::Rule(5),
            PageKey::Rule(3),
            PageKey::Rule(2),
        ]
    );
}

#[test]
fn the_lists_have_their_order() {
    let model = page_model();
    let ids = |kind| -> Vec<u64> { model.list(kind).iter().map(|line| line.id()).collect() };

    assert_eq!(ids(ListKind::Rules), [1, 2, 7, 3, 5, 6]);
    assert_eq!(ids(ListKind::Terms), [1, 2]);
    assert_eq!(ids(ListKind::Threads), [9, 8, 10, 11]);
    assert_eq!(ids(ListKind::Parts), [1, 2]);
}

#[test]
fn p_opens_the_page_only_from_home_and_esc_goes_back() {
    let mut model = page_model();

    model.open_list(ListKind::Rules);
    assert_eq!(*model.view(), View::Home);

    model.open_page();
    assert!(shown_page(&model).is_some_and(|page| page.list().is_none()));

    model.open_list(ListKind::Threads);
    model.open_list(ListKind::Rules);
    assert!(
        shown_page(&model)
            .and_then(|page| page.list())
            .map(|list| list.kind)
            == Some(ListKind::Threads)
    );

    model.back();
    assert!(shown_page(&model).is_some_and(|page| page.list().is_none()));
    model.back();
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn a_project_change_goes_back_to_home_from_the_page() {
    let mut model = page_model();
    model.open_page();
    model.open_list(ListKind::Rules);

    assert!(model.select(1, None));
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn the_cursor_of_a_list_moves_scrolls_and_keeps_its_object() {
    let mut model = page_model();
    model.open_page();
    model.open_list(ListKind::Rules);

    for _ in 0..4 {
        model.move_cursor(Move::Down);
    }
    // 2 rows of the view: the line of the cursor, rule 5, is on the last one.
    let screen = model_screen(&model, 100, 5);
    assert!(
        screen[2].starts_with(" ✓  domain    send-window · "),
        "{screen:?}"
    );
    assert!(
        screen[3].starts_with(" ○  conduct   go-for-shared · "),
        "{screen:?}"
    );

    let mut store = page_store();
    store.apply(
        serde_json::from_value(store_event(json!({
            "removed": { "persons": [], "rules": [1], "terms": [], "threads": [], "parts": [], "held": [], "parleys": [], "asks": [] }
        })))
        .unwrap(),
    );
    model.set_store(Link::Watched(store));
    let Some(page) = shown_page(&model) else {
        panic!("no page");
    };
    assert_eq!(model.list_cursor(page.list().unwrap()), 3);
}

#[test]
fn the_cursor_of_the_page_has_the_selected_background_and_skips_the_blank_row() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = page_app(&sandbox);
    press(&mut app, KeyCode::Char('P'));
    presses(&mut app, &[KeyCode::Down; 3]);

    let mut terminal = terminal(100, 13);
    crate::support::draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();

    assert_eq!(buffer[(50, 6)].bg, Color::Rgb(0x54, 0x37, 0x1d));
    assert_eq!(buffer[(50, 5)].bg, Color::Reset);
    assert_eq!(
        screen_of(&app, 100, 13)[12].trim_end(),
        " enter source · r rules · g terms · c threads · v parts · esc home"
    );
}

#[test]
fn the_keys_of_the_store_act_on_the_lines_of_the_page() {
    let sandbox = Sandbox::new();
    let (host, mut app) = page_app(&sandbox);
    press(&mut app, KeyCode::Char('P'));

    press(&mut app, KeyCode::Char('y'));
    host.requests_of("held", &mut app, 1);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('x'));
    host.requests_of("message", &mut app, 1);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('u'));
    host.requests_of("message", &mut app, 2);
    // On a rule and in a list, no key acts.
    press(&mut app, KeyCode::Down);
    presses(
        &mut app,
        &[KeyCode::Char('y'), KeyCode::Char('x'), KeyCode::Char('u')],
    );
    presses(
        &mut app,
        &[KeyCode::Up, KeyCode::Char('c'), KeyCode::Char('u')],
    );
    press(&mut app, KeyCode::Esc);
    press(&mut app, KeyCode::Char('u'));
    host.requests_of("message", &mut app, 3);

    let requests: Vec<Value> = host
        .requests()
        .into_iter()
        .filter(|request| request["type"] == "held" || request["type"] == "message")
        .collect();
    assert_eq!(
        requests,
        [
            json!({ "type": "held", "action": "approve", "caller": "orda", "id": 1 }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 19, "state": "dropped" }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "draft" }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "draft" }),
        ]
    );
}

#[test]
fn the_key_line_of_the_page_gives_the_keys_of_its_line() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = page_app(&sandbox);
    press(&mut app, KeyCode::Char('P'));
    let key_line = |app: &App, width: u16| screen_of(app, width, 13)[12].trim().to_owned();

    press(&mut app, KeyCode::Down);
    assert_eq!(
        key_line(&app, 100),
        "y mark sent · x drop · enter open · r rules · g terms · c threads · v parts · esc home"
    );
    assert_eq!(key_line(&app, 40), "y mark sent · x drop · esc home");
    press(&mut app, KeyCode::Down);
    assert_eq!(key_line(&app, 40), "u mark draft · esc home");
    press(&mut app, KeyCode::Down);
    assert_eq!(key_line(&app, 40), "enter source · esc home");
}

#[test]
fn the_page_shows_no_host_and_the_error_of_the_store() {
    let mut model = page_model();
    model.open_page();

    model.set_store(Link::Absent);
    assert_eq!(
        model_screen(&model, 100, 5)[4].trim_end(),
        " r rules · g terms · c threads · v parts · esc home · no host"
    );

    model.set_store(Link::Error("The store broke".to_owned()));
    assert_eq!(
        model_screen(&model, 100, 5)[4].trim_end(),
        " The store broke"
    );
}

#[test]
fn the_list_keys_and_p_do_nothing_elsewhere() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = page_app(&sandbox);

    presses(
        &mut app,
        &[
            KeyCode::Char('r'),
            KeyCode::Char('g'),
            KeyCode::Char('c'),
            KeyCode::Char('v'),
        ],
    );
    assert_eq!(*app.model().view(), View::Home);

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('P'));
    assert!(matches!(app.model().view(), View::Library(_)));
    press(&mut app, KeyCode::Tab);

    press(&mut app, KeyCode::Char('P'));
    presses(
        &mut app,
        &[
            KeyCode::Tab,
            KeyCode::Char('t'),
            KeyCode::Char('o'),
            KeyCode::Char('n'),
            KeyCode::Char('P'),
        ],
    );
    assert!(shown_page(app.model()).is_some_and(|page| page.list().is_none()));
    assert_eq!(app.model().draft(), None);
    assert_eq!(app.model().note(), None);
}

/// The model of `page_model` with the store of `page_store` that `change` changed.
fn model_with(change: impl FnOnce(&mut Value)) -> orda::model::Model {
    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("page/watch-project.jsonl")).unwrap())
            .unwrap();
    let mut store = line["value"].clone();
    change(&mut store);
    let mut model = page_model();
    model.set_store(Link::Watched(serde_json::from_value(store).unwrap()));
    model
}

#[test]
fn a_rule_or_a_part_of_a_kind_or_a_status_that_orda_does_not_know_shows_as_other_and_open() {
    let mut model = model_with(|store| {
        let mut draft = store["rules"][0].clone();
        draft["id"] = json!(8);
        draft["name"] = json!("draft-rule");
        draft["kind"] = json!("policy");
        draft["status"] = json!("draft");
        draft["at"] = json!(1_794_600_000_000_u64);
        let mut decided = draft.clone();
        decided["id"] = json!(9);
        decided["name"] = json!("decided-rule");
        decided["status"] = json!("decided");
        decided["at"] = json!(1_794_000_000_000_u64);
        store["rules"]
            .as_array_mut()
            .unwrap()
            .extend([draft, decided]);
        store["parts"][1]["kind"] = json!("video");
    });

    // The status reads as open: the rule is on the page, with the mark `○` and the kind `other`.
    assert_eq!(model.page()[3].key(), PageKey::Rule(8));
    model.open_page();
    let rows = model_screen(&model, 100, 12);
    let words: Vec<&str> = rows[6].split_whitespace().take(3).collect();
    assert_eq!(words, ["○", "other", "draft-rule"], "{}", rows[6]);

    // A decided rule of an unknown kind comes after the decided domain rules, and a rule of an unknown status with the
    // open rules.
    let ids: Vec<u64> = model
        .list(ListKind::Rules)
        .iter()
        .map(|line| line.id())
        .collect();
    assert_eq!(ids, [1, 2, 7, 3, 9, 5, 6, 8]);

    model.open_list(ListKind::Parts);
    let rows = model_screen(&model, 100, 6);
    let words: Vec<&str> = rows[3].split_whitespace().take(2).collect();
    assert_eq!(words, ["other", "Orda/gate.md"], "{}", rows[3]);
}

#[test]
fn a_held_action_or_a_message_of_a_state_that_orda_does_not_know_has_no_line() {
    let model = model_with(|store| {
        store["held"][0]["state"] = json!("expired");
        store["threads"][1]["waits"][0]["state"] = json!("queued");
    });

    let keys: Vec<PageKey> = model.page().iter().map(|line| line.key()).collect();
    assert_eq!(keys[0], PageKey::Store(HomeKey::Message(17)));
    assert_eq!(keys[1], PageKey::Rule(7));
    let home: Vec<HomeKey> = model.home().iter().map(|line| line.key()).collect();
    assert!(!home.contains(&HomeKey::Held(1)), "{home:?}");
    assert!(!home.contains(&HomeKey::Message(19)), "{home:?}");
    assert!(home.contains(&HomeKey::Message(17)), "{home:?}");
}
