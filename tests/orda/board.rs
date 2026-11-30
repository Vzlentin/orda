use orda::app::App;
use orda::model::agent::{Pick, Target};
use orda::model::new::Section;
use orda::model::{Mode, Model, View};
use orda::project::ItemStage;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Size;
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::support::{
    Host, Sandbox, check_screens, draw, fixture, fixtures_from, press, presses, rows, screen_of,
    terminal, wait_until,
};

/// The error color of the key line.
const ERROR: Color = Color::Rgb(0xe9, 0x87, 0x7f);

/// The ID of the card of the cursor of the board of `model`, none when it shows no board or no card.
fn card(model: &Model) -> Option<u64> {
    let columns = model.board_columns();
    let (column, row) = model.board_cursor(&columns)?;
    matches!(model.view(), View::Board(_)).then(|| columns[column].cards[row].item.id)
}

/// Whether `model` has the store, the tree with the conversation of khan, and the runs.
fn ready(model: &Model) -> bool {
    matches!(model.store(), Link::Watched(_))
        && model
            .agents()
            .iter()
            .any(|agent| agent.conversation.is_some())
        && !model.reading()
}

/// The app on the project `orda` with the runs of the fixtures of `board` and a host with the store of the fixtures of
/// `fixtures`, once it has them, on the board once its done items came.
fn start_with(sandbox: &Sandbox, fixtures: &std::path::Path) -> (Host, App) {
    let repo = sandbox.home_host();
    let host = Host::serve(sandbox, "orda", fixtures);
    let mut app = App::start(sandbox.fake(&repo, &fixture("board")), None).unwrap();
    wait_until(&mut app, "store, khan and runs", ready);
    press(&mut app, KeyCode::Char('b'));
    wait_until(&mut app, "the done items", |model| model.board_count() == 9);

    (host, app)
}

/// The app of `start_with` with the store of the fixtures of `board`.
fn start(sandbox: &Sandbox) -> (Host, App) {
    start_with(sandbox, &fixtures_from(sandbox, "board"))
}

/// The `item` requests of `host` but the reads, after a wait for `count` of them.
fn item_sets(host: &Host, app: &mut App, count: usize) -> Vec<Value> {
    host.requests_of("item", app, count);
    app.receive(std::time::Duration::from_millis(100));
    host.requests()
        .into_iter()
        .filter(|request| request["type"] == "item" && request["action"] == "set")
        .collect()
}

/// The key line of `app` at 100 columns, with no margin.
fn key_line(app: &App) -> String {
    screen_of(app, 100, 10)[9].trim().to_owned()
}

#[test]
fn draws_the_board_at_40_100_and_160_columns() {
    let sandbox = Sandbox::new();
    let (_host, app) = start(&sandbox);

    check_screens(&app, "Board");
}

#[test]
fn b_opens_the_board_and_esc_or_b_go_back_to_home_with_its_cursor() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let _host = Host::serve(&sandbox, "orda", &fixtures_from(&sandbox, "board"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("board")), None).unwrap();
    wait_until(&mut app, "store, khan and runs", ready);
    let cursor = app.model().home()[2].key();
    crate::support::select(&mut app, cursor.clone());

    for back in [KeyCode::Esc, KeyCode::Char('b')] {
        press(&mut app, KeyCode::Char('b'));
        assert!(matches!(app.model().view(), View::Board(_)));
        press(&mut app, back);
        assert_eq!(*app.model().view(), View::Home, "{back:?}");
        assert_eq!(
            app.model().home()[app.model().home_cursor()].key(),
            cursor,
            "{back:?}"
        );
    }
}

#[test]
fn a_digit_keeps_the_board_open_on_the_other_project_and_reads_its_done_items() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_host();
    let other = sandbox.dir("other");
    sandbox.repo(&other, "main");
    sandbox.write_hosts(&json!({ "orda": repo, "other": other }).to_string());
    let _host = Host::serve(&sandbox, "orda", &fixtures_from(&sandbox, "board"));
    let other_host = Host::serve(&sandbox, "other", &fixtures_from(&sandbox, "board"));
    let mut app = App::start(sandbox.fake(&repo, &fixture("board")), None).unwrap();
    wait_until(&mut app, "store, khan and runs", ready);
    press(&mut app, KeyCode::Char('b'));
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);

    press(&mut app, KeyCode::Char('2'));
    assert_eq!(app.model().selected_host().name, "other");
    assert!(matches!(app.model().view(), View::Board(_)));
    let lists = other_host.requests_of("item", &mut app, 1);
    assert_eq!(lists[0]["action"], "list");
    wait_until(&mut app, "the board of other", |model| {
        model.board_count() == 9
    });
    assert_eq!(card(app.model()), Some(11));
}

#[test]
fn d_or_x_then_y_sets_the_item_done_or_dropped_and_another_key_cancels() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    assert_eq!(card(app.model()), Some(11));

    for cancel in [KeyCode::Char('n'), KeyCode::Esc, KeyCode::Down] {
        press(&mut app, KeyCode::Char('d'));
        assert_eq!(app.model().mode(), Mode::Confirm);
        assert_eq!(key_line(&app), "done Add the todo verbs to a script? y/n");
        press(&mut app, cancel);
        assert_eq!(app.model().mode(), Mode::Commands, "{cancel:?}");
        assert_eq!(card(app.model()), Some(11), "{cancel:?}");
    }
    press(&mut app, KeyCode::Char('x'));
    assert_eq!(key_line(&app), "drop Add the todo verbs to a script? y/n");
    press(&mut app, KeyCode::Char('n'));
    assert_eq!(item_sets(&host, &mut app, 1), Vec::<Value>::new());

    presses(&mut app, &[KeyCode::Char('d'), KeyCode::Char('y')]);
    presses(&mut app, &[KeyCode::Char('x'), KeyCode::Char('y')]);
    assert_eq!(
        item_sets(&host, &mut app, 3),
        [
            json!({ "type": "item", "action": "set", "caller": "orda", "id": 11, "state": "done" }),
            json!({ "type": "item", "action": "set", "caller": "orda", "id": 11, "state": "dropped" }),
        ]
    );
}

#[test]
fn a_confirm_cuts_a_long_title_and_keeps_its_y_n_whole() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(card(app.model()), Some(15));

    press(&mut app, KeyCode::Char('d'));
    check_screens(&app, "Board with a long title to confirm");
    press(&mut app, KeyCode::Char('n'));

    press(&mut app, KeyCode::Char('x'));
    assert_eq!(
        screen_of(&app, 40, 10)[9],
        "drop Show the age of an item on th…? y/n"
    );
    // When even the fixed words do not fit, the end of the question shows after `…`.
    assert_eq!(screen_of(&app, 8, 10)[9], "…rd? y/n");
}

#[test]
fn a_confirm_cuts_a_wide_title_before_a_wide_character_that_does_not_fit() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_from(&sandbox, "board");
    let store = fixtures.join("watch-project.jsonl");
    let lines = std::fs::read_to_string(&store).unwrap().replace(
        "Show the age of an item on the board",
        "看板に項目の年齢を表示する機能を追加",
    );
    std::fs::write(&store, lines).unwrap();
    let (_host, mut app) = start_with(&sandbox, &fixtures);
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert_eq!(card(app.model()), Some(15));

    // The room of the title is 30 columns: 14 wide characters and `…` take 29, and the 15th does not fit.
    press(&mut app, KeyCode::Char('d'));
    let mut terminal = terminal(40, 10);
    draw(&mut terminal, &app);
    let line: String = rows(&terminal)[9]
        .chars()
        .filter(|char| *char != ' ')
        .collect();
    assert_eq!(line, "done看板に項目の年齢を表示する機…?y/n");
    // The question takes 39 columns, and the last column stays blank.
    assert_eq!(terminal.backend().buffer()[(38, 9)].symbol(), "n");
    assert_eq!(terminal.backend().buffer()[(39, 9)].symbol(), " ");
}

#[test]
fn a_refusal_of_the_host_shows_on_the_key_line_until_the_next_key() {
    let sandbox = Sandbox::new();
    let fixtures = fixtures_from(&sandbox, "board");
    let refusal = "Item 11 cannot be done: run run:20261110T100002-a1b2c302 serves it and is live";
    std::fs::write(
        fixtures.join("item-set.jsonl"),
        format!("{}\n", json!({ "ok": false, "error": refusal })),
    )
    .unwrap();
    let (_host, mut app) = start_with(&sandbox, &fixtures);

    presses(&mut app, &[KeyCode::Char('d'), KeyCode::Char('y')]);
    wait_until(&mut app, "the refusal", |model| model.note().is_some());
    let mut terminal = terminal(100, 10);
    draw(&mut terminal, &app);
    assert_eq!(rows(&terminal)[9].trim(), refusal, "the key line");
    assert_eq!(terminal.backend().buffer()[(1, 9)].fg, ERROR);

    press(&mut app, KeyCode::Down);
    assert_eq!(app.model().note(), None);
    assert_eq!(
        key_line(&app),
        "enter start · d done · x drop · n new · esc home · q quit"
    );
}

#[test]
fn d_and_x_on_a_done_card_ask_nothing() {
    let sandbox = Sandbox::new();
    let (host, mut app) = start(&sandbox);
    presses(&mut app, &[KeyCode::Right; 4]);
    assert_eq!(card(app.model()), Some(8));
    assert_eq!(key_line(&app), "enter open · n new · esc home · q quit");

    for key in ['d', 'x'] {
        press(&mut app, KeyCode::Char(key));
        assert_eq!(app.model().mode(), Mode::Commands);
        press(&mut app, KeyCode::Char('y'));
    }
    assert!(
        host.requests()
            .iter()
            .all(|request| request["action"] != "set")
    );
}

#[test]
fn the_arrows_move_across_the_columns_from_100_columns_and_through_the_list_below() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);

    // One list below 100 columns: the arrows go through the stages.
    app.resize(Size::new(40, 22));
    let mut seen = vec![card(app.model()).unwrap()];
    for _ in 0..9 {
        press(&mut app, KeyCode::Down);
        seen.push(card(app.model()).unwrap());
    }
    assert_eq!(seen, [11, 14, 15, 12, 13, 9, 10, 8, 7, 7]);
    press(&mut app, KeyCode::Left);
    assert_eq!(card(app.model()), Some(9));
    presses(&mut app, &[KeyCode::Left, KeyCode::Left]);
    assert_eq!(card(app.model()), Some(12));
    press(&mut app, KeyCode::Right);
    assert_eq!(card(app.model()), Some(13));

    // The columns side by side: `←` and `→` keep the row, or go to the last card of the column.
    app.resize(Size::new(100, 17));
    presses(
        &mut app,
        &[KeyCode::Left, KeyCode::Left, KeyCode::Down, KeyCode::Down],
    );
    assert_eq!(card(app.model()), Some(15));
    press(&mut app, KeyCode::Down);
    assert_eq!(card(app.model()), Some(15));
    press(&mut app, KeyCode::Right);
    assert_eq!(card(app.model()), Some(12));
    presses(&mut app, &[KeyCode::Right, KeyCode::Right, KeyCode::Down]);
    assert_eq!(card(app.model()), Some(10));
    press(&mut app, KeyCode::Right);
    assert_eq!(card(app.model()), Some(7));
    press(&mut app, KeyCode::Right);
    assert_eq!(card(app.model()), Some(7));
    presses(&mut app, &[KeyCode::Up, KeyCode::Up]);
    assert_eq!(card(app.model()), Some(8));
}

/// Goes back to home, opens the board of `app` again with its done items, and puts its cursor on the card `id`, from
/// 100 columns.
fn select(app: &mut App, id: u64) {
    presses(app, &[KeyCode::Esc, KeyCode::Char('b')]);
    wait_until(app, "the done items", |model| model.board_count() == 9);
    app.resize(Size::new(100, 17));
    for _ in 0..20 {
        if card(app.model()) == Some(id) {
            return;
        }
        let columns = app.model().board_columns();
        let (column, _) = app.model().board_cursor(&columns).unwrap();
        let target = columns
            .iter()
            .position(|column| column.cards.iter().any(|card| card.item.id == id))
            .unwrap();
        let key = match column.cmp(&target) {
            std::cmp::Ordering::Less => KeyCode::Right,
            std::cmp::Ordering::Greater => KeyCode::Left,
            std::cmp::Ordering::Equal => KeyCode::Down,
        };
        press(app, key);
    }
    panic!("no card {id}");
}

#[test]
fn enter_on_a_card_opens_what_its_item_points_at() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);

    // Inbox: the new screen on the item, with the focus on `with`.
    press(&mut app, KeyCode::Enter);
    let View::New(view) = app.model().view() else {
        panic!("no new screen: {:?}", app.model().view());
    };
    assert_eq!(view.focus, Section::With);
    let items = app.model().items();
    assert_eq!(
        view.cursor(&items).map(|index| items[index].item.id),
        Some(11)
    );

    // Shaping: the parley view of the envoy that asks its parley.
    select(&mut app, 12);
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.model().view(), View::Parley(view) if view.agent.as_deref() == Some("c0ffee02")),
        "{:?}",
        app.model().view()
    );

    // Ready: the contract screen.
    select(&mut app, 13);
    press(&mut app, KeyCode::Enter);
    assert!(
        matches!(app.model().view(), View::Parley(view) if view.agent.is_none() && view.slug() == Some("give-workflows-the-item-verbs"))
    );

    // Building: khan, or the map of the run that serves the item; `o` opens them in Pi.
    select(&mut app, 9);
    assert_eq!(
        app.model().pi(),
        Some(Pick::Agent(Target::Handle("7f3a9c01".to_owned())))
    );
    assert_eq!(
        key_line(&app),
        "enter open · o in Pi · d done · x drop · n new · esc home · q quit"
    );
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Agent(_)));
    select(&mut app, 10);
    assert_eq!(
        app.model().pi(),
        Some(Pick::Run("20261110T100003-a1b2c303".to_owned()))
    );
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Map(map) if map.id == "20261110T100003-a1b2c303"));

    // Done: the map of the run that landed it, and nothing when no run serves it.
    select(&mut app, 8);
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.model().view(), View::Map(map) if map.id == "20261110T100005-a1b2c305"));
    select(&mut app, 7);
    assert_eq!(app.model().board_stage(), Some(ItemStage::Done));
    press(&mut app, KeyCode::Enter);
    assert_eq!(card(app.model()), Some(7));
}

#[test]
fn n_opens_the_new_screen_from_the_board() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = start(&sandbox);

    press(&mut app, KeyCode::Char('n'));
    let View::New(view) = app.model().view() else {
        panic!("no new screen");
    };
    assert_eq!(view.focus, Section::Item);
}
