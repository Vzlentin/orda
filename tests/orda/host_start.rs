use std::fs;
use std::time::{Duration, Instant};

use orda::app::{App, Flow};
use orda::env::{Env, Program};
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::json;

use crate::support::{
    Host, Sandbox, check_screens, fake_calls, first_read, fixture, fixtures_from, press, screen_of,
    wait_until,
};

/// The environment of the project `orda`, a repository on `main` whose runs are `[]`, with the fake `harness` of the
/// fixtures, which waits for the socket of the host that the test serves.
fn fake_harness(sandbox: &Sandbox) -> Env {
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());

    Env {
        harness: Program {
            name: "sh".to_owned(),
            args: vec![fixture("bin/harness").display().to_string()],
        },
        ..sandbox.env(&repo)
    }
}

/// The app of `env`, after its first read.
fn open(env: Env) -> App {
    let mut app = App::start(env, None).unwrap();
    wait_until(&mut app, "the first read", |model| !model.reading());
    app
}

#[test]
fn the_watch_starts_the_host_at_open_and_the_board_fills_with_no_key() {
    let sandbox = Sandbox::new();
    let mut app = open(fake_harness(&sandbox));

    // While the start of the host waits, home and the board say that the host starts.
    check_screens(&app, "Home with a host that starts");
    press(&mut app, KeyCode::Char('b'));
    check_screens(&app, "Board with a host that starts");
    assert_eq!(
        fake_calls(&sandbox, &mut app, "harness", 1),
        [["--host", "orda", "tree", "--json"]]
    );

    let _host = Host::serve(&sandbox, "orda", &fixtures_from(&sandbox, "board"));
    wait_until(&mut app, "the cards of the board", |model| {
        model.host().watched().is_some() && model.board_count() > 0
    });
    assert!(screen_of(&app, 100, 10)[2].starts_with(" inbox "));
    assert_eq!(fake_calls(&sandbox, &mut app, "harness", 1).len(), 1);
}

#[test]
fn a_start_that_fails_shows_on_home_and_the_board() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("orda");
    sandbox.repo(&repo, "main");
    sandbox.write_hosts(&json!({ "orda": repo }).to_string());
    let mut app = open(sandbox.env(&repo));
    first_read(&mut app);

    check_screens(&app, "Home with a host that did not start");
    press(&mut app, KeyCode::Char('b'));
    check_screens(&app, "Board with a host that did not start");
}

#[test]
fn the_line_of_a_start_that_failed_has_the_error_of_harness() {
    let sandbox = Sandbox::new();
    fs::write(sandbox.home.join("harness.fail"), "harness: no node\n").unwrap();
    let mut app = open(fake_harness(&sandbox));

    wait_until(&mut app, "the failed start", |model| {
        *model.host() == Link::Unstarted("harness: no node".to_owned())
    });
    assert_eq!(
        screen_of(&app, 100, 6)[2],
        format!(
            "{:100}",
            " ?  host      host did not start: harness: no node"
        )
    );
}

#[test]
fn each_watch_starts_the_host_again_at_most_once_in_5_s() {
    let sandbox = Sandbox::new();
    fs::write(sandbox.home.join("harness.fail"), "harness: no node\n").unwrap();
    let mut app = open(fake_harness(&sandbox));
    // The watch of the tree and the watch of the store each start the host once.
    fake_calls(&sandbox, &mut app, "harness", 2);

    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        app.receive(Duration::from_millis(50));
    }
    assert_eq!(fake_calls(&sandbox, &mut app, "harness", 2).len(), 2);
}

#[test]
fn a_host_that_closes_the_watch_is_watched_again_at_once_with_no_start() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = open(fake_harness(&sandbox));
    host.requests_of("watch-tree", &mut app, 1);

    let closed = Instant::now();
    host.close("watch-tree");
    host.requests_of("watch-tree", &mut app, 2);

    assert!(closed.elapsed() < Duration::from_secs(4));
    assert!(!sandbox.home.join("harness.log").exists());
}

#[test]
fn the_digit_key_starts_the_host_of_the_other_project() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = open(fake_harness(&sandbox));
    wait_until(&mut app, "the tree", |model| {
        model.host().watched().is_some()
    });
    let other = app.model().hosts()[1].name.clone();
    fs::write(sandbox.home.join("harness.fail"), "harness: no node\n").unwrap();

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().selected_host().name, other);
    assert_eq!(
        fake_calls(&sandbox, &mut app, "harness", 1),
        [["--host", other.as_str(), "tree", "--json"]]
    );
}

#[test]
fn quit_stops_no_host_and_no_agent() {
    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = open(fake_harness(&sandbox));
    wait_until(&mut app, "the tree", |model| {
        model.host().watched().is_some()
    });

    assert_eq!(press(&mut app, KeyCode::Char('q')), Flow::Quit);
    drop(app);
    std::thread::sleep(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "stop")
    );
}
