use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use orda::app::App;
use orda::env::Env;
use orda::model::agent::Note;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use crate::agent::{campaign_env, implement, start};
use crate::support::{
    Host, Sandbox, copy, draw, fake_calls, fixture, press, presses, screen_of, terminal,
    wait_until, with_multiplexer,
};

const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);

/// The note of the model of `app`, once one came.
fn note(app: &mut App) -> Note {
    wait_until(app, "note", |model| model.note().is_some());
    app.model().note().unwrap().clone()
}

#[test]
fn with_no_multiplexer_o_shows_the_command_until_the_next_key() {
    let sandbox = Sandbox::new();
    let env = Env {
        harness: orda::env::Program::parse(Some("node /harness/src/cli.ts"), "harness"),
        ..campaign_env(&sandbox)
    };
    let mut app = start(env);
    implement(&mut app);

    press(&mut app, KeyCode::Char('o'));
    assert_eq!(
        note(&mut app),
        Note::Hint(
            "no multiplexer: run node /harness/src/cli.ts --host orda attach --conversation 769"
                .to_owned()
        )
    );

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    assert_eq!(
        screen_of(&app, 100, 15)[14],
        format!(
            "{:100}",
            " no multiplexer: run node /harness/src/cli.ts --host orda attach --conversation 769"
        )
    );
    assert_eq!(terminal.backend().buffer()[(1, 14)].fg, MUTED);

    press(&mut app, KeyCode::Left);
    assert_eq!(app.model().note(), None);
    assert_eq!(
        screen_of(&app, 100, 15)[14],
        format!("{:100}", " ↑↓ scroll · o open in Pi, beside Orda · esc up")
    );
}

#[test]
fn with_a_multiplexer_o_runs_harness_attach_on_the_side() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(with_multiplexer(campaign_env(&sandbox)));
    implement(&mut app);

    press(&mut app, KeyCode::Char('o'));
    let calls = fake_calls(&sandbox, &mut app, "harness", 1);

    assert_eq!(
        calls[0],
        [
            "--host",
            "orda",
            "attach",
            "--conversation",
            "769",
            "--side"
        ]
    );

    // A harness that succeeds leaves no note.
    app.receive(Duration::from_millis(200));
    assert_eq!(app.model().note(), None);
}

#[test]
fn a_harness_attach_that_fails_shows_its_error_in_red_before_the_keys() {
    let sandbox = Sandbox::new();
    let mut app = start(with_multiplexer(campaign_env(&sandbox)));
    fs::write(
        sandbox.home.join("harness.fail"),
        "harness: the window did not open\n",
    )
    .unwrap();
    implement(&mut app);

    press(&mut app, KeyCode::Char('o'));
    assert_eq!(
        note(&mut app),
        Note::Failed("harness: the window did not open".to_owned())
    );

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(1, 14)].fg, ERROR);
}

/// The hint of `o` with no multiplexer on the agent of `conversation`, with the `harness` of `Sandbox::env`.
fn attach_hint(conversation: u64) -> Note {
    Note::Hint(format!(
        "no multiplexer: run sh {} --host orda attach --conversation {conversation}",
        fixture("harness-fails.sh").display()
    ))
}

/// The fixtures of `map` in the sandbox, with `agent` of the show of the run `20261109T074611-83f4987b` set to
/// `agent`, or removed when it is `None`.
fn with_agent(sandbox: &Sandbox, agent: Option<&str>) -> PathBuf {
    let fixtures = copy(sandbox, "map");
    let show = fixtures.join("show-20261109T074611-83f4987b.json");
    let text = fs::read_to_string(&show).unwrap();
    let old = r#""agent":{"conversation":5094,"host":"orda"},"#;
    assert!(text.contains(old));
    fs::write(&show, text.replacen(old, agent.unwrap_or(""), 1)).unwrap();
    fixtures
}

#[test]
fn o_on_a_run_of_home_opens_the_agent_in_its_show() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));

    presses(&mut app, &[KeyCode::Down, KeyCode::Char('o')]);
    assert_eq!(note(&mut app), attach_hint(5094));

    // The agent of the show wins over the agents of the run: 4993 is not the last one, and it does not work.
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = with_agent(
        &sandbox,
        Some(r#""agent":{"conversation":4993,"host":"orda"},"#),
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));

    presses(&mut app, &[KeyCode::Down, KeyCode::Char('o')]);
    assert_eq!(note(&mut app), attach_hint(4993));
}

#[test]
fn o_on_a_run_of_home_whose_show_has_no_agent_is_an_error() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = with_agent(&sandbox, None);
    let mut app = start(sandbox.fake(&repo, &fixtures));

    presses(&mut app, &[KeyCode::Down, KeyCode::Char('o')]);
    assert_eq!(
        note(&mut app),
        Note::Failed("The run 20261109T074611-83f4987b has no agent".to_owned())
    );
}

#[test]
fn o_does_nothing_in_the_library_and_on_a_map() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));

    press(&mut app, KeyCode::Tab);
    assert_eq!(app.model().pi(), None);

    press(&mut app, KeyCode::Enter);
    assert_eq!(app.model().pi(), None);
}
