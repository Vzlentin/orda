use orda::app::App;
use orda::env::Env;
use orda::model::agent::{Above, Target, Task};
use orda::model::read::Read;
use orda::model::{Mark, Model, View};
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::style::{Color, Modifier};

use crate::support::{
    Host, Sandbox, copy, draw, fixture, press, presses, replace, screen, screen_of, terminal,
    wait_until,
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

    assert_eq!(
        screen_of(&app, 40, 10),
        padded(
            &[
                "campaign › item 1 › try 1 › ship › impl…",
                "",
                "implementer",
                "",
                "prompt   Implement the plan of this ite…",
                "todos    ✓ 1 Move the config to vite.co…",
                "         ✓ 2 Make npm run check pass",
                "answer   The toolchain is on Vite+, and…",
                "",
                "o open in Pi, beside Orda · esc up",
            ],
            40
        )
    );

    let wide = screen_of(&app, 160, 10);
    assert_eq!(
        wide,
        padded(
            &[
                &format!(
                    " campaign › item 1 › try 1 › ship › implement{}✓ 10m 29s · +3115 −736 in 67 files ",
                    " ".repeat(80)
                ),
                "",
                &format!(
                    " implementer{}claude-pool/claude-opus-5-5 · high",
                    " ".repeat(113)
                ),
                "",
                " prompt   Implement the plan of this item, then commit the change.",
                " todos    ✓ 1 Move the config to vite.config.ts",
                "          ✓ 2 Make npm run check pass",
                " answer   The toolchain is on Vite+, and npm run check passes.",
                "",
                " o open in Pi, beside Orda · esc up",
            ],
            160
        )
    );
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
fn with_no_host_the_agent_has_its_role_its_prompt_and_its_answer() {
    let sandbox = Sandbox::new();
    let mut app = start(campaign_env(&sandbox));

    implement(&mut app);

    let rows = screen_of(&app, 100, 9);
    assert_eq!(
        rows[2..6],
        padded(
            &[
                " implementer",
                "",
                " prompt   Implement the plan of this item, then commit the change.",
                " answer   The toolchain is on Vite+, and npm run check passes.",
            ],
            100
        )
    );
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

    // Tab, the arrows and enter do nothing on an agent.
    press(&mut app, KeyCode::Enter);
    let agent = app.model().view().clone();
    presses(
        &mut app,
        &[KeyCode::Tab, KeyCode::Left, KeyCode::Down, KeyCode::Enter],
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
                " prompt   orda: agents, a todo and a view",
                " todos    ✓ 1 campaign · item 1 of 2",
                "          ◉ 2 campaign · item 2 of 2",
                " answer   I start the campaign.",
                "",
                " o open in Pi, beside Orda · esc up",
            ],
            100
        )
    );

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn an_idle_khan_with_no_todo_waits_for_you_on_home() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "host");
    replace(
        &fixtures.join("watch-tree.jsonl"),
        r#""name":"khan","kind":"agent","state":"busy","todos":[{"id":1,"text":"campaign · item 1 of 2","state":"done"},{"id":2,"text":"campaign · item 2 of 2","state":"doing"}]"#,
        r#""name":"khan","kind":"agent","state":"idle","todos":[]"#,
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
    assert_eq!(agent.answer.as_deref(), Some("I start the campaign."));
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
