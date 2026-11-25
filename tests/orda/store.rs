use std::fs;

use orda::app::App;
use orda::model::{HomeKey, Model};
use orda::project::Served;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::support::{
    Host, Sandbox, aged, draw, fixture, fixtures_from, press, presses, rows, screen, screen_of,
    select, store_event, terminal, through, wait_until,
};

/// The app on the project `orda` with the runs of the fixtures of `home`, and a host with the store of the fixtures of
/// `store` and no agent, with its first read and its store taken. The first read waits until the store and the tree
/// came, as with a real host, whose replies come before the `workflows` child ends: a store that comes after the runs
/// and the tree finds the cursor on the first run, and keeps it there.
fn start(sandbox: &Sandbox) -> (Host, App) {
    let repo = sandbox.home_host();
    let wait = sandbox.home.join("workflows.wait");
    fs::write(&wait, "").unwrap();
    let host = Host::serve(sandbox, "orda", &fixtures_from(sandbox, "store"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();

    wait_until(&mut app, "store and tree", |model| {
        matches!(model.store(), Link::Watched(_)) && matches!(model.host(), Link::Watched(_))
    });
    fs::remove_file(&wait).unwrap();
    wait_until(&mut app, "runs", |model| model.runs().len() == 4);
    (host, app)
}

/// The keys of the lines of home.
fn keys(model: &Model) -> Vec<HomeKey> {
    model.home().iter().map(|line| line.key()).collect()
}

/// The `message` requests that the host got.
fn store_requests(host: &Host) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "message")
        .collect()
}

/// Sends the event of the store with the lists of `value`, and the other lists empty.
fn push(host: &Host, value: Value) {
    host.push(
        "watch-project",
        &json!({ "event": store_event(value) }).to_string(),
    );
}

#[test]
fn draws_home_with_the_store_at_40_100_and_160_columns() {
    let sandbox = Sandbox::new();
    let (_host, app) = start(&sandbox);

    for heading in [
        "Home (40 columns)",
        "Home (100 columns)",
        "Home (160 columns)",
    ] {
        let expected = screen(heading);
        let width = expected[0].chars().count() as u16;
        let mut expected = expected;
        let columns = usize::from(width);
        if width >= 60 {
            // The host of the fixtures has no live agent. The parley and khan of the fixtures are runs, 3 days old, and
            // the running runs run other steps than the design.
            expected[0] = with_right(&expected[0], "2 needs you · 2 at work");
            for (row, title, place) in [
                (3, "shades", "question 3 of 4"),
                (4, "view", "item 2/2: Add the view › implement"),
                (5, "harness", "research"),
                (6, "script", "judge 1.00 · not on main"),
            ] {
                expected[row] = aged(columns, through(&expected[row], title), place, "3d", 3);
            }
        } else {
            // The runs of the fixtures are runs, also the parley, with their short places.
            for (row, text) in [
                (3, "? parley  Decide the l…  question 3 of 4"),
                (4, "◉ khan    orda: agents, a to…  implement"),
                (5, "◉ ship    Fix the flaky lock…   research"),
                (6, "✓ ship    Add the todo ver…  not on main"),
            ] {
                expected[row] = format!("{text:40}");
            }
        }

        assert_eq!(
            screen_of(&app, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

/// `row` with its right part replaced by `right` and the margin of one column.
fn with_right(row: &str, right: &str) -> String {
    let at = row.trim_end().rfind("  ").unwrap() + 2;
    let left = row[..at].trim_end();
    let width = row.chars().count();
    let gap = width - left.chars().count() - right.chars().count() - 1;

    format!("{left}{}{right} ", " ".repeat(gap))
}

#[test]
fn the_draft_needs_you_and_the_sent_message_is_muted() {
    let sandbox = Sandbox::new();
    let (_host, app) = start(&sandbox);
    let mut terminal = terminal(100, 10);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    let warning = Color::Rgb(0xb3, 0xa9, 0x50);
    let muted = Color::Rgb(0xb2, 0xa4, 0x92);

    for (y, color) in [(2, warning), (7, muted)] {
        assert_eq!(buffer[(1, y)].fg, color, "row {y}");
        assert_eq!(buffer[(93, y)].fg, color, "row {y}");
        assert_eq!(buffer[(98, y)].fg, muted, "row {y}");
    }
    assert!(rows(&terminal)[0].contains("2 needs you · 2 at work"));
}

#[test]
fn a_wait_names_a_missing_person_by_its_id() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);

    push(
        &host,
        json!({ "removed": { "persons": [2], "rules": [], "threads": [], "parleys": [], "asks": [], "items": [] } }),
    );
    wait_until(&mut app, "person removed", |model| match model.store() {
        Link::Watched(Served::Store(store)) => store.persons.len() == 1,
        _ => false,
    });

    assert!(screen_of(&app, 100, 10)[2].starts_with(" ?  draft     person 2 · double loyalty "));
}

#[test]
fn the_key_line_gives_the_keys_of_the_line_of_the_cursor() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);
    select(&mut app, HomeKey::Message(18));
    let key_line = |app: &App, width: u16| screen_of(app, width, 10)[9].trim().to_owned();

    assert_eq!(
        key_line(&app, 100),
        "y mark sent · x drop · enter open · n new · b board · K knowledge · tab library · q quit"
    );
    assert_eq!(key_line(&app, 40), "y mark sent · x drop · tab library");

    press(&mut app, KeyCode::Down);
    assert_eq!(
        key_line(&app, 100),
        "enter open · n new · b board · K knowledge · t answer · o in Pi · tab library · q quit"
    );

    presses(&mut app, &[KeyCode::Down; 4]);
    assert_eq!(app.model().home()[5].key(), HomeKey::Message(17));
    assert_eq!(
        key_line(&app, 100),
        "u mark draft · enter open · n new · b board · K knowledge · tab library · q quit"
    );
    assert_eq!(key_line(&app, 40), "u mark draft · tab library");
}

#[test]
fn each_key_sends_the_request_of_its_line() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    select(&mut app, HomeKey::Message(18));

    press(&mut app, KeyCode::Char('y'));
    host.requests_of("message", &mut app, 1);
    press(&mut app, KeyCode::Char('x'));
    host.requests_of("message", &mut app, 2);
    presses(&mut app, &[KeyCode::Down; 5]);
    press(&mut app, KeyCode::Char('u'));
    host.requests_of("message", &mut app, 3);

    assert_eq!(
        store_requests(&host),
        [
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 18, "state": "sent" }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 18, "state": "dropped" }),
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "draft" }),
        ]
    );
}

#[test]
fn a_key_of_another_line_sends_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    select(&mut app, HomeKey::Message(18));

    // On the draft, `u`; on a run, `y`, `x` and `u`; on the sent message, `y` and `x`.
    press(&mut app, KeyCode::Char('u'));
    press(&mut app, KeyCode::Down);
    presses(
        &mut app,
        &[KeyCode::Char('y'), KeyCode::Char('x'), KeyCode::Char('u')],
    );
    presses(&mut app, &[KeyCode::Down; 4]);
    presses(&mut app, &[KeyCode::Char('y'), KeyCode::Char('x')]);
    press(&mut app, KeyCode::Char('u'));
    host.requests_of("message", &mut app, 1);

    assert_eq!(
        store_requests(&host),
        [
            json!({ "type": "message", "action": "mark", "caller": "orda", "message": 17, "state": "draft" })
        ]
    );
}

#[test]
fn a_sent_message_that_orda_logged_has_no_line_and_one_of_an_agent_has_one() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);

    let sent = |id: u64, by: &str| {
        json!({
            "id": id, "thread": 8, "from": "user", "direction": "out", "at": 1_794_575_549_013_u64,
            "text": "Own brand C+P.", "by": by, "state": "sent"
        })
    };
    push(
        &host,
        json!({ "threads": [{
            "id": 8, "topic": "own brand", "persons": [1], "last": 1_794_575_549_013_u64,
            "waits": [sent(30, "orda"), sent(31, "7f3a9c01")]
        }] }),
    );
    wait_until(&mut app, "the sent message of the agent", |model| {
        keys(model).contains(&HomeKey::Message(31))
    });

    assert!(!keys(app.model()).contains(&HomeKey::Message(30)));
    assert!(!keys(app.model()).contains(&HomeKey::Message(17)));
}
