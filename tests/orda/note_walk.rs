use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use orda::app::App;
use orda::model::View;
use orda::model::agent::Note;
use orda::model::knowledge::{KnowledgeLine, Section, StoreView};
use orda::model::note_walk::NoteView;
use orda::model::wiki::{self, Entry, NoteLink, NoteText};
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Size;
use ratatui::style::{Modifier, Style};

use crate::support::{
    Sandbox, check_screens, draw, fixture, press, presses, ruled_app, screen_of, shift_tab,
    shown_knowledge, terminal, vault_app, vault_dir,
};

/// The note of the walk that `app` shows.
fn walk(app: &App) -> &NoteView {
    match app.model().view() {
        View::Store(view) => match view.top() {
            StoreView::Note(view) => view,
            view => panic!("no note: {view:?}"),
        },
        view => panic!("no note: {view:?}"),
    }
}

/// The name of the note of the cursor of the list of the vault that `app` shows.
fn vault_cursor(app: &App) -> String {
    let knowledge = shown_knowledge(app.model()).expect("the knowledge screen");
    assert_eq!(knowledge.section, Section::Vault);
    match app.model().knowledge_line(knowledge) {
        Some(KnowledgeLine::Note(entry)) => entry.note.clone(),
        line => panic!("no note line: {line:?}"),
    }
}

/// The style of the first cell of `word` on the row `y` of `app` at 100 columns and 20 rows.
fn style_of(app: &App, y: u16, word: &str) -> Style {
    let mut terminal = terminal(100, 20);
    draw(&mut terminal, app);
    let buffer = terminal.backend().buffer();
    let row: String = (0..100).map(|x| buffer[(x, y)].symbol()).collect();
    let at = row
        .find(word)
        .unwrap_or_else(|| panic!("no {word} in {row:?}"));
    let x = row[..at].chars().count() as u16;

    buffer[(x, y)].style()
}

/// The text of each file of the folder `dir` and of its folders, by path.
fn files(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                files.insert(
                    path.display().to_string(),
                    fs::read_to_string(&path).unwrap(),
                );
            }
        }
    }
    files
}

/// The app of `vault_app`, of 100 columns, on the note `decisions/knowledge`, the first line of the list.
fn note_app(sandbox: &Sandbox) -> App {
    let (_host, mut app) = vault_app(sandbox);
    app.resize(Size::new(100, 20));
    presses(&mut app, &[KeyCode::Char('K'), KeyCode::Enter]);
    assert_eq!(walk(&app).page.name, "decisions/knowledge");
    app
}

#[test]
fn draws_the_vault_with_no_index_and_each_screen_of_a_note() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = ruled_app(&sandbox);
    let vault = vault_dir(&sandbox);
    fs::create_dir_all(vault.join("decisions")).unwrap();
    fs::create_dir_all(vault.join(".drafts")).unwrap();
    fs::write(vault.join("decisions/knowledge.md"), "# Knowledge\n").unwrap();
    fs::write(vault.join(".drafts/hidden.md"), "hidden").unwrap();
    fs::write(vault.join("notes.txt"), "no note").unwrap();
    press(&mut app, KeyCode::Char('K'));
    check_screens(&app, "Vault with no index");

    let sandbox = Sandbox::new();
    let mut app = note_app(&sandbox);
    check_screens(&app, "Note");
    press(&mut app, KeyCode::Char('B'));
    check_screens(&app, "Note with the index");
    press(&mut app, KeyCode::Char('B'));
    presses(&mut app, &[KeyCode::Tab, KeyCode::Tab, KeyCode::Enter]);
    check_screens(&app, "Note with a missing link");
    assert_eq!(walk(&app).page.name, "decisions/knowledge");
}

#[test]
fn the_top_line_ends_with_the_type_of_the_note() {
    let sandbox = Sandbox::new();
    let mut app = note_app(&sandbox);

    for width in [40, 100, 160] {
        let top = screen_of(&app, width, 20).remove(0);
        assert!(top.trim_end().ends_with("decision"), "{top:?}");
        assert!(top.contains("knowledge"), "{top:?}");
    }

    // A note with no type has no right part.
    fs::write(vault_dir(&sandbox).join("decisions/walk.md"), "# Walk\n").unwrap();
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    assert_eq!(walk(&app).page.name, "decisions/walk");
    let top = screen_of(&app, 100, 20).remove(0);
    assert!(!top.contains("decision "), "{top:?}");
    assert!(top.trim_end().ends_with("walk"), "{top:?}");
}

#[test]
fn enter_follows_a_link_and_esc_goes_back_one_note_then_to_the_list_and_home() {
    let sandbox = Sandbox::new();
    let vault = vault_dir(&sandbox);
    let mut app = note_app(&sandbox);
    let before = files(&vault);

    // `enter` with no selected link does nothing.
    press(&mut app, KeyCode::Enter);
    assert_eq!(walk(&app).page.name, "decisions/knowledge");

    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    let note = walk(&app);
    assert_eq!(note.page.name, "decisions/walk");
    assert_eq!(note.link(), None);
    assert_eq!(
        note.links(app.model().store_notes()),
        [NoteLink::Note("decisions/knowledge".to_owned())]
    );

    press(&mut app, KeyCode::Esc);
    assert_eq!(walk(&app).page.name, "decisions/knowledge");
    assert_eq!(walk(&app).link(), Some(0));
    press(&mut app, KeyCode::Esc);
    assert_eq!(vault_cursor(&app), "decisions/knowledge");
    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);

    // The walk reads the vault and writes nothing in it.
    assert_eq!(files(&vault), before);
}

#[test]
fn a_link_to_a_file_is_plain_text_and_tab_skips_it_and_a_missing_link_is_muted() {
    let sandbox = Sandbox::new();
    let mut app = note_app(&sandbox);
    assert_eq!(
        walk(&app).links(app.model().store_notes()),
        [
            NoteLink::Note("decisions/walk".to_owned()),
            NoteLink::Missing("decisions/page".to_owned()),
        ]
    );

    // The last row of the body has the three links.
    let underlined = |style: Style| style.add_modifier.contains(Modifier::UNDERLINED);
    assert!(underlined(style_of(&app, 13, "the walk")));
    let missing = style_of(&app, 13, "decisions/page");
    assert!(underlined(missing));
    assert_ne!(missing.fg, style_of(&app, 13, "the walk").fg);
    assert!(!underlined(style_of(&app, 13, "knowledge.png")));
    // A heading shows in bold, with no `#`.
    assert!(
        style_of(&app, 2, "Knowledge")
            .add_modifier
            .contains(Modifier::BOLD)
    );

    let mut seen = Vec::new();
    for _ in 0..3 {
        press(&mut app, KeyCode::Tab);
        seen.push(walk(&app).link());
    }
    assert_eq!(seen, [Some(0), Some(1), Some(0)]);
    shift_tab(&mut app);
    assert_eq!(walk(&app).link(), Some(1));

    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint(
            "no note decisions/page in the vault".to_owned()
        ))
    );
    assert_eq!(walk(&app).page.name, "decisions/knowledge");
}

#[test]
fn b_folds_the_index_from_60_columns_and_keeps_it_across_notes_and_views() {
    let sandbox = Sandbox::new();
    let mut app = note_app(&sandbox);
    assert!(!app.model().index_open());

    press(&mut app, KeyCode::Char('B'));
    assert!(app.model().index_open());
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    assert_eq!(walk(&app).page.name, "decisions/walk");
    assert!(app.model().index_open());

    presses(
        &mut app,
        &[KeyCode::Esc, KeyCode::Esc, KeyCode::Esc, KeyCode::Char('K')],
    );
    assert!(app.model().index_open());
    press(&mut app, KeyCode::Enter);
    assert!(app.model().index_open());

    // Below 60 columns, the note has no index, and `B` does nothing.
    app.resize(Size::new(40, 20));
    press(&mut app, KeyCode::Char('B'));
    assert!(app.model().index_open());
    app.resize(Size::new(100, 20));
    press(&mut app, KeyCode::Char('B'));
    assert!(!app.model().index_open());
}

#[test]
fn arrows_scroll_a_note() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = vault_app(&sandbox);
    app.resize(Size::new(40, 12));
    presses(&mut app, &[KeyCode::Char('K'), KeyCode::Enter]);

    let first = |app: &App| {
        let mut terminal = terminal(40, 12);
        draw(&mut terminal, app);
        let buffer = terminal.backend().buffer();
        (0..40).map(|x| buffer[(x, 2)].symbol()).collect::<String>()
    };
    assert!(first(&app).starts_with("Knowledge"));
    presses(&mut app, &[KeyCode::Down, KeyCode::Down]);
    assert!(first(&app).starts_with("K on home opens"));
    presses(&mut app, &[KeyCode::Up, KeyCode::Up, KeyCode::Up]);
    assert!(first(&app).starts_with("Knowledge"));
}

#[test]
fn enter_on_a_missing_entry_of_the_index_gives_a_hint() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = vault_app(&sandbox);
    press(&mut app, KeyCode::Char('K'));
    presses(&mut app, &[KeyCode::Down; 3]);
    assert_eq!(vault_cursor(&app), "decisions/images");

    press(&mut app, KeyCode::Enter);
    assert_eq!(
        app.model().note(),
        Some(&Note::Hint(
            "no note decisions/images in the vault".to_owned()
        ))
    );
    assert_eq!(vault_cursor(&app), "decisions/images");
}

#[test]
fn a_note_that_does_not_read_goes_back_to_the_list_with_its_error() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = vault_app(&sandbox);
    press(&mut app, KeyCode::Char('K'));
    let file = vault_dir(&sandbox).join("decisions/knowledge.md");
    fs::remove_file(&file).unwrap();

    press(&mut app, KeyCode::Enter);
    let Some(Note::Failed(error)) = app.model().note() else {
        panic!("no error: {:?}", app.model().note());
    };
    assert!(error.starts_with(&file.display().to_string()), "{error}");
    assert_eq!(vault_cursor(&app), "decisions/knowledge");
}

#[test]
fn the_index_gives_an_entry_for_each_list_line_whose_first_link_is_not_a_file() {
    let notes = ["a/one", "two"].map(str::to_owned);
    let index = [
        "# Index",
        "[[two]] is no list line",
        "- [[one]] - the first [[two|second]] note",
        "  * [[gone|Gone]]",
        "- no link",
        "- [[map.png]] a file",
        "- [[two]]",
    ]
    .join("\n");

    assert_eq!(
        wiki::index(&index, &notes),
        [
            Entry {
                note: "a/one".to_owned(),
                about: "the first second note".to_owned(),
                found: true,
            },
            Entry {
                note: "gone".to_owned(),
                about: String::new(),
                found: false,
            },
            Entry {
                note: "two".to_owned(),
                about: String::new(),
                found: true,
            },
        ]
    );
}

#[test]
fn a_note_has_the_type_and_the_description_of_its_front_matter_and_the_lines_of_its_body() {
    assert_eq!(
        NoteText::read("---\ntype: 'decision'\ndescription: \"The walk.\"\n---\n# Walk\n\ntext"),
        NoteText {
            kind: Some("decision".to_owned()),
            description: Some("The walk.".to_owned()),
            body: ["# Walk", "", "text"].map(str::to_owned).to_vec(),
            charts: Vec::new(),
        }
    );
    assert_eq!(
        NoteText::read("---\nno end\n# Walk"),
        NoteText {
            kind: None,
            description: None,
            body: ["---", "no end", "# Walk"].map(str::to_owned).to_vec(),
            charts: Vec::new(),
        }
    );
}

/// The app of `note_app` on the note `decisions/walk` with the body `body` after its heading, then its link back.
fn chart_app(sandbox: &Sandbox, body: &str) -> App {
    let mut app = note_app(sandbox);
    fs::write(
        vault_dir(sandbox).join("decisions/walk.md"),
        format!("# Walk\n\n{body}\nBack to [[decisions/knowledge]].\n"),
    )
    .unwrap();
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    assert_eq!(walk(&app).page.name, "decisions/walk");
    app
}

/// The text of the fixture `flowchart/<name>.md`.
fn chart_fixture(name: &str) -> String {
    fs::read_to_string(fixture(&format!("flowchart/{name}.md"))).unwrap()
}

#[test]
fn a_flowchart_draws_as_boxes_when_the_note_has_60_columns() {
    let sandbox = Sandbox::new();
    let mut app = note_app(&sandbox);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    assert_eq!(walk(&app).page.name, "decisions/walk");
    check_screens(&app, "Note with a flowchart");

    // With the index, the note of 100 columns has 68, and the chart needs more: it shows as typed.
    press(&mut app, KeyCode::Char('B'));
    let rows = screen_of(&app, 100, 40);
    assert!(
        rows.iter().any(|row| row.contains("flowchart LR")),
        "{rows:#?}"
    );
    assert!(!rows.iter().any(|row| row.contains('╭')), "{rows:#?}");
}

#[test]
fn a_flowchart_from_top_to_bottom_draws_its_layers_as_rows() {
    let sandbox = Sandbox::new();
    let app = chart_app(&sandbox, &chart_fixture("parley"));
    let rows = screen_of(&app, 100, 60);
    let row = |text: &str| {
        rows.iter()
            .position(|row| row.contains(text))
            .unwrap_or_else(|| panic!("no {text} in {rows:#?}"))
    };

    assert!(
        !rows
            .iter()
            .any(|row| row.contains("flowchart TB") || row.contains("```"))
    );
    assert!(row("│ record.md in the │") < row("│ render.mjs │"));
    assert!(row("│ render.mjs │") < row("│ one HTML page with │"));
    assert!(row("│ one HTML page with │") < row("│ Radius: Copy │"));
    assert_eq!(row("│ Radius: Copy │"), row("│ tmp and open: Copy │"));
}

#[test]
fn a_diagram_that_does_not_draw_shows_as_typed() {
    let cycle = "```mermaid\nflowchart LR\n  A --> B\n  B --> A\n```\n";
    let blocks = [
        chart_fixture("parley-sequence"),
        chart_fixture("pi-install"),
        cycle.to_owned(),
    ];

    for block in blocks {
        let sandbox = Sandbox::new();
        let app = chart_app(&sandbox, &block);
        let rows = screen_of(&app, 100, 40);

        for line in block.lines() {
            assert!(
                rows.iter().any(|row| row.trim_end() == format!(" {line}")),
                "no {line:?} in {rows:#?}"
            );
        }
    }
}

#[test]
fn arrows_scroll_a_note_to_the_last_row_of_its_flowchart() {
    let sandbox = Sandbox::new();
    let mut app = note_app(&sandbox);
    presses(&mut app, &[KeyCode::Tab, KeyCode::Enter]);
    app.resize(Size::new(100, 12));
    presses(&mut app, &[KeyCode::Down; 30]);

    let rows = screen_of(&app, 100, 12);
    assert!(
        rows.iter().any(|row| row.contains("╰───── hs.charge ─┤")),
        "{rows:#?}"
    );
    assert!(
        rows.iter()
            .any(|row| row.contains("Back to decisions/knowledge.")),
        "{rows:#?}"
    );
}

#[test]
fn wide_characters_in_a_box_and_in_a_link_text_keep_the_borders_in_line() {
    let sandbox = Sandbox::new();
    let block =
        "```mermaid\nflowchart LR\n  A[日本語 text] -->|ラベル| B[ok]\n  C[éa] --> B\n```\n";
    let app = chart_app(&sandbox, block);
    let rows = screen_of(&app, 100, 20);
    // Each cell of the screen is one character of its row, also the cell that a wide character hides.
    let cells: Vec<Vec<char>> = rows.iter().map(|row| row.chars().collect()).collect();
    let at = |row: usize, glyph: char| cells[row].iter().position(|&cell| cell == glyph);
    let text = rows
        .iter()
        .position(|row| row.contains('日'))
        .unwrap_or_else(|| panic!("no box in {rows:#?}"));

    assert!(rows[text].contains("ラ"), "{rows:#?}");
    assert_eq!(at(text, '├'), at(text - 1, '╮'), "{rows:#?}");
    assert_eq!(at(text, '├'), at(text + 1, '╯'), "{rows:#?}");
    let into = at(text, '┤').unwrap_or_else(|| panic!("no port into ok in {rows:#?}"));
    let top = cells[text - 1][into..].iter().position(|&cell| cell == '╭');
    assert_eq!(top, Some(0), "{rows:#?}");
    assert!(rows[text].trim_end().ends_with("┤ ok │"), "{rows:#?}");
}
