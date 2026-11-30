use std::fs;
use std::time::{Duration, Instant};

use orda::day::Zone;
use orda::model::agent::Note;
use orda::model::land::Landing;
use orda::model::map::Move;
use orda::model::{HarnessHost, HomeKey, HomeLine, Mode, Model, Place, Run, Runs, State};
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::contract::{BUILT_RUN, push, start_built};
use crate::support::{
    NOW, Sandbox, check_screens, press, screen, screen_of, select, status, wait_until,
};

/// The number of reads of the runs that the fake `workflows` had.
fn lists(sandbox: &Sandbox) -> usize {
    sandbox
        .log()
        .iter()
        .filter(|line| line.ends_with(" list --json"))
        .count()
}

#[test]
fn l_on_a_run_at_not_on_main_asks_and_lands_its_branch_in_the_background_only_after_y() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start_built(&sandbox);
    select(&mut app, HomeKey::Run(BUILT_RUN.to_owned()));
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
    // The branch is cut, and ` on main? y/n` stays whole.
    assert_eq!(screen_of(&app, 25, 10)[9], "land ship/o… on main? y/n");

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
        ["land", BUILT_RUN, "--background"]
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
    let first = app.model().home()[0].key();
    select(&mut app, first);

    for at in 0..count {
        let built = matches!(app.model().home()[at], HomeLine::Run(run) if run.id == BUILT_RUN);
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
fn a_run_whose_work_item_is_done_is_at_item_done_and_l_lands_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start_built(&sandbox);
    push(
        &host,
        json!({ "items": [{
            "id": 9, "title": "orda: agents, a todo and a view", "state": "done", "stage": "done",
            "needsYou": false, "at": 1, "by": "cli", "edges": []
        }] }),
    );
    wait_until(&mut app, "the run at item done", |model| {
        model
            .runs()
            .iter()
            .any(|run| run.id == BUILT_RUN && matches!(run.place, Place::ItemDone(_)))
    });
    select(&mut app, HomeKey::Run(BUILT_RUN.to_owned()));
    check_screens(&app, "Home with a run of a done work item");

    press(&mut app, KeyCode::Char('L'));
    assert_eq!(app.model().mode(), Mode::Commands);
    app.receive(Duration::from_millis(200));
    assert!(!sandbox.home.join("land.args").exists());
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
        labels: Vec::new(),
        branch: branch.map(String::from),
    };
    let landable = |run: Run| {
        let project = HarnessHost {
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
    select(&mut app, HomeKey::Run(BUILT_RUN.to_owned()));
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
