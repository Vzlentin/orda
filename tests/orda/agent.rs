use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use orda::app::App;
use orda::env::Env;
use orda::model::agent::{Above, Answer, Note, Target, Task};
use orda::model::read::Read;
use orda::model::scroll::Scroll;
use orda::model::{HomeKey, Mark, Model, View};
use orda::watch::Link;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::style::{Color, Modifier};
use serde_json::json;

use crate::support::{
    Host, Sandbox, bold_split, copy, draw, fixture, press, presses, replace, rows, screen,
    screen_of, select, terminal, until, wait_until,
};

const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const TEXT: Color = Color::Rgb(0xff, 0xff, 0xff);

/// The env of the project `orda` of `Sandbox::home_host`, with the campaign of the fixtures of `map`.
pub fn campaign_env(sandbox: &Sandbox) -> Env {
    let repo = sandbox.home_host();
    sandbox.fake(&repo, &fixture("map"))
}

/// The app of `env`, after the first read of its runs.
pub fn start(env: Env) -> App {
    let mut app = App::start(env, None).unwrap();
    wait_until(&mut app, "read of the runs", |model| {
        !model.runs().is_empty()
    });
    app
}

/// Whether the model shows a map that read its run.
fn ready(model: &Model) -> bool {
    matches!(model.view(), View::Map(map) if matches!(map.walk.state, Read::Ready(_)))
}

/// Opens the campaign from the library, then the agent of `implement` of try 1 of `item 1`.
pub fn implement(app: &mut App) {
    presses(app, &[KeyCode::Tab, KeyCode::Enter]);
    wait_until(app, "read of the map", ready);
    presses(
        app,
        &[
            KeyCode::Right,
            KeyCode::Enter,
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Enter,
        ],
    );
}

/// Whether the agent view shows what the host says of the agent.
fn looked(model: &Model) -> bool {
    matches!(model.view(), View::Agent(agent) if !agent.model.is_empty())
}

fn padded(rows: &[&str], width: usize) -> Vec<String> {
    rows.iter().map(|row| format!("{row:width$}")).collect()
}

#[test]
fn draws_the_agent_at_100_columns() {
    let sandbox = Sandbox::new();
    let env = campaign_env(&sandbox);
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(env);

    implement(&mut app);
    wait_until(&mut app, "look at the agent", looked);

    assert_eq!(screen_of(&app, 100, 15), screen("Agent (100 columns)"));
    let View::Agent(agent) = app.model().view() else {
        panic!("no agent");
    };
    assert_eq!(agent.target, Target::Conversation("769".to_owned()));
    assert_eq!(
        agent.todos[0],
        Task {
            id: 1,
            mark: Mark::EndedWell,
            text: "Move the config to vite.config.ts".to_owned()
        }
    );
}

#[test]
fn draws_the_agent_at_40_and_160_columns() {
    let sandbox = Sandbox::new();
    let env = campaign_env(&sandbox);
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(env);

    implement(&mut app);
    wait_until(&mut app, "look at the agent", looked);

    assert_eq!(screen_of(&app, 40, 20), screen("Agent (40 columns)"));
    assert_eq!(screen_of(&app, 160, 18), screen("Agent (160 columns)"));
}

#[test]
fn draws_the_styles_of_the_agent() {
    let sandbox = Sandbox::new();
    let env = campaign_env(&sandbox);
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = start(env);

    implement(&mut app);
    wait_until(&mut app, "look at the agent", looked);

    let mut terminal = terminal(100, 15);
    draw(&mut terminal, &app);
    let buffer = terminal.backend().buffer();

    // The first word of the path and the name are bold, the labels and the model are muted.
    assert!(buffer[(1, 0)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(10, 0)].fg, MUTED);
    assert_eq!(buffer[(1, 2)].fg, TEXT);
    assert!(buffer[(1, 2)].modifier.contains(Modifier::BOLD));
    assert_eq!(buffer[(98, 2)].fg, MUTED);
    assert_eq!(buffer[(1, 4)].fg, MUTED);
    assert_eq!(buffer[(10, 5)].fg, Color::Rgb(0xa2, 0xaf, 0x5f));
}

#[test]
fn with_no_host_the_agent_has_its_role_its_answer_and_its_prompt() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));

    implement(&mut app);

    let rows = screen_of(&app, 100, 15);
    assert_eq!(
        rows[2..6],
        padded(
            &[
                " implementer",
                "",
                " answer   summary: The toolchain is on Vite+, and npm run check passes.",
                "          checks:",
            ],
            100
        )
    );
    assert_eq!(rows[11], format!("{:100}", " prompt   ## memory"));
}

#[test]
fn esc_goes_back_to_the_map_on_the_same_box() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));
    implement(&mut app);
    let View::Agent(agent) = app.model().view() else {
        panic!("no agent");
    };
    let Above::Map(map) = &agent.above else {
        panic!("not under a map");
    };
    let map = View::Map(map.clone());

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), map);
    assert_eq!(screen_of(&app, 100, 15), screen("Ship map (100 columns)"));

    // Tab, left, right and enter do nothing on an agent.
    press(&mut app, KeyCode::Enter);
    let agent = app.model().view().clone();
    presses(
        &mut app,
        &[KeyCode::Tab, KeyCode::Left, KeyCode::Right, KeyCode::Enter],
    );
    assert_eq!(*app.model().view(), agent);

    // A digit that changes the project goes back to the view that opened the map.
    press(&mut app, KeyCode::Char('2'));
    assert!(matches!(app.model().view(), View::Library(_)));
}

#[test]
fn enter_on_khan_opens_its_agent_with_the_todos_of_the_tree_and_its_last_answer() {
    let sandbox = Sandbox::new();
    let _host = Host::serve(&sandbox, "orda", &fixture("host"));
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "khan", |model| model.agents().len() == 2);

    // Enter on the envoy of the parley opens the parley view, and esc goes back to home.
    select(&mut app, HomeKey::Agent(ENVOY.to_owned()));
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Parley(_)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);

    select(&mut app, HomeKey::Agent(KHAN.to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "look at khan", looked);

    assert_eq!(
        screen_of(&app, 100, 10),
        padded(
            &[
                &format!(" khan{}◉ busy ", " ".repeat(88)),
                "",
                &format!(" khan{}anthropic/claude-opus-4-5 · high ", " ".repeat(62)),
                "",
                " todos    ✓ 1 campaign · item 1 of 2",
                "          ◉ 2 campaign · item 2 of 2",
                " answer   I start the campaign.",
                " prompt   orda: agents, a todo and a view",
                "",
                " ↑↓ scroll · o open in Pi, beside Orda · x stop · esc up",
            ],
            100
        )
    );

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn a_watch_reply_that_does_not_parse_shows_its_error_on_the_key_line_of_the_agent() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    std::fs::write(
        fixtures.join("watch-7f3a9c01.jsonl"),
        "{\"ok\":true,\"value\":{\"view\":1}}\n",
    )
    .unwrap();
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "khan", |model| model.agents().len() == 2);

    select(&mut app, HomeKey::Agent(KHAN.to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "the error of the look", |model| {
        model.note().is_some()
    });

    // The watch that failed is the last.
    let watched = watches(&host, KHAN);
    for _ in 0..10 {
        host.push("watch-tree", &khan_event("busy", "doing"));
        app.receive(Duration::from_millis(50));
    }
    assert_eq!(watches(&host, KHAN), watched);

    assert!(matches!(app.model().view(), View::Agent(_)));
    assert_eq!(
        app.model().note(),
        Some(&Note::Failed(
            "The harness host sent an invalid reply: {\"ok\":true,\"value\":{\"view\":1}}"
                .to_owned()
        ))
    );
}

#[test]
fn an_idle_khan_with_no_todo_waits_for_you_on_home() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    replace(
        &fixtures.join("watch-tree.jsonl"),
        r#""name":"khan","kind":"agent","labels":["item:9"],"state":"busy","todos":[{"id":1,"text":"campaign · item 1 of 2","state":"done"},{"id":2,"text":"campaign · item 2 of 2","state":"doing"}]"#,
        r#""name":"khan","kind":"agent","labels":["item:9"],"state":"idle","todos":[]"#,
    );
    replace(
        &fixtures.join("watch-7f3a9c01.jsonl"),
        r#""harness.todos":{"todos":[{"id":1,"text":"campaign · item 1 of 2","state":"done"},{"id":2,"text":"campaign · item 2 of 2","state":"doing"}]}"#,
        r#""harness.todos":{"todos":[]}"#,
    );
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "khan", |model| model.agents().len() == 2);
    app.update(&Event::Resize(100, 30));

    // Both agents need you, so they keep their tree order: khan comes first.
    let home = app.model().home();
    assert_eq!(home[0].what(), "khan");
    assert_eq!(home[0].mark(), Mark::NeedsYou);

    select(&mut app, HomeKey::Agent(KHAN.to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "look at khan", looked);
    let View::Agent(agent) = app.model().view() else {
        panic!("no agent view");
    };
    assert_eq!(agent.mark, Mark::NeedsYou);
    assert_eq!(
        agent.answer,
        Some(Answer::Text("I start the campaign.".to_owned()))
    );
    assert!(agent.todos.is_empty());

    presses(&mut app, &[KeyCode::Esc, KeyCode::Char('t')]);
    assert_eq!(app.model().draft().unwrap().prompt, "khan");
    for char in "go on".chars() {
        press(&mut app, KeyCode::Char(char));
    }
    press(&mut app, KeyCode::Enter);

    let inputs = host.requests_of("input", &mut app, 1);
    assert_eq!(inputs[0]["handle"], "7f3a9c01");
    assert_eq!(inputs[0]["message"], "go on");
}

#[test]
fn up_and_down_scroll_the_agent_by_a_row_and_stop_at_its_ends() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));
    implement(&mut app);
    app.update(&Event::Resize(40, 10));

    // With no host, the agent has no todo: the body has 7 rows for 20 lines, and the last line shows after 13 rows down.
    let top = screen_of(&app, 40, 10);
    assert_eq!(top[2], format!("{:40}", "implementer"));

    press(&mut app, KeyCode::Down);
    assert_eq!(screen_of(&app, 40, 10)[2], format!("{:40}", ""));

    for _ in 0..20 {
        press(&mut app, KeyCode::Down);
    }
    let View::Agent(agent) = app.model().view() else {
        panic!("no agent");
    };
    assert_eq!(agent.scroll, Scroll::Last);
    let bottom = screen_of(&app, 40, 10);
    assert_eq!(
        bottom[8],
        format!("{:40}", "         and run npm run check.")
    );

    press(&mut app, KeyCode::Up);
    assert_eq!(
        screen_of(&app, 40, 10)[8],
        format!("{:40}", "         change, then commit the change")
    );
    for _ in 0..20 {
        press(&mut app, KeyCode::Up);
    }
    assert_eq!(screen_of(&app, 40, 10), top);
}

#[test]
fn a_string_answer_shows_as_its_lines_with_no_blank_row_after_it() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":"The toolchain is on Vite+.\n\n  - npm run check passes, and the page builds on Vite.\n  12. npm test passes with the new tests.\n\n""#,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    // The next lines of a list item start after its marker.
    assert_eq!(
        screen_of(&app, 40, 14)[4..12],
        padded(
            &[
                "answer   The toolchain is on Vite+.",
                "",
                "           - npm run check passes, and",
                "             the page builds on Vite.",
                "           12. npm test passes with the",
                "               new tests.",
                "prompt   ## memory",
                "         #0 item 1 planner: the",
            ],
            40
        )
    );
}

#[test]
fn a_tab_in_a_string_answer_shows_as_four_spaces_and_its_line_wraps_at_its_column() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":"Config:\n{\n\t\"a\": {\n\t\t\"b\": \"one two three four\"\n\t}\n}""#,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    // The two tabs take 8 columns, so the line of "b" wraps at 40 columns, and goes on at the column of its text.
    assert_eq!(
        screen_of(&app, 40, 14)[4..12],
        padded(
            &[
                "answer   Config:",
                "         {",
                "             \"a\": {",
                "                 \"b\": \"one two three",
                "                 four\"",
                "             }",
                "         }",
                "prompt   ## memory",
            ],
            40
        )
    );
    for width in [100, 160] {
        let rows: Vec<String> = screen_of(&app, width, 14)[4..11]
            .iter()
            .map(|row| row.trim_end().to_owned())
            .collect();
        // The view is one column in from 100 columns.
        assert_eq!(
            rows,
            [
                " answer   Config:",
                "          {",
                "              \"a\": {",
                "                  \"b\": \"one two three four\"",
                "              }",
                "          }",
                " prompt   ## memory",
            ]
        );
    }
}

#[test]
fn a_tab_in_a_field_key_counts_in_the_column_of_the_next_lines() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":{"a\tb":"one two three four five six"}"#,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    // The tab of the key takes 4 columns, and the next line of the value starts under its first character.
    assert_eq!(
        screen_of(&app, 40, 14)[4..7],
        padded(
            &[
                "answer   a    b: one two three four five",
                "                 six",
                "prompt   ## memory",
            ],
            40
        )
    );
}

#[test]
fn a_string_answer_shows_its_bold_marks_and_the_prompt_shows_as_typed() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    let show = fixtures.join("show-20261109T074611-83f4987b.json");
    replace(
        &show,
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":"**Summary:** The repo is tiny.""#,
    );
    replace(
        &show,
        r###""prompt":"## memory"###,
        r###""prompt":"## **memory**"###,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    for width in [40, 100, 160] {
        let mut terminal = terminal(width, 14);
        draw(&mut terminal, &app);
        let buffer = terminal.backend().buffer();

        assert!(
            rows(&terminal)[..5].iter().all(|row| !row.contains("**")),
            "{width} columns"
        );
        let (bold, plain) = bold_split(buffer, 4);
        assert_eq!(
            (bold.as_str(), plain.trim_start()),
            ("Summary:", "answer    The repo is tiny."),
            "{width} columns"
        );
        let at = rows(&terminal)[4].find("The").unwrap();
        assert_eq!(buffer[(at as u16, 4)].fg, Color::Reset, "{width} columns");
        let (bold, plain) = bold_split(buffer, 5);
        assert_eq!(
            (bold.as_str(), plain.trim_start()),
            ("", "prompt   ## **memory**"),
            "{width} columns"
        );
    }
}

#[test]
fn the_sender_line_of_a_prompt_shows_on_its_own_row_above_the_prompt() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    let show = fixtures.join("show-20261109T074611-83f4987b.json");
    replace(
        &show,
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":"Done.""#,
    );
    replace(
        &show,
        r###""prompt":"## memory"###,
        r###""prompt":"[from envoy: x (abc1)]\n## memory"###,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    for width in [40, 100, 160] {
        let screen = screen_of(&app, width, 14);
        let at = screen
            .iter()
            .position(|row| row.trim_start().starts_with("prompt"))
            .unwrap_or_else(|| panic!("no prompt row at {width} columns"));
        // The left margin of the screen depends on its width.
        let margin = &screen[at][..screen[at].find("prompt").unwrap()];

        assert_eq!(
            screen[at..at + 2],
            padded(
                &[
                    &format!("{margin}prompt   [from envoy: x (abc1)]"),
                    &format!("{margin}         ## memory"),
                ],
                width.into()
            ),
            "{width} columns"
        );
    }
}

#[test]
fn a_json_answer_shows_its_fields_and_the_items_of_its_lists_under_their_keys() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":{"verdicts":[{"item":1,"verdict":"PASS"},["a","b"]],"notes":[],"the name of a long key":"its value"}"#,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    assert_eq!(
        screen_of(&app, 40, 14)[4..12],
        padded(
            &[
                "answer   verdicts:",
                "           - item: 1",
                "             verdict: PASS",
                "           - - a",
                "             - b",
                "         notes: []",
                "         the name of a long key:",
                "           its value",
            ],
            40
        )
    );
}

#[test]
fn a_json_answer_that_ends_with_blank_lines_has_no_blank_row_before_the_prompt() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""result":{"summary":"The toolchain is on Vite+, and npm run check passes.","checks":["npm run check","npm test"],"commit":{"sha":"9e03423","files":67}}"#,
        r#""result":{"summary":"done\n\n"}"#,
    );
    let mut app = start(sandbox.fake(&repo, &fixtures));
    implement(&mut app);

    assert_eq!(
        screen_of(&app, 40, 14)[4..6],
        padded(&["answer   summary: done", "prompt   ## memory"], 40)
    );
}

/// The ID of khan in the fixtures of `host`, and the file of the reply to its `watch`.
const KHAN: &str = "7f3a9c01";

/// The handle of the envoy of the parley in the fixtures of `host`.
const ENVOY: &str = "c0ffee02";
const KHAN_WATCH: &str = "watch-7f3a9c01.jsonl";

/// The answer of the agent view, if it shows one.
fn answer(model: &Model) -> Option<&Answer> {
    match model.view() {
        View::Agent(agent) => agent.answer.as_ref(),
        _ => None,
    }
}

/// The recorded reply to the `watch` of khan, from `tests/fixtures/host`.
fn khan_reply() -> String {
    std::fs::read_to_string(fixture("host").join(KHAN_WATCH)).unwrap()
}

/// Writes `reply` as the reply to the `watch` of khan in `fixtures`, in one rename, so that the host of the test never
/// reads half of it. An empty reply closes the connection.
fn write_khan_reply(fixtures: &Path, reply: &str) {
    let new = fixtures.join("watch-khan.new");
    std::fs::write(&new, reply).unwrap();
    std::fs::rename(new, fixtures.join(KHAN_WATCH)).unwrap();
}

/// Writes the reply to the `watch` of khan in `fixtures` with the state `state` and the answer `text`.
fn reply_of_khan(fixtures: &Path, state: &str, text: &str) {
    let reply = khan_reply()
        .replace(
            r#""text":"I start the campaign.""#,
            &format!(r#""text":{}"#, serde_json::to_string(text).unwrap()),
        )
        .replace(
            r#""name":"khan","state":"busy""#,
            &format!(r#""name":"khan","state":"{state}""#),
        );
    write_khan_reply(fixtures, &reply);
}

/// The event of the tree that gives khan the state `state`, with its todos of the fixtures: todo 1 done, and todo 2 in
/// the state `second`.
fn khan_event(state: &str, second: &str) -> String {
    json!({ "event": { "nodes": [
        { "id": KHAN, "parent": "agent", "name": "khan", "kind": "agent", "labels": [], "state": state, "todos": [
            { "id": 1, "text": "campaign · item 1 of 2", "state": "done" },
            { "id": 2, "text": "campaign · item 2 of 2", "state": second }
        ] }
    ] } })
    .to_string()
}

/// Sends `event` on the watch of the tree and takes the messages of `app`, again and again, until `done` holds for its
/// model. It fails after `READ`.
fn push_until(host: &Host, app: &mut App, event: &str, what: &str, done: impl Fn(&Model) -> bool) {
    until(
        || {
            if done(app.model()) {
                return Some(());
            }
            host.push("watch-tree", event);
            app.receive(Duration::from_millis(50));
            None
        },
        || format!("no {what}"),
    );
}

/// The `watch` requests of `target`, a handle or a conversation, that the host got.
fn watches(host: &Host, target: &str) -> usize {
    host.requests()
        .iter()
        .filter(|request| {
            request["type"] == "watch"
                && (request["handle"] == target || request["conversation"] == target)
        })
        .count()
}

/// The app with the host of a copy of the fixtures of `host`, on the agent view of khan after its first read.
fn khan_view(sandbox: &Sandbox) -> (Host, PathBuf, App) {
    let fixtures = copy(sandbox, "host");
    let host = Host::serve(sandbox, "orda", &fixtures);
    let mut app = crate::support::start(sandbox);
    wait_until(&mut app, "khan", |model| model.agents().len() == 2);
    select(&mut app, HomeKey::Agent(KHAN.to_owned()));
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "look at khan", looked);
    assert_eq!(
        answer(app.model()),
        Some(&Answer::Text("I start the campaign.".to_owned()))
    );

    (host, fixtures, app)
}

#[test]
fn the_agent_view_shows_the_answer_that_comes_while_it_is_open() {
    let sandbox = Sandbox::new();
    let (host, fixtures, mut app) = khan_view(&sandbox);

    reply_of_khan(
        &fixtures,
        "busy",
        "The rule no-push-to-main is in my rules.",
    );
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "new answer",
        |model| {
            answer(model)
                == Some(&Answer::Text(
                    "The rule no-push-to-main is in my rules.".to_owned(),
                ))
        },
    );

    assert_eq!(
        screen_of(&app, 100, 10)[6],
        format!(
            "{:100}",
            " answer   The rule no-push-to-main is in my rules."
        )
    );
}

#[test]
fn the_agent_view_of_khan_follows_its_todos_after_its_line_goes() {
    let sandbox = Sandbox::new();
    let (host, fixtures, mut app) = khan_view(&sandbox);
    let marks = |model: &Model| match model.view() {
        View::Agent(agent) => agent.todos.iter().map(|task| task.mark).collect(),
        _ => Vec::new(),
    };
    assert_eq!(marks(app.model()), [Mark::EndedWell, Mark::AtWork]);

    // Khan goes idle with both todos done: home has no line of it, and the watch of the view gives the todos.
    let reply = khan_reply()
        .replace(
            r#"{"id":2,"text":"campaign · item 2 of 2","state":"doing"}"#,
            r#"{"id":2,"text":"campaign · item 2 of 2","state":"done"}"#,
        )
        .replace(
            r#""name":"khan","state":"busy""#,
            r#""name":"khan","state":"idle""#,
        );
    write_khan_reply(&fixtures, &reply);
    push_until(
        &host,
        &mut app,
        &khan_event("idle", "done"),
        "done todos",
        |model| marks(model) == [Mark::EndedWell, Mark::EndedWell],
    );

    assert!(matches!(app.model().view(), View::Agent(_)));
    let screen = screen_of(&app, 100, 15);
    let todos = padded(
        &[
            " todos    ✓ 1 campaign · item 1 of 2",
            "          ✓ 2 campaign · item 2 of 2",
        ],
        100,
    );
    assert!(
        screen.windows(2).any(|rows| rows == todos),
        "no done todos in {screen:#?}"
    );
}

#[test]
fn the_agent_view_of_a_khan_that_ends_reads_it_a_last_time_and_stays_open() {
    let sandbox = Sandbox::new();
    let (host, fixtures, mut app) = khan_view(&sandbox);

    reply_of_khan(&fixtures, "ended", "Done: the rule is no-push-to-main.");
    push_until(
        &host,
        &mut app,
        &khan_event("ended", "doing"),
        "last answer",
        |model| {
            answer(model)
                == Some(&Answer::Text(
                    "Done: the rule is no-push-to-main.".to_owned(),
                ))
        },
    );

    // Home has no line of the ended khan, and its view stays open.
    assert_eq!(app.model().agents().len(), 1);
    assert!(matches!(app.model().view(), View::Agent(_)));

    // The read that saw the end is the last.
    let watched = watches(&host, KHAN);
    for _ in 0..10 {
        host.push("watch-tree", &khan_event("ended", "doing"));
        app.receive(Duration::from_millis(50));
    }
    assert_eq!(watches(&host, KHAN), watched);

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn a_new_answer_keeps_the_scroll_of_the_agent_view_and_follows_its_end_from_the_end() {
    let sandbox = Sandbox::new();
    let (host, fixtures, mut app) = khan_view(&sandbox);
    app.update(&Event::Resize(100, 6));

    // Away from the end, the view keeps its first row.
    press(&mut app, KeyCode::Down);
    reply_of_khan(&fixtures, "busy", "one\ntwo");
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "answer of two lines",
        |model| answer(model) == Some(&Answer::Text("one\ntwo".to_owned())),
    );
    let View::Agent(agent) = app.model().view() else {
        panic!("no agent view");
    };
    assert_eq!(agent.scroll, Scroll::Row(1));

    // At the end, the view follows the end.
    presses(&mut app, &[KeyCode::Down; 10]);
    assert_eq!(
        screen_of(&app, 100, 6)[4],
        format!("{:100}", " prompt   orda: agents, a todo and a view")
    );
    reply_of_khan(&fixtures, "busy", "one\ntwo\nthree");
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "answer of three lines",
        |model| answer(model) == Some(&Answer::Text("one\ntwo\nthree".to_owned())),
    );
    assert_eq!(
        screen_of(&app, 100, 6)[4],
        format!("{:100}", " prompt   orda: agents, a todo and a view")
    );
}

#[test]
fn the_agent_view_reads_again_after_the_host_closed_the_connection_of_its_watch() {
    let sandbox = Sandbox::new();
    let (host, fixtures, mut app) = khan_view(&sandbox);

    // The host closes the watches of khan: the view reads again at the next update of the tree.
    write_khan_reply(&fixtures, "");
    let watched = watches(&host, KHAN);
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "watch of khan after a closed one",
        |_| watches(&host, KHAN) >= watched + 2,
    );

    // The host answers again, and the view shows its new answer with no key.
    reply_of_khan(&fixtures, "busy", "The host is back.");
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "answer after the closed watches",
        |model| answer(model) == Some(&Answer::Text("The host is back.".to_owned())),
    );
    assert_eq!(
        screen_of(&app, 100, 10)[6],
        format!("{:100}", " answer   The host is back.")
    );
}

#[test]
fn a_read_with_no_answer_keeps_the_answer_of_the_agent_view() {
    let sandbox = Sandbox::new();
    let (host, fixtures, mut app) = khan_view(&sandbox);

    let entry = r#",{"id":33,"conversationId":31,"kind":"pi.assistant","model":[{"role":"assistant","content":[{"type":"text","text":"I start the campaign."}]}]}"#;
    let reply = khan_reply();
    assert!(
        reply.contains(entry),
        "the reply of khan has no answer to remove"
    );
    assert!(
        reply.contains("claude-opus-4-5"),
        "the reply of khan has no model to rename"
    );
    let reply = reply
        .replace(entry, "")
        .replace("claude-opus-4-5", "claude-opus-4-6");
    write_khan_reply(&fixtures, &reply);
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "read with no answer",
        |model| matches!(model.view(), View::Agent(agent) if agent.model.contains("claude-opus-4-6")),
    );

    assert_eq!(
        answer(app.model()),
        Some(&Answer::Text("I start the campaign.".to_owned()))
    );
}

#[test]
fn the_agent_view_keeps_the_result_of_an_ask_when_the_host_has_another_answer() {
    let sandbox = Sandbox::new();
    let env = campaign_env(&sandbox);
    let fixtures = copy(&sandbox, "host");
    replace(
        &fixtures.join("watch-769.jsonl"),
        r#""entries":[]"#,
        r#""entries":[{"id":770,"conversationId":769,"kind":"pi.assistant","model":[{"role":"assistant","content":[{"type":"text","text":"Another answer."}]}]}]"#,
    );
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(env);

    implement(&mut app);
    let asked = answer(app.model()).cloned();
    assert!(asked.is_some());
    push_until(
        &host,
        &mut app,
        &khan_event("busy", "doing"),
        "third read of the agent",
        |_| watches(&host, "769") >= 3,
    );

    assert_eq!(answer(app.model()), asked.as_ref());
}

#[test]
fn the_agent_view_reads_again_at_each_read_of_the_runs_with_no_watch_of_the_tree() {
    let sandbox = Sandbox::new();
    let env = campaign_env(&sandbox);
    let fixtures = copy(&sandbox, "host");
    std::fs::remove_file(fixtures.join("watch-tree.jsonl")).unwrap();
    let host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = start(env);
    wait_until(&mut app, "failed watch of the tree", |model| {
        matches!(model.host(), Link::Error(_))
    });

    implement(&mut app);
    wait_until(&mut app, "look at the agent", looked);
    let watched = watches(&host, "769");

    // With no update of the tree, the next read of the runs on the timer reads the agent again.
    until(
        || {
            app.receive(Duration::from_millis(50));
            (watches(&host, "769") > watched).then_some(())
        },
        || "no read of the agent at a read of the runs".to_owned(),
    );
}

/// The app with the agent of the step `judge` of the recorded ship `20261116T175218-927f0fc2` open, with no host.
fn resumed_judge(sandbox: &Sandbox) -> App {
    let fixtures = copy(sandbox, "map");
    fs::write(
        fixtures.join("list.json"),
        r#"[{"runId":"20261116T175218-927f0fc2","workflow":"ship","title":"{","state":"done","result":{"status":"shipped","code":0,"score":1},"branch":"feat/add-version-flag-and-a-small-readme","startedAt":"2026-11-16T17:52:18.511Z","item":"@STATE@/orda/items/add-a-version-flag-to-the-small-readme.md","repository":"@HOME@/orda","steps":["✓ research  8s","✓ plan  28s","✓ implement  39s","  +29 -1 in 3 files","✓ round 1/3: review  6s","  SHIP","commit 9b3b07c feat: add --version flag and a small README","✓ judge  7s","  judge 1.00"]}]"#,
    )
    .unwrap();
    let mut app = start(sandbox.fake(&sandbox.home_host(), &fixtures));
    select(
        &mut app,
        HomeKey::Run("20261116T175218-927f0fc2".to_owned()),
    );
    press(&mut app, KeyCode::Enter);
    wait_until(&mut app, "read of the map", ready);
    presses(
        &mut app,
        &[
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Right,
            KeyCode::Enter,
        ],
    );
    assert!(matches!(app.model().view(), View::Agent(_)));
    app
}

#[test]
fn the_prompt_of_the_judge_goes_on_after_its_comma_on_the_next_row_at_120_columns() {
    let sandbox = Sandbox::new();
    let app = resumed_judge(&sandbox);
    let rows = screen_of(&app, 120, 200);

    let comma = rows
        .iter()
        .position(|row| row.trim_end().ends_with("list every finding in one pass,"))
        .unwrap_or_else(|| panic!("no row ends with the comma: {rows:#?}"));
    assert!(
        rows[comma + 1]
            .trim_start()
            .starts_with("not only the first."),
        "{}",
        rows[comma + 1]
    );
}
