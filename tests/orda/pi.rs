use std::fs;
use std::time::{Duration, Instant};

use orda::app::App;
use orda::env::Env;
use orda::model::agent::Note;
use orda::pi;
use ratatui::crossterm::event::KeyCode;
use ratatui::style::Color;

use crate::agent::{campaign_env, implement, start};
use crate::support::{
    Host, READ, Sandbox, copy, draw, fixture, press, screen_of, terminal, wait_until,
};

const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);

/// `env` in the hc terminal `t1`, with the fake `hc` first on its `PATH`.
fn in_hc(env: Env) -> Env {
    let path = std::env::var("PATH").unwrap_or_default();

    Env {
        hc_terminal: Some("t1".to_owned()),
        path: Some(format!("{}:{path}", fixture("bin").display()).into()),
        ..env
    }
}

/// The calls of the fake `hc`, each one with its arguments, once `count` calls came. It fails after `READ`.
fn hc_calls(sandbox: &Sandbox, app: &mut App, count: usize) -> Vec<Vec<String>> {
    let deadline = Instant::now() + READ;

    loop {
        let log = fs::read_to_string(sandbox.home.join("hc.log")).unwrap_or_default();
        let calls: Vec<Vec<String>> = log
            .split_terminator("\n\n")
            .map(|call| call.lines().map(String::from).collect())
            .collect();

        if calls.len() >= count {
            return calls;
        }
        assert!(Instant::now() < deadline, "no {count} hc calls");
        app.receive(Duration::from_millis(50));
    }
}

/// The note of the model of `app`, once one came.
fn note(app: &mut App) -> Note {
    wait_until(app, "note", |model| model.note().is_some());
    app.model().note().unwrap().clone()
}

#[test]
fn the_terminal_name_is_the_label_in_lowercase_with_only_the_characters_that_hc_takes() {
    assert_eq!(
        pi::terminal_name("implementer").as_deref(),
        Some("implementer")
    );
    assert_eq!(
        pi::terminal_name("--Parley: Levels & Shades").as_deref(),
        Some("parley--levels---shades")
    );
    assert_eq!(
        pi::terminal_name(&"a".repeat(40)).as_deref(),
        Some("a".repeat(32).as_str())
    );
    assert_eq!(pi::terminal_name("t7"), None);
    assert_eq!(pi::terminal_name("t1b"), None);
    assert_eq!(pi::terminal_name("ta"), Some("ta".to_owned()));
    assert_eq!(pi::terminal_name("t0"), Some("t0".to_owned()));
    assert_eq!(pi::terminal_name("--"), None);
}

#[test]
fn outside_hc_o_shows_the_command_until_the_next_key() {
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
            "not in hc: run node /harness/src/cli.ts --project orda attach --conversation 769"
                .to_owned()
        )
    );

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    assert_eq!(
        screen_of(&app, 100, 15)[14],
        format!(
            "{:100}",
            " not in hc: run node /harness/src/cli.ts --project orda attach --conversation 769"
        )
    );
    assert_eq!(terminal.backend().buffer()[(1, 14)].fg, MUTED);

    press(&mut app, KeyCode::Left);
    assert_eq!(app.model().note(), None);
    assert_eq!(
        screen_of(&app, 100, 15)[14],
        format!("{:100}", " o open in Pi, beside Orda · esc up")
    );
}

#[test]
fn in_hc_o_runs_harness_attach_in_a_terminal_beside_orda() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(in_hc(campaign_env(&sandbox)));
    implement(&mut app);

    press(&mut app, KeyCode::Char('o'));
    let calls = hc_calls(&sandbox, &mut app, 2);

    assert_eq!(calls[0], ["get", "--json", "t1"]);
    let state = format!("XDG_STATE_HOME={}", sandbox.state.display());
    let config = format!("XDG_CONFIG_HOME={}", sandbox.config.display());
    assert_eq!(
        calls[1],
        [
            "run",
            "--bg",
            "--keep",
            "--no-parent",
            "--cwd",
            "/home/vzl/Dev/orda",
            "--name",
            "implementer",
            "--label",
            "herdr.space=orda",
            "--label",
            "herdr.tab=orda-1",
            "--",
            "env",
            &state,
            &config,
            "harness",
            "--project",
            "orda",
            "attach",
            "--conversation",
            "769",
        ]
    );

    // A run that succeeds leaves no note.
    app.receive(Duration::from_millis(200));
    assert_eq!(app.model().note(), None);
}

#[test]
fn in_hc_with_no_host_o_runs_in_the_project_directory_with_no_name() {
    let sandbox = Sandbox::new();
    let mut app = start(in_hc(campaign_env(&sandbox)));
    implement(&mut app);

    press(&mut app, KeyCode::Char('o'));
    let calls = hc_calls(&sandbox, &mut app, 2);

    assert_eq!(
        calls[1][..6],
        [
            "run",
            "--bg",
            "--keep",
            "--no-parent",
            "--cwd",
            &sandbox.home.join("orda").display().to_string(),
        ]
    );
    assert_eq!(calls[1][6], "--label");
}

#[test]
fn an_hc_that_fails_shows_its_error_in_red_before_the_keys() {
    let sandbox = Sandbox::new();
    let mut app = start(in_hc(campaign_env(&sandbox)));
    fs::write(sandbox.home.join("hc.fail"), "hc: no server\n").unwrap();
    implement(&mut app);

    press(&mut app, KeyCode::Char('o'));
    assert_eq!(note(&mut app), Note::Failed("hc: no server".to_owned()));

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    assert_eq!(terminal.backend().buffer()[(1, 14)].fg, ERROR);
    assert_eq!(hc_calls(&sandbox, &mut app, 1).len(), 1);
}

#[test]
fn o_on_a_run_of_home_opens_its_last_agent_and_a_run_with_no_agent_is_an_error() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));

    press(&mut app, KeyCode::Char('o'));
    assert_eq!(
        note(&mut app),
        Note::Hint("not in hc: run harness --project orda attach --conversation 5163".to_owned())
    );

    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "map");
    let agents = fixtures.join("agents-20261109T074611-83f4987b.json");
    let text = fs::read_to_string(&agents).unwrap();
    let start_of_agents = text.find(r#""agents":["#).unwrap();
    fs::write(
        &agents,
        format!("{}\"agents\":[]}}\n", &text[..start_of_agents]),
    )
    .unwrap();
    let mut app = start(sandbox.fake(&repo, &fixtures));

    press(&mut app, KeyCode::Char('o'));
    assert_eq!(
        note(&mut app),
        Note::Failed("The run 20261109T074611-83f4987b has no agent".to_owned())
    );
}

#[test]
fn o_on_a_run_of_home_opens_its_last_agent_at_work_before_one_that_started_later() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "map");
    let agents = fixtures.join("agents-20261109T074611-83f4987b.json");
    let text = fs::read_to_string(&agents).unwrap();
    let start_of_agents = text.find(r#""agents":["#).unwrap();
    let agent = |mark: &str, conversation: u64, started_at: &str| {
        format!(
            r#"{{"kind":"agent","depth":0,"mark":"{mark}","text":"Work.","phase":"work","model":"","asks":1,"conversation":{conversation},"startedAt":"{started_at}","facts":"1 ask"}}"#
        )
    };
    let list = [
        agent("◉", 11, "2026-11-09T08:00:00.000Z"),
        agent("◉", 22, "2026-11-09T08:01:00.000Z"),
        agent("✓", 33, "2026-11-09T09:00:00.000Z"),
    ]
    .join(",");
    fs::write(
        &agents,
        format!("{}\"agents\":[{list}]}}\n", &text[..start_of_agents]),
    )
    .unwrap();
    let mut app = start(sandbox.fake(&repo, &fixtures));

    press(&mut app, KeyCode::Char('o'));
    assert_eq!(
        note(&mut app),
        Note::Hint("not in hc: run harness --project orda attach --conversation 22".to_owned())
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
