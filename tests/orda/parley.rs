use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;
use orda::day::Zone;
use orda::host::{VERSION, View as HostView, ViewChange};
use orda::model::agent::{Note, Target};
use orda::model::ask::{Answer, Ask, Choice};
use orda::model::map::Move;
use orda::model::new::{Item, Section, With};
use orda::model::parley::{self, ParleyState, Said, Sent, Took, ViewSize, ViewStage};
use orda::model::reply::Recipient;
use orda::model::todo::Classifier;
use orda::model::{
    Agent, AgentPlace, AgentState, HomeKey, Host as Tree, Model, Project, Role, Runs, View, Watch,
};
use orda::workflows::Id;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::layout::Size;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::support::{
    Host, NOW, Sandbox, bold_split, copy, draw, fixture, model_screen, press, presses, replace,
    rows, safe_path, screen, screen_of, start_on, terminal, until, wait_until, write_parley_as,
};

/// The child of the parley in the watch events, in `state`.
fn child(state: &str) -> Value {
    json!({
        "handle": "c0ffee02",
        "name": "parley: levels-and-shades",
        "state": state,
        "provider": "anthropic",
        "model": "claude-opus-4-5",
        "thinking": "high",
        "cwd": "/home/vzl/Dev/orda",
        "serves": { "kind": "spawner" },
    })
}

/// Whether the parley view shows, with its agent in `state`.
fn parley_in(state: ParleyState) -> impl Fn(&orda::model::Model) -> bool {
    move |model| matches!(model.view(), View::Parley(view) if view.state == state)
}

/// Pushes the events of the watch of a turn of the parley with no new answer: busy, then idle. It waits until the view
/// takes them.
fn idle(host: &Host, app: &mut App) {
    let busy = json!({ "event": { "change": {}, "child": child("busy") } });
    host.push_watch("c0ffee02", &busy.to_string());
    let idle = json!({ "event": { "change": {}, "child": child("idle") } });
    host.push_watch("c0ffee02", &idle.to_string());
    wait_until(app, "an idle parley", parley_in(ParleyState::Idle));
}

/// The app on the project `orda` with the fake host, in a terminal of 100 columns and 30 rows, on home with its two
/// agents.
fn home(sandbox: &Sandbox) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixture("host"));
    let mut app = crate::support::start(sandbox);
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);

    (host, app)
}

/// The app with the parley view open with `key` on the parley, the first line of home, and its question taken.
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

/// The messages of `inputs`, after a check that each one is a follow-up to the parley with its own request ID.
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

#[test]
fn enter_on_the_parley_shows_its_question_at_100_columns() {
    let sandbox = Sandbox::new();
    let (_host, app) = open(&sandbox, KeyCode::Enter);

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

/// The link of the page of the parley, as the answer of `A`.
const LINK: &str = "The page: http://100.64.0.1:8484/parley/levels-and-shades";

/// An assistant entry `id` with the text `text`, as the host gives it.
fn answer(id: u64, text: &str) -> Value {
    json!({
        "id": id,
        "kind": "pi.assistant",
        "model": [{ "role": "assistant", "content": [{ "type": "text", "text": text }] }],
    })
}

/// The fixtures of `host` in the sandbox, whose reply of the watch of the parley ends with the answers `texts`, in
/// order.
fn reply_with(sandbox: &Sandbox, texts: &[&str]) -> PathBuf {
    let fixtures = copy(sandbox, "host");
    let path = fixtures.join("watch-c0ffee02.jsonl");
    let mut reply: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let entries = reply["value"]["view"]["entries"].as_array_mut().unwrap();
    for (id, text) in (49..).zip(texts) {
        entries.push(answer(id, text));
    }
    fs::write(&path, format!("{reply}\n")).unwrap();
    fixtures
}

#[test]
fn a_reply_whose_last_answer_has_no_options_shows_it_above_the_options() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &reply_with(&sandbox, &[LINK]));
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);

    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );

    // The answer goes nowhere else: the key line keeps the keys.
    assert_eq!(app.model().note(), None);
    for width in [40, 100, 160] {
        let heading = format!("Parley with an answer ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_recorded_reply_of_a_real_host_shows_its_question() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    let tree = json!({
        "ok": true,
        "value": {
            "nodes": [
                { "id": "agent", "name": "orda agent", "kind": "agent", "serves": { "kind": "project" }, "state": "idle", "todos": [] },
                { "id": "d3448c", "parent": "agent", "name": "parley: pick-a-greeting-for-the-demo-readme", "kind": "agent", "serves": { "kind": "spawner" }, "state": "idle", "todos": [] }
            ]
        }
    });
    fs::write(fixtures.join("watch-tree.jsonl"), format!("{tree}\n")).unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "the parley", |model| model.agents().len() == 1);

    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.ask().is_some()),
    );

    let View::Parley(view) = app.model().view() else {
        panic!("no parley view");
    };
    let ask = view.ask().unwrap();
    assert_eq!(
        ask.title.lines().collect::<Vec<_>>(),
        [
            "README.md",
            "  # demo",
            "  <greeting line>     <- the line we pick",
            "",
            "Which tone does the greeting have?",
        ]
    );
    assert_eq!(
        ask.options,
        [
            Choice {
                key: 'a',
                label: "formal: Welcome to the demo.".to_owned()
            },
            Choice {
                key: 'b',
                label: "casual: Hi there, welcome to the demo!".to_owned()
            },
        ]
    );
    assert_eq!(ask.plan, Some('b'));
    assert_eq!(app.model().note(), None);
    // No parley file has the slug, so the top line has the slug and the state of the agent.
    let rows: Vec<String> = [
            " parley  pick-a-greeting-for-the-demo-readme                                                   idle ",
            "",
            "   README.md",
            "     # demo",
            "     <greeting line>     <- the line we pick",
            "",
            "   Which tone does the greeting have?",
            "",
            "   a  formal: Welcome to the demo.",
            "   b  casual: Hi there, welcome to the demo!                                                my plan ",
            "   c  your own words",
            " a b c answer · ? explain · A artifact · esc back",
        ]
        .iter()
        .map(|row| format!("{row:100}"))
        .collect();
    assert_eq!(screen_of(&app, 100, 12), rows);
}

#[test]
fn the_question_is_the_text_then_the_options_of_its_last_block() {
    let ask =
        parley::ask("\n\nsketch\n\nWhich one?\n\na  first   my plan\nb   second  \nz  last\n\n");
    assert_eq!(ask.title, "sketch\n\nWhich one?");
    assert_eq!(ask.plan, Some('a'));
    assert_eq!(
        ask.options,
        [
            Choice {
                key: 'a',
                label: "first".to_owned()
            },
            Choice {
                key: 'b',
                label: "second".to_owned()
            },
            Choice {
                key: 'z',
                label: "last".to_owned()
            },
        ]
    );
    assert_eq!(ask.own(), None);

    // A label with one space before `my plan` is not the plan.
    let ask = parley::ask("Which one?\n\na  first my plan");
    assert_eq!(ask.plan, None);
    assert_eq!(ask.own(), Some('b'));

    // A line of the last block that is not an option leaves no options.
    for text in [
        "Which one?\n\na  first\nnot an option",
        "a first\nB  second",
        "a\nb  second",
    ] {
        let ask = parley::ask(text);
        assert_eq!(ask.options, [], "{text}");
        assert_eq!(ask.own(), Some('a'));
    }
}

#[test]
fn a_parley_file_maps_its_decisions_into_asks() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let dir = sandbox.state.join("parley");
    fs::create_dir_all(&dir).unwrap();
    let file = json!({
        "status": "open",
        "title": "Decide the levels",
        "decisions": [
            {
                "n": 1, "kind": "choice", "title": "The levels\nHow many levels?", "tension": "room against depth",
                "options": [
                    { "key": "a", "label": "Three", "gains": ["room"], "costs": ["depth"] },
                    { "key": "b", "label": "Five", "gains": ["depth"], "costs": ["room"] },
                    { "key": "ab", "label": "Both" }
                ],
                "plan": "a", "answer": "b"
            },
            {
                "title": "The shade",
                "options": [{ "key": "a", "label": "Grey" }],
                "plan": "ab", "answer": "own", "label": "A blue", "words": ["blue reads better"]
            },
            { "n": 3, "title": "The order", "options": [{ "key": "a", "label": "First" }] }
        ]
    });
    fs::write(dir.join("levels.json"), file.to_string()).unwrap();

    let choice = |key, label: &str| Choice {
        key,
        label: label.to_owned(),
    };
    let file = orda::parley::read(&env, "levels").unwrap();
    assert_eq!(
        file.asks,
        [
            Ask {
                n: Some(1),
                options: vec![choice('a', "Three"), choice('b', "Five")],
                plan: Some('a'),
                answer: Some(Answer::Key {
                    key: 'b',
                    label: None,
                    words: Vec::new(),
                }),
                ..Ask::new("The levels\nHow many levels?")
            },
            Ask {
                options: vec![choice('a', "Grey")],
                answer: Some(Answer::Own {
                    label: "A blue".to_owned(),
                    words: vec!["blue reads better".to_owned()],
                }),
                ..Ask::new("The shade")
            },
            Ask {
                n: Some(3),
                options: vec![choice('a', "First")],
                ..Ask::new("The order")
            },
        ]
    );
    assert_eq!(
        file.terms()
            .iter()
            .map(|term| (term.n, term.label.as_str()))
            .collect::<Vec<_>>(),
        [(1, "Five"), (2, "A blue")]
    );
}

#[test]
fn the_keys_send_letters_own_words_explain_and_artifact_to_the_parley() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // An option sends its letter.
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["a\nview: 96x27"]
    );
    idle(&host, &mut app);

    // The key of your own words opens an empty draft; a blank draft sends nothing.
    press(&mut app, KeyCode::Char('c'));
    let draft = app.model().draft().unwrap();
    assert_eq!(
        (draft.prompt.as_str(), draft.text.as_str()),
        ("your own words", "")
    );
    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert!(app.model().draft().is_some());
    presses(
        &mut app,
        &[
            KeyCode::Backspace,
            KeyCode::Char('q'),
            KeyCode::Char('o'),
            KeyCode::Enter,
        ],
    );
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 2))[1],
        "qo\nview: 96x27"
    );
    idle(&host, &mut app);

    // Another letter opens a draft with that letter.
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(app.model().draft().unwrap().text, "xy");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 3))[2],
        "xy\nview: 96x27"
    );
    idle(&host, &mut app);

    // `?` asks about the open decision of the parley file: its third.
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 4))[3],
        "?3\nview: 96x27"
    );
    idle(&host, &mut app);

    // `A` asks for the page; its answer shows between the question and the options, and the key line keeps the keys.
    press(&mut app, KeyCode::Char('A'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 5))[4],
        "A\nview: 96x27"
    );

    let event = json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(49, LINK)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the link",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );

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
    assert_eq!(host.requests_of("input", &mut app, 5).len(), 5);
}

#[test]
fn the_answer_to_a_shows_under_the_answer_to_explain_at_each_width() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // `?` gives the question again, with an explanation over it.
    press(&mut app, KeyCode::Char('?'));
    let explanation = "Five shades keep each level apart; three merge rpi and implement.\n\n\
        a  5 levels, one shade each, as the workflows nest today   my plan\n\
        b  3 levels: your chain, a workflow, an agent";
    let event = json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(49, explanation)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the explanation",
        |model| matches!(model.view(), View::Parley(view) if view.question.as_ref().is_some_and(|question| question.answers.is_some())),
    );

    // `A` gives the page, which shows under its own label, and the explanation keeps its label.
    press(&mut app, KeyCode::Char('A'));
    let event = json!({
        "event": {
            "change": { "entries": { "from": 3, "items": [answer(50, LINK)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the link",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );

    for (width, height) in [(40, 18), (100, 13), (160, 13)] {
        let heading = format!("Parley with the answer to A after ? ({width} columns)");
        assert_eq!(
            screen_of(&app, width, height),
            screen(&heading),
            "{heading}"
        );
    }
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

    // On the read-back, the label and `working…` come above the terms.
    let sandbox = Sandbox::new();
    let (_host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");
    press(&mut app, KeyCode::Char('?'));
    let rows = screen_of(&app, 100, 12);
    assert_eq!(
        rows[2..6].iter().map(|row| row.trim()).collect::<Vec<_>>(),
        [
            "answer to ?",
            "working…",
            "",
            "1  The levels: 5 levels, one shade each, as the workflows nest today"
        ]
    );
}

#[test]
fn the_answer_to_explain_shows_under_its_label() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    press(&mut app, KeyCode::Char('?'));
    host.requests_of("input", &mut app, 1);
    host.push_watch(
        "c0ffee02",
        &answered(49, "Each level is a depth of the map."),
    );
    wait_until(
        &mut app,
        "the explanation",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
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
        &answered(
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
        messages(&host.requests_of("input", &mut app, 1)),
        ["b\nview: 96x27"]
    );
}

#[test]
fn a_send_gives_the_room_of_the_view_at_the_last_resize() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    app.update(&Event::Resize(40, 20));
    press(&mut app, KeyCode::Char('b'));

    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["b\nview: 38x17"]
    );
}

/// A question whose options are wider than the view at 100 columns.
const LONG: &str = "Which one do you pick for the long run of the test?\n\n\
    a  alpha bravo charlie delta echo foxtrot golf hotel india juliett kilo lima mike november oscar papa quebec \
    romeo sierra tango   my plan\n\
    b  uniform victor whiskey xray yankee zulu, then the long tail of the second option that wraps too";

#[test]
fn long_options_wrap_under_their_label_and_keep_every_word() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);
    let event = json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(49, LONG)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the long question",
        |model| matches!(model.view(), View::Parley(view) if view.ask().is_some_and(|ask| ask.options[0].label.starts_with("alpha"))),
    );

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

    // The send makes the parley busy at once: the view is muted, its option keeps its mark, and keys do nothing.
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
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["b\nview: 96x27"]
    );

    // A turn that ends with no new answer gives the own colors back, and keeps the mark.
    idle(&host, &mut app);
    assert_eq!(foregrounds(&app), own);
    assert_eq!(marked_rows(&app), [8]);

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
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["b\nview: 96x27"]
    );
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

    let event = json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(50, "Next?\n\na  yes\nb  no")] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the next question",
        |model| matches!(model.view(), View::Parley(view) if view.ask().is_some_and(|ask| ask.title == "Next?")),
    );
    assert_eq!(marked_rows(&app), Vec::<u16>::new());
    // The new question has its own colors: its text is not muted, and it has no plan mark.
    assert_eq!(foregrounds(&app), [Color::Reset]);
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(
            " {:98} ",
            "a b c answer · ? explain · A artifact · esc back"
        )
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
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["n\nview: 96x27"]
    );
    assert_eq!(marked_rows(&app), [9]);
    // The row of your own words shows the sent text.
    assert_eq!(screen_of(&app, 100, 12)[9].trim(), "c  n");
    idle(&host, &mut app);
    assert_eq!(marked_rows(&app), [9]);

    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 2))[1],
        "?3\nview: 96x27"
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

#[test]
fn a_send_that_fails_clears_the_mark() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    fs::write(
        fixtures.join("input.jsonl"),
        "{\"ok\":false,\"error\":\"No child c0ffee02\"}\n",
    )
    .unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some()),
    );

    press(&mut app, KeyCode::Char('b'));
    assert_eq!(marked_rows(&app), [8]);
    assert_eq!(foregrounds(&app), [MUTED]);
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("No child c0ffee02".to_owned()))
    );
    assert_eq!(marked_rows(&app), Vec::<u16>::new());

    // The parley waits again: the view has its own colors, and the key line shows the error in the error color.
    assert!(parley_in(ParleyState::Idle)(app.model()));
    assert_eq!(foregrounds(&app), [Color::Reset, MUTED]);
    let mut terminal = terminal(100, 12);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(1, 11)].fg, Color::Rgb(0xe9, 0x87, 0x7f));
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "No child c0ffee02")
    );
}

/// The room of the view at 100 columns and 30 rows.
const ROOM: ViewSize = ViewSize {
    columns: 96,
    rows: 27,
};

/// The question of the parley `c0ffee02` in the models of the tests.
fn which() -> Said {
    Said {
        entry: Id::Number(1),
        text: "Which?\n\na  yes\nb  no".to_owned(),
    }
}

/// The watch of the tree with the idle parley `c0ffee02` of the work item `title` at `place`.
fn parley_tree(title: &str, place: AgentPlace) -> Tree {
    Tree::Watched(Watch {
        agents: vec![Agent {
            id: "c0ffee02".to_owned(),
            role: Role::Parley,
            title: title.to_owned(),
            state: AgentState::Idle,
            place,
            todos: Vec::new(),
            since: None,
        }],
        todos: Vec::new(),
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    })
}

/// The model of the project `orda` in the parley view of the parley `c0ffee02` of the work item `title`, on its
/// question.
fn asked_on(title: &str) -> Model {
    let project = Project {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.set_host(parley_tree(title, AgentPlace::State));
    model.open();
    model.heard(ParleyState::Idle, vec![which()]);

    model
}

/// The model of `asked_on` with the work item `orda: sent`.
fn asked() -> Model {
    asked_on("orda: sent")
}

#[test]
fn a_tree_event_at_the_read_back_hides_the_question_until_the_file_reads_again() {
    let mut model = asked_on("Decide the levels and shades");

    // The tree is at the read-back before the view reads the file again: the view is behind, and gives the read.
    assert!(model.set_host(parley_tree(
        "Decide the levels and shades",
        AgentPlace::ReadBack,
    )));

    let rows = model_screen(&model, 100, 6);
    assert_eq!(rows, screen("Parley before the read-back (100 columns)"));
    assert!(!rows.iter().any(|row| row.contains("Which?")), "{rows:#?}");
    assert!(!rows[5].contains("answer ·"), "{rows:#?}");
    assert_eq!(model.parley_key('a', ROOM), None);
    assert_eq!(model.parley_key('A', ROOM), None);
    assert_eq!(model.draft(), None);
}

/// The model of `asked`, after it sent `b`.
fn sent_b() -> Model {
    let mut model = asked();
    model.parley_key('b', ROOM);

    model
}

#[test]
fn an_idle_state_with_no_new_answer_after_a_send_keeps_the_view_busy() {
    let mut model = asked();
    assert!(model.parley_key('A', ROOM).is_some());

    // An idle line from before the turn of the send takes nothing, and keeps the sent `A`.
    assert_eq!(
        model.heard(ParleyState::Idle, vec![which()]),
        Some(Took::default())
    );
    assert!(parley_in(ParleyState::Busy)(&model));
    assert_eq!(
        model_screen(&model, 100, 12)[11],
        format!(" {:98} ", "sent A · the parley works · esc back")
    );
    assert_eq!(model.parley_key('A', ROOM), None);

    // The turn runs, then ends with the link, which opens.
    model.heard(ParleyState::Busy, vec![which()]);
    let page = Said {
        entry: Id::Number(2),
        text: LINK.to_owned(),
    };
    let took = model.heard(ParleyState::Idle, vec![which(), page]);
    assert_eq!(
        took.and_then(|took| took.link).as_deref(),
        Some("http://100.64.0.1:8484/parley/levels-and-shades")
    );
    assert_eq!(sent(&model), None);
}

#[test]
fn an_explanation_that_repeats_the_options_shows_under_its_label() {
    let mut model = asked();
    assert!(model.parley_key('?', ROOM).is_some());
    model.heard(ParleyState::Busy, vec![which()]);

    // The explanation has the options again, so it is the question, and no aside.
    let explanation = Said {
        entry: Id::Number(2),
        text: "Yes keeps the map, no drops it.\n\na  yes\nb  no".to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), explanation]);

    let rows: Vec<String> = model_screen(&model, 100, 12)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[2..8],
        [
            "answer to ?",
            "Yes keeps the map, no drops it.",
            "",
            "a  yes",
            "b  no",
            "c  your own words"
        ],
        "{rows:#?}"
    );

    // The next answer, to an option, has no label.
    model.parley_key('a', ROOM);
    let next = Said {
        entry: Id::Number(3),
        text: "Which now?\n\na  this\nb  that".to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), next]);
    let rows = model_screen(&model, 100, 12);
    assert!(
        !rows.iter().any(|row| row.contains("answer to")),
        "{rows:#?}"
    );
}

#[test]
fn the_label_of_an_explanation_stays_while_an_artifact_shows_under_its_own() {
    let mut model = asked();
    assert!(model.parley_key('?', ROOM).is_some());
    model.heard(ParleyState::Busy, vec![which()]);
    let explanation = Said {
        entry: Id::Number(2),
        text: "Yes keeps the map, no drops it.\n\na  yes\nb  no".to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), explanation.clone()]);

    // While the agent works on `A`, the explanation keeps its label.
    assert!(model.parley_key('A', ROOM).is_some());
    model.heard(ParleyState::Busy, vec![which(), explanation.clone()]);
    let rows: Vec<String> = model_screen(&model, 100, 14)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[2..7],
        [
            "answer to ?",
            "Yes keeps the map, no drops it.",
            "",
            "answer to A",
            "working…",
        ],
        "{rows:#?}"
    );

    // The link is the aside, under its own label, and the explanation keeps its label.
    let page = Said {
        entry: Id::Number(3),
        text: LINK.to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), explanation, page]);
    let rows: Vec<String> = model_screen(&model, 100, 14)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[2..11],
        [
            "answer to ?",
            "Yes keeps the map, no drops it.",
            "",
            "answer to A",
            LINK,
            "",
            "a  yes",
            "b  no",
            "c  your own words",
        ],
        "{rows:#?}"
    );

    // The next question, after an option, has no label.
    model.parley_key('a', ROOM);
    let next = Said {
        entry: Id::Number(4),
        text: "Which now?\n\na  this\nb  that".to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), next]);
    let rows = model_screen(&model, 100, 14);
    assert!(
        !rows.iter().any(|row| row.contains("answer to")),
        "{rows:#?}"
    );
}

#[test]
fn a_new_question_with_an_answer_after_it_has_no_label() {
    let mut model = asked();
    assert!(model.parley_key('?', ROOM).is_some());
    model.heard(ParleyState::Busy, vec![which()]);
    let explanation = Said {
        entry: Id::Number(2),
        text: "Yes keeps the map, no drops it.\n\na  yes\nb  no".to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), explanation.clone()]);

    // The next question comes with a later answer, which is the aside.
    model.parley_key('a', ROOM);
    let next = Said {
        entry: Id::Number(4),
        text: "Which now?\n\na  this\nb  that".to_owned(),
    };
    let note = Said {
        entry: Id::Number(5),
        text: "A note.".to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), explanation, next, note]);
    let rows = model_screen(&model, 100, 14);
    assert!(
        rows.iter().any(|row| row.contains("Which now?")),
        "{rows:#?}"
    );
    assert!(
        !rows.iter().any(|row| row.contains("answer to")),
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
fn a_parley_that_stops_shows_its_error_in_red() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    let ended = json!({ "event": { "change": {}, "child": child("ended") } });
    host.push_watch("c0ffee02", &ended.to_string());
    wait_until(
        &mut app,
        "a stopped parley",
        parley_in(ParleyState::Ended("The parley stopped".to_owned())),
    );

    assert_eq!(app.model().alert(), Some("The parley stopped"));
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(
        host.requests()
            .iter()
            .filter(|r| r["type"] == "input")
            .count(),
        0
    );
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

/// The links that the fake `open` and `xdg-open` of `tests/fixtures/browser` opened, once `count` came. It fails after
/// `READ`.
fn opened(sandbox: &Sandbox, app: &mut App, count: usize) -> Vec<String> {
    until(
        || {
            let log = fs::read_to_string(sandbox.home.join("open.log")).unwrap_or_default();
            let links: Vec<String> = log.lines().map(String::from).collect();

            if links.len() >= count {
                return Some(links);
            }
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no {count} links opened"),
    )
}

/// The app on the parley view with its question, with `path` as the `PATH` of its `Env`.
fn open_on(sandbox: &Sandbox, path: OsString) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixture("host"));
    // With no `git` on `path`, the line of the Git failure comes first, and the parley line is under it.
    let git = std::env::split_paths(&path).any(|dir| dir.join("git").is_file());
    let mut app = start_on(sandbox, Some(path));
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    if !git {
        wait_until(&mut app, "the Git line", |model| {
            model.home().first().map(|line| line.key()) == Some(HomeKey::VaultGit)
        });
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask().is_some()),
    );

    (host, app)
}

/// The event of the watch of the parley that brings the answer `text` with the entry `id`, after which it waits.
fn answered(id: u64, text: &str) -> String {
    json!({
        "event": {
            "change": { "entries": { "from": 2, "items": [answer(id, text)] } },
            "child": child("idle"),
        },
    })
    .to_string()
}

#[test]
fn the_link_of_an_answer_to_a_opens_in_the_browser_of_the_machine() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open_on(&sandbox, safe_path());

    // An answer with a link that does not answer `A` opens nothing.
    press(&mut app, KeyCode::Char('?'));
    host.requests_of("input", &mut app, 1);
    host.push_watch("c0ffee02", &answered(49, LINK));
    wait_until(
        &mut app,
        "the explanation",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );

    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 2);
    host.push_watch(
        "c0ffee02",
        &answered(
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
    host.push_watch("c0ffee02", &answered(49, LINK));
    wait_until(
        &mut app,
        "the link",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );
    app.receive(Duration::from_millis(200));

    assert_eq!(app.model().note(), None);
    assert!(
        screen_of(&app, 100, 14)
            .iter()
            .any(|row| row.trim() == LINK)
    );
    assert!(!sandbox.home.join("open.log").exists());
}

/// The app on the parley view on the read-back: the parley file of the fixtures `name` replaces the file of the parley
/// once home shows its line.
fn read_back(sandbox: &Sandbox, fixtures: &Path, name: &str) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", fixtures);
    let mut app = crate::support::start(sandbox);
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    write_parley_as(sandbox, name, "levels-and-shades");
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the read-back",
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.stage() == ViewStage::ReadBack),
    );

    (host, app)
}

#[test]
fn the_words_of_a_term_follow_you_said_in_the_muted_color() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = crate::support::start(&sandbox);
    app.update(&Event::Resize(100, 30));
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    write_parley_as(&sandbox, "levels-and-shades-read-back", "levels-and-shades");
    replace(
        &sandbox.state.join("parley/levels-and-shades.json"),
        "\"answer\": \"a\"\n    },\n    {\n      \"n\": 2,",
        "\"answer\": \"a\",\n      \"words\": [\"as deep as the workflows nest\"]\n    },\n    {\n      \"n\": 2,",
    );
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the read-back",
        |model| matches!(model.view(), View::Parley(view) if view.stage() == ViewStage::ReadBack),
    );

    let mut terminal = terminal(100, 20);
    draw(&mut terminal, &app);
    assert_eq!(
        rows(&terminal)[3],
        format!("{:100}", "      you said  as deep as the workflows nest")
    );
    let buffer = terminal.backend().buffer();
    for x in 6..45 {
        assert_eq!(buffer[(x, 3)].fg, MUTED, "{x}");
    }
}

#[test]
fn the_read_back_shows_the_terms_and_enter_sends_ok() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");

    for width in [40, 100, 160] {
        let heading = format!("Parley read-back ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    // A key of an option of the old question, or another character, opens no draft.
    presses(&mut app, &[KeyCode::Char('b'), KeyCode::Char('-')]);
    assert_eq!(app.model().draft(), None);
    // A digit selects a project, as everywhere.
    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.model().draft(), None);

    // `t` opens an empty draft, where `A`, `?` and a digit type, send nothing and keep the project.
    let project = app.model().project().clone();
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
    assert_eq!(*app.model().project(), project);
    assert!(matches!(app.model().view(), View::Parley(_)));
    press(&mut app, KeyCode::Esc);
    assert!(host.requests_of("input", &mut app, 0).is_empty());

    // `?` asks about the terms, with no decision open.
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["?\nview: 96x27"]
    );
    idle(&host, &mut app);

    press(&mut app, KeyCode::Enter);
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 2))[1],
        "ok\nview: 96x27"
    );
    assert_eq!(
        screen_of(&app, 100, 12)[11],
        format!(" {:98} ", "sent ok · the parley works · esc back")
    );
}

#[test]
fn the_read_back_shows_the_goal() {
    let sandbox = Sandbox::new();
    let (_host, app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-goal");

    for width in [40, 100, 160] {
        let heading = format!("Parley read-back with a goal ({width} columns)");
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

#[test]
fn a_correction_that_changes_only_the_goal_shows_the_new_goal() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-goal");

    presses(
        &mut app,
        &[
            KeyCode::Char('t'),
            KeyCode::Char('g'),
            KeyCode::Char('o'),
            KeyCode::Enter,
        ],
    );
    host.requests_of("input", &mut app, 1);
    replace(
        &sandbox.state.join("parley/levels-and-shades.json"),
        "so the eye finds the level of a box at once",
        "so a box tells its level by its shade",
    );
    host.push_watch("c0ffee02", &answered(50, "The goal changed."));

    until(
        || {
            app.receive(Duration::from_millis(50));
            screen_of(&app, 100, 30)[2]
                .contains("so a box tells its level by its shade")
                .then_some(())
        },
        || "no new goal on the read-back".to_owned(),
    );
}

#[test]
fn the_close_of_the_parley_view_reads_the_parley_folder() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");
    wait_until(&mut app, "the runs", |model| !model.reading());
    assert!(app.model().contracts().is_empty());

    write_parley_as(&sandbox, "levels-and-shades-contract", "levels-and-shades");
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    wait_until(&mut app, "the contract", |model| {
        !model.contracts().is_empty()
    });
}

#[test]
fn a_correction_on_the_read_back_shows_under_the_terms() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");

    presses(
        &mut app,
        &[
            KeyCode::Char('t'),
            KeyCode::Char('n'),
            KeyCode::Char('o'),
            KeyCode::Char(' '),
            KeyCode::Char('3'),
            KeyCode::Enter,
        ],
    );
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["no 3\nview: 96x27"]
    );

    let rows = screen_of(&app, 100, 30);
    let at = rows.iter().position(|row| row.trim() == "no 3").unwrap();
    assert_eq!(marked_rows_of(&app, 100, 30), [at as u16]);
}

#[test]
fn the_arrows_scroll_the_terms_and_stop_at_their_ends() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");
    // A terminal of 40 columns and 10 rows has 7 rows for the 13 lines of the terms.
    app.update(&Event::Resize(40, 10));
    let body = |app: &App| screen_of(app, 40, 10)[2..9].to_vec();
    let top = body(&app);
    assert_eq!(top[0].trim(), "1  The levels: 5 levels, one shade");

    press(&mut app, KeyCode::Up);
    assert_eq!(body(&app), top);

    for _ in 0..10 {
        press(&mut app, KeyCode::Down);
    }
    let bottom = body(&app);
    assert_eq!(bottom[6].trim(), "line, so the cursor reads");

    press(&mut app, KeyCode::Up);
    assert_eq!(body(&app)[6].trim(), bottom[5].trim());
}

#[test]
fn the_contract_stops_the_parley_and_enter_opens_the_new_screen_on_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");

    press(&mut app, KeyCode::Enter);
    host.requests_of("input", &mut app, 1);
    write_parley_as(&sandbox, "levels-and-shades-contract", "levels-and-shades");
    host.push_watch(
        "c0ffee02",
        &answered(50, "/state/parley/levels-and-shades.json"),
    );

    let stop = host.requests_of("stop", &mut app, 1);
    assert_eq!(stop.len(), 1);
    assert_eq!(
        (stop[0]["caller"].as_str(), stop[0]["handle"].as_str()),
        (Some("512"), Some("c0ffee02"))
    );

    // The parley ends; its view keeps the terms, with no error.
    let ended = json!({ "event": { "change": {}, "child": child("ended") } });
    host.push_watch("c0ffee02", &ended.to_string());
    wait_until(
        &mut app,
        "a stopped parley",
        parley_in(ParleyState::Ended("The parley stopped".to_owned())),
    );
    assert_eq!(app.model().alert(), None);
    for width in [40, 100, 160] {
        let heading = format!("Parley contract ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    // No key sends to the parley.
    presses(
        &mut app,
        &[KeyCode::Char('a'), KeyCode::Char('?'), KeyCode::Char('A')],
    );
    assert_eq!(app.model().draft(), None);
    assert_eq!(host.requests_of("input", &mut app, 1).len(), 1);

    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the contract", |model| !model.items().is_empty());
    let View::New(view) = app.model().view() else {
        panic!("no new screen");
    };
    assert_eq!((view.focus, &view.with), (Section::With, &With::Khan));
    let items = app.model().items();
    let item = view.cursor(&items).map(|index| items[index]);
    assert!(
        matches!(item, Some(Item::Contract(contract)) if contract.slug == "levels-and-shades"),
        "{item:?}"
    );
    assert_eq!(host.requests_of("stop", &mut app, 1).len(), 1);
}

#[test]
fn a_stop_that_fails_shows_its_error() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    fs::remove_file(fixtures.join("stop.jsonl")).unwrap();
    let (host, mut app) = read_back(&sandbox, &fixtures, "levels-and-shades-read-back");

    press(&mut app, KeyCode::Enter);
    host.requests_of("input", &mut app, 1);
    write_parley_as(&sandbox, "levels-and-shades-contract", "levels-and-shades");
    host.push_watch("c0ffee02", &answered(50, "the contract"));
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("Unknown request: stop".to_owned()))
    );
}

#[test]
fn a_parley_that_works_before_its_first_answer_says_so() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    let path = fixtures.join("watch-c0ffee02.jsonl");
    let mut reply: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    reply["value"]["view"]["entries"]
        .as_array_mut()
        .unwrap()
        .truncate(1);
    reply["value"]["child"]["state"] = json!("busy");
    fs::write(&path, format!("{reply}\n")).unwrap();
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);

    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "a busy parley", parley_in(ParleyState::Busy));

    for width in [40, 100, 160] {
        let heading = format!("Parley at work ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    let mut terminal = terminal(100, 6);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(3, 2)].fg, MUTED);
}

#[test]
fn a_wrapped_line_of_an_answer_starts_at_the_column_of_its_first_line() {
    let sandbox = Sandbox::new();
    let text = "README.md\n    an indented line that is much wider than the room of the view at forty columns\n\nWhich?\n\na  yes\nb  no";
    let _host = Host::serve(&sandbox, "orda", &reply_with(&sandbox, &[text]));
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.ask().is_some_and(|ask| ask.line() == "README.md")),
    );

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
    let project = Project {
        name: "orda".to_owned(),
        dir: "/orda".into(),
    };
    let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
    model.read("orda", Ok(Runs::default()));
    model.set_host(Tree::Watched(Watch {
        agents: vec![Agent {
            id: "c0ffee02".to_owned(),
            role: Role::Parley,
            title: "Decide the levels and shades".to_owned(),
            state: AgentState::Idle,
            place: AgentPlace::ReadBack,
            todos: Vec::new(),
            since: None,
        }],
        todos: Vec::new(),
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    }));

    assert_eq!(
        model_screen(&model, 100, 5)[2],
        format!(
            " ?  parley    Decide the levels and shades{}read-back ",
            " ".repeat(48)
        )
    );
}

#[test]
fn a_tree_event_at_the_read_back_reads_the_parley_file_again() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    write_parley_as(&sandbox, "levels-and-shades-read-back", "levels-and-shades");
    let tree: Value = serde_json::from_str(
        &fs::read_to_string(fixture("host").join("watch-tree.jsonl")).unwrap(),
    )
    .unwrap();
    host.push(
        "watch-tree",
        &json!({ "event": { "nodes": tree["value"]["nodes"] } }).to_string(),
    );

    // No frame shows the old question under the place `read-back`, and the read-back shows once the file reads again.
    until(
        || {
            app.receive(Duration::from_millis(50));
            let rows = screen_of(&app, 100, 30);
            let old = rows
                .iter()
                .any(|row| row.contains("How many levels") || row.contains("answer · ? explain"));
            assert!(!(rows[0].contains("read-back") && old), "{rows:#?}");
            let read = matches!(app.model().view(), View::Parley(view) if view.stage() == ViewStage::ReadBack);

            (read && rows[29].contains("enter ok · t correct")).then_some(())
        },
        || "no read-back after the tree event".to_owned(),
    );
}

/// A question whose text has a table with bold in its heading and one row longer than the others.
const TABLE: &str = "| **option** | lines | cost |
|---|---|---|
| a | 5 | none |
| b | 12 | a second file to keep |

Which one do you keep?

a  five levels in one file  my plan
b  twelve lines in two files";

/// An explanation of the question `TABLE`, with bold and a list item that wraps at 40 columns.
const EXPLAINED: &str = "**Option a:** five levels in one file.
- **Gains:** each level of the map gets its own shade.";

/// The app with the parley view open on a reply that ends with the answers `texts`, once its question shows.
fn open_with(sandbox: &Sandbox, texts: &[&str]) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &reply_with(sandbox, texts));
    let mut app = crate::support::start(sandbox);
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    press(&mut app, KeyCode::Enter);
    let aside = texts.len() > 1;
    wait_until(
        &mut app,
        "the question",
        |model| matches!(model.view(), View::Parley(view) if view.ask().is_some() && view.aside.is_some() == aside),
    );

    (host, app)
}

#[test]
fn bold_and_tables_of_an_answer_show_with_no_marks() {
    let sandbox = Sandbox::new();
    let (_host, app) = open_with(&sandbox, &[TABLE, EXPLAINED]);

    for width in [40, 100, 160] {
        let heading = format!("Parley with marks ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
}

#[test]
fn the_text_between_two_stars_is_bold_and_keeps_its_color() {
    let sandbox = Sandbox::new();
    let (_host, app) = open_with(&sandbox, &[TABLE, EXPLAINED]);
    let mut terminal = terminal(100, 16);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();

    assert!(rows(&terminal).iter().all(|row| !row.contains("**")));
    assert_eq!(
        bold_split(buffer, 9),
        (
            "Option a:".to_owned(),
            "    five levels in one file.".to_owned()
        )
    );
    assert_eq!(
        bold_split(buffer, 10),
        (
            "Gains:".to_owned(),
            "   -  each level of the map gets its own shade.".to_owned()
        )
    );
    assert_eq!(bold_split(buffer, 2).0, "option");
    assert_eq!(buffer[(5, 9)].fg, Color::Reset);
}

#[test]
fn artifact_on_the_read_back_sends_artifact() {
    let sandbox = Sandbox::new();
    let (host, mut app) = read_back(&sandbox, &fixture("host"), "levels-and-shades-read-back");

    press(&mut app, KeyCode::Char('A'));
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        messages(&host.requests_of("input", &mut app, 1)),
        ["A\nview: 96x27"]
    );
}

#[test]
fn a_long_question_shows_the_answer_to_artifact_and_the_options_and_scrolls() {
    let sandbox = Sandbox::new();
    let text: Vec<String> = (1..=35).map(|n| format!("row {n} of the sketch")).collect();
    let question = format!("{}\n\na  the first way\nb  the second way", text.join("\n"));
    let (host, mut app) = open_with(&sandbox, &[&question]);
    app.update(&Event::Resize(120, 34));

    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 1);
    // The event keeps the question, the third entry, and adds the link after it.
    let event = json!({
        "event": {
            "change": { "entries": { "from": 3, "items": [answer(50, LINK)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the link",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );

    let rows: Vec<String> = screen_of(&app, 120, 34)
        .iter()
        .map(|row| row.trim().to_owned())
        .collect();
    assert_eq!(
        rows[23..33],
        [
            "row 33 of the sketch",
            "row 34 of the sketch",
            "row 35 of the sketch",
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
    let (host, mut app) = open_with(
        &sandbox,
        &["Which way?\n\na  the first way\nb  the second way"],
    );

    press(&mut app, KeyCode::Char('A'));
    host.requests_of("input", &mut app, 1);
    let event = json!({
        "event": {
            "change": { "entries": { "from": 3, "items": [answer(50, LINK)] } },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(
        &mut app,
        "the link",
        |model| matches!(model.view(), View::Parley(view) if view.aside.is_some()),
    );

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
    let question = format!("Where does the greeting go?\n\na  {PLAN}  my plan\nb  below it");
    let (_host, app) = open_with(&sandbox, &[&question]);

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
    let question = "Keep this block?\n\tone two three four five six seven eight nine ten\n\na  keep it\nb  drop it";
    let (_host, app) = open_with(&sandbox, &[question]);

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
    let mut model = asked_on("Decide the levels and shades");
    assert!(model.parley_key('?', ROOM).is_some());
    model.heard(ParleyState::Busy, vec![which()]);
    let explanation = Said {
        entry: Id::Number(2),
        text: "The request has two parts: a --version flag and a small README.\n\n\
            - Yes keeps the map as it is today, with one shade for each level of the runs.\n\
            - No drops the map, and the levels show as a plain list.\n\n\
            Both keep the keys of the map."
            .to_owned(),
    };
    model.heard(ParleyState::Idle, vec![which(), explanation]);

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
