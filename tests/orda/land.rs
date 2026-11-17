use std::fs;
use std::time::{Duration, Instant};

use orda::app::App;
use orda::day::Zone;
use orda::model::agent::Note;
use orda::model::land::Landing;
use orda::model::map::Move;
use orda::model::{HomeLine, Mode, Model, Place, Project, Run, Runs, State};
use ratatui::crossterm::event::KeyCode;

use crate::contract::start_built;
use crate::support::{NOW, Sandbox, press, screen, screen_of, status, wait_until};

/// The run of the fixtures of `built` at `not on main`, with the branch `ship/orda-agents`.
const BUILT: &str = "20261113T130002-b0b0b002";

/// The number of reads of the runs that the fake `workflows` had.
fn lists(sandbox: &Sandbox) -> usize {
    sandbox
        .log()
        .iter()
        .filter(|line| line.ends_with(" list --json"))
        .count()
}

/// Moves the cursor of home of `app` to the line of the run `id`.
fn to_run(app: &mut App, id: &str) {
    let at = app
        .model()
        .home()
        .iter()
        .position(|line| matches!(line, HomeLine::Run(run) if run.id == id))
        .unwrap();
    while app.model().home_cursor() < at {
        press(app, KeyCode::Down);
    }
}

#[test]
fn l_on_a_run_at_not_on_main_asks_and_lands_its_branch_in_the_background_only_after_y() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);
    to_run(&mut app, BUILT);
    for width in [40, 100, 160] {
        let heading = format!("Home with a run to land ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    press(&mut app, KeyCode::Char('L'));
    assert_eq!(app.model().mode(), Mode::Confirm);
    for width in [40, 100, 160] {
        let heading = format!("Home with a land to confirm ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }

    press(&mut app, KeyCode::Char('n'));
    assert_eq!(app.model().mode(), Mode::Commands);
    assert_eq!(app.model().confirming(), None);
    app.receive(Duration::from_millis(200));
    assert!(!sandbox.home.join("land.args").exists());

    let before = lists(&sandbox);
    press(&mut app, KeyCode::Char('L'));
    press(&mut app, KeyCode::Char('y'));
    assert_eq!(app.model().mode(), Mode::Commands);
    let deadline = Instant::now() + Duration::from_secs(3);
    while !sandbox.home.join("land.args").exists() || lists(&sandbox) == before {
        assert!(
            Instant::now() < deadline,
            "no land, or no read of the runs after it"
        );
        app.receive(Duration::from_millis(50));
    }

    let args = fs::read_to_string(sandbox.home.join("land.args")).unwrap();
    assert_eq!(
        args.lines().collect::<Vec<_>>(),
        ["land", BUILT, "--background"]
    );
    let lands: Vec<String> = sandbox
        .log()
        .into_iter()
        .filter(|line| line.contains(" land "))
        .collect();
    assert_eq!(lands.len(), 1);
    let repo = sandbox.home.join("orda");
    assert!(
        lands[0].starts_with(&format!("{} orda ", repo.display())),
        "{lands:?}"
    );
    assert_eq!(app.model().note(), None);
}

#[test]
fn l_on_every_other_line_of_home_does_nothing() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);
    let count = app.model().home().len();

    for at in 0..count {
        let built = matches!(app.model().home()[at], HomeLine::Run(run) if run.id == BUILT);
        press(&mut app, KeyCode::Char('L'));
        assert_eq!(
            app.model().mode(),
            if built { Mode::Confirm } else { Mode::Commands },
            "line {at}"
        );
        if built {
            press(&mut app, KeyCode::Char('n'));
        }
        press(&mut app, KeyCode::Down);
    }
    app.receive(Duration::from_millis(200));
    assert!(!sandbox.home.join("land.args").exists());

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('L'));
    assert_eq!(app.model().mode(), Mode::Commands);
}

#[test]
fn a_run_at_not_on_main_with_no_branch_has_no_land() {
    let run = |branch: Option<&str>, place: Place| Run {
        id: "1".to_owned(),
        workflow: "ship".to_owned(),
        title: "a run".to_owned(),
        status: status(State::Done),
        place,
        started: None,
        serves: None,
        branch: branch.map(String::from),
    };
    let landable = |run: Run| {
        let project = Project {
            name: "orda".to_owned(),
            dir: "/orda".into(),
        };
        let mut model = Model::new(vec![project], 0, None, Zone::Fixed(0), NOW);
        model.read(
            "orda",
            Ok(Runs {
                home: vec![run],
                ended: Vec::new(),
            }),
        );
        while !matches!(
            model.home().get(model.home_cursor()),
            Some(HomeLine::Run(_))
        ) {
            model.move_cursor(Move::Down);
        }
        model.landable()
    };

    assert_eq!(
        landable(run(Some("ship/a"), Place::NotOnMain(None))),
        Some(Landing {
            id: "1".to_owned(),
            branch: "ship/a".to_owned()
        })
    );
    assert_eq!(landable(run(None, Place::NotOnMain(None))), None);
    assert_eq!(landable(run(Some("ship/a"), Place::Status)), None);
}

#[test]
fn a_land_that_fails_to_start_leaves_its_error_on_the_key_line() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);
    to_run(&mut app, BUILT);
    fs::write(
        sandbox.home.join("workflows.fail"),
        "workflows: unknown run\n",
    )
    .unwrap();

    press(&mut app, KeyCode::Char('L'));
    press(&mut app, KeyCode::Char('y'));
    wait_until(&mut app, "error of the land", |model| {
        model.note().is_some()
    });

    assert_eq!(
        app.model().note(),
        Some(&Note::Failed("workflows: unknown run".to_owned()))
    );
    assert_eq!(screen_of(&app, 100, 10)[9].trim(), "workflows: unknown run");
}
