use orda::app::App;
use orda::env::Env;
use orda::model::agent::{Above, Answer, Note, Target, Task};
use orda::model::read::Read;
use orda::model::{Mark, Model, View};
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::style::{Color, Modifier};

use crate::support::{
    Host, Sandbox, bold_split, copy, draw, fixture, press, presses, replace, rows, screen,
    screen_of, terminal, wait_until,
};

const MUTED: Color = Color::Rgb(0xb2, 0xa4, 0x92);
const TEXT: Color = Color::Rgb(0xff, 0xff, 0xff);

/// The env of the project `orda` of `Sandbox::home_project`, with the campaign of the fixtures of `map`.
pub fn campaign_env(sandbox: &Sandbox) -> Env {
    let repo = sandbox.home_project();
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
    matches!(model.view(), View::Map(map) if matches!(map.state, Read::Ready(_)))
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

    // The parley comes first, as it needs you: enter on it opens the parley view, and esc goes back to home.
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Parley(_)));
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);

    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);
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
                " ↑↓ scroll · o open in Pi, beside Orda · esc up",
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
    let _host = Host::serve(&sandbox, "orda", &fixtures);
    let mut app = crate::support::start(&sandbox);
    wait_until(&mut app, "khan", |model| model.agents().len() == 2);

    presses(&mut app, &[KeyCode::Down, KeyCode::Enter]);
    wait_until(&mut app, "the error of the look", |model| {
        model.note().is_some()
    });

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
        r#""name":"khan","kind":"agent","serves":{"kind":"spawner"},"state":"busy","todos":[{"id":1,"text":"campaign · item 1 of 2","state":"done"},{"id":2,"text":"campaign · item 2 of 2","state":"doing"}]"#,
        r#""name":"khan","kind":"agent","serves":{"kind":"spawner"},"state":"idle","todos":[]"#,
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
    assert_eq!(agent.scroll, 13);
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
    let repo = sandbox.home_project();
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
    let repo = sandbox.home_project();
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
    let repo = sandbox.home_project();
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
    let repo = sandbox.home_project();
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
fn a_json_answer_shows_its_fields_and_the_items_of_its_lists_under_their_keys() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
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
    let repo = sandbox.home_project();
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
