use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use orda::app::App;
use orda::model::agent::{Leaf, Target};
use orda::model::map::{Move, Session};
use orda::model::read::Read;
use orda::model::reply::Submit;
use orda::model::store::StoreKey;
use orda::model::{HomeKey, Mark, Mode, Model, View};
use orda::project::Request;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::agent::{campaign_env, implement, start};
use crate::map::at_work_with;
use crate::support::{
    Host, Sandbox, copy, fixture, model_screen, press, presses, replace, screen, screen_of, select,
    wait_until,
};

/// The show of the campaign of the fixtures of `map`.
const SHOW: &str = "show-20261109T074611-83f4987b.json";

/// The fixtures of `map` in the sandbox, with the campaign running and its last box, `judge`, at work with its one
/// agent, the conversation 5094.
fn running(sandbox: &Sandbox) -> PathBuf {
    let fixtures = copy(sandbox, "map");
    let show = fixtures.join(SHOW);
    replace(
        &fixtures.join("list.json"),
        r#""state":"done""#,
        r#""state":"running""#,
    );
    replace(&show, r#""state":"done""#, r#""state":"running""#);
    replace(
        &show,
        r#""✓ judge  1m51s","  judge 1.00"]"#,
        r#""◉ judge"]"#,
    );
    replace(
        &show,
        r###"{"kind":"agent","depth":1,"mark":"✓","text":"## Vocabulary","phase":"judge","asks":1,"conversation":5094,"startedAt":"2026-11-09T09:58:05.574Z","facts":"1 ask  1m51s","endedAt":"2026-11-09T09:59:57.143Z"}"###,
        r###"{"kind":"agent","depth":1,"mark":"◉","text":"## Vocabulary","phase":"judge","asks":1,"conversation":5094,"startedAt":"2026-11-09T09:58:05.574Z","facts":"1 ask"}"###,
    );
    fixtures
}

/// Whether the model shows a map that read its run.
fn ready(model: &Model) -> bool {
    matches!(model.view(), View::Map(map) if matches!(map.walk.state, Read::Ready(_)))
}

/// Whether the agent view shows what the host says of the agent.
fn looked(model: &Model) -> bool {
    matches!(model.view(), View::Agent(agent) if !agent.model.is_empty())
}

/// The host of the fixtures of `host`, with the reply of the watch of the conversation 5094, and the app on the map
/// of the running campaign of `running`, with the cursor on its last box.
fn live_map(sandbox: &Sandbox) -> (Host, App) {
    let repo = sandbox.home_host();
    let fixtures = running(sandbox);
    let replies = copy(sandbox, "host");
    fs::copy(
        replies.join("watch-769.jsonl"),
        replies.join("watch-5094.jsonl"),
    )
    .unwrap();
    let host = Host::serve(sandbox, "orda", &replies);
    let mut app = App::start(sandbox.fake(&repo, &fixtures), None).unwrap();
    wait_until(&mut app, "runs and host", |model| {
        model.runs().len() == 1 && model.agents().len() == 2
    });
    select(
        &mut app,
        HomeKey::Run("20261109T074611-83f4987b".to_owned()),
    );
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "read of the map", ready);
    presses(&mut app, &[KeyCode::Right; 6]);
    (host, app)
}

/// The host of the fixtures of `host`, and the app on the view of khan.
fn khan(sandbox: &Sandbox) -> (Host, App) {
    let host = Host::serve(sandbox, "orda", &fixture("host"));
    let mut app = crate::support::start(sandbox);
    wait_until(&mut app, "khan", |model| model.agents().len() == 2);
    select(&mut app, HomeKey::Agent("7f3a9c01".to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "look at khan", looked);
    (host, app)
}

/// The model of `at_work_with`, with the implementer of the conversation 5094 at work under `implement`.
fn implementer_at_work() -> Model {
    at_work_with(vec![Session {
        mark: Mark::AtWork,
        took: None,
        leaf: Leaf {
            conversation: "5094".to_owned(),
            role: "implementer".to_owned(),
            prompt: None,
            model: String::new(),
            answer: None,
        },
    }])
}

/// The key line of `app` at `width` columns, with no margin.
fn key_line(app: &App, width: u16) -> String {
    screen_of(app, width, 10)[9].trim().to_owned()
}

/// The `stop` requests of `host`, once it has `count` of them and a while after.
fn stops(host: &Host, app: &mut App, count: usize) -> Vec<Value> {
    host.requests_of("stop", app, count);
    app.receive(Duration::from_millis(100));
    host.requests_of("stop", app, count)
}

/// Asserts that no `stop` request came to `host`.
fn no_stop(host: &Host, app: &mut App) {
    app.receive(Duration::from_millis(100));
    assert!(
        host.requests()
            .iter()
            .all(|request| request["type"] != "stop")
    );
}

/// Asserts that `x` shows the confirm `stop <name>? y/n`, and that `n`, `esc` and an arrow each cancel it and keep the
/// view.
fn cancels(app: &mut App, name: &str) {
    let view = app.model().view().clone();

    for cancel in [KeyCode::Char('n'), KeyCode::Esc, KeyCode::Down] {
        press(app, KeyCode::Char('x'));
        assert_eq!(app.model().mode(), Mode::Confirm);
        assert_eq!(key_line(app, 100), format!("stop {name}? y/n"));

        press(app, cancel);
        assert_eq!(app.model().mode(), Mode::Commands, "{cancel:?}");
        assert_eq!(*app.model().view(), view, "{cancel:?}");
    }
}

#[test]
fn the_map_of_an_agent_at_work_has_x_stop_and_its_confirm_screens() {
    let mut model = implementer_at_work();
    model.move_cursor(Move::Right);
    assert_eq!(
        model_screen(&model, 100, 10)[9].trim(),
        "←→ ↑↓ move · enter down · x stop · esc up"
    );
    assert_eq!(
        model_screen(&model, 40, 10)[9].trim(),
        "enter down · x stop · esc up"
    );

    assert_eq!(model.store_key(StoreKey::Drop), None);
    assert_eq!(model.mode(), Mode::Confirm);
    for width in [40, 100, 160] {
        let heading = format!("Map with a stop to confirm ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(
            model_screen(&model, width, rows.len() as u16),
            rows,
            "{heading}"
        );
    }
    assert_eq!(model_screen(&model, 15, 10)[9], "stop impl…? y/n");

    assert_eq!(model.confirm(false), None);
    assert_eq!(model.mode(), Mode::Commands);
    assert_eq!(model.store_key(StoreKey::Drop), None);
    assert_eq!(
        model.confirm(true),
        Some(Submit::Request(Request::Stop(Target::Conversation(
            "5094".to_owned()
        ))))
    );
    assert_eq!(model.mode(), Mode::Commands);
}

#[test]
fn x_on_a_live_box_of_a_map_stops_its_agent_by_conversation_as_cli_only_after_y() {
    let sandbox = Sandbox::new();
    let (host, mut app) = live_map(&sandbox);

    assert_eq!(key_line(&app, 40), "enter down · x stop · esc up");
    for width in [100, 160] {
        assert_eq!(
            key_line(&app, width),
            "←→ ↑↓ move · enter down · x stop · esc up"
        );
    }
    cancels(&mut app, "judge");
    no_stop(&host, &mut app);

    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(app.model().mode(), Mode::Commands);
    assert_eq!(
        stops(&host, &mut app, 1),
        [json!({ "type": "stop", "caller": "cli", "conversation": "5094" })]
    );
}

#[test]
fn x_does_nothing_on_a_box_that_ended_and_on_the_map_of_a_run_that_ended() {
    let sandbox = Sandbox::new();
    let (host, mut app) = live_map(&sandbox);

    // `split`, at the start of the map, ended with its one agent.
    presses(&mut app, &[KeyCode::Left; 6]);
    assert_eq!(key_line(&app, 100), "←→ ↑↓ move · enter down · esc up");
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.model().mode(), Mode::Commands);
    no_stop(&host, &mut app);

    let sandbox = Sandbox::new();
    let host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(campaign_env(&sandbox));
    implement(&mut app);
    wait_until(&mut app, "look at the agent", looked);
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.model().mode(), Mode::Commands);
    press(&mut app, KeyCode::Esc);
    assert!(matches!(app.model().view(), View::Map(_)));
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(app.model().mode(), Mode::Commands);
    no_stop(&host, &mut app);
}

#[test]
fn x_on_the_agent_of_a_live_box_stops_it_by_conversation_after_y() {
    let sandbox = Sandbox::new();
    let (host, mut app) = live_map(&sandbox);
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "look at the agent", looked);

    assert_eq!(
        key_line(&app, 100),
        "↑↓ scroll · o open in Pi, beside Orda · x stop · esc up"
    );
    assert_eq!(key_line(&app, 40), "↑↓ scroll · o in Pi · x stop · esc up");
    cancels(&mut app, "judge");
    no_stop(&host, &mut app);

    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(
        stops(&host, &mut app, 1),
        [json!({ "type": "stop", "caller": "cli", "conversation": "5094" })]
    );
}

#[test]
fn x_on_khan_stops_it_by_handle_as_cli_only_after_y() {
    let sandbox = Sandbox::new();
    let (host, mut app) = khan(&sandbox);

    assert_eq!(key_line(&app, 40), "↑↓ scroll · o in Pi · x stop · esc up");
    press(&mut app, KeyCode::Char('x'));
    for width in [40, 100, 160] {
        let heading = format!("Agent with a stop to confirm ({width} columns)");
        let rows = screen(&heading);
        assert_eq!(screen_of(&app, width, rows.len() as u16), rows, "{heading}");
    }
    press(&mut app, KeyCode::Char('n'));
    cancels(&mut app, "khan");
    no_stop(&host, &mut app);

    let View::Agent(view) = app.model().view() else {
        panic!("no agent view");
    };
    let Target::Handle(handle) = view.target.clone() else {
        panic!("khan has no handle");
    };
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(
        stops(&host, &mut app, 1),
        [json!({ "type": "stop", "caller": "cli", "handle": handle })]
    );
}
