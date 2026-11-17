use orda::app::{App, Flow};
use orda::model::field::{Field, one_line};
use orda::model::{Edit, View};
use orda::views::field::lines;
use ratatui::crossterm::event::{Event, KeyCode};
use ratatui::text::Text;

use crate::support::{READ, Sandbox, fixture, press, rows, screen, start, terminal};

/// The text of the field screens of `docs/screens.md`: two lines, the second wider than a row.
const SAID: &str =
    "Keep the old run.\r\nThen land the branch on main, and close the parley that asked for it.";

/// The line that the scrolled field adds to `SAID`.
const MORE: &str = "\nWrite the note of the land in the vault, under decisions.";

/// The app on the project `orda` of the fixtures `fixtures`, with no host and its first read taken.
fn start_on(sandbox: &Sandbox, fixtures: &str) -> App {
    let repo = sandbox.home_project();
    let mut app = App::start(sandbox.fake(&repo, &fixture(fixtures)), None).unwrap();

    assert!(app.receive(READ));
    assert_eq!(app.model().error(), None);
    app
}

fn paste(app: &mut App, text: &str) -> Flow {
    app.update(&Event::Paste(text.to_owned()))
}

/// The rows of the field of `text` with the prompt `you said`, in `width` columns and at most `room` rows, as a
/// terminal draws them.
fn field_rows(text: &str, width: u16, room: usize) -> Vec<String> {
    let mut field = Field::default();
    field.paste(text);
    let lines = lines("you said", &field, usize::from(width), room);
    let height = u16::try_from(lines.len()).unwrap();

    let mut terminal = terminal(width, height);
    let Ok(_) = terminal.draw(|frame| frame.render_widget(Text::from(lines), frame.area()));
    rows(&terminal)
}

#[test]
fn a_field_keeps_the_line_breaks_of_a_paste_and_drops_the_control_characters() {
    let mut field = Field::default();
    field.paste("one\r\ntwo\rthree\nfour\tfive\x1b[A\x03");

    assert_eq!(field.text(), "one\ntwo\nthree\nfour five[A");
    assert_eq!(
        field.lines().collect::<Vec<_>>(),
        ["one", "two", "three", "four five[A"]
    );

    field.edit(Edit::Erase);
    field.edit(Edit::Type('!'));
    assert_eq!(field.text(), "one\ntwo\nthree\nfour five[!");
    assert_eq!(Field::default().lines().collect::<Vec<_>>(), [""]);
}

#[test]
fn a_paste_in_a_line_puts_a_space_for_each_line_break() {
    assert_eq!(one_line("a\r\nb\rc\nd\te\x07f"), "a b c d ef");
}

#[test]
fn a_paste_types_in_the_draft_line_and_no_character_of_it_acts() {
    let sandbox = Sandbox::new();
    let mut app = start_on(&sandbox, "home");
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Char('t'));

    assert_eq!(paste(&mut app, "one\r\ntwo\rq\x1b\x03"), Flow::Continue);
    assert_eq!(app.model().draft().unwrap().text, "one two q");
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn a_paste_types_in_the_open_filter_line_only() {
    let sandbox = Sandbox::new();
    let mut app = start_on(&sandbox, "library");
    press(&mut app, KeyCode::Tab);

    // The filter line is closed: the paste does nothing, also not the `/` in it.
    paste(&mut app, "/vite");
    assert!(matches!(app.model().view(), View::Library(library) if library.filter().is_none()));

    press(&mut app, KeyCode::Char('/'));
    paste(&mut app, "vite\nship");
    assert!(
        matches!(app.model().view(), View::Library(library) if library.filter() == Some("vite ship"))
    );
}

#[test]
fn a_paste_types_on_the_typed_line_of_the_new_screen() {
    let sandbox = Sandbox::new();
    let mut app = start(&sandbox);
    press(&mut app, KeyCode::Char('n'));

    paste(&mut app, "fix the\r\nslow test");
    assert!(matches!(app.model().view(), View::New(view) if view.text == "fix the slow test"));
}

#[test]
fn a_paste_on_home_does_nothing() {
    let sandbox = Sandbox::new();
    let mut app = start_on(&sandbox, "home");
    press(&mut app, KeyCode::Down);
    let before = app.model().clone();

    // `t` would open the draft line, and `q` would quit, as keys.
    assert_eq!(paste(&mut app, "tq"), Flow::Continue);
    assert_eq!(*app.model(), before);
}

#[test]
fn a_field_grows_with_its_rows_at_40_100_and_160_columns() {
    for width in [40, 100, 160] {
        assert_eq!(
            field_rows(SAID, width, 6),
            screen(&format!("Field grown ({width} columns)")),
            "{width} columns"
        );
    }
}

#[test]
fn a_field_past_its_room_shows_its_last_rows_under_the_prompt_at_40_100_and_160_columns() {
    for width in [40, 100, 160] {
        assert_eq!(
            field_rows(&format!("{SAID}{MORE}"), width, 2),
            screen(&format!("Field scrolled ({width} columns)")),
            "{width} columns"
        );
    }
}
