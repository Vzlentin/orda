use orda::app::App;
use orda::host::{View as HostView, ViewChange};
use orda::model::View;
use orda::model::agent::Note;
use orda::model::parley::{Ask, Choice, ParleyState, Said};
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{Host, Sandbox, fixture, press, presses, screen, screen_of, wait_until};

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
    })
}

/// Whether the parley view shows, with its agent in `state`.
fn parley_in(state: ParleyState) -> impl Fn(&orda::model::Model) -> bool {
    move |model| matches!(model.view(), View::Parley(view) if view.state == state)
}

/// The app on the project `orda` with the fake host, on home with its two agents.
fn home(sandbox: &Sandbox) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixture("host"));
    let mut app = crate::support::start(sandbox);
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
        |model| matches!(model.view(), View::Parley(view) if view.state == ParleyState::Idle && view.ask.is_some()),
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
            "  level 4     3       2      1",
            "  0",
            "",
            "  How many levels get a shade in the",
            "  map?",
            "",
            "  a  5 levels, one shade each,…  my plan",
            "  b  3 levels: your chain, a workflow,…",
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
fn the_question_is_the_text_then_the_options_of_its_last_block() {
    let ask =
        Ask::parse("\n\nsketch\n\nWhich one?\n\na  first   my plan\nb   second  \nz  last\n\n");
    assert_eq!(ask.text, ["sketch", "", "Which one?"]);
    assert_eq!(
        ask.options,
        [
            Choice {
                key: 'a',
                label: "first".to_owned(),
                plan: true
            },
            Choice {
                key: 'b',
                label: "second".to_owned(),
                plan: false
            },
            Choice {
                key: 'z',
                label: "last".to_owned(),
                plan: false
            },
        ]
    );
    assert_eq!(ask.own(), None);

    // A label with one space before `my plan` is not the plan.
    let ask = Ask::parse("Which one?\n\na  first my plan");
    assert!(!ask.options[0].plan);
    assert_eq!(ask.own(), Some('b'));

    // A line of the last block that is not an option leaves no options.
    for text in [
        "Which one?\n\na  first\nnot an option",
        "a first\nB  second",
        "a\nb  second",
    ] {
        let ask = Ask::parse(text);
        assert_eq!(ask.options, [], "{text}");
        assert_eq!(ask.own(), Some('a'));
    }
}

#[test]
fn the_keys_send_letters_own_words_explain_and_artifact_to_the_parley() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    // An option sends its letter.
    press(&mut app, KeyCode::Char('a'));
    assert_eq!(messages(&host.inputs(&mut app, 1)), ["a"]);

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
    assert_eq!(messages(&host.inputs(&mut app, 2))[1], "qo");

    // Another letter opens a draft with that letter.
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(app.model().draft().unwrap().text, "xy");
    press(&mut app, KeyCode::Enter);
    assert_eq!(messages(&host.inputs(&mut app, 3))[2], "xy");

    // `?` asks about the open decision of the parley file: its third.
    press(&mut app, KeyCode::Char('?'));
    assert_eq!(messages(&host.inputs(&mut app, 4))[3], "?3");

    // `A` asks for the page; its answer goes to the key line, and the view keeps its question.
    press(&mut app, KeyCode::Char('A'));
    assert_eq!(messages(&host.inputs(&mut app, 5))[4], "A");
    let question = screen_of(&app, 100, 12);

    let link = "The page: http://100.64.0.1:8484/parley/levels-and-shades";
    let event = json!({
        "event": {
            "change": {
                "entries": {
                    "from": 2,
                    "items": [{
                        "id": "019ac0ff-0000-7000-8000-000000000009",
                        "kind": "pi.assistant",
                        "model": [{ "role": "assistant", "content": [{ "type": "text", "text": link }] }],
                    }],
                },
            },
            "child": child("idle"),
        },
    });
    host.push_watch("c0ffee02", &event.to_string());
    wait_until(&mut app, "the link", |model| model.note().is_some());

    assert_eq!(app.model().note(), Some(&Note::Hint(link.to_owned())));
    let mut rows = question.clone();
    rows[11] = format!(" {link:98} ");
    assert_eq!(screen_of(&app, 100, 12), rows);

    // The next key clears the link; esc goes back to home.
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
    assert_eq!(app.model().note(), None);
    assert_eq!(host.inputs(&mut app, 5).len(), 5);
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

    let idle = json!({ "event": { "change": {}, "child": child("idle") } });
    host.push_watch("c0ffee02", &idle.to_string());
    wait_until(&mut app, "an idle parley", parley_in(ParleyState::Idle));
    press(&mut app, KeyCode::Char('b'));

    assert_eq!(messages(&host.inputs(&mut app, 1)), ["b"]);
    assert_eq!(screen_of(&app, 100, 12), screen("Parley (100 columns)"));
}

#[test]
fn a_parley_that_stops_shows_its_error_in_red() {
    let sandbox = Sandbox::new();
    let (host, mut app) = open(&sandbox, KeyCode::Enter);

    host.push_watch("c0ffee02", r#"{"event":{"stopped":true}}"#);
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
fn entry(id: &str, kind: &str, role: &str, text: &str) -> Value {
    json!({ "id": id, "kind": kind, "model": [{ "role": role, "content": text }] })
}

#[test]
fn a_change_replaces_the_entries_from_its_index_and_the_docs_it_names() {
    let mut view: HostView = serde_json::from_value(json!({
        "conversation": { "id": 1 },
        "entries": [
            entry("1", "pi.user", "user", "go"),
            entry("2", "pi.assistant", "assistant", "first"),
            entry("3", "pi.assistant", "assistant", "second"),
        ],
        "docs": { "harness.todos": { "todos": [] }, "other": {} },
    }))
    .unwrap();

    let change = json!({
        "entries": {
            "from": 2,
            "items": [entry("4", "pi.assistant", "toolResult", "not an answer")],
        },
        "docs": { "other": null },
    });
    view.apply(serde_json::from_value::<ViewChange>(change).unwrap());

    let ids: Vec<&str> = view.entries.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, ["1", "2", "4"]);
    assert_eq!(view.docs.keys().collect::<Vec<_>>(), ["harness.todos"]);
    // An entry of the kind `pi.assistant` whose first message is not of the assistant is not an answer.
    assert_eq!(
        view.said(),
        Some(Said {
            entry: "2".to_owned(),
            text: "first".to_owned()
        })
    );

    // A `from` after the end appends; the whole view replaces the view.
    let change = json!({ "entries": { "from": 9, "items": [entry("5", "pi.assistant", "assistant", "late")] } });
    view.apply(serde_json::from_value::<ViewChange>(change).unwrap());
    assert_eq!(view.said().unwrap().entry, "5");

    let whole = json!({ "view": { "conversation": { "id": 1 }, "entries": [], "docs": {} } });
    view.apply(serde_json::from_value::<ViewChange>(whole).unwrap());
    assert_eq!(view.entries, []);
    assert_eq!(view.said(), None);
}
