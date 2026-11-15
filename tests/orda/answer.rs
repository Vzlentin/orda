use std::fs;

use orda::app::App;
use orda::model::agent::Note;
use orda::model::ask::Ask;
use orda::model::home::HomeLine;
use orda::model::{Place, View};
use ratatui::crossterm::event::{Event, KeyCode};

use crate::support::{
    Host, READ, Sandbox, copy, fixture, press, presses, replace, screen_of, wait_until,
};

/// The app on the project `orda` of the fixtures of `home`, with no host, its first read taken, and the cursor on the
/// first line below the line of no host.
fn start(sandbox: &Sandbox) -> App {
    let repo = sandbox.home_project();
    let mut app = App::start(sandbox.fake(&repo, &fixture("home")), None).unwrap();

    assert!(app.receive(READ));
    assert_eq!(app.model().error(), None);
    press(&mut app, KeyCode::Down);
    app
}

/// Types `text` on the open draft line.
fn type_text(app: &mut App, text: &str) {
    for char in text.chars() {
        press(app, KeyCode::Char(char));
    }
}

/// The calls of the fake `workflows` that are not reads.
fn resumes(sandbox: &Sandbox) -> Vec<String> {
    sandbox
        .log()
        .into_iter()
        .filter(|line| line.contains(" resume "))
        .collect()
}

#[test]
fn t_on_a_waiting_run_resumes_it_with_the_answer() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);

    // The waiting run comes first: its question is the prompt of the draft line.
    press(&mut app, KeyCode::Char('t'));
    type_text(&mut app, "5 levels");
    assert_eq!(
        screen_of(&app, 100, 8)[7],
        format!(" {:98} ", "question 3 of 4  5 levels")
    );
    assert_eq!(
        screen_of(&app, 40, 8)[7],
        format!("{:40}", "question 3 of 4  5 levels")
    );
    type_text(&mut app, ", one shade each, as the workflows nest");
    assert_eq!(
        screen_of(&app, 40, 8)[7],
        "question 3 of 4  … as the workflows nest"
    );

    press(&mut app, KeyCode::Enter);
    assert_eq!(app.model().draft(), None);
    wait_until(&mut app, "the resume", |_| {
        sandbox.home.join("resume.args").exists()
    });

    let answer = "5 levels, one shade each, as the workflows nest";
    let log = resumes(&sandbox);
    assert_eq!(log.len(), 1);
    assert!(
        log[0].ends_with(&format!(
            " resume 20261110T100001-a1b2c301 --answer={answer} --background"
        )),
        "{log:?}"
    );
    let args = fs::read_to_string(sandbox.home.join("resume.args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        [
            "resume",
            "20261110T100001-a1b2c301",
            &format!("--answer={answer}"),
            "--background"
        ]
    );
}

#[test]
fn a_waiting_run_keeps_its_whole_question_and_shows_its_first_line() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);

    let question = "question 3 of 4\nHow many levels get a shade in the map?";
    let place = app.model().home().into_iter().find_map(|line| match line {
        HomeLine::Run(run) if run.id == "20261110T100001-a1b2c301" => Some(run.place.clone()),
        _ => None,
    });
    assert_eq!(place, Some(Place::Question(Ask::new(question))));

    // The home row and the prompt of `t` show the first line of the ask.
    let screen = screen_of(&app, 100, 8);
    assert!(
        screen.iter().any(|row| row.contains("question 3 of 4")),
        "{screen:#?}"
    );
    assert!(
        !screen.iter().any(|row| row.contains("How many levels")),
        "{screen:#?}"
    );
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.model().draft().unwrap().prompt, "question 3 of 4");
}

#[test]
fn esc_closes_the_draft_and_sends_nothing() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);

    press(&mut app, KeyCode::Char('t'));
    type_text(&mut app, "tq");
    // `q` types on the draft line: it does not quit.
    assert_eq!(app.model().draft().unwrap().text, "tq");
    press(&mut app, KeyCode::Esc);
    assert_eq!(app.model().draft(), None);
    assert_eq!(*app.model().view(), View::Home);

    // `t` on a line that does not wait opens no draft.
    presses(&mut app, &[KeyCode::Down, KeyCode::Char('t')]);
    assert_eq!(app.model().draft(), None);
    app.receive(std::time::Duration::from_millis(200));
    assert_eq!(resumes(&sandbox), Vec::<String>::new());
}

#[test]
fn a_resume_that_fails_leaves_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    fs::write(
        sandbox.home.join("workflows.fail"),
        "The run is not waiting\n",
    )
    .unwrap();

    press(&mut app, KeyCode::Char('t'));
    type_text(&mut app, "b");
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the error", |model| model.note().is_some());

    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("The run is not waiting".to_owned()))
    );
}

#[test]
fn t_on_an_idle_khan_sends_the_answer_as_input() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    replace(
        &fixtures.join("watch-tree.jsonl"),
        r#""name":"khan","kind":"agent","serves":{"kind":"spawner"},"state":"busy""#,
        r#""name":"khan","kind":"agent","serves":{"kind":"spawner"},"state":"idle""#,
    );
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "agents", |model| model.agents().len() == 2);
    // An answer to khan has no line of the room of the parley view.
    app.update(&Event::Resize(100, 30));

    // Both agents need you, so they keep their tree order: khan comes first.
    press(&mut app, KeyCode::Char('t'));
    assert_eq!(app.model().draft().unwrap().prompt, "khan");
    type_text(&mut app, "go on");
    press(&mut app, KeyCode::Enter);

    let inputs = host.requests_of("input", &mut app, 1);
    assert_eq!(inputs[0]["handle"], "7f3a9c01");
    assert_eq!(inputs[0]["message"], "go on");
    assert_eq!(inputs[0]["followUp"], true);
}
