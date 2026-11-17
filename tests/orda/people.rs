use std::fs;

use orda::app::{App, Flow};
use orda::env::{Env, Program};
use orda::model::agent::Note;
use orda::model::knowledge::StoreView;
use orda::model::people::{note_name, note_text};
use orda::model::thread::ThreadView;
use orda::model::{Model, View};
use orda::project::Person;
use ratatui::crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;
use serde_json::json;

use crate::support::{
    Host, Sandbox, check_screens, copy_tree, fake_calls, fixture, fixtures_from, in_hc, press,
    presses, screen_of, terminal, vault_dir, wait_until,
};

/// The background of the cursor and of a selected link.
const BACKGROUND: Color = Color::Rgb(0x54, 0x37, 0x1d);

/// The person `id` named `name`.
fn person(id: u64, name: &str) -> Person {
    Person {
        id,
        name: name.to_owned(),
    }
}

/// Sam, the person of the fixtures with a note in the vault.
fn sam() -> Person {
    person(1, "Sam")
}

/// The lines of the body of the page of the walk that shows, once its text came.
fn page_body(model: &Model) -> Vec<String> {
    let View::Store(view) = model.view() else {
        return Vec::new();
    };
    let StoreView::Note(walk) = view.top() else {
        return Vec::new();
    };
    walk.page
        .text
        .as_ref()
        .map(|text| text.body.clone())
        .unwrap_or_default()
}

/// Opens the people of the knowledge screen from home, and the person page of the line `line`, the first one at 0.
fn open_person(app: &mut App, line: usize) {
    press(app, KeyCode::Char('K'));
    press(app, KeyCode::BackTab);
    presses(app, &vec![KeyCode::Down; line]);
    press(app, KeyCode::Enter);
}

/// The trimmed rows of `app` in a terminal of 100 columns and 13 rows.
fn trimmed(app: &App) -> Vec<String> {
    screen_of(app, 100, 13)
        .into_iter()
        .map(|row| row.trim_end().to_owned())
        .collect()
}

/// The app of the project `orda` with the store of the fixtures of `knowledge`, the notes of `tests/fixtures/vault`,
/// and the environment that `env` gives, once the check of the vault has the description of the note of Sam.
pub(crate) fn people_app(sandbox: &Sandbox, env: impl FnOnce(Env) -> Env) -> (Host, App) {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_projects(&json!({ "orda": repo }).to_string());
    let host = Host::serve(sandbox, "orda", &fixtures_from(sandbox, "knowledge"));
    copy_tree(&fixture("vault"), &vault_dir(sandbox));
    let mut app = App::start(env(sandbox.env(&repo)), None).unwrap();

    wait_until(&mut app, "the store and the description of Sam", |model| {
        model.persons().len() == 2 && model.person_description(&sam()).is_some()
    });
    (host, app)
}

/// `env` with the fake editor.
fn with_editor(env: Env) -> Env {
    Env {
        editor: Some(Program {
            name: "sh".to_owned(),
            args: vec![fixture("editor.sh").display().to_string()],
        }),
        ..env
    }
}

#[test]
fn the_note_of_a_person_is_the_slug_of_its_name_in_persons() {
    assert_eq!(note_name(&sam()), "persons/sam");
    assert_eq!(
        note_name(&person(4, "Jean-Luc Picard")),
        "persons/jean-luc-picard"
    );
    assert_eq!(note_name(&person(7, "李")), "persons/person-7");
    assert_eq!(
        note_text(&person(2, "Benoit")),
        "---\ntype: person\ndescription: Notes about Benoit.\n---\n# Benoit\n"
    );
}

#[test]
fn the_people_show_the_description_of_each_note_and_enter_opens_the_person_page() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, |env| env);

    press(&mut app, KeyCode::Char('K'));
    press(&mut app, KeyCode::BackTab);
    check_screens(&app, "People");

    // Only the description takes the `…`: the threads and the day of the last message stay whole.
    for width in [50, 120] {
        let rows = screen_of(&app, width, 13);
        let sam = rows[3].trim_end();
        assert!(
            sam.contains("Sam") && sam.ends_with("  3 threads · last 13 Nov"),
            "{width}: {sam}"
        );
    }

    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);
    check_screens(&app, "Person page");

    // `esc` goes back to the people, with the cursor on Sam.
    press(&mut app, KeyCode::Esc);
    check_screens(&app, "People");
}

#[test]
fn c_on_the_people_adds_a_person_and_a_blank_name_sends_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);

    // `c` adds no person on home and on the vault.
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.model().draft(), None);
    press(&mut app, KeyCode::Char('K'));
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(app.model().draft(), None);

    press(&mut app, KeyCode::BackTab);
    press(&mut app, KeyCode::Char('c'));
    assert_eq!(
        app.model().draft().map(|draft| draft.prompt.as_str()),
        Some("name")
    );
    assert_eq!(screen_of(&app, 100, 6)[5].trim_end(), " name");

    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert!(
        app.model().draft().is_some(),
        "a blank name closes the field"
    );

    press(&mut app, KeyCode::Backspace);
    for char in "Ana".chars() {
        press(&mut app, KeyCode::Char(char));
    }
    check_screens(&app, "New person");
    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        host.requests_of("person", &mut app, 1),
        [json!({ "type": "person", "action": "add", "caller": "orda", "name": "Ana" })]
    );
}

#[test]
fn tab_on_a_person_page_selects_its_threads_and_esc_from_a_thread_goes_back_to_the_page() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, |env| env);
    open_person(&mut app, 0);

    // Benoit has no note: the page has only his threads.
    check_screens(&app, "Person page with no note");

    presses(&mut app, &[KeyCode::Tab, KeyCode::Tab]);
    let mut terminal = terminal(100, 13);
    let Ok(_) = terminal.draw(|frame| orda::views::draw(frame, app.model()));
    let buffer = terminal.backend().buffer();
    assert_eq!(buffer[(1, 4)].bg, BACKGROUND);
    assert_eq!(buffer[(98, 4)].bg, BACKGROUND);
    assert_eq!(buffer[(1, 3)].bg, Color::Reset);
    assert!(trimmed(&app)[12].starts_with(" enter open · tab link · e edit"));

    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the thread",
        |model| matches!(model.view(), View::Store(view) if matches!(view.top(), StoreView::Thread(_))),
    );
    assert_eq!(trimmed(&app)[0], " thread  Sam, Benoit · send window");

    press(&mut app, KeyCode::Esc);
    let rows = trimmed(&app);
    assert_eq!(rows[0], " people › Benoit");
    assert!(rows[12].starts_with(" enter open"), "{}", rows[12]);

    // `shift tab` goes back to the first thread, then to the last one, and `esc` goes back to the people on Benoit.
    presses(&mut app, &[KeyCode::BackTab, KeyCode::BackTab]);
    press(&mut app, KeyCode::Enter);
    wait_until(
        &mut app,
        "the thread",
        |model| matches!(model.view(), View::Store(view) if matches!(view.top(), StoreView::Thread(_))),
    );
    assert_eq!(trimmed(&app)[0], " thread  Sam, Benoit · kickoff");
    presses(&mut app, &[KeyCode::Esc, KeyCode::Esc]);
    let rows = trimmed(&app);
    assert!(rows[2].starts_with(" Benoit"), "{}", rows[2]);
    assert_eq!(rows[12], " enter open · n thread · c new · tab · esc back");
}

#[test]
fn e_with_no_editor_gives_a_hint_and_makes_no_note() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, |env| env);
    open_person(&mut app, 0);

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Continue);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("EDITOR is not set".to_owned()))
    );
    assert!(!vault_dir(&sandbox).join("persons/benoit.md").exists());
}

#[test]
fn e_makes_a_missing_note_keeps_a_note_that_exists_and_the_page_shows_the_change() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, with_editor);
    let vault = vault_dir(&sandbox);

    // On home and on the people, `e` opens no editor.
    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Continue);
    open_person(&mut app, 0);
    assert_eq!(page_body(app.model()), Vec::<String>::new());

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Edit);
    app.edit();
    let note = vault.join("persons/benoit.md");
    assert_eq!(
        fs::read_to_string(&note).unwrap(),
        format!("{}// edited\n", note_text(&person(2, "Benoit")))
    );
    let log = fs::read_to_string(sandbox.home.join("editor.log")).unwrap();
    assert_eq!(
        log.trim_end(),
        format!(
            "{} {}",
            fs::canonicalize(&vault).unwrap().display(),
            note.display()
        )
    );
    assert_eq!(page_body(app.model()), ["# Benoit", "// edited"]);
    let top = &trimmed(&app)[0];
    assert!(
        top.starts_with(" people › Benoit ") && top.ends_with(" person"),
        "{top}"
    );

    // The people show the description of the new note after the next check.
    press(&mut app, KeyCode::Esc);
    let benoit = person(2, "Benoit");
    wait_until(&mut app, "the description of Benoit", |model| {
        model.person_description(&benoit) == Some("Notes about Benoit.")
    });

    // The note of Sam exists: the editor opens it as it is.
    let sam_note = vault.join("persons/sam.md");
    let before = fs::read_to_string(&sam_note).unwrap();
    presses(
        &mut app,
        &[KeyCode::Down, KeyCode::Enter, KeyCode::Char('e')],
    );
    app.edit();
    assert_eq!(
        fs::read_to_string(&sam_note).unwrap(),
        format!("{before}// edited\n")
    );
    assert_eq!(page_body(app.model()).last().unwrap(), "// edited");
}

#[test]
fn in_hc_e_opens_the_note_beside_orda_and_the_page_follows_the_file() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, |env| in_hc(with_editor(env)));
    let vault = vault_dir(&sandbox);
    open_person(&mut app, 0);

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Continue);
    let note = vault.join("persons/benoit.md");
    let calls = fake_calls(&sandbox, &mut app, "hc", 2);
    assert_eq!(
        calls[1],
        [
            "run",
            "--bg",
            "--rm",
            "--no-parent",
            "--cwd",
            &vault.display().to_string(),
            "--label",
            "herdr.space=orda",
            "--label",
            "herdr.tab=orda-1",
            "--",
            "sh",
            &fixture("editor.sh").display().to_string(),
            &note.display().to_string(),
        ]
    );
    assert_eq!(
        fs::read_to_string(&note).unwrap(),
        note_text(&person(2, "Benoit"))
    );

    // The editor saves the note: the check of the vault sees it, and the page reads it again.
    fs::write(
        &note,
        "---\ntype: person\ndescription: Runs loyalty.\n---\nLikes points.\n",
    )
    .unwrap();
    wait_until(&mut app, "the new text of the note", |model| {
        page_body(model) == ["Likes points."]
    });
    assert_eq!(trimmed(&app)[2], " Likes points.");
}

/// The thread view that `model` shows, if it shows one.
fn shown_thread(model: &Model) -> Option<&ThreadView> {
    let View::Store(view) = model.view() else {
        return None;
    };
    match view.top() {
        StoreView::Thread(view) => Some(view),
        _ => None,
    }
}

/// The `thread` requests of `host` with the action `action`, once `count` of them came.
fn thread_requests(
    host: &Host,
    app: &mut App,
    action: &str,
    count: usize,
) -> Vec<serde_json::Value> {
    let of_action = || -> Vec<serde_json::Value> {
        host.requests()
            .into_iter()
            .filter(|request| request["type"] == "thread" && request["action"] == action)
            .collect()
    };
    wait_until(app, &format!("{count} thread {action}"), |_| {
        of_action().len() >= count
    });
    of_action()
}

/// Types `text` in the open field of `app`.
pub(crate) fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

#[test]
fn n_on_a_person_starts_a_thread_with_him_and_opens_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);

    // `n` starts no thread on the vault and on the messages.
    press(&mut app, KeyCode::Char('K'));
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.model().draft(), None);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Tab]);
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.model().draft(), None);

    // On the people, the cursor is on Benoit.
    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "pricing");
    check_screens(&app, "New thread");

    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        thread_requests(&host, &mut app, "add", 1),
        [
            json!({ "type": "thread", "action": "add", "caller": "orda", "topic": "pricing", "persons": [2] })
        ]
    );
    wait_until(&mut app, "the new thread", |model| {
        shown_thread(model).is_some_and(|view| view.thread == 12 && view.read.ready().is_some())
    });
    assert_eq!(trimmed(&app)[0], " thread  Benoit · pricing");

    press(&mut app, KeyCode::Esc);
    assert_eq!(
        trimmed(&app)[12],
        " enter open · n thread · c new · tab · esc back"
    );
}

#[test]
fn a_blank_topic_closes_the_field_with_a_hint_and_sends_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);
    open_person(&mut app, 0);
    assert!(trimmed(&app)[12].contains(" · e edit · n thread · "));

    press(&mut app, KeyCode::Char('n'));
    assert_eq!(
        app.model().draft().map(|draft| draft.prompt.as_str()),
        Some("thread with Benoit")
    );
    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("a thread needs a topic".to_owned()))
    );
    assert_eq!(trimmed(&app)[0], " people › Benoit");

    // The add of a thread from the page opens it above the page.
    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "pricing");
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the new thread", |model| {
        shown_thread(model).is_some_and(|view| view.thread == 12)
    });
    press(&mut app, KeyCode::Esc);
    assert_eq!(trimmed(&app)[0], " people › Benoit");
    assert_eq!(thread_requests(&host, &mut app, "add", 1).len(), 1);
}

#[test]
fn plus_on_a_thread_lists_the_persons_not_in_it_and_enter_adds_one() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);

    // Benoit alone is in his first thread, `double loyalty`.
    open_person(&mut app, 0);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    wait_until(&mut app, "the thread", |model| {
        shown_thread(model).is_some_and(|view| view.thread == 9 && view.read.ready().is_some())
    });
    assert_eq!(
        trimmed(&app)[12],
        " t you said · r reply · + add · e edit · esc back"
    );

    press(&mut app, KeyCode::Char('+'));
    check_screens(&app, "Add to thread");

    // `esc` closes the list and keeps the thread.
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        trimmed(&app)[12],
        " t you said · r reply · + add · e edit · esc back"
    );
    assert_eq!(trimmed(&app)[0], " thread  Benoit · double loyalty");

    presses(
        &mut app,
        &[KeyCode::Char('+'), KeyCode::Down, KeyCode::Enter],
    );
    assert_eq!(
        trimmed(&app)[12],
        " t you said · r reply · + add · e edit · esc back"
    );
    assert_eq!(
        thread_requests(&host, &mut app, "join", 1),
        [json!({ "type": "thread", "action": "join", "caller": "orda", "id": 9, "person": 1 })]
    );

    // Each person is in `send window`: `+` gives a hint and opens no list.
    press(&mut app, KeyCode::Esc);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    wait_until(&mut app, "the thread", |model| {
        shown_thread(model).is_some_and(|view| view.thread == 10)
    });
    press(&mut app, KeyCode::Char('+'));
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("no person to add".to_owned()))
    );
    assert!(shown_thread(app.model()).is_some_and(|view| view.list.is_none()));
}

/// Opens the thread `thread` of the person page of the line `line` of the people, through its link `links`, once
/// its read came.
pub(crate) fn open_thread_of(app: &mut App, line: usize, links: usize, thread: u64) {
    open_person(app, line);
    presses(app, &vec![KeyCode::Tab; links]);
    press(app, KeyCode::Enter);
    wait_until(app, "the thread", |model| {
        shown_thread(model).is_some_and(|view| view.thread == thread && view.read.ready().is_some())
    });
}

/// The `message` requests that `host` got.
fn message_requests(host: &Host) -> Vec<serde_json::Value> {
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "message")
        .collect()
}

/// Pastes `text` in `app`, as a terminal with the bracketed paste gives it.
fn paste(app: &mut App, text: &str) {
    app.update(&Event::Paste(text.to_owned()));
}

#[test]
fn t_on_a_thread_logs_what_you_said_as_sent_and_the_thread_reads_again() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);
    open_thread_of(&mut app, 0, 1, 9);

    // `esc` closes the field and logs nothing.
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(
        app.model().draft().map(|draft| draft.prompt.as_str()),
        Some("you")
    );
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.model().draft(), None);
    assert_eq!(trimmed(&app)[0], " thread  Benoit · double loyalty");
    assert_eq!(message_requests(&host), Vec::<serde_json::Value>::new());

    // A paste keeps its line breaks, and the field grows over the messages.
    press(&mut app, KeyCode::Char('t'));
    paste(&mut app, "Yes, in May.\r\nOnly with the loyalty card.");
    check_screens(&app, "Your message");

    // The thread reads again after the log, and shows the new message.
    let fixtures = sandbox.dir("fixtures-host");
    fs::copy(
        fixture("knowledge/thread-9-logged.jsonl"),
        fixtures.join("thread-9.jsonl"),
    )
    .unwrap();
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        host.requests_of("message", &mut app, 1),
        [json!({
            "type": "message", "action": "log", "caller": "orda", "thread": 9, "from": "user",
            "direction": "out", "state": "sent", "text": "Yes, in May.\nOnly with the loyalty card."
        })]
    );
    wait_until(&mut app, "the thread read again", |model| {
        shown_thread(model)
            .and_then(|view| view.read.ready())
            .is_some_and(|read| read.messages.len() == 3)
    });
    assert_eq!(thread_requests(&host, &mut app, "read", 2).len(), 2);
}

#[test]
fn r_on_a_thread_of_one_person_opens_his_field_at_once_and_a_blank_text_stays_open() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);
    open_thread_of(&mut app, 0, 1, 9);

    press(&mut app, KeyCode::Char('r'));
    assert_eq!(
        app.model().draft().map(|draft| draft.prompt.as_str()),
        Some("Benoit")
    );
    presses(&mut app, &[KeyCode::Char(' '), KeyCode::Enter]);
    assert!(
        app.model().draft().is_some(),
        "a blank text closes the field"
    );

    press(&mut app, KeyCode::Backspace);
    paste(&mut app, "Yes, from May 1.\nThe loyalty team knows.");
    check_screens(&app, "Their message");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        host.requests_of("message", &mut app, 1),
        [json!({
            "type": "message", "action": "log", "caller": "orda", "thread": 9, "from": 2,
            "direction": "in", "text": "Yes, from May 1.\nThe loyalty team knows."
        })]
    );
}

#[test]
fn r_on_a_thread_of_several_persons_lists_them_to_pick_who_said_it() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);
    open_thread_of(&mut app, 0, 2, 10);

    press(&mut app, KeyCode::Char('r'));
    assert_eq!(app.model().draft(), None);
    check_screens(&app, "Pick who said it");

    // While the list is open, `t`, `r` and `+` do nothing, and `esc` closes it.
    presses(
        &mut app,
        &[KeyCode::Char('t'), KeyCode::Char('r'), KeyCode::Char('+')],
    );
    assert_eq!(app.model().draft(), None);
    assert_eq!(trimmed(&app)[12], " ↑↓ select · enter pick · esc back");
    press(&mut app, KeyCode::Esc);
    assert_eq!(
        trimmed(&app)[12],
        " t you said · r reply · + add · e edit · esc back"
    );

    // The persons come in the order of the people: Benoit, then Sam.
    presses(
        &mut app,
        &[KeyCode::Char('r'), KeyCode::Down, KeyCode::Enter],
    );
    assert!(shown_thread(app.model()).is_some_and(|view| view.list.is_none()));
    assert_eq!(
        app.model().draft().map(|draft| draft.prompt.as_str()),
        Some("Sam")
    );
    type_text(&mut app, "Every day.");
    press(&mut app, KeyCode::Enter);
    assert_eq!(
        host.requests_of("message", &mut app, 1),
        [json!({
            "type": "message", "action": "log", "caller": "orda", "thread": 10, "from": 1,
            "direction": "in", "text": "Every day."
        })]
    );
    assert_eq!(message_requests(&host).len(), 1);
}

/// The file of the thread 9 as Orda writes it.
const THREAD_9: &str = "# Benoit · double loyalty

## Benoit · 12 Nov 2026 10:45 <!-- 18 -->

Sales start at J+1 and end at J+35.

## you · 13 Nov 2026 13:20 <!-- 19 -->

Double loyalty points in May?
";

/// `ctrl-e` in `app`.
fn ctrl_e(app: &mut App) -> Flow {
    app.update(&Event::Key(KeyEvent::new(
        KeyCode::Char('e'),
        KeyModifiers::CONTROL,
    )))
}

/// The files of the temporary directory of `sandbox`.
pub(crate) fn temp_files(sandbox: &Sandbox) -> Vec<String> {
    fs::read_dir(&sandbox.temp)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

#[test]
fn e_on_a_thread_edits_it_as_one_file_and_sends_each_change_also_after_a_refused_one() {
    let sandbox = Sandbox::new();
    // In hc too, the file opens in the terminal of Orda.
    let (host, mut app) = people_app(&sandbox, |env| in_hc(with_editor(env)));
    open_thread_of(&mut app, 0, 1, 9);
    let before = temp_files(&sandbox);

    // The host refuses to delete message 18, the source of rule 3.
    fs::write(
        sandbox.dir("fixtures-host").join("message-delete.jsonl"),
        "{\"ok\":false,\"error\":\"Message 18 is the source of rule 3\"}\n",
    )
    .unwrap();
    fs::write(
        sandbox.home.join("editor.in"),
        "# Benoit · double loyalty

## you · 13 Nov 2026 13:20 <!-- 19 -->

Double loyalty points in June?

## Benoit

Only online.
",
    )
    .unwrap();

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Edit);
    app.edit();
    assert_eq!(
        fs::read_to_string(sandbox.home.join("editor.out")).unwrap(),
        THREAD_9
    );
    assert_eq!(temp_files(&sandbox), before);
    assert_eq!(
        host.requests_of("message", &mut app, 3),
        [
            json!({
                "type": "message", "action": "edit", "caller": "orda", "message": 19,
                "text": "Double loyalty points in June?"
            }),
            json!({ "type": "message", "action": "delete", "caller": "orda", "message": 18 }),
            json!({
                "type": "message", "action": "log", "caller": "orda", "thread": 9, "from": 2,
                "direction": "in", "text": "Only online."
            }),
        ]
    );
    wait_until(&mut app, "the error of the delete", |model| {
        model.note()
            == Some(&Note::Failed(
                "Message 18 is the source of rule 3".to_owned(),
            ))
    });
    assert_eq!(thread_requests(&host, &mut app, "read", 2).len(), 2);
}

#[test]
fn ctrl_e_in_the_field_moves_its_text_to_the_file_and_a_file_that_does_not_parse_sends_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, with_editor);
    open_thread_of(&mut app, 0, 1, 9);

    // A block of a person who is not in the thread names itself, and the field keeps its text.
    fs::write(
        sandbox.home.join("editor.in"),
        "## Sam · 12 Nov 2026 10:45 <!-- 18 -->\n\nSales start at J+1.\n",
    )
    .unwrap();
    press(&mut app, KeyCode::Char('r'));
    type_text(&mut app, "Yes");
    assert_eq!(ctrl_e(&mut app), Flow::Edit);
    app.edit();
    assert_eq!(
        fs::read_to_string(sandbox.home.join("editor.out")).unwrap(),
        format!("{THREAD_9}\n## Benoit\n\nYes\n")
    );
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(
            "block \"## Sam · 12 Nov 2026 10:45\": no person Sam in this thread".to_owned()
        ))
    );
    assert_eq!(
        app.model().draft().map(|draft| draft.text.as_str()),
        Some("Yes")
    );

    // A file that parses closes the field, and logs the block of the field now.
    fs::remove_file(sandbox.home.join("editor.in")).unwrap();
    assert_eq!(ctrl_e(&mut app), Flow::Edit);
    app.edit();
    assert_eq!(app.model().draft(), None);
    assert_eq!(
        host.requests_of("message", &mut app, 1),
        [json!({
            "type": "message", "action": "log", "caller": "orda", "thread": 9, "from": 2,
            "direction": "in", "text": "Yes\n// edited"
        })]
    );
    assert_eq!(message_requests(&host).len(), 1);
}

#[test]
fn e_on_a_thread_with_no_editor_gives_a_hint_and_writes_no_file() {
    let sandbox = Sandbox::new();
    let (host, mut app) = people_app(&sandbox, |env| env);
    open_thread_of(&mut app, 0, 1, 9);
    let before = temp_files(&sandbox);

    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Continue);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint("EDITOR is not set".to_owned()))
    );
    assert_eq!(temp_files(&sandbox), before);
    assert_eq!(message_requests(&host), Vec::<serde_json::Value>::new());
}

#[test]
fn esc_from_a_thread_that_n_started_on_a_person_page_goes_back_to_the_page_after_its_messages() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = people_app(&sandbox, with_editor);
    open_person(&mut app, 0);
    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Edit);
    app.edit();

    press(&mut app, KeyCode::Char('n'));
    type_text(&mut app, "pricing");
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the new thread", |model| {
        shown_thread(model).is_some_and(|view| view.thread == 12 && view.read.ready().is_some())
    });
    presses(&mut app, &[KeyCode::Char('+'), KeyCode::Enter]);
    press(&mut app, KeyCode::Char('t'));
    type_text(&mut app, "Fine for me.");
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('r'));
    type_text(&mut app, "Done.");
    press(&mut app, KeyCode::Enter);
    assert_eq!(press(&mut app, KeyCode::Char('e')), Flow::Edit);
    app.edit();
    press(&mut app, KeyCode::Char('t'));
    type_text(&mut app, "From the field.");
    assert_eq!(ctrl_e(&mut app), Flow::Edit);
    app.edit();
    wait_until(&mut app, "the thread read again", |model| {
        shown_thread(model).is_some_and(|view| view.thread == 12 && view.read.ready().is_some())
    });

    press(&mut app, KeyCode::Esc);
    let rows = trimmed(&app);
    assert!(rows[0].starts_with(" people › Benoit"), "{}", rows[0]);
    assert!(
        rows[12].starts_with(" tab link · e edit · n thread"),
        "{}",
        rows[12]
    );
}
