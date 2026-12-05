use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;
use orda::model::knowledge::{KnowledgeLine, Section, StoreView};
use orda::model::lone::LoneAsk;
use orda::model::parley::ParleyState;
use orda::model::wiki::{self, Target};
use orda::model::{Agent, AgentPlace, AgentState, HomeKey, HomeLine, Mark, Model, Role, View};
use orda::project::Store;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::style::{Color, Modifier};
use serde_json::{Value, json};

use crate::support::{
    Host, Sandbox, draw, fixtures_from, press, replace, screen, screen_of, select, shift_tab,
    shown_knowledge, store_event, terminal, wait_until,
};

/// The handle of khan in the fixtures of `host`, whose conversation is `31`.
const KHAN: &str = "7f3a9c01";

/// The ID of the open ask of khan in the fixtures of `ask`.
const ASK: u64 = 5;

/// The fixtures of `host` with the store of `ask`: the parley of `host`, and the asks with no parley `5`, open, of the
/// conversation `31` of khan, `6`, open, of a run, `7`, answered, and `8`, dropped. With `idle`, khan is idle in its
/// watch, so that the ask view takes keys.
fn fixtures(sandbox: &Sandbox, idle: bool) -> PathBuf {
    let fixtures = fixtures_from(sandbox, "ask");
    if idle {
        replace(
            &fixtures.join(format!("watch-{KHAN}.jsonl")),
            "\"state\":\"busy\"",
            "\"state\":\"idle\"",
        );
    }
    fixtures
}

/// The app on the project `orda` with the host of `fixtures`, in a terminal of 100 columns and 30 rows, on home with its
/// agents and the ask of khan.
fn home_with(sandbox: &Sandbox, fixtures: &Path) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", fixtures);
    let mut app = crate::support::start(sandbox);
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "the ask of khan", |model| {
        !model.reading()
            && model.agents().len() == 2
            && model
                .asks()
                .iter()
                .any(|ask| ask.id == ASK && ask.khan.is_some())
    });

    (host, app)
}

/// The app of `home_with` with the cursor on the ask, after `key` opens its view, and the view takes keys.
fn open(sandbox: &Sandbox, key: KeyCode) -> (Host, App) {
    let (host, mut app) = home_with(sandbox, &fixtures(sandbox, true));
    select(&mut app, HomeKey::Ask(ASK));
    press(&mut app, key);
    wait_until(
        &mut app,
        "the ask view of an idle khan",
        ask_in(ParleyState::Idle),
    );

    (host, app)
}

/// Whether the ask view shows, with its agent in `state`.
fn ask_in(state: ParleyState) -> impl Fn(&Model) -> bool {
    move |model| matches!(model.view(), View::Parley(view) if view.lone().is_some() && view.state == state)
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

/// The requests of the type `kind` that the host got.
fn requests(host: &Host, kind: &str) -> Vec<Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == kind)
        .collect()
}

/// The key line of `app` at 100 columns and 30 rows, with no margin.
fn key_line(app: &App) -> String {
    screen_of(app, 100, 30)[29].trim().to_owned()
}

/// The ask 5 of the fixtures in `state`, with `fields`.
fn ask_five(state: &str, fields: Value) -> Value {
    let mut ask = json!({
        "id": ASK,
        "title": "Ship item 2 before the review of item 1 ends?",
        "kind": "your call",
        "options": [
            { "key": "a", "label": "yes: the two items change other files" },
            { "key": "b", "label": "no: wait for the review of item 1" },
        ],
        "asker": "31",
        "state": state,
        "at": 1_794_575_554_000_u64,
        "by": "orda",
    });
    for (key, value) in fields.as_object().unwrap() {
        ask[key] = value.clone();
    }
    ask
}

/// Pushes the store event with the lists of `value` on the watch of the store.
fn push_store(host: &Host, value: Value) {
    host.push(
        "watch-project",
        &json!({ "event": store_event(value) }).to_string(),
    );
}

/// The line of khan of home with the conversation `conversation`.
fn khan(conversation: Option<&str>) -> Agent {
    Agent {
        id: KHAN.to_owned(),
        role: Role::Khan,
        title: "orda: agents".to_owned(),
        state: AgentState::Idle,
        place: AgentPlace::State,
        todos: Vec::new(),
        since: None,
        conversation: conversation.map(str::to_owned),
        labels: Vec::new(),
    }
}

#[test]
fn the_asks_with_no_parley_are_the_open_asks_that_no_run_asks_each_with_its_khan() {
    let line: Value = serde_json::from_str(
        &std::fs::read_to_string(crate::support::fixture("ask/watch-project.jsonl")).unwrap(),
    )
    .unwrap();
    let store: Store = serde_json::from_value(line["value"].clone()).unwrap();

    let asks = LoneAsk::of(&store, &[khan(Some("31"))]);
    let shown: Vec<_> = asks
        .iter()
        .map(|ask| (ask.id, ask.asker.as_str(), ask.khan.as_deref()))
        .collect();
    // The asks of the parley, of the run, and the answered and dropped asks have no line.
    assert_eq!(shown, [(ASK, "31", Some(KHAN))]);
    assert_eq!(asks[0].ask.options.len(), 2);
    assert_eq!(asks[0].ask.plan, Some('b'));

    // With no khan of that conversation, no agent asks it.
    let asks = LoneAsk::of(&store, &[khan(Some("32")), khan(None)]);
    assert_eq!(asks[0].khan, None);
}

#[test]
fn home_shows_the_open_ask_of_khan_after_the_parleys() {
    let sandbox = Sandbox::new();
    let (_host, app) = home_with(&sandbox, &fixtures(&sandbox, false));

    let home = app.model().home();
    assert!(matches!(home[1], HomeLine::Ask(ask) if ask.id == ASK));
    assert_eq!(home[1].key(), HomeKey::Ask(ASK));
    for width in [40, 100, 160] {
        let heading = format!("Home with an ask ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn an_idle_khan_that_waits_for_its_ask_has_no_line_and_the_ask_counts_once() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox, true);
    replace(
        &fixtures.join("watch-tree.jsonl"),
        r#""name":"khan","kind":"agent","labels":["item:9"],"state":"busy""#,
        r#""name":"khan","kind":"agent","labels":["item:9"],"state":"idle""#,
    );
    let (_host, app) = home_with(&sandbox, &fixtures);

    let home = app.model().home();
    assert!(
        home.iter()
            .all(|line| !matches!(line, HomeLine::Agent(agent) if agent.id == KHAN)),
        "{home:?}"
    );
    assert_eq!(home[1].key(), HomeKey::Ask(ASK));
    for width in [40, 100, 160] {
        let heading = format!("Home with an ask of an idle khan ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_counts_of_home_count_the_lines_of_home_with_an_ended_khan_and_an_answered_ask() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox, false);
    replace(
        &fixtures.join("watch-tree.jsonl"),
        r#""name":"khan","kind":"agent","labels":["item:9"],"state":"busy""#,
        r#""name":"khan","kind":"agent","labels":["item:9"],"state":"ended""#,
    );
    replace(
        &fixtures.join("watch-project.jsonl"),
        r#""asker":"31","state":"open""#,
        r#""asker":"31","state":"answered","author":{"kind":"user"},"answer":"b""#,
    );
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "home with the envoy", |model| {
        !model.reading() && model.agents().len() == 1 && model.live() > 0
    });
    drop(host);

    let model = app.model();
    let home = model.home();
    // No line of khan and no line of the ask: the one line that needs you and the one live agent are the idle envoy.
    assert!(
        home.iter().all(|line| !matches!(line, HomeLine::Ask(_))
            && !matches!(line, HomeLine::Agent(agent) if agent.id == KHAN)),
        "{home:?}"
    );
    let needs = home
        .iter()
        .filter(|line| line.mark() == Mark::NeedsYou)
        .count();
    let agents = home
        .iter()
        .filter(|line| matches!(line, HomeLine::Agent(_)))
        .count();
    assert_eq!((needs, agents, model.live()), (1, 1, 1), "{home:?}");
    let top = screen_of(&app, 100, 10)[0].clone();
    assert!(
        top.trim_end().ends_with("1 needs you · 1 live agent"),
        "{top}"
    );
}

/// An open rule of the store, which comes first on home.
fn open_rule() -> Value {
    json!({
        "id": 1, "name": "no-push", "kind": "conduct", "value": "Do not push without asking.", "status": "open",
        "saidBy": "user", "at": 1_794_575_570_000_u64, "by": "orda",
    })
}

#[test]
fn the_cursor_of_home_stays_on_its_line_when_a_line_comes_above_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = home_with(&sandbox, &fixtures(&sandbox, false));
    let at = |app: &App| app.model().home()[app.model().home_cursor()].key();
    let parley = HomeKey::Agent("c0ffee02".to_owned());

    // With no move, the cursor is on the first line, and stays on it.
    assert_eq!(at(&app), parley);
    push_store(&host, json!({ "rules": [open_rule()] }));
    wait_until(&mut app, "the open rule", |model| {
        matches!(model.home()[0].key(), HomeKey::Rule(1))
    });
    assert_eq!(app.model().home_cursor(), 1);
    assert_eq!(at(&app), parley);

    // When the line of the cursor goes, the cursor is on the first line, and stays on it.
    press(&mut app, KeyCode::Down);
    assert_eq!(at(&app), HomeKey::Ask(ASK));
    let mut removed = store_event(json!({}))["removed"].clone();
    removed["rules"] = json!([1]);
    push_store(
        &host,
        json!({ "asks": [ask_five("dropped", json!({}))], "removed": removed }),
    );
    wait_until(&mut app, "no ask and no open rule", |model| {
        model.asks().is_empty() && model.home()[0].key() == parley
    });
    assert_eq!(at(&app), parley);
    push_store(&host, json!({ "rules": [open_rule()] }));
    wait_until(&mut app, "the open rule again", |model| {
        matches!(model.home()[0].key(), HomeKey::Rule(1))
    });
    assert_eq!(at(&app), parley);
}

#[test]
fn a_new_ask_above_the_cursor_of_home_shows_a_notice_until_the_cursor_reaches_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = home_with(&sandbox, &fixtures(&sandbox, false));
    let at = |app: &App| app.model().home()[app.model().home_cursor()].key();
    let khan = HomeKey::Agent(KHAN.to_owned());
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(at(&app), khan);

    push_store(&host, json!({ "asks": [ask_five("dropped", json!({}))] }));
    wait_until(&mut app, "no ask", |model| model.asks().is_empty());
    push_store(&host, json!({ "asks": [ask_five("open", json!({}))] }));
    wait_until(&mut app, "the ask again", |model| !model.asks().is_empty());

    // The cursor stays on khan, and the top line counts the new ask above it.
    assert_eq!(at(&app), khan);
    for width in [40, 100, 160] {
        let heading = format!("Home with a new ask above the cursor ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    let mut terminal = terminal(100, 8);
    draw(&mut terminal, &app);
    let top = &crate::support::rows(&terminal)[0];
    let column = top[..top.find("↑ 1 new").unwrap()].chars().count() as u16;
    assert_eq!(
        terminal.backend().buffer()[(column, 0)].fg,
        Color::Rgb(0xb3, 0xa9, 0x50)
    );

    // The notice goes when the cursor reaches the ask.
    press(&mut app, KeyCode::Up);
    assert_eq!(at(&app), HomeKey::Ask(ASK));
    assert!(!screen_of(&app, 100, 8)[0].contains("new"));
}

#[test]
fn enter_on_the_ask_opens_its_view_with_khan_and_watches_khan() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    for width in [40, 100, 160] {
        let heading = format!("Ask ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    let watches = requests(&host, "watch");
    assert!(watches.iter().any(|watch| watch["handle"] == KHAN));

    // `esc` goes back to home with the cursor on the ask.
    press(&mut app, KeyCode::Esc);
    app.receive(Duration::from_millis(50));
    assert_eq!(app.model().view(), &View::Home);
    assert_eq!(app.model().home_cursor(), 1);
}

#[test]
fn t_on_the_ask_opens_its_view() {
    let sandbox = Sandbox::new();
    let (_host, app) = open(&sandbox, KeyCode::Char('t'));

    assert_eq!(app.model().mode(), orda::model::Mode::Letters);
}

#[test]
fn the_key_of_an_option_writes_the_answer_by_the_id_of_the_ask_and_home_drops_it_once_answered() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    press(&mut app, KeyCode::Char('b'));
    assert_eq!(key_line(&app), "sent b · khan works · esc back");
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "id": ASK, "answer": "b" })]
    );
    assert!(requests(&host, "input").is_empty());

    // The store answers the ask: the view goes back to home, which has no line for it.
    push_store(
        &host,
        json!({ "asks": [ask_five("answered", json!({ "author": { "kind": "user" }, "answer": "b" }))] }),
    );
    wait_until(&mut app, "home", |model| model.view() == &View::Home);
    assert!(app.model().asks().is_empty());
    assert!(
        !app.model()
            .home()
            .iter()
            .any(|line| matches!(line, HomeLine::Ask(_)))
    );
}

#[test]
fn own_words_write_an_answer_own_with_its_label_and_words() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    press(&mut app, KeyCode::Char('c'));
    assert_eq!(
        app.model().draft().map(|draft| draft.text.as_str()),
        Some("")
    );
    for char in "only after the tests".chars() {
        press(&mut app, KeyCode::Char(char));
    }
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({
            "id": ASK,
            "answer": "own",
            "label": "only after the tests",
            "words": ["only after the tests"],
        })]
    );
    assert_eq!(key_line(&app), "sent your words · khan works · esc back");
}

#[test]
fn a_question_mark_asks_khan_by_its_handle_and_a_does_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    press(&mut app, KeyCode::Char('A'));
    app.receive(Duration::from_millis(100));
    assert!(requests(&host, "input").is_empty());
    assert!(app.model().draft().is_none());

    press(&mut app, KeyCode::Char('?'));
    let inputs = host.requests_of("input", &mut app, 1);
    assert_eq!(inputs.len(), 1);
    assert_eq!(inputs[0]["handle"], KHAN);
    assert_eq!(inputs[0]["followUp"], true);
    assert_eq!(inputs[0]["message"], format!("?{ASK}\nview: 96x27"));
    assert_eq!(key_line(&app), "sent ? · khan works · esc back");
    assert!(requests(&host, "ask").is_empty());
}

#[test]
fn the_keys_wait_while_khan_works() {
    let sandbox = Sandbox::new();
    let (host, mut app) = home_with(&sandbox, &fixtures(&sandbox, false));
    select(&mut app, HomeKey::Ask(ASK));
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the ask view of a busy khan",
        ask_in(ParleyState::Busy),
    );

    for key in ['b', '?', 'c'] {
        press(&mut app, KeyCode::Char(key));
    }
    app.receive(Duration::from_millis(100));
    assert!(requests(&host, "ask").is_empty());
    assert!(requests(&host, "input").is_empty());
    assert!(app.model().draft().is_none());
    assert_eq!(key_line(&app), "khan works · esc back");
}

#[test]
fn an_ask_that_no_khan_of_home_asks_answers_with_no_agent_and_no_question_mark() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox, false);
    replace(
        &fixtures.join("watch-project.jsonl"),
        "\"asker\":\"31\",\"state\":\"open\"",
        "\"asker\":\"99\",\"state\":\"open\"",
    );
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "the ask with no agent", |model| {
        !model.reading()
            && model.agents().len() == 2
            && model.asks().iter().any(|ask| ask.khan.is_none())
    });
    select(&mut app, HomeKey::Ask(ASK));
    let row = &screen_of(&app, 100, 30)[3];
    assert!(row.trim_end().ends_with("no agent  30m"), "{row}");

    press(&mut app, KeyCode::Enter);
    assert!(ask_in(ParleyState::Idle)(app.model()));
    assert!(screen_of(&app, 100, 30)[0].trim_end().ends_with("no agent"));
    assert_eq!(key_line(&app), "a b c answer · esc back");

    press(&mut app, KeyCode::Char('?'));
    app.receive(Duration::from_millis(100));
    assert!(requests(&host, "input").is_empty());

    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "id": ASK, "answer": "a" })]
    );
}

#[test]
fn a_failed_write_of_an_ask_with_no_agent_lets_the_view_answer_again() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures(&sandbox, false);
    replace(
        &fixtures.join("watch-project.jsonl"),
        "\"asker\":\"31\",\"state\":\"open\"",
        "\"asker\":\"99\",\"state\":\"open\"",
    );
    std::fs::remove_file(fixtures.join("ask-answer.jsonl")).unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "the ask with no agent", |model| {
        model.agents().len() == 2 && !model.asks().is_empty()
    });
    select(&mut app, HomeKey::Ask(ASK));
    press(&mut app, KeyCode::Enter);

    press(&mut app, KeyCode::Char('b'));
    wait_until(&mut app, "the failed write", |model| model.note().is_some());
    assert!(ask_in(ParleyState::Idle)(app.model()));
    let View::Parley(view) = app.model().view() else {
        panic!("no ask view");
    };
    assert_eq!(view.sent, None);
}

#[test]
fn the_ask_view_goes_back_to_home_when_the_store_drops_its_ask() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    push_store(&host, json!({ "asks": [ask_five("dropped", json!({}))] }));
    wait_until(&mut app, "home", |model| model.view() == &View::Home);
    assert!(app.model().asks().is_empty());
}

#[test]
fn the_view_of_an_option_of_an_ask_shows_under_its_label() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    let options = json!([
        { "key": "a", "label": "yes: the two items change other files", "view": "item 1: src/a.rs\nitem 2: src/b.rs" },
        { "key": "b", "label": "no: wait for the review of item 1" },
    ]);
    push_store(
        &host,
        json!({ "asks": [ask_five("open", json!({ "options": options }))] }),
    );
    wait_until(
        &mut app,
        "the option view",
        |model| matches!(model.view(), View::Parley(view) if view.ask().is_some_and(|ask| ask.options[0].view.is_some())),
    );

    let rows: Vec<String> = screen_of(&app, 100, 30)
        .iter()
        .map(|row| row.trim_end().to_owned())
        .collect();
    let a = rows
        .iter()
        .position(|row| row.trim_start().starts_with("a  yes"))
        .expect("no row of a");
    assert_eq!(
        rows[a..a + 6],
        [
            "   a  yes: the two items change other files",
            "",
            "      item 1: src/a.rs",
            "      item 2: src/b.rs",
            "",
            "   b  no: wait for the review of item 1",
        ]
    );
}

/// The selected background of the view.
const BACKGROUND: Color = Color::Rgb(0x54, 0x37, 0x1d);

/// The ask 5 with links: in a cell of the table of its view, with `\|` before its text, alone in a cell, and in its
/// title.
fn linked_ask() -> Value {
    ask_five(
        "open",
        json!({
            "plan": "b",
            "view": "| item | state |\n|---|---|\n| [[items/one\\|item 1]] | review |\n| [[item-2]] | ready |",
            "title": "Ship item 2 before the [[review#round 2|review]] of item 1 ends?",
        }),
    )
}

/// The app of `open` on the ask of `linked_ask`.
fn open_linked(sandbox: &Sandbox) -> (Host, App) {
    let (host, mut app) = open(sandbox, KeyCode::Enter);
    push_store(&host, json!({ "asks": [linked_ask()] }));
    wait_until(
        &mut app,
        "the ask with links",
        |model| matches!(model.view(), View::Parley(view) if view.links().len() == 3),
    );

    (host, app)
}

/// The selected link of the view of `app`.
fn selected(app: &App) -> Option<usize> {
    match app.model().view() {
        View::Parley(view) => view.link,
        _ => None,
    }
}

/// The columns of the row `y` of `app` at 100 columns and 30 rows that are underlined, and those that have the selected
/// background, in the body after its 2 columns.
fn styled_columns(app: &App, y: u16) -> (Vec<u16>, Vec<u16>) {
    let mut terminal = terminal(100, 30);
    draw(&mut terminal, app);
    let buffer = terminal.backend().buffer();
    let columns = |test: &dyn Fn(u16) -> bool| (3..99).filter(|x| test(*x)).collect::<Vec<_>>();

    (
        columns(&|x| buffer[(x, y)].modifier.contains(Modifier::UNDERLINED)),
        columns(&|x| buffer[(x, y)].bg == BACKGROUND),
    )
}

#[test]
fn the_links_of_an_ask_show_their_text_underlined_and_tab_selects_the_next_one() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = open_linked(&sandbox);

    let View::Parley(view) = app.model().view() else {
        panic!("no ask view");
    };
    assert_eq!(view.links(), ["items/one", "item-2", "review"]);
    for width in [40, 100, 160] {
        let heading = format!("Ask with links ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    // The text of each link is underlined, and no link is selected.
    assert_eq!(styled_columns(&app, 4), ((3..9).collect(), Vec::new()));
    assert_eq!(styled_columns(&app, 5), ((3..9).collect(), Vec::new()));
    assert_eq!(styled_columns(&app, 7), ((26..32).collect(), Vec::new()));

    press(&mut app, KeyCode::Tab);
    assert_eq!(selected(&app), Some(0));
    for width in [40, 100, 160] {
        let heading = format!("Ask with a link selected ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    // Only the text of the selected link has the selected background.
    assert_eq!(
        styled_columns(&app, 4),
        ((3..9).collect(), (3..9).collect())
    );
    assert_eq!(styled_columns(&app, 7).1, Vec::<u16>::new());

    // `tab` goes on in the order of the view, and after the last link back to the first.
    press(&mut app, KeyCode::Tab);
    assert_eq!(styled_columns(&app, 5).1, (3..9).collect::<Vec<_>>());
    press(&mut app, KeyCode::Tab);
    assert_eq!(styled_columns(&app, 7).1, (26..32).collect::<Vec<_>>());
    press(&mut app, KeyCode::Tab);
    assert_eq!(selected(&app), Some(0));

    // `shift tab` goes back, and from the first link to the last one.
    shift_tab(&mut app);
    assert_eq!(selected(&app), Some(2));
    shift_tab(&mut app);
    assert_eq!(selected(&app), Some(1));
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    assert_eq!(selected(&app), Some(0));

    // `esc` clears the selection and stays, and the next `esc` goes back to home.
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app), None);
    // With no link selected, `shift tab` selects the last one.
    shift_tab(&mut app);
    assert_eq!(selected(&app), Some(2));
    press(&mut app, KeyCode::Esc);
    assert_eq!(selected(&app), None);
    assert!(matches!(app.model().view(), View::Parley(_)));
    assert_eq!(
        key_line(&app),
        "a b c answer · ? explain · tab link · esc back"
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.model().view(), &View::Home);
}

#[test]
fn enter_on_a_selected_link_opens_its_note_in_the_vault_and_a_missing_note_gives_a_hint() {
    let sandbox = Sandbox::new();
    let vault = sandbox.state.join("orda/projects/orda/vault");
    fs::create_dir_all(vault.join("items")).unwrap();
    // A vault that follows its structure, so that home has no vault line.
    let front = "---\ntype: note\ndescription: The item.\n---\n";
    fs::write(vault.join("items/one.md"), format!("{front}# Item 1\n")).unwrap();
    fs::write(vault.join("items/_index.md"), format!("{front}# Items\n")).unwrap();
    let (host, mut app) = open_linked(&sandbox);

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Enter);
    for width in [40, 100, 160] {
        let heading = format!("Ask with a missing note ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    // With a link selected, the key of an option still answers.
    press(&mut app, KeyCode::Char('b'));
    assert_eq!(
        answers(&host, &mut app, 1),
        [json!({ "id": ASK, "answer": "b" })]
    );

    shift_tab(&mut app);
    press(&mut app, KeyCode::Enter);
    let View::Store(view) = app.model().view() else {
        panic!("no note: {:?}", app.model().view());
    };
    let StoreView::Note(view) = view.top() else {
        panic!("no note: {view:?}");
    };
    assert_eq!(view.page.name, "items/one");
    assert_eq!(
        view.page.text.as_ref().map(|text| text.body.clone()),
        Some(vec!["# Item 1".to_owned()])
    );
    // Only the answer `b` went to the host, and no browser opened.
    assert_eq!(requests(&host, "ask").len(), 1);
    assert!(!sandbox.home.join("open.log").exists());

    // The walk goes back to the list of the vault, with the cursor on the note, and not to the ask.
    press(&mut app, KeyCode::Esc);
    let knowledge = shown_knowledge(app.model()).expect("the knowledge screen");
    assert_eq!(knowledge.section, Section::Vault);
    assert!(matches!(
        app.model().knowledge_line(knowledge),
        Some(KnowledgeLine::Note(entry)) if entry.note == "items/one"
    ));
}

#[test]
fn a_change_of_the_links_of_the_ask_clears_the_selected_link() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_linked(&sandbox);
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Tab);

    // The same links keep it.
    let mut ask = linked_ask();
    ask["kind"] = json!("an other kind");
    push_store(&host, json!({ "asks": [ask.clone()] }));
    app.receive(Duration::from_millis(100));
    assert_eq!(selected(&app), Some(1));

    ask["title"] = json!("Ship item 2 now?");
    push_store(&host, json!({ "asks": [ask] }));
    wait_until(
        &mut app,
        "the ask with two links",
        |model| matches!(model.view(), View::Parley(view) if view.links().len() == 2),
    );
    assert_eq!(selected(&app), None);
}

#[test]
fn a_link_names_a_note_by_its_path_or_its_bare_name() {
    let notes = ["a/walk", "b/walk", "note"].map(str::to_owned);

    assert_eq!(
        wiki::resolve("note", &notes),
        Target::Note("note".to_owned())
    );
    assert_eq!(
        wiki::resolve("b/walk", &notes),
        Target::Note("b/walk".to_owned())
    );
    assert_eq!(
        wiki::resolve("walk", &notes),
        Target::Note("a/walk".to_owned())
    );
    for name in ["../note", "/tmp/note", "x/walk", "other", "", "drawing.md"] {
        assert_eq!(wiki::resolve(name, &notes), Target::Missing, "{name}");
    }
    assert_eq!(wiki::resolve("diagram.png", &notes), Target::File);
}
