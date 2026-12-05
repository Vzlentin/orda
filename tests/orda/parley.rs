use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::Duration;

use orda::app::App;
use orda::day::Zone;
use orda::host::{VERSION, View as HostView, ViewChange};
use orda::model::agent::{Note, Target};
use orda::model::ask::{Answer, Ask, Choice};
use orda::model::contract::{Parley, ParleyAsk, Stage};
use orda::model::map::Move;
use orda::model::new::{Section, With};
use orda::model::parley::{ParleyState, Said, Sent, Took, ViewSize, ViewStage};
use orda::model::reply::{Recipient, Submit};
use orda::model::{
    AgentState, ChildNode, HarnessHost, HomeKey, HomeLine, Host as Tree, Mark, Model, Runs, View,
    Watch,
};
use orda::project::{Served, Store};
use orda::watch::Link;
use orda::workflows::Id;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::layout::Size;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::support::{
    Host, NOW, Sandbox, bold_split, check_screens, copy, draw, fixture, fixtures_with,
    model_screen, opened, press, presses, rows, safe_path, screen, screen_of, select, start_on,
    store_event, terminal, until, wait_until,
};

/// The slug of the parley of the fixtures.
const SLUG: &str = "levels-and-shades";

/// The goal of the parley of the fixtures.
const GOAL: &str =
    "Each level of the map shows in its own shade, so the eye finds the level of a box at once";

/// The time of the objects of the store events of the tests.
const AT: u64 = 1_794_575_554_000;

/// The child of the envoy in the watch events, in `state`.
fn child(state: &str) -> Value {
    json!({
        "handle": "c0ffee02",
        "name": "envoy: levels-and-shades",
        "state": state,
        "provider": "anthropic",
        "model": "claude-opus-4-5",
        "thinking": "high",
        "cwd": "/home/vzl/Dev/orda",
        "labels": [],
    })
}

/// The parley of the fixtures in the store, with `status` and `goal`.
fn store_parley(status: &str, goal: &str) -> Value {
    json!({
        "id": 1,
        "slug": SLUG,
        "title": "Decide the levels and shades",
        "goal": goal,
        "status": status,
        "at": AT,
        "by": "orda",
    })
}

/// The open ask `n` of the parley of the fixtures, with the ID `n`, `title` and `options`.
fn ask(n: u64, title: &str, options: &[(&str, &str)]) -> Value {
    let options: Vec<Value> = options
        .iter()
        .map(|(key, label)| json!({ "key": key, "label": label }))
        .collect();

    json!({
        "id": n,
        "title": title,
        "kind": "your call",
        "options": options,
        "parley": { "id": 1, "n": n },
        "asker": "c0ffee02",
        "state": "open",
        "at": AT,
        "by": "orda",
    })
}

/// The open read-back `n` of the parley of the fixtures: an ask with no options.
fn read_back_ask(n: u64) -> Value {
    json!({
        "id": n,
        "title": "Read back",
        "parley": { "id": 1, "n": n },
        "asker": "c0ffee02",
        "state": "open",
        "at": AT,
        "by": "orda",
    })
}

/// `ask` with `answer` of the user.
fn answered(mut ask: Value, answer: &str) -> Value {
    ask["state"] = json!("answered");
    ask["author"] = json!({ "kind": "user" });
    ask["answer"] = json!(answer);
    ask
}

/// `ask` with an answer in own words of the user, with `label` and `words`.
fn answered_own(ask: Value, label: &str, words: &[&str]) -> Value {
    let mut ask = answered(ask, "own");
    ask["label"] = json!(label);
    ask["words"] = json!(words);
    ask
}

/// The ask 3 of the fixtures, open.
fn third() -> Value {
    let mut ask = ask(
        3,
        "How many levels get a shade in the map?",
        &[
            ("a", "5 levels, one shade each, as the workflows nest today"),
            ("b", "3 levels: your chain, a workflow, an agent"),
        ],
    );
    ask["plan"] = json!("a");
    ask["view"] = json!(
        "campaign ── ship ── rpi ── implement ── agent\nlevel 4     3       2      1            0"
    );
    ask
}

/// The ask 4 of the fixtures, open.
fn fourth() -> Value {
    ask(
        4,
        "The muted color",
        &[("a", "the muted color of the theme"), ("b", "a gray")],
    )
}

/// The asks 3 and 4 of the parley at its read-back, with the answers of `docs/screens.md`, and the read-back 5.
fn read_back_asks() -> Value {
    json!([
        answered(
            ask(
                3,
                "The accent",
                &[("a", "the accent of the theme"), ("b", "no accent")]
            ),
            "a"
        ),
        answered_own(
            fourth(),
            "the muted color of the theme, a step darker on the selected line",
            &["darker on the selected line, so the cursor reads"],
        ),
        read_back_ask(5),
    ])
}

/// Pushes the store event with the lists of `value` on the watch of the store.
fn push_store(host: &Host, value: Value) {
    host.push(
        "watch-project",
        &json!({ "event": store_event(value) }).to_string(),
    );
}

/// Whether the parley view shows, with its agent in `state`.
fn parley_in(state: ParleyState) -> impl Fn(&Model) -> bool {
    move |model| matches!(model.view(), View::Parley(view) if view.state == state)
}

/// Whether the parley view shows the answer `text` of the envoy as its aside.
fn aside(text: &'static str) -> impl Fn(&Model) -> bool {
    move |model| matches!(model.view(), View::Parley(view) if view.aside.as_ref().is_some_and(|aside| aside.text == text))
}

/// Whether the parley view shows at `stage`.
fn at_stage(stage: Stage) -> impl Fn(&Model) -> bool {
    move |model| matches!(model.view(), View::Parley(view) if view.stage() == ViewStage::Parley(stage))
}

/// Whether the parley of the fixtures in the store is at `stage`.
fn stored_at(stage: Stage) -> impl Fn(&Model) -> bool {
    move |model| {
        model
            .parley(SLUG)
            .is_some_and(|parley| parley.stage() == stage)
    }
}

/// Pushes the events of the watch of a turn of the envoy with no new answer: busy, then idle. It waits until the
/// view takes them.
fn idle(host: &Host, app: &mut App) {
    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    let idle = json!({ "event": { "change": {}, "child": child("idle") } });
    host.push_watch("c0ffee02", &idle.to_string());
    wait_until(app, "an idle parley", parley_in(ParleyState::Idle));
}

/// The app on the project `orda` with the host of the fixtures `fixtures`, in a terminal of 100 columns and 30 rows, on
/// home with its two agents and the store, and the cursor on the envoy of the parley.
fn home_with(sandbox: &Sandbox, fixtures: &Path) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", fixtures);
    let mut app = crate::support::start(sandbox);
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "agents", |model| {
        model.agents().len() == 2 && model.parley(SLUG).is_some()
    });
    select(&mut app, HomeKey::Agent("c0ffee02".to_owned()));

    (host, app)
}

/// The app of `home_with` on the fixtures of `host`.
fn home(sandbox: &Sandbox) -> (Host, App) {
    home_with(sandbox, &fixture("host"))
}

/// The app with the parley view open with `key` on the envoy of the parley, and its question taken.
fn open(sandbox: &Sandbox, key: KeyCode) -> (Host, App) {
    let (host, mut app) = home(sandbox);
    press(&mut app, key);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some()),
    );

    (host, app)
}

/// The app with the parley view open on the question `ask`, in place of the ask 3 of the fixtures.
fn open_on_question(sandbox: &Sandbox, ask: Value) -> (Host, App) {
    let (host, mut app) = home(sandbox);
    let title = ask["title"].as_str().unwrap().to_owned();
    push_store(&host, json!({ "asks": [ask] }));
    wait_until(&mut app, "the question in the store", |model| {
        model
            .parley(SLUG)
            .and_then(Parley::question)
            .is_some_and(|question| question.ask.title == title)
    });
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some()),
    );

    (host, app)
}

/// The messages of `inputs`, after a check that each one is a follow-up to the envoy with its own request ID.
fn messages(inputs: &[Value]) -> Vec<&str> {
    let mut ids: Vec<&str> = inputs
        .iter()
        .map(|input| input["requestId"].as_str().unwrap())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), inputs.len(), "{inputs:?}");

    inputs
        .iter()
        .map(|input| {
            assert_eq!(input["handle"], "c0ffee02");
            assert_eq!(input["followUp"], true);
            assert!(input["requestId"].as_str().unwrap().starts_with("orda-"));
            input["message"].as_str().unwrap()
        })
        .collect()
}

/// The answers of the `ask answer` requests that the host got, once `count` came, after a check that each one is a
/// write of Orda as the user.
fn answers(host: &Host, app: &mut App, count: usize) -> Vec<Value> {
    host.requests_of("ask", app, count)
        .iter()
        .flat_map(|request| {
            assert_eq!(request["action"], "answer", "{request}");
            assert_eq!(request["caller"], "orda", "{request}");
            assert_eq!(request["user"], true, "{request}");
            request["answers"].as_array().unwrap().clone()
        })
        .collect()
}

/// The `input` requests that the host got.
fn inputs(host: &Host) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "input")
        .collect()
}

/// The `ask` requests that the host got.
fn asks(host: &Host) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "ask")
        .collect()
}

/// Types the characters of `text`.
fn typed(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

#[test]
fn enter_on_the_parley_shows_its_question_at_100_columns() {
    let sandbox = Sandbox::new();
    let (_host, app) = open(&sandbox, KeyCode::Enter);

    // The last answer of the envoy answers no `?` or `A`, so it does not show.
    assert_eq!(screen_of(&app, 100, 12), screen("Parley (100 columns)"));
}

#[test]
fn t_on_the_parley_opens_its_view_at_40_and_160_columns() {
    let sandbox = Sandbox::new();
    let (_host, app) = open(&sandbox, KeyCode::Char('t'));

    assert_eq!(
        screen_of(&app, 40, 12),
        [
            "parley  Decide the levels and s…  3 of 4",
            "",
            // The first lines drop, as the wrapped lines do not fit.
            "",
            "  How many levels get a shade in the",
            "  map?",
            "",
            "  a  5 levels, one shade each, as the",
            "     workflows nest today        my plan",
            "  b  3 levels: your chain, a workflow,",
            "     an agent",
            "  c  your own words",
            "a b c answer · ? explain · A artifact · ",
        ]
        .map(|row| format!("{row:40}"))
    );

    let mut rows = vec![format!(
        " parley  Decide the levels and shades{}question 3 of 4 ",
        " ".repeat(107)
    )];
    rows.extend(
        [
            "",
            "  campaign ── ship ── rpi ── implement ── agent",
            "  level 4     3       2      1            0",
            "",
            "  How many levels get a shade in the map?",
            "",
        ]
        .map(|row| format!(" {row:158} ")),
    );
    rows.push(format!(
        "   a  5 levels, one shade each, as the workflows nest today{}my plan ",
        " ".repeat(93)
    ));
    rows.extend(
        [
            "  b  3 levels: your chain, a workflow, an agent",
            "  c  your own words",
            "",
            "a b c answer · ? explain · A artifact · esc back",
        ]
        .map(|row| format!(" {row:158} ")),
    );
    assert_eq!(screen_of(&app, 160, 12), rows);
}

#[test]
fn an_option_writes_its_key_as_the_answer_of_the_user() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    press(&mut app, KeyCode::Char('a'));

    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "slug": SLUG, "n": 3, "answer": "a" })]
    );
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "sent a · the parley works · esc back")
    );
    app.receive(Duration::from_millis(200));
    assert_eq!(asks(&host).len(), 1);
    assert_eq!(inputs(&host), Vec::<Value>::new());
}

#[test]
fn own_words_write_own_with_their_plain_label_and_their_words() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // The key of your own words opens an empty draft; a blank draft writes nothing.
    press(&mut app, KeyCode::Char('c'));
    let draft = app.model().draft().unwrap();
    assert_eq!(
        (draft.prompt.as_str(), draft.text.as_str()),
        ("your own words", "")
    );
    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert!(app.model().draft().is_some());
    press(&mut app, KeyCode::Backspace);

    // The label is the text with no `**` and no backtick.
    typed(&mut app, "**five** `levels`");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({
            "slug": SLUG,
            "n": 3,
            "answer": "own",
            "label": "five levels",
            "words": ["**five** `levels`"],
        })]
    );
    idle(&host, &mut app);

    // Another letter opens a draft with that letter.
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(app.model().draft().unwrap().text, "xy");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        answers(&host, &mut app, 2)[1],
        json!({ "slug": SLUG, "n": 3, "answer": "own", "label": "xy", "words": ["xy"] })
    );
    idle(&host, &mut app);

    // A text with no plain letters has the label `own words`.
    press(&mut app, KeyCode::Char('c'));
    typed(&mut app, "``");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        answers(&host, &mut app, 3)[2],
        json!({ "slug": SLUG, "n": 3, "answer": "own", "label": "own words", "words": ["``"] })
    );
    assert_eq!(inputs(&host), Vec::<Value>::new());
}

#[test]
fn explain_and_artifact_go_to_the_envoy_with_the_room_of_the_view() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // `?` asks about the open ask of the parley: its third.
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["?3\nview: 96x27"]
    );
    idle(&host, &mut app);

    // `A` asks for the page; its answer shows between the question and the options, and the key line keeps the keys.
    press(&mut app, KeyCode::Char('A'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 2))[1],
        "A\nview: 96x27"
    );

    let event = json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(49, LINK)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(&mut app, "the link", aside(LINK));

    assert_eq!(app.model().note(), None);
    for (width, height) in [(40, 22), (100, 15), (160, 15)] {
        let heading = format!("Parley with the answer to A ({width} columns)");
        assert_eq!(
            screen_of(&app, width, height),
            screen(&heading),
            "{heading}"
        );
    }

    // A character that is not a letter answers nothing on a question; esc goes back to home.
    press(&mut app, KeyCode::Char('-'));
    assert_eq!(app.model().draft(), None);
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    assert_eq!(host.requests_of("input", &mut app, 2).len(), 2);
    assert_eq!(asks(&host), Vec::<Value>::new());
}

/// The link of the page of the parley, as the answer of `A`.
const LINK: &str = "The page: http://100.64.0.1:8484/c0ffee02/levels-and-shades/";

/// An assistant entry `id` with the text `text`, as the host gives it.
fn answer(id: u64, text: &str) -> Value {
    json!({
        "id": id,
        "kind": "pi.assistant",
        "model": [{ "role": "assistant", "content": [{ "type": "text", "text": text }] }],
    })
}

/// The event of the watch of the envoy that brings the answer `text` with the entry `id`, after which it waits.
fn said(id: u64, text: &str) -> String {
    json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(id, text)] } },
            "child": child("idle"),
        },
    })
    .to_string()
}

#[test]
fn a_sent_explain_or_artifact_shows_its_label_and_working_at_once() {
    for key in ['?', 'A'] {
        let sandbox = Sandbox::new();
        let (_host, mut app) = open(&sandbox, KeyCode::Enter);
        press(&mut app, KeyCode::Char(key));

        for (width, height) in [(40, 20), (100, 15), (160, 15)] {
            let heading = format!("Parley after ? ({width} columns)");
            let expected: Vec<String> = screen(&heading)
                .iter()
                .map(|row| {
                    row.replace("answer to ?", &format!("answer to {key}"))
                        .replace("sent ?", &format!("sent {key}"))
                })
                .collect();
            assert_eq!(screen_of(&app, width, height), expected, "{heading} {key}");
        }
    }

    // On the read-back, the label and `working…` come above the goal.
    let sandbox = Sandbox::new();
    let (_host, mut app) = read_back(&sandbox, &fixture("host"));
    press(&mut app, KeyCode::Char('?'));
    let rows = screen_of(&app, 100, 12);
    assert_eq!(
        rows[2..6].iter().map(|row| row.trim()).collect::<Vec<_>>(),
        ["answer to ?", "working…", "", &format!("goal  {GOAL}")]
    );
}

#[test]
fn the_answer_to_explain_shows_under_its_label() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    press(&mut app, KeyCode::Char('?'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &said(49, "Each level is a depth of the map."));
    wait_until(
        &mut app,
        "the explanation",
        aside("Each level is a depth of the map."),
    );

    let rows = screen_of(&app, 100, 15);
    assert_eq!(
        rows[5..11].iter().map(|row| row.trim()).collect::<Vec<_>>(),
        [
            "How many levels get a shade in the map?",
            "",
            "answer to ?",
            "Each level is a depth of the map.",
            "",
            "a  5 levels, one shade each, as the workflows nest today                                 my plan"
        ]
    );
    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(3, 7)].fg, MUTED);
    assert_eq!(terminal.backend().buffer()[(3, 8)].fg, Color::Reset);
}

#[test]
fn an_idle_line_before_the_turn_of_a_send_keeps_the_send() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on(&sandbox, safe_path());

    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 1);

    // The host commits a digest before the submit, and writes its line while the child still reads idle.
    let digest = json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [
                { "id": 49, "kind": "harness.digest", "model": [] }
            ] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &digest.to_string());
    until(
        || app.receive(Duration::from_millis(50)).then_some(()),
        || "the digest line was not taken".to_owned(),
    );

    // The view still waits for the turn: the key line keeps `sent A`, and a second `A` sends nothing.
    assert_eq!(
        screen_of(&app, 100, 15)[14],
        format!(" {:98} ", "sent A · the parley works · esc back")
    );
    press(&mut app, KeyCode::Char('A'));

    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    host.push_watch(
        "c0ffee02",
        &said(
            50,
            "Here: https://100.64.0.1:8484/parley/levels-and-shades.",
        ),
    );

    assert_eq!(
        opened(&sandbox, &mut app, 1),
        ["https://100.64.0.1:8484/parley/levels-and-shades"]
    );
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["A\nview: 96x27"]
    );
}

#[test]
fn a_busy_parley_takes_no_key() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    wait_until(&mut app, "a busy parley", parley_in(ParleyState::Busy));
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "the parley works · esc back")
    );
    presses(&mut app, &[KeyCode::Char('a'), KeyCode::Char('x')]);
    assert_eq!(app.model().draft(), None);

    idle(&host, &mut app);
    assert_eq!(screen_of(&app, 100, 12), screen("Parley (100 columns)"));
    press(&mut app, KeyCode::Char('b'));

    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "slug": SLUG, "n": 3, "answer": "b" })]
    );
}

#[test]
fn a_send_gives_the_room_of_the_view_at_the_last_resize() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    app.update(&Event::Resize(40, 20));
    press(&mut app, KeyCode::Char('?'));

    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["?3\nview: 38x17"]
    );
}

#[test]
fn long_options_wrap_under_their_label_and_keep_every_word() {
    let sandbox = Sandbox::new();
    let mut long = ask(
        3,
        "Which one do you pick for the long run of the test?",
        &[
            (
                "a",
                "alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar \
                 papa quebec romeo sierra tango",
            ),
            (
                "b",
                "uniform victor whiskey xray yankee zulu, then the long tail of the second option that wraps too",
            ),
        ],
    );
    long["plan"] = json!("a");
    let (_host, mut app) = open_on_question(&sandbox, long);

    let mut rows = vec![screen_of(&app, 100, 12)[0].clone(), " ".repeat(100)];
    rows.extend(
        [
            "  Which one do you pick for the long run of the test?",
            "",
            "  a  alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar",
            "     papa quebec romeo sierra tango                                                        my plan",
            "  b  uniform victor whiskey xray yankee zulu, then the long tail of the second option that wraps",
            "     too",
            "  c  your own words",
            "",
            "",
            "a b c answer · ? explain · A artifact · esc back",
        ]
        .map(|row| format!(" {row:98} ")),
    );
    assert_eq!(screen_of(&app, 100, 12), rows);

    let rows = screen_of(&app, 40, 15);
    assert_eq!(
        rows[2..13],
        [
            "  Which one do you pick for the long run",
            "  of the test?",
            "",
            "  a  alpha bravo charlie delta echo",
            "     foxtrot golf hotel india juliett",
            "     kilo lima mike november oscar papa",
            "     quebec romeo sierra tango   my plan",
            "  b  uniform victor whiskey xray yankee",
            "     zulu, then the long tail of the",
            "     second option that wraps too",
            "  c  your own words",
        ]
        .map(|row| format!("{row:40}"))
    );

    // The send of an option marks each of its lines.
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(marked_rows(&app), [4, 5]);
}

/// The background of the selected line.
const BACKGROUND: Color = Color::Rgb(0x54, 0x37, 0x1d);

/// The muted color.
const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);

/// The distinct colors of the characters of the body of the parley view of `app` at 100 columns, rows 2 to 10, in the
/// order in which they first come.
fn foregrounds(app: &App) -> Vec<Color> {
    let mut terminal = terminal(100, 12);
    draw(&mut terminal, app);
    let buffer = terminal.backend().buffer();
    let mut colors = Vec::new();

    for y in 2..11 {
        for x in 0..100 {
            let cell = &buffer[(x, y)];
            if cell.symbol() != " " && !colors.contains(&cell.fg) {
                colors.push(cell.fg);
            }
        }
    }

    colors
}

#[test]
fn a_send_mutes_the_view_until_the_parley_waits_again() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);
    let own = [Color::Reset, MUTED];
    assert_eq!(foregrounds(&app), own);

    // The write makes the parley busy at once: the view is muted, its option keeps its mark, and keys do nothing.
    press(&mut app, KeyCode::Char('b'));
    assert!(parley_in(ParleyState::Busy)(app.model()));
    assert_eq!(foregrounds(&app), [MUTED]);
    assert_eq!(marked_rows(&app), [8]);
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "sent b · the parley works · esc back")
    );
    presses(&mut app, &[KeyCode::Char('a'), KeyCode::Char('?')]);
    assert_eq!(app.model().draft(), None);
    assert_eq!(answers(&host, &mut app, 1).len(), 1);

    // A turn that ends with no new answer gives the own colors back, and keeps the mark.
    idle(&host, &mut app);
    assert_eq!(foregrounds(&app), own);
    assert_eq!(marked_rows(&app), [8]);
    assert_eq!(asks(&host).len(), 1);
    assert_eq!(inputs(&host), Vec::<Value>::new());

    // `?` and a draft mute the view too.
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(foregrounds(&app), [MUTED]);
    idle(&host, &mut app);
    presses(
        &mut app,
        &[KeyCode::Char('c'), KeyCode::Char('n'), KeyCode::Enter],
    );
    assert_eq!(foregrounds(&app), [MUTED]);
    assert_eq!(marked_rows(&app), [9]);
}

/// The rows of the parley view of `app` at 100 columns whose cells across the view, from column 1 to column 98, have the
/// selected background.
fn marked_rows(app: &App) -> Vec<u16> {
    marked_rows_of(app, 100, 12)
}

/// The rows of the parley view of `app` in a terminal of `width` columns and `height` rows whose cells across the view
/// have the selected background.
fn marked_rows_of(app: &App, width: u16, height: u16) -> Vec<u16> {
    let mut terminal = terminal(width, height);
    draw(&mut terminal, app);
    let buffer = terminal.backend().buffer();

    (0..height)
        .filter(|y| (1..width - 1).all(|x| buffer[(x, *y)].bg == BACKGROUND))
        .collect()
}

#[test]
fn a_sent_answer_shows_on_the_key_line_and_on_its_option_until_the_next_answer() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);
    assert_eq!(marked_rows(&app), Vec::<u16>::new());

    press(&mut app, KeyCode::Char('b'));
    answers(&host, &mut app, 1);
    assert_eq!(marked_rows(&app), [8]);

    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    wait_until(&mut app, "a busy parley", parley_in(ParleyState::Busy));
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "sent b · the parley works · esc back")
    );
    assert_eq!(marked_rows(&app), [8]);
    assert_eq!(foregrounds(&app), [MUTED]);

    // The store takes the answer: the view is on the next ask, whose option `b` has no mark while the envoy works.
    push_store(&host, json!({ "asks": [answered(third(), "b")] }));
    wait_until(
        &mut app,
        "the next question",
        at_stage(Stage::Question { n: 4, m: 4 }),
    );
    assert_eq!(marked_rows(&app), Vec::<u16>::new());
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "the parley works · esc back")
    );

    // The envoy answers, and waits.
    host.push_watch("c0ffee02", &said(50, "Next, the muted color."));
    wait_until(
        &mut app,
        "the next question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some_and(|ask| ask.title == "The muted color")),
    );
    assert_eq!(marked_rows(&app), Vec::<u16>::new());
    // The new question has its own colors: its text is not muted, and it has no plan mark.
    assert_eq!(foregrounds(&app), [Color::Reset]);
    let rows = screen_of(&app, 100, 12);
    assert!(rows[0].ends_with("question 4 of 4 "), "{rows:#?}");
    assert_eq!(
        rows[11],
        format!(
            " {:98} ",
            "a b c answer · ? explain · A artifact · esc back"
        )
    );
}

#[test]
fn an_answer_of_the_user_from_outside_orda_moves_the_view_to_the_next_ask() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // The user answers the third ask in a Pi chat: the store gives the answer, and Orda writes nothing.
    push_store(&host, json!({ "asks": [answered(third(), "a")] }));
    wait_until(
        &mut app,
        "the fourth question",
        at_stage(Stage::Question { n: 4, m: 4 }),
    );

    let rows: Vec<String> = screen_of(&app, 100, 12)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[..7],
        [
            format!(
                "parley  Decide the levels and shades{}question 4 of 4",
                " ".repeat(47)
            ),
            String::new(),
            "The muted color".to_owned(),
            String::new(),
            "a  the muted color of the theme".to_owned(),
            "b  a gray".to_owned(),
            "c  your own words".to_owned(),
        ]
    );
    app.receive(Duration::from_millis(200));
    assert_eq!(asks(&host), Vec::<Value>::new());

    // The next key answers the fourth ask.
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "slug": SLUG, "n": 4, "answer": "b" })]
    );
}

#[test]
fn answers_of_the_page_of_a_move_the_view_to_the_next_ask_then_the_read_back() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // `A` gives the page; its answer line goes to the envoy, which writes the answers to the store with the author `hosted`.
    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &said(49, LINK));
    wait_until(&mut app, "the link", aside(LINK));

    let lines = fs::read_to_string(fixture("parley/page-answers.jsonl")).unwrap();
    let stages = [
        Stage::Question { n: 4, m: 4 },
        Stage::Waiting,
        Stage::ReadBack,
    ];
    for (line, stage) in lines.lines().zip(stages) {
        host.push("watch-project", line);
        wait_until(&mut app, &format!("{stage:?}"), at_stage(stage));
    }

    // Orda writes no answer and sends nothing more to the envoy.
    app.receive(Duration::from_millis(200));
    assert_eq!(asks(&host), Vec::<Value>::new());
    assert_eq!(messages(&inputs(&host)), ["A\nview: 96x27"]);
}

#[test]
fn the_answer_to_a_on_a_question_does_not_show_under_the_next_question() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);
    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &said(49, LINK));
    wait_until(&mut app, "the link", aside(LINK));
    assert!(
        screen_of(&app, 100, 30)
            .iter()
            .any(|row| row.trim() == "answer to A")
    );

    // The page answers the question 3, and the view moves to the question 4.
    push_store(&host, json!({ "asks": [answered(third(), "a")] }));
    wait_until(
        &mut app,
        "the question 4",
        at_stage(Stage::Question { n: 4, m: 4 }),
    );

    let View::Parley(view) = app.model().view() else {
        panic!("no parley view");
    };
    assert_eq!(view.aside, None);
    let rows = screen_of(&app, 100, 30);
    assert!(
        rows.iter()
            .all(|row| !row.contains("answer to A") && !row.contains(LINK)),
        "{rows:#?}"
    );
}

#[test]
fn own_words_mark_their_line_and_explain_marks_only_the_key_line() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    presses(
        &mut app,
        &[KeyCode::Char('c'), KeyCode::Char('n'), KeyCode::Enter],
    );
    assert_eq!(answers(&host, &mut app, 1)[0]["words"], json!(["n"]));
    assert_eq!(marked_rows(&app), [9]);
    // The row of your own words shows the sent text.
    assert_eq!(screen_of(&app, 100, 12)[9].trim(), "c  n");
    idle(&host, &mut app);
    assert_eq!(marked_rows(&app), [9]);

    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["?3\nview: 96x27"]
    );
    assert_eq!(marked_rows(&app), Vec::<u16>::new());

    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    wait_until(&mut app, "a busy parley", parley_in(ParleyState::Busy));
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "sent ? · the parley works · esc back")
    );
}

/// Opens the parley view on the fixtures of `fixtures`, and presses `key`, whose send fails. It checks that the mark
/// clears, that the parley waits again, and that the key line shows `error` in the error color.
fn fails(sandbox: &Sandbox, fixtures: &Path, key: char, error: &str) {
    let (_host, mut app) = home_with(sandbox, fixtures);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some()),
    );

    press(&mut app, KeyCode::Char(key));
    assert_eq!(foregrounds(&app), [MUTED]);
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(app.model().note(), Some(&Note::Failed(error.to_owned())));
    assert_eq!(marked_rows(&app), Vec::<u16>::new());

    // The parley waits again: the view has its own colors, and the key line shows the error in the error color.
    assert!(parley_in(ParleyState::Idle)(app.model()));
    assert_eq!(foregrounds(&app), [Color::Reset, MUTED]);
    let mut terminal = terminal(100, 12);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(1, 11)].fg, Color::Rgb(0xe9, 0x87, 0x7f));
    assert_eq!(screen_of(&app, 100, 12)[11], format!(" {error:98} "));
}

#[test]
fn a_write_of_an_answer_that_fails_clears_the_mark_and_shows_the_error() {
    let sandbox = Sandbox::new();
    let error = "Ask 3 of levels-and-shades is not open";
    let fixtures = fixtures_with(
        &sandbox,
        "ask-answer",
        &format!("{}\n", json!({ "ok": false, "error": error })),
    );

    fails(&sandbox, &fixtures, 'b', error);
}

#[test]
fn a_send_that_fails_clears_the_mark() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_with(
        &sandbox,
        "input",
        "{\"ok\":false,\"error\":\"No child c0ffee02\"}\n",
    );

    fails(&sandbox, &fixtures, '?', "No child c0ffee02");
}

/// The room of the view at 100 columns and 30 rows.
const ROOM: ViewSize = ViewSize {
    columns: 96,
    rows: 27,
};

/// The last answer of the envoy `c0ffee02` in the models of the tests.
fn asked_answer() -> Said {
    Said {
        entry: Id::Number(1),
        text: "The third ask is open.".to_owned(),
    }
}

/// The store of the fixtures of `host`.
fn host_store() -> Store {
    let line: Value =
        serde_json::from_str(&fs::read_to_string(fixture("host/watch-project.jsonl")).unwrap())
            .unwrap();
    serde_json::from_value(line["value"].clone()).unwrap()
}

/// The watch of the tree with the idle envoy `c0ffee02` of the parley `levels-and-shades`.
fn parley_tree() -> Tree {
    Tree::Watched(Watch {
        agents: Vec::new(),
        children: vec![ChildNode {
            id: "c0ffee02".to_owned(),
            slug: Some(SLUG.to_owned()),
            state: Some(AgentState::Idle),
            settled: true,
            todos: Vec::new(),
        }],
        version: VERSION,
        live: 1,
        sessions: Vec::new(),
    })
}

/// The model of the project `orda` in the parley view of the envoy `c0ffee02`, with the store of the fixtures of
/// `host`, on its question 3.
fn asked() -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.set_store(Link::Watched(Served::Store(host_store())));
    model.set_host(parley_tree());
    model.open();
    model.heard(ParleyState::Idle, &[asked_answer()]);
    assert!(at_stage(Stage::Question { n: 3, m: 4 })(&model));

    model
}

/// The model of `asked`, after it wrote `b`.
fn sent_b() -> Model {
    let mut model = asked();
    assert!(matches!(
        model.parley_key('b', ROOM),
        Some(Submit::Answer { .. })
    ));

    model
}

#[test]
fn an_idle_state_with_no_new_answer_after_a_send_keeps_the_view_busy() {
    let mut model = asked();
    assert!(model.parley_key('A', ROOM).is_some());

    // An idle line from before the turn of the send takes nothing, and keeps the sent `A`.
    assert_eq!(
        model.heard(ParleyState::Idle, &[asked_answer()]),
        Some(Took::default())
    );
    assert!(parley_in(ParleyState::Busy)(&model));
    assert_eq!(
        model_screen(&model, 100, 12)[11],
        format!(" {:98} ", "sent A · the parley works · esc back")
    );
    assert_eq!(model.parley_key('A', ROOM), None);

    // The turn runs, then ends with the link, which opens.
    model.heard(ParleyState::Busy, &[asked_answer()]);
    let page = Said {
        entry: Id::Number(2),
        text: LINK.to_owned(),
    };
    let took = model.heard(ParleyState::Idle, &[asked_answer(), page]);
    assert_eq!(
        took.and_then(|took| took.link).as_deref(),
        Some("http://100.64.0.1:8484/c0ffee02/levels-and-shades/")
    );
    assert_eq!(sent(&model), None);
}

#[test]
fn an_explanation_shows_under_its_label_until_the_next_answer() {
    let mut model = asked();
    assert!(model.parley_key('?', ROOM).is_some());
    model.heard(ParleyState::Busy, &[asked_answer()]);

    let explanation = Said {
        entry: Id::Number(2),
        text: "Five keeps each level apart.".to_owned(),
    };
    model.heard(ParleyState::Idle, &[asked_answer(), explanation.clone()]);

    let rows: Vec<String> = model_screen(&model, 100, 14)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[7..11],
        [
            "answer to ?",
            "Five keeps each level apart.",
            "",
            "a  5 levels, one shade each, as the workflows nest today                                 my plan"
        ],
        "{rows:#?}"
    );

    // The next answer of the envoy, after an option, answers no key, so it does not show on the question.
    model.parley_key('a', ROOM);
    let next = Said {
        entry: Id::Number(3),
        text: "Noted.".to_owned(),
    };
    model.heard(ParleyState::Idle, &[asked_answer(), explanation, next]);
    let rows = model_screen(&model, 100, 14);
    assert!(
        !rows
            .iter()
            .any(|row| row.contains("answer to") || row.contains("Noted.")),
        "{rows:#?}"
    );
}

/// The sent answer of the parley view of `model`.
fn sent(model: &Model) -> Option<Sent> {
    match model.view() {
        View::Parley(view) => view.sent.clone(),
        _ => panic!("the parley view is not open"),
    }
}

#[test]
fn a_failed_send_to_another_agent_keeps_the_mark() {
    let mut model = sent_b();
    assert_eq!(sent(&model), Some(Sent::Option('b')));
    assert!(parley_in(ParleyState::Busy)(&model));

    let other = Recipient::Agent(Target::Handle("c0ffee01".to_owned()));
    assert!(model.unsent("orda", &other, "No child c0ffee01".to_owned()));
    assert_eq!(sent(&model), Some(Sent::Option('b')));
    assert_eq!(
        model.note(),
        Some(&Note::Failed("No child c0ffee01".to_owned()))
    );

    let run = Recipient::Run("20261111T211718-763bddd8".to_owned());
    assert!(model.unsent("orda", &run, "locked".to_owned()));
    assert_eq!(sent(&model), Some(Sent::Option('b')));
    assert!(parley_in(ParleyState::Busy)(&model));

    let this = Recipient::Agent(Target::Handle("c0ffee02".to_owned()));
    assert!(model.unsent("orda", &this, "No child c0ffee02".to_owned()));
    assert_eq!(sent(&model), None);
    assert!(parley_in(ParleyState::Idle)(&model));
}

#[test]
fn an_envoy_that_stops_shows_its_error_in_red() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    let ended = json!({ "event": { "change": {}, "child": child("ended") } });
    host.push_watch("c0ffee02", &ended.to_string());
    wait_until(
        &mut app,
        "a stopped envoy",
        parley_in(ParleyState::Ended("The envoy stopped".to_owned())),
    );

    assert_eq!(app.model().alert(), Some("The envoy stopped"));
    presses(&mut app, &[KeyCode::Char('a'), KeyCode::Char('?')]);
    app.receive(Duration::from_millis(200));
    assert_eq!(inputs(&host), Vec::<Value>::new());
    assert_eq!(asks(&host), Vec::<Value>::new());
}

/// An entry `id` of `kind`, whose first message has `role` and the text `text`.
fn entry(id: u64, kind: &str, role: &str, text: &str) -> Value {
    json!({ "id": id, "kind": kind, "model": [{ "role": role, "content": text }] })
}

#[test]
fn a_change_replaces_the_entries_from_its_index_and_the_docs_it_names() {
    let mut view: HostView = serde_json::from_value(json!({
        "conversation": { "id": 1 },
        "entries": [
            entry(1, "pi.user", "user", "go"),
            entry(2, "pi.assistant", "assistant", "first"),
            entry(3, "pi.assistant", "assistant", "second"),
        ],
        "docs": { "harness.todos": { "todos": [] }, "other": {} },
    }))
    .unwrap();

    let change = json!({
        "entries": {
            "from": 2,
            "items": [entry(4, "pi.assistant", "toolResult", "not an answer")],
        },
        "docs": { "other": null },
    });
    view.apply(serde_json::from_value::<ViewChange>(change).unwrap());

    let ids: Vec<Id> = view.entries.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(ids, [Id::Number(1), Id::Number(2), Id::Number(4)]);
    assert_eq!(view.docs.keys().collect::<Vec<_>>(), ["harness.todos"]);
    // An entry of the kind `pi.assistant` whose first message is not of the assistant is not an answer.
    assert_eq!(
        view.said(),
        Some(Said {
            entry: Id::Number(2),
            text: "first".to_owned()
        })
    );

    // A `from` after the end appends; the whole view replaces the view.
    let change = json!({ "entries": { "from": 9, "items": [entry(5, "pi.assistant", "assistant", "late")] } });
    view.apply(serde_json::from_value::<ViewChange>(change).unwrap());
    assert_eq!(view.said().unwrap().entry, Id::Number(5));

    let whole = json!({ "view": { "conversation": { "id": 1 }, "entries": [], "docs": {} } });
    view.apply(serde_json::from_value::<ViewChange>(whole).unwrap());
    assert_eq!(view.entries, []);
    assert_eq!(view.said(), None);
}

#[test]
fn the_store_gives_the_asks_of_a_parley_in_order_with_their_answers() {
    let mut accent = answered_own(
        ask(1, "The accent", &[("a", "the accent"), ("ab", "both")]),
        "a blue",
        &["blue reads better"],
    );
    accent["plan"] = json!("ab");
    let mut levels = answered(ask(2, "The levels", &[("a", "Three"), ("b", "Five")]), "b");
    levels["plan"] = json!("a");
    let mut dropped = ask(3, "The order", &[("a", "First")]);
    dropped["state"] = json!("dropped");
    let mut read_back = answered(read_back_ask(4), "ok");
    read_back["label"] = json!("all good");
    let other = json!({
        "id": 9, "title": "Not of a parley", "kind": "your call", "asker": "c0ffee02", "state": "open",
        "at": AT, "by": "orda",
    });
    let mut done = store_parley("done", GOAL);
    done["id"] = json!(2);
    done["slug"] = json!("done");
    let store: Store = serde_json::from_value(store_event(json!({
        "parleys": [store_parley("open", GOAL), done],
        "asks": [read_back, levels, dropped, accent, other],
    })))
    .unwrap();

    let choice = |key, label: &str| Choice {
        key,
        label: label.to_owned(),
        view: None,
    };
    let parleys = Parley::of(&store);
    assert_eq!(parleys.len(), 1, "{parleys:#?}");
    let parley = &parleys[0];
    assert_eq!(
        (parley.slug.as_str(), parley.goal.as_str(), parley.contract),
        (SLUG, GOAL, false)
    );
    assert_eq!(
        parley.asks,
        [
            ParleyAsk {
                id: 1,
                n: 1,
                ask: Ask {
                    options: vec![choice('a', "the accent")],
                    answer: Some(Answer::Own {
                        label: "a blue".to_owned(),
                        words: vec!["blue reads better".to_owned()],
                    }),
                    ..Ask::new("The accent")
                },
            },
            ParleyAsk {
                id: 2,
                n: 2,
                ask: Ask {
                    options: vec![choice('a', "Three"), choice('b', "Five")],
                    plan: Some('a'),
                    answer: Some(Answer::Key {
                        key: 'b',
                        label: None,
                        words: Vec::new(),
                    }),
                    ..Ask::new("The levels")
                },
            },
            ParleyAsk {
                id: 4,
                n: 4,
                ask: Ask {
                    answer: Some(Answer::Ok {
                        label: Some("all good".to_owned()),
                        words: Vec::new(),
                    }),
                    ..Ask::new("Read back")
                },
            },
        ]
    );
    assert_eq!(parley.stage(), Stage::Waiting);
    assert_eq!(
        parley
            .terms()
            .iter()
            .map(|term| (term.n, term.label.as_str()))
            .collect::<Vec<_>>(),
        [(1, "a blue"), (2, "Five")]
    );
}

/// The app on the parley view with its question, with `path` as the `PATH` of its `Env`.
fn open_on(sandbox: &Sandbox, path: OsString) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixture("host"));
    // With no `git` on `path`, the line of the Git failure comes first, and the parley line is under it.
    let git = std::env::split_paths(&path).any(|dir| dir.join("git").is_file());
    let mut app = start_on(sandbox, Some(path));
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "agents", |model| {
        model.agents().len() == 2 && model.parley(SLUG).is_some()
    });
    if !git {
        wait_until(&mut app, "the Git line", |model| {
            model.home().first().map(|line| line.key()) == Some(HomeKey::VaultGit)
        });
    }
    select(&mut app, HomeKey::Agent("c0ffee02".to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some()),
    );

    (host, app)
}

#[test]
fn the_link_of_an_answer_to_a_opens_in_the_browser_of_the_machine() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on(&sandbox, safe_path());

    // An answer with a link that does not answer `A` opens nothing.
    press(&mut app, KeyCode::Char('?'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &said(49, LINK));
    wait_until(&mut app, "the explanation", aside(LINK));

    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 2);
    host.push_watch(
        "c0ffee02",
        &said(
            50,
            "Here: https://100.64.0.1:8484/parley/levels-and-shades.",
        ),
    );

    assert_eq!(
        opened(&sandbox, &mut app, 1),
        ["https://100.64.0.1:8484/parley/levels-and-shades"]
    );
}

#[test]
fn a_machine_with_no_command_to_open_a_link_shows_it_in_the_view_only() {
    let sandbox = Sandbox::new();
    // `sh` alone, for the fake `workflows`, and no `open` or `xdg-open`.
    let bin = sandbox.dir("bin");
    std::os::unix::fs::symlink("/bin/sh", bin.join("sh")).unwrap();
    let (host, mut app) = open_on(&sandbox, bin.into_os_string());

    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &said(49, LINK));
    wait_until(&mut app, "the link", aside(LINK));
    app.receive(Duration::from_millis(200));

    assert_eq!(app.model().note(), None);
    assert!(
        screen_of(&app, 100, 14)
            .iter()
            .any(|row| row.trim() == LINK)
    );
    assert!(!sandbox.home.join("open.log").exists());
}

/// The app on the parley view on the read-back, on the host of the fixtures `fixtures`: the store event of
/// `read_back_asks` comes once home shows the parley.
fn read_back(sandbox: &Sandbox, fixtures: &Path) -> (Host, App) {
    read_back_with(sandbox, fixtures, read_back_asks())
}

/// The app of `read_back`, with the asks `asks` in the store event.
fn read_back_with(sandbox: &Sandbox, fixtures: &Path, asks: Value) -> (Host, App) {
    let (host, mut app) = home_with(sandbox, fixtures);
    push_store(&host, json!({ "asks": asks }));
    wait_until(
        &mut app,
        "the read-back in the store",
        stored_at(Stage::ReadBack),
    );
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the read-back",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.stage() == ViewStage::Parley(Stage::ReadBack)),
    );

    (host, app)
}

#[test]
fn the_words_of_a_term_follow_you_said_in_the_muted_color() {
    let sandbox = Sandbox::new();
    let mut asks = read_back_asks();
    asks.as_array_mut().unwrap().push(answered_own(
        ask(
            1,
            "The levels",
            &[
                ("a", "5 levels, one shade each, as the workflows nest today"),
                ("b", "3 levels: your chain, a workflow, an agent"),
            ],
        ),
        "5 levels, one shade each, as the workflows nest today",
        &["as deep as the workflows nest"],
    ));
    let (_host, app) = read_back_with(&sandbox, &fixture("host"), asks);

    let mut terminal = terminal(100, 20);
    draw(&mut terminal, &app);
    assert_eq!(
        rows(&terminal)[5],
        format!("{:100}", "      you said  as deep as the workflows nest")
    );
    let buffer = terminal.backend().buffer();
    for x in 6..45 {
        assert_eq!(buffer[(x, 5)].fg, MUTED, "{x}");
    }
}

#[test]
fn the_read_back_shows_the_goal_and_the_terms() {
    let sandbox = Sandbox::new();
    let (_host, app) = read_back(&sandbox, &fixture("host"));

    for width in [40, 100, 160] {
        let heading = format!("Parley read-back with a goal ({width} columns)");
        let n = if heading.contains("marks") {
            if width == 40 { 19 } else { 18 }
        } else {
            6
        };
        eprintln!(
            "## {heading}\n\n```text\n{}\n```\n",
            screen_of(&app, width, n).join("\n")
        );
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    let mut terminal = terminal(100, 20);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    for x in 3..7 {
        assert_eq!(buffer[(x, 2)].fg, MUTED, "{x}");
    }
    assert_ne!(buffer[(9, 2)].fg, MUTED);
}

/// The text of the cells of `app` at 100 columns and 20 rows that have the selected background, in the body after its
/// 2 columns, row by row.
fn selected_text(app: &App) -> String {
    let mut terminal = terminal(100, 20);
    draw(&mut terminal, app);
    let buffer = terminal.backend().buffer();

    (2..19)
        .flat_map(|y| (3..99).map(move |x| (x, y)))
        .filter(|cell| buffer[*cell].bg == BACKGROUND)
        .map(|cell| buffer[cell].symbol().to_owned())
        .collect()
}

#[test]
fn tab_on_the_read_back_selects_the_links_of_the_goal_then_of_the_terms_in_their_order() {
    let sandbox = Sandbox::new();
    let asks = json!([
        answered(
            ask(3, "The [[accent]]", &[("a", "the accent"), ("b", "none")]),
            "a"
        ),
        answered_own(
            fourth(),
            "a step darker",
            &["darker, as [[notes/cursor|the cursor]] reads"],
        ),
        read_back_ask(5),
    ]);
    let (host, mut app) = read_back_with(&sandbox, &fixture("host"), asks);
    let line = fs::read_to_string(fixture("host/watch-project.jsonl")).unwrap();
    let store: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    let mut parley = store["value"]["parleys"][0].clone();
    parley["goal"] = json!("Each level shows in its own [[shade]], so the eye finds it");
    push_store(&host, json!({ "parleys": [parley] }));
    wait_until(
        &mut app,
        "the goal with a link",
        |model| matches!(model.view(), View::Parley(view) if view.links().len() == 3),
    );
    assert_eq!(
        screen_of(&app, 100, 20)[19].trim(),
        "enter ok · t correct · ? explain · A artifact · tab link · ↑↓ scroll · esc back"
    );

    let mut shown = Vec::new();
    for _ in 0..4 {
        press(&mut app, KeyCode::Tab);
        shown.push(selected_text(&app));
    }
    assert_eq!(shown, ["shade", "accent", "the cursor", "shade"]);

    // `enter` opens the selected link, and writes no `ok`: the vault has no such note.
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        screen_of(&app, 100, 20)[19].trim(),
        "no note shade in the vault"
    );
    assert!(host.requests_of("ask", &mut app, 0).is_empty());
}

#[test]
fn the_keys_of_the_read_back_and_enter_writes_ok() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));

    // A key of an option of an old question, or another character, opens no draft.
    presses(&mut app, &[KeyCode::Char('b'), KeyCode::Char('-')]);
    assert_eq!(app.model().draft(), None);
    // A digit selects a project, as everywhere.
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.model().draft(), None);

    // `t` opens an empty draft, where `A`, `?` and a digit type, send nothing and keep the project.
    let project = app.model().selected_host().clone();
    press(&mut app, KeyCode::Char('t'));
    let draft = app.model().draft().unwrap();
    assert_eq!(
        (draft.prompt.as_str(), draft.text.as_str()),
        ("your own words", "")
    );
    presses(
        &mut app,
        &[KeyCode::Char('A'), KeyCode::Char('?'), KeyCode::Char('1')],
    );
    assert_eq!(app.model().draft().unwrap().text, "A?1");
    assert_eq!(*app.model().selected_host(), project);
    assert!(matches!(app.model().view(), View::Parley(_)));
    press(&mut app, KeyCode::Esc);
    assert!(host.requests_of("input", &mut app, 0).is_empty());

    // `?` asks about the terms, with no ask number.
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["?\nview: 96x27"]
    );
    idle(&host, &mut app);

    // `enter` writes `ok` to the read-back, the fifth ask.
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "slug": SLUG, "n": 5, "answer": "ok" })]
    );
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "sent ok · the parley works · esc back")
    );
    assert_eq!(host.requests_of("input", &mut app, 1).len(), 1);
}

#[test]
fn a_correction_on_the_read_back_writes_own_words_and_shows_under_the_terms() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));

    press(&mut app, KeyCode::Char('t'));
    typed(&mut app, "no 3");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "slug": SLUG, "n": 5, "answer": "own", "label": "no 3", "words": ["no 3"] })]
    );
    assert_eq!(inputs(&host), Vec::<Value>::new());

    let rows = screen_of(&app, 100, 30);
    let at = rows.iter().position(|row| row.trim() == "no 3").unwrap();
    assert_eq!(marked_rows_of(&app, 100, 30), [at as u16]);
}

#[test]
fn a_correction_that_changes_only_the_goal_shows_the_new_goal() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));

    press(&mut app, KeyCode::Char('t'));
    typed(&mut app, "go");
    press(&mut app, KeyCode::Enter);
    answers(&host, &mut app, 1);

    // The envoy changes the goal, and asks a new read-back.
    let goal =
        "Each level of the map shows in its own shade, so a box tells its level by its shade";
    push_store(
        &host,
        json!({
            "parleys": [store_parley("open", goal)],
            "asks": [answered(read_back_ask(5), "own"), read_back_ask(6)],
        }),
    );
    host.push_watch("c0ffee02", &said(50, "The goal changed."));

    until(
        || {
            app.receive(Duration::from_millis(50));
            let rows = screen_of(&app, 100, 30);
            (rows[2].contains("so a box tells its level by its shade")
                && rows[29].contains("enter ok · t correct"))
            .then_some(())
        },
        || "no new goal on the read-back".to_owned(),
    );

    press(&mut app, KeyCode::Enter);
    assert_eq!(
        answers(&host, &mut app, 2)[1],
        json!({ "slug": SLUG, "n": 6, "answer": "ok" })
    );
}

#[test]
fn a_correction_that_the_envoy_writes_on_its_ask_keeps_one_term_in_its_place() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));
    let correction = "2: one hue, lighter at each level";

    press(&mut app, KeyCode::Char('t'));
    typed(&mut app, correction);
    press(&mut app, KeyCode::Enter);
    answers(&host, &mut app, 1);

    // The envoy writes the new answer on the ask 2, and asks a new read-back.
    let line = fs::read_to_string(fixture("parley/corrected.jsonl")).unwrap();
    host.push("watch-project", line.trim_end());
    host.push_watch("c0ffee02", &said(50, "The shades changed."));
    wait_until(&mut app, "the new read-back", |model| {
        matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle
            && view.parley().and_then(Parley::read_back).is_some_and(|ask| ask.n == 6))
    });

    let View::Parley(view) = app.model().view() else {
        panic!("no parley view");
    };
    let terms = view.parley().unwrap().terms();
    assert_eq!(
        terms
            .iter()
            .map(|term| (term.n, term.label.as_str()))
            .collect::<Vec<_>>(),
        [
            (1, "5 levels, one shade each, as the workflows nest today"),
            (2, "one hue, lighter at each level"),
            (3, "the accent of the theme"),
            (
                4,
                "the muted color of the theme, a step darker on the selected line"
            ),
        ]
    );
    for width in [40, 100, 160] {
        let heading = format!("Parley read-back after a correction ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_arrows_scroll_the_terms_and_stop_at_their_ends() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = read_back(&sandbox, &fixture("host"));
    // A terminal of 40 columns and 10 rows has 7 rows for the 17 lines of the goal and the terms.
    app.update(&Event::Resize(40, 10));
    let body = |app: &App| screen_of(app, 40, 10)[2..9].to_vec();
    let top = body(&app);
    assert_eq!(top[0].trim(), "goal  Each level of the map shows in");

    press(&mut app, KeyCode::Up);
    assert_eq!(body(&app), top);

    for _ in 0..15 {
        press(&mut app, KeyCode::Down);
    }
    let bottom = body(&app);
    assert_eq!(bottom[6].trim(), "line, so the cursor reads");

    press(&mut app, KeyCode::Up);
    assert_eq!(body(&app)[6].trim(), bottom[5].trim());
}

/// The store event that makes the parley a contract, with its read-back answered `ok`.
fn contract() -> Value {
    json!({
        "parleys": [store_parley("contract", GOAL)],
        "asks": [answered(read_back_ask(5), "ok")],
    })
}

#[test]
fn the_contract_stops_the_envoy_and_enter_opens_the_new_screen_on_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));

    press(&mut app, KeyCode::Enter);
    answers(&host, &mut app, 1);
    push_store(&host, contract());
    host.push("watch-tree", &saving("done"));

    let stop = host.requests_of("stop", &mut app, 1);
    assert_eq!(stop.len(), 1);
    assert_eq!(
        (stop[0]["caller"].as_str(), stop[0]["handle"].as_str()),
        (Some("512"), Some("c0ffee02"))
    );

    // The envoy ends; its view keeps the terms, with no error.
    let ended = json!({ "event": { "change": {}, "child": child("ended") } });
    host.push_watch("c0ffee02", &ended.to_string());
    wait_until(
        &mut app,
        "a stopped envoy",
        parley_in(ParleyState::Ended("The envoy stopped".to_owned())),
    );
    assert_eq!(app.model().alert(), None);
    for width in [40, 100, 160] {
        let heading = format!("Parley contract ({width} columns)");
        let n = if heading.contains("marks") {
            if width == 40 { 19 } else { 18 }
        } else {
            6
        };
        eprintln!(
            "## {heading}\n\n```text\n{}\n```\n",
            screen_of(&app, width, n).join("\n")
        );
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    // No key sends to the envoy.
    presses(
        &mut app,
        &[KeyCode::Char('a'), KeyCode::Char('?'), KeyCode::Char('A')],
    );
    assert_eq!(app.model().draft(), None);
    assert_eq!(inputs(&host), Vec::<Value>::new());
    assert_eq!(asks(&host).len(), 1);

    // The host gives the contract its work item, which the new screen selects.
    push_store(
        &host,
        json!({ "items": [{
            "id": 9, "title": "Decide the levels and shades", "state": "open", "stage": "ready", "needsYou": false,
            "at": 1, "by": "cli",
            "edges": [{ "from": format!("parley:{SLUG}"), "kind": "shapes", "to": "item:9", "at": 1, "by": "cli" }]
        }] }),
    );
    wait_until(&mut app, "the item of the contract", |model| {
        model.store_items().iter().any(|item| item.id == 9)
    });
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the item", |model| !model.items().is_empty());
    let View::New(view) = app.model().view() else {
        panic!("no new screen");
    };
    assert_eq!((view.focus, &view.with), (Section::With, &With::Khan));
    let items = app.model().items();
    let item = view.cursor(&items).map(|index| items[index].item.id);
    assert_eq!(item, Some(9));
    assert_eq!(host.requests_of("stop", &mut app, 1).len(), 1);
}

/// The event of the watch of the tree of the fixtures, with `change` applied to the node of the envoy `c0ffee02`.
fn tree_with(change: impl Fn(&mut Value)) -> String {
    let tree: Value = serde_json::from_str(
        &fs::read_to_string(fixture("host").join("watch-tree.jsonl")).unwrap(),
    )
    .unwrap();
    let mut nodes = tree["value"]["nodes"].clone();
    for node in nodes.as_array_mut().unwrap() {
        if node["id"] == "c0ffee02" {
            change(node);
        }
    }

    json!({ "event": { "nodes": nodes } }).to_string()
}

/// The event of the watch of the tree of the fixtures, with the todo `Save to the vault` of an ask in `state` on the
/// envoy `c0ffee02`.
fn saving(state: &str) -> String {
    tree_with(|node| {
        node["todos"] =
            json!([{ "id": 1, "text": "Save to the vault: Which shade?", "state": state }]);
    })
}

/// Whether the envoy `c0ffee02` in the watch of the tree has an open or doing todo.
fn saves(model: &Model) -> bool {
    model.host().watched().is_some_and(|watch| {
        watch
            .children
            .iter()
            .any(|node| node.id == "c0ffee02" && !node.settled)
    })
}

#[test]
fn the_contract_stops_no_envoy_that_saves_to_the_vault() {
    for state in ["open", "doing"] {
        let sandbox = Sandbox::new();
        let (host, mut app) = read_back(&sandbox, &fixture("host"));
        host.push("watch-tree", &saving(state));
        wait_until(&mut app, "the todo of the save", saves);

        push_store(&host, contract());
        wait_until(&mut app, "the contract", at_stage(Stage::Contract));
        app.receive(Duration::from_millis(300));
        let stops: Vec<Value> = host
            .requests()
            .into_iter()
            .filter(|request| request["type"] == "stop")
            .collect();
        assert_eq!(stops, Vec::<Value>::new(), "{state}");

        // Once the save ends, the envoy stops, once.
        host.push("watch-tree", &saving("done"));
        let stops = host.requests_of("stop", &mut app, 1);
        assert_eq!(stops[0]["handle"], "c0ffee02", "{state}");
        host.push("watch-tree", &saving("done"));
        app.receive(Duration::from_millis(300));
        assert_eq!(host.requests_of("stop", &mut app, 1).len(), 1, "{state}");
    }
}

#[test]
fn a_live_envoy_of_a_contract_stops_once_the_store_ends_the_contract() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));
    host.push("watch-tree", &saving("open"));
    wait_until(&mut app, "the todo of the save", saves);
    push_store(&host, contract());
    wait_until(&mut app, "the contract", at_stage(Stage::Contract));

    press(&mut app, KeyCode::Esc);
    let needs_you = |model: &Model| {
        model
            .home()
            .iter()
            .filter(|line| line.mark() == Mark::NeedsYou)
            .count()
    };
    let before = needs_you(app.model());
    assert!(host.requests_of("stop", &mut app, 0).is_empty());

    push_store(&host, json!({ "parleys": [store_parley("done", GOAL)] }));
    let stops = host.requests_of("stop", &mut app, 1);
    assert_eq!(stops[0]["handle"], "c0ffee02");
    assert!(app.model().home().iter().all(|line| !matches!(
        line,
        HomeLine::Agent(agent) if agent.id == "c0ffee02"
    )));
    assert!(needs_you(app.model()) <= before);
    for row in screen_of(&app, 100, 10) {
        assert!(!row.contains(SLUG), "{row}");
    }

    host.push("watch-tree", &saving("open"));
    app.receive(Duration::from_millis(300));
    assert_eq!(host.requests_of("stop", &mut app, 1).len(), 1);
}

#[test]
fn a_stop_that_fails_shows_its_error() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    fs::remove_file(fixtures.join("stop.jsonl")).unwrap();
    let (host, mut app) = read_back(&sandbox, &fixtures);

    press(&mut app, KeyCode::Enter);
    answers(&host, &mut app, 1);
    push_store(&host, contract());
    host.push("watch-tree", &saving("done"));
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("Unknown request: stop".to_owned()))
    );
}

/// The asks 3 and 4 of the fixtures, answered: the parley has no open ask.
fn all_answered() -> Value {
    json!({ "asks": [answered(third(), "a"), answered(fourth(), "b")] })
}

#[test]
fn a_parley_with_no_open_ask_shows_the_last_answer_of_the_envoy() {
    let sandbox = Sandbox::new();
    let (host, mut app) = home(&sandbox);
    push_store(&host, all_answered());
    wait_until(&mut app, "no open ask", stored_at(Stage::Waiting));
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the parley", parley_in(ParleyState::Idle));
    host.push_watch(
        "c0ffee02",
        &said(
            49,
            "The four asks have their answers. I write the read-back now.",
        ),
    );
    wait_until(
        &mut app,
        "the answer",
        |model| matches!(model.view(), View::Parley(view) if view.aside.as_ref().is_some_and(|aside| aside.text.starts_with("The four"))),
    );

    for width in [40, 100, 160] {
        let heading = format!("Parley with no open ask ({width} columns)");
        let n = if heading.contains("marks") {
            if width == 40 { 19 } else { 18 }
        } else {
            6
        };
        eprintln!(
            "## {heading}\n\n```text\n{}\n```\n",
            screen_of(&app, width, n).join("\n")
        );
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    // `a` opens an empty draft to the envoy, which goes as an input, and `?` asks with no ask number.
    press(&mut app, KeyCode::Char('a'));
    typed(&mut app, "go on");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["go on\nview: 96x27"]
    );
    idle(&host, &mut app);
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 2))[1],
        "?\nview: 96x27"
    );
    assert_eq!(asks(&host), Vec::<Value>::new());
}

#[test]
fn a_parley_that_works_with_no_open_ask_says_so() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    let path = fixtures.join("watch-c0ffee02.jsonl");
    let mut reply: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    reply["value"]["view"]["entries"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    fs::write(&path, format!("{reply}\n")).unwrap();
    let (host, mut app) = home_with(&sandbox, &fixtures);
    push_store(&host, all_answered());
    wait_until(&mut app, "no open ask", stored_at(Stage::Waiting));

    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the parley", parley_in(ParleyState::Idle));

    // The envoy works, in its watch and in the tree.
    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    host.push(
        "watch-tree",
        &tree_with(|node| node["state"] = json!("busy")),
    );
    wait_until(&mut app, "a busy parley", |model| {
        parley_in(ParleyState::Busy)(model)
            && model
                .home_agent("c0ffee02")
                .is_some_and(|agent| agent.state == AgentState::Busy)
    });

    for width in [40, 100, 160] {
        let heading = format!("Parley at work ({width} columns)");
        let n = if heading.contains("marks") {
            if width == 40 { 19 } else { 18 }
        } else {
            6
        };
        eprintln!(
            "## {heading}\n\n```text\n{}\n```\n",
            screen_of(&app, width, n).join("\n")
        );
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    let mut terminal = terminal(100, 6);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(3, 2)].fg, MUTED);
}

#[test]
fn a_wrapped_line_of_a_view_starts_at_the_column_of_its_first_line() {
    let sandbox = Sandbox::new();
    let mut which = ask(3, "Which?", &[("a", "yes"), ("b", "no")]);
    which["view"] = json!(
        "README.md\n    an indented line that is much wider than the room of the view at forty columns"
    );
    let (_host, app) = open_on_question(&sandbox, which);

    assert_eq!(
        screen_of(&app, 40, 16)[2..7],
        [
            "  README.md",
            "      an indented line that is much",
            "      wider than the room of the view at",
            "      forty columns",
            "",
        ]
        .map(|row| format!("{row:40}"))
    );
}

#[test]
fn home_shows_a_parley_that_reads_its_terms_back() {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.read("orda", Ok(Runs::default()));
    let store = store_event(json!({
        "parleys": [store_parley("open", GOAL)],
        "asks": read_back_asks(),
    }));
    model.set_store(Link::Watched(Served::Store(
        serde_json::from_value(store).unwrap(),
    )));
    model.set_host(parley_tree());

    assert_eq!(
        model_screen(&model, 100, 5)[2],
        format!(
            " ?  parley    Decide the levels and shades{}read-back ",
            " ".repeat(48)
        )
    );
}

/// A view of a question with a table with bold in its heading and one row longer than the others.
const TABLE: &str = "| **option** | lines | cost |
|---|---|---|
| a | 5 | none |
| b | 12 | a second file to keep |";

/// An explanation of the question of `TABLE`, with bold and a list item that wraps at 40 columns.
const EXPLAINED: &str = "**Option a:** five levels in one file.
- **Gains:** each level of the map gets its own shade.";

/// The app with the parley view open on the question of `TABLE`, after `?` and its answer `EXPLAINED`.
fn explained(sandbox: &Sandbox) -> (Host, App) {
    let mut table = ask(
        3,
        "Which one do you keep?",
        &[
            ("a", "five levels in one file"),
            ("b", "twelve lines in two files"),
        ],
    );
    table["plan"] = json!("a");
    table["view"] = json!(TABLE);
    let (host, mut app) = open_on_question(sandbox, table);
    press(&mut app, KeyCode::Char('?'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &said(49, EXPLAINED));
    wait_until(&mut app, "the explanation", aside(EXPLAINED));

    (host, app)
}

#[test]
fn bold_and_tables_of_a_question_and_an_answer_show_with_no_marks() {
    let sandbox = Sandbox::new();
    let (_host, app) = explained(&sandbox);

    for width in [40, 100, 160] {
        let heading = format!("Parley with marks ({width} columns)");
        let n = if heading.contains("marks") {
            if width == 40 { 19 } else { 18 }
        } else {
            6
        };
        eprintln!(
            "## {heading}\n\n```text\n{}\n```\n",
            screen_of(&app, width, n).join("\n")
        );
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_text_between_two_stars_is_bold_and_keeps_its_color() {
    let sandbox = Sandbox::new();
    let (_host, app) = explained(&sandbox);
    let mut terminal = terminal(100, 17);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();

    assert!(rows(&terminal).iter().all(|row| !row.contains("**")));
    assert_eq!(
        bold_split(buffer, 10),
        (
            "Option a:".to_owned(),
            "    five levels in one file.".to_owned()
        )
    );
    assert_eq!(
        bold_split(buffer, 11),
        (
            "Gains:".to_owned(),
            "   -  each level of the map gets its own shade.".to_owned()
        )
    );
    assert_eq!(bold_split(buffer, 2).0, "option");
    assert_eq!(buffer[(5, 10)].fg, Color::Reset);
}

#[test]
fn artifact_on_the_read_back_sends_artifact() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"));

    press(&mut app, KeyCode::Char('A'));
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["A\nview: 96x27"]
    );
}

/// The ask 3 with the title `Which way?`, the view `view`, and two options.
fn which_way(view: Option<&str>) -> Value {
    let mut which = ask(
        3,
        "Which way?",
        &[("a", "the first way"), ("b", "the second way")],
    );
    if let Some(view) = view {
        which["view"] = json!(view);
    }
    which
}

/// Presses `A` on the parley view of `app`, and gives it the answer `LINK`.
fn artifact(host: &Host, app: &mut App) {
    press(app, KeyCode::Char('A'));
    host.requests_of("input", app, 1);
    host.push_watch("c0ffee02", &said(50, LINK));
    wait_until(app, "the link", aside(LINK));
}

#[test]
fn a_long_question_shows_the_answer_to_artifact_and_the_options_and_scrolls() {
    let sandbox = Sandbox::new();
    let sketch: Vec<String> = (1..=35).map(|n| format!("row {n} of the sketch")).collect();
    let (host, mut app) = open_on_question(&sandbox, which_way(Some(&sketch.join("\n"))));
    app.update(&Event::Resize(120, 34));
    artifact(&host, &mut app);

    let rows: Vec<String> = screen_of(&app, 120, 34)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[21..33],
        [
            "row 33 of the sketch",
            "row 34 of the sketch",
            "row 35 of the sketch",
            "",
            "Which way?",
            "",
            "answer to A",
            LINK,
            "",
            "a  the first way",
            "b  the second way",
            "c  your own words",
        ]
    );
    assert_eq!(
        rows[33],
        "a b c answer · ? explain · A artifact · ↑↓ scroll · esc back"
    );

    presses(&mut app, &[KeyCode::Up; 40]);
    assert_eq!(screen_of(&app, 120, 34)[2].trim(), "row 1 of the sketch");

    presses(&mut app, &[KeyCode::Down; 40]);
    assert_eq!(screen_of(&app, 120, 34)[32].trim(), "c  your own words");
}

#[test]
fn the_answer_to_artifact_is_its_own_lines_between_the_question_and_the_options() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on_question(&sandbox, which_way(None));
    artifact(&host, &mut app);

    for height in [34, 60] {
        app.update(&Event::Resize(120, height));
        let rows: Vec<String> = screen_of(&app, 120, height)
            .iter()
            .map(|row| row.trim().to_owned())
            .collect();
        assert_eq!(
            rows[2..11],
            [
                "Which way?",
                "",
                "answer to A",
                LINK,
                "",
                "a  the first way",
                "b  the second way",
                "c  your own words",
                "",
            ],
            "at 120x{height}"
        );
    }
}

/// The plan of finding 14: at 50 columns, a first-row rule puts `my plan` between two of its words.
const PLAN: &str = "# Print a greeting, above the print line";

#[test]
fn my_plan_ends_the_last_row_of_the_plan() {
    let sandbox = Sandbox::new();
    let mut question = ask(
        3,
        "Where does the greeting go?",
        &[("a", PLAN), ("b", "below it")],
    );
    question["plan"] = json!("a");
    let (_host, app) = open_on_question(&sandbox, question);

    assert_eq!(
        screen_of(&app, 50, 9)[2..7],
        [
            "  Where does the greeting go?",
            "",
            "  a  # Print a greeting, above the print",
            "     line                                  my plan",
            "  b  below it",
        ]
        .map(|row| format!("{row:50}"))
    );

    for width in [40u16, 100, 160] {
        let rows = screen_of(&app, width, 10);
        let first = rows
            .iter()
            .position(|row| row.trim_start().starts_with("a  #"))
            .unwrap();
        let last = rows
            .iter()
            .position(|row| row.trim_start().starts_with("b  below"))
            .unwrap()
            - 1;
        let edge = if width < 60 { "my plan" } else { "my plan " };
        assert!(rows[last].ends_with(edge), "{width}: {rows:?}");
        let words: Vec<&str> = rows[first..=last]
            .iter()
            .flat_map(|row| row.split_whitespace())
            .collect();
        let plan: Vec<&str> = PLAN.split_whitespace().chain(["my", "plan"]).collect();
        assert_eq!(
            words,
            ["a"].into_iter().chain(plan).collect::<Vec<_>>(),
            "{width}"
        );
    }
}

#[test]
fn a_tab_in_a_question_shows_as_four_spaces_and_its_line_wraps_at_its_column() {
    let sandbox = Sandbox::new();
    let question = ask(
        3,
        "Keep this block?\n\tone two three four five six seven eight nine ten",
        &[("a", "keep it"), ("b", "drop it")],
    );
    let (_host, app) = open_on_question(&sandbox, question);

    // The tab takes 4 columns, so the line wraps at 40 columns, and goes on at the column of its text.
    let wrapped = [
        "  Keep this block?",
        "      one two three four five six seven",
        "      eight nine ten",
        "",
    ];
    // The view is one column in from 100 columns.
    let whole = [
        "   Keep this block?",
        "       one two three four five six seven eight nine ten",
        "",
        "   a  keep it",
    ];
    for (width, shown) in [(40, wrapped), (100, whole), (160, whole)] {
        let rows: Vec<String> = screen_of(&app, width, 12)[2..6]
            .iter()
            .map(|row| row.trim_end().to_owned())
            .collect();
        assert_eq!(rows, shown, "{width} columns");
    }
}

#[test]
fn a_long_answer_to_explain_opens_at_its_label() {
    let mut model = asked();
    assert!(model.parley_key('?', ROOM).is_some());
    model.heard(ParleyState::Busy, &[asked_answer()]);
    let explanation = Said {
        entry: Id::Number(2),
        text: "The request has two parts: a --version flag and a small README.\n\n\
            - Yes keeps the map as it is today, with one shade for each level of the runs.\n\
            - No drops the map, and the levels show as a plain list.\n\n\
            Both keep the keys of the map."
            .to_owned(),
    };
    model.heard(ParleyState::Idle, &[asked_answer(), explanation]);

    let heading = "Parley with a long answer to ? (50 columns)";
    assert_eq!(model_screen(&model, 50, 12), screen(heading), "{heading}");

    // `↓` scrolls from the row that shows, by one row.
    let View::Parley(view) = model.view() else {
        panic!("no parley view");
    };
    let room = orda::views::parley_size(Size::new(50, 12));
    let (first, overflow) = orda::views::parley::shown(view, room);
    assert!(first < overflow, "{first} {overflow}");
    model.scroll_parley(Move::Down, first, overflow);
    let rows = model_screen(&model, 50, 12);
    assert_eq!(rows[2], screen(heading)[3], "{rows:#?}");
    assert!(
        !rows.iter().any(|row| row.contains("answer to ?")),
        "{rows:#?}"
    );
}

/// The view of the option `b` of the ask of `option_views`.
const B_VIEW: &str =
    "The [[map]] shades **5 levels**:\n- campaign, ship, rpi, implement and the agent under them";

/// The ask 3 of the fixtures with the option `a` with no view, and the option `b`, the plan, with `view`.
fn option_views(view: &str) -> Value {
    let mut ask = ask(
        3,
        "How many levels get a shade in the map?",
        &[
            ("a", "3 levels: your chain, a workflow, an agent"),
            ("b", "5 levels, one shade each"),
        ],
    );
    ask["plan"] = json!("b");
    ask["options"][1]["view"] = json!(view);
    ask
}

/// The rows of `app` at 100 columns and 13 rows, with no trailing spaces.
fn trimmed_rows(app: &App) -> Vec<String> {
    screen_of(app, 100, 13)
        .iter()
        .map(|row| row.trim_end().to_owned())
        .collect()
}

#[test]
fn the_view_of_an_option_shows_under_its_label_and_its_links_count() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on_question(&sandbox, option_views(B_VIEW));

    check_screens(&app, "Parley with option views");
    let View::Parley(view) = app.model().view() else {
        panic!("no parley view");
    };
    assert_eq!(view.links(), ["map"]);

    // An option with a view that is empty or only spaces has no view rows.
    for blank in ["", "   "] {
        push_store(&host, json!({ "asks": [option_views(blank)] }));
        wait_until(
            &mut app,
            "the option with no view",
            |model| matches!(model.view(), View::Parley(view) if view.ask().is_some_and(|ask| ask.options[1].label == "5 levels, one shade each" && ask.options[1].view.is_none())),
        );
        assert_eq!(
            trimmed_rows(&app)[1..8],
            [
                "",
                "   How many levels get a shade in the map?",
                "",
                "   a  3 levels: your chain, a workflow, an agent",
                &format!("   b  5 levels, one shade each{}my plan", " ".repeat(62)),
                "   c  your own words",
                "",
            ],
            "{blank:?}"
        );
    }
}

#[test]
fn the_rows_of_an_option_view_scroll_and_take_no_mark_of_the_sent_answer() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on_question(&sandbox, option_views(B_VIEW));
    // 10 rows hold the question with no view rows, but not with them.
    app.update(&Event::Resize(100, 10));

    let rows = screen_of(&app, 100, 10);
    assert_eq!(
        rows[9].trim(),
        "a b c answer · ? explain · A artifact · tab link · ↑↓ scroll · esc back"
    );
    assert_eq!(rows[8].trim(), "c  your own words");
    press(&mut app, KeyCode::Up);
    let up = screen_of(&app, 100, 10);
    assert_eq!(up[3..9], rows[2..8]);

    press(&mut app, KeyCode::Char('b'));
    answers(&host, &mut app, 1);
    let rows = screen_of(&app, 100, 10);
    let b = rows
        .iter()
        .position(|row| row.trim_start().starts_with("b  5 levels"))
        .expect("no row of b") as u16;
    assert_eq!(marked_rows_of(&app, 100, 10), [b]);
}

#[test]
fn the_view_of_an_option_parses_and_a_blank_one_is_no_view() {
    let mut levels = ask(
        3,
        "How many levels get a shade in the map?",
        &[("a", "one"), ("b", "two"), ("c", "three"), ("d", "four")],
    );
    levels["options"][0]["view"] = json!("after a");
    levels["options"][1]["view"] = json!("");
    levels["options"][2]["view"] = json!("  ");
    let store: Store = serde_json::from_value(store_event(json!({
        "parleys": [store_parley("open", GOAL)],
        "asks": [levels],
    })))
    .unwrap();

    let parleys = Parley::of(&store);
    let question = parleys[0].question().expect("no question");
    let views: Vec<_> = question
        .ask
        .options
        .iter()
        .map(|option| option.view.as_deref())
        .collect();
    assert_eq!(views, [Some("after a"), None, None, None]);
}
