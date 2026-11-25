use std::fs;
use std::path::Path;

use orda::app::App;
use orda::day::Zone;
use orda::env::{Env, Program};
use orda::model::agent::Note;
use orda::model::{HarnessHost, HomeKey, Model, Runs};
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::support::{NOW, Sandbox, fake_calls, fixture, model_screen, press, screen, wait_until};

/// The keys of the lines of home of `app`.
fn keys(app: &App) -> Vec<HomeKey> {
    app.model().home().iter().map(|line| line.key()).collect()
}

/// Whether home of `app` has the line of the folder with no host.
fn unhosted(app: &App) -> bool {
    keys(app).contains(&HomeKey::Unhosted)
}

/// The names of the hosts of `app`.
fn names(app: &App) -> Vec<String> {
    app.model()
        .hosts()
        .iter()
        .map(|host| host.name.clone())
        .collect()
}

/// The environment of `sandbox.env(cwd)` with the fake `harness` of the fixtures.
fn fake_harness(sandbox: &Sandbox, cwd: &Path) -> Env {
    Env {
        harness: Program {
            name: "sh".to_owned(),
            args: vec![fixture("bin/harness").display().to_string()],
        },
        ..sandbox.env(cwd)
    }
}

/// The `create` calls of the fake `harness`, after at least `count` calls.
fn creates(sandbox: &Sandbox, app: &mut App, count: usize) -> Vec<Vec<String>> {
    fake_calls(sandbox, app, "harness", count)
        .into_iter()
        .filter(|call| call.first().is_some_and(|arg| arg == "create"))
        .collect()
}

/// Waits until `app` has the note of the failure `error`.
fn wait_failed(app: &mut App, error: &str) {
    wait_until(app, "the note of the create", |model| {
        model.note() == Some(&Note::Failed(error.to_owned()))
    });
}

#[test]
fn home_shows_the_line_first_with_the_cursor_on_it_in_a_folder_with_no_host() {
    let sandbox = Sandbox::new();
    let dir = sandbox.dir("Demo");
    let app = App::start(sandbox.env(&dir), None).unwrap();

    assert_eq!(app.model().selected_host().name, "main");
    assert_eq!(keys(&app)[0], HomeKey::Unhosted);
    assert_eq!(app.model().home_cursor(), 0);
    assert_eq!(app.model().home()[0].title(), "no host for this folder");
}

#[test]
fn home_shows_no_line_with_a_host_named_or_found_or_in_the_home_directory() {
    let sandbox = Sandbox::new();
    let demo = sandbox.dir("demo");
    let sub = sandbox.dir("demo/sub");
    let other = sandbox.dir("Other");
    sandbox.write_hosts(&json!({ "demo": demo }).to_string());

    let cases = [
        (sandbox.env(&other), Some("main")),
        (
            Env {
                harness_host: Some("main".to_owned()),
                ..sandbox.env(&other)
            },
            None,
        ),
        (sandbox.env(&demo), None),
        (sandbox.env(&sub), None),
        (sandbox.env(&sandbox.home), None),
    ];

    for (env, arg) in cases {
        let cwd = env.cwd.clone();
        let app = App::start(env, arg).unwrap();
        assert!(!unhosted(&app), "{} with {arg:?}", cwd.display());
    }

    let app = App::start(sandbox.env(&other), None).unwrap();
    assert!(unhosted(&app));
}

#[test]
fn the_line_goes_on_another_host_and_comes_back_on_main() {
    let sandbox = Sandbox::new();
    let demo = sandbox.dir("demo");
    let other = sandbox.dir("Other");
    sandbox.write_hosts(&json!({ "demo": demo }).to_string());
    let mut app = App::start(sandbox.env(&other), None).unwrap();

    press(&mut app, KeyCode::Char('1'));
    assert_eq!(app.model().selected_host().name, "demo");
    assert!(!unhosted(&app));

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().selected_host().name, "main");
    assert!(unhosted(&app));
}

#[test]
fn c_creates_the_host_of_the_folder_and_selects_it() {
    let sandbox = Sandbox::new();
    let dir = sandbox.dir("Demo");
    fs::write(
        sandbox.home.join("harness.hosts"),
        json!({ "demo": dir }).to_string(),
    )
    .unwrap();
    let mut app = App::start(fake_harness(&sandbox, &dir), None).unwrap();

    press(&mut app, KeyCode::Char('c'));
    wait_until(&mut app, "the new host", |model| {
        model.selected_host().name == "demo"
    });

    let cwd = dir.display().to_string();
    assert_eq!(
        creates(&sandbox, &mut app, 1),
        [["create", "demo", "--cwd", cwd.as_str()]]
    );
    assert_eq!(names(&app), ["demo", "main"]);
    assert!(!unhosted(&app));

    press(&mut app, KeyCode::Char('2'));
    assert!(!unhosted(&app));
}

#[test]
fn a_create_that_fails_leaves_its_error_on_main_until_the_next_key() {
    let sandbox = Sandbox::new();
    let dir = sandbox.dir("Demo");
    fs::write(sandbox.home.join("harness.fail"), "harness: name taken\n").unwrap();
    let mut app = App::start(fake_harness(&sandbox, &dir), None).unwrap();

    press(&mut app, KeyCode::Char('c'));
    wait_failed(&mut app, "harness: name taken");

    assert_eq!(app.model().selected_host().name, "main");
    assert_eq!(names(&app), ["main"]);
    assert!(unhosted(&app));

    press(&mut app, KeyCode::Down);
    assert_eq!(app.model().note(), None);
}

#[test]
fn a_create_that_adds_no_host_fails_on_main() {
    let sandbox = Sandbox::new();
    let dir = sandbox.dir("Demo");
    let mut app = App::start(fake_harness(&sandbox, &dir), None).unwrap();

    press(&mut app, KeyCode::Char('c'));
    wait_failed(&mut app, "harness create added no host demo");

    assert_eq!(app.model().selected_host().name, "main");
    assert!(unhosted(&app));

    press(&mut app, KeyCode::Down);
    assert_eq!(app.model().note(), None);
}

#[test]
fn home_with_no_host_for_this_folder_has_c_create_host_on_its_key_line() {
    let main = HarnessHost {
        name: "main".to_owned(),
        dir: "/home/me".into(),
    };
    let mut model = Model::new(vec![main], 0, None, Zone::Fixed(0), NOW);
    model.read("main", Ok(Runs::default()));
    model.set_unhosted(Some("/home/me/Demo".into()));

    for width in [40, 100, 160] {
        let heading = format!("Home with no host for this folder ({width} columns)");
        assert_eq!(
            model_screen(&model, width, 7),
            screen(&heading),
            "{heading}"
        );
    }
    assert_eq!(model.create_host(), Some("/home/me/Demo".into()));

    assert!(model.toggle_board());
    assert_eq!(model.create_host(), None);
}
