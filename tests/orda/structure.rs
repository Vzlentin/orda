//! The check of the structure of the vault: the notes that break it, the line of home that names them, and their list.

use std::collections::BTreeMap;
use std::fs;

use orda::day::Zone;
use orda::model::knowledge::StoreView;
use orda::model::map::Move;
use orda::model::wiki::structure::{Break, Lack, breaks};
use orda::model::{HarnessHost, HomeKey, Model, Runs, View};
use orda::watch::Link;

use crate::support::{
    NOW, Sandbox, copy_tree, fixture, model_screen, replace, ruled_app, screen, vault_app,
    vault_dir, wait_until,
};

/// The title of the vault line of home, when it has one.
fn vault_line(model: &Model) -> Option<String> {
    model
        .home()
        .iter()
        .find(|line| line.what() == "vault")
        .map(|line| line.title().into_owned())
}

/// The notes of `tests/fixtures/structure`, with their names and texts, and the note `AGENTS`.
fn fixture_notes() -> Vec<(String, String)> {
    let mut notes: Vec<(String, String)> = [
        "_index",
        "_log",
        "README",
        "clean",
        "guide/README",
        "loose/note",
        "markdown-link",
        "no-description",
        "no-type",
    ]
    .into_iter()
    .map(|name| {
        let text = fs::read_to_string(fixture(&format!("structure/{name}.md"))).unwrap();
        (name.to_owned(), text)
    })
    .collect();
    notes.push(("AGENTS".to_owned(), "# Agents\n".to_owned()));
    notes
}

/// The break of the note `note` with the lacks `lacks`.
fn broken(note: &str, lacks: &[Lack]) -> Break {
    Break {
        note: note.to_owned(),
        lacks: lacks.to_vec(),
    }
}

/// The notes of one note `name` with the text `text`, and the index of its folder.
fn alone(name: &str, text: &str) -> Vec<Break> {
    let index = match name.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/_index"),
        None => "_index".to_owned(),
    };
    breaks(&[(name.to_owned(), text.to_owned()), (index, String::new())])
}

/// The front matter of a note that follows the structure.
const FRONT: &str = "---\ntype: note\ndescription: A note.\n---\n";

#[test]
fn home_names_the_notes_that_break_the_structure_of_the_vault_until_they_follow_it() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = ruled_app(&sandbox);
    let vault = vault_dir(&sandbox);
    copy_tree(&fixture("structure"), &vault);
    fs::write(vault.join("AGENTS.md"), "# Agents\n").unwrap();

    let title = "4 notes break the structure: loose/_index, markdown-link, no-description, no-type";
    wait_until(&mut app, title, |model| {
        vault_line(model).as_deref() == Some(title)
    });

    replace(
        &vault.join("no-type.md"),
        "description:",
        "type: note\ndescription:",
    );
    let title = "3 notes break the structure: loose/_index, markdown-link, no-description";
    wait_until(&mut app, title, |model| {
        vault_line(model).as_deref() == Some(title)
    });

    for note in ["markdown-link.md", "no-description.md"] {
        fs::remove_file(vault.join(note)).unwrap();
    }
    fs::remove_dir_all(vault.join("loose")).unwrap();
    wait_until(&mut app, "no vault line", |model| {
        vault_line(model).is_none()
    });
}

#[test]
fn a_vault_that_follows_the_structure_shows_only_the_note_that_breaks_it() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = vault_app(&sandbox);
    let loose = vault_dir(&sandbox).join("decisions/loose.md");
    fs::write(&loose, "See [walk](walk.md).\n").unwrap();

    let title = "1 note breaks the structure: decisions/loose";
    wait_until(&mut app, title, |model| {
        vault_line(model).as_deref() == Some(title)
    });
    assert_eq!(
        app.model().breaks(),
        [broken(
            "decisions/loose",
            &[Lack::Type, Lack::Description, Lack::MarkdownLink]
        )]
    );

    fs::remove_file(&loose).unwrap();
    wait_until(&mut app, "no vault line", |model| {
        vault_line(model).is_none()
    });
}

#[test]
fn each_note_that_breaks_the_structure_has_what_it_lacks_sorted_by_name() {
    assert_eq!(
        breaks(&fixture_notes()),
        [
            broken("loose/_index", &[Lack::Index]),
            broken("markdown-link", &[Lack::MarkdownLink]),
            broken("no-description", &[Lack::Description]),
            broken("no-type", &[Lack::Type]),
        ]
    );
    assert_eq!(
        breaks(&[("a".to_owned(), "# A\n".to_owned())]),
        [
            broken("_index", &[Lack::Index]),
            broken("a", &[Lack::Type, Lack::Description]),
        ]
    );
    assert_eq!(
        alone("a", "---\ntype: ' '\ndescription:\n---\n# A\n"),
        [broken("a", &[Lack::Type, Lack::Description])]
    );
}

#[test]
fn only_a_markdown_link_to_a_note_out_of_code_breaks_the_structure() {
    let link = |body: &str| alone("a", &format!("{FRONT}{body}\n"));
    let markdown = [broken("a", &[Lack::MarkdownLink])];

    for body in [
        "[b](b.md)",
        "See [b](x.md#h).",
        "[b](folder/b.md?x)",
        "[b](<b c.md> \"title\")",
        "`code` then [b](b.md)",
    ] {
        assert_eq!(link(body), markdown, "{body}");
    }
    for body in [
        "[b](https://example.com/b.md)",
        "[b](mailto:b.md)",
        "[b](b.png)",
        "[b](#heading)",
        "[[b]]",
        "`[b](b.md)`",
        "```\n[b](b.md)\n```",
        "~~~md\n[b](b.md)\n```\n[c](c.md)\n~~~",
        "(b.md)",
    ] {
        assert_eq!(link(body), [], "{body}");
    }
    assert_eq!(link("```\nno end\n[b](b.md)"), []);
}

#[test]
fn notes_exempt_by_name_are_not_checked_and_need_no_index() {
    let exempt = [
        "AGENTS",
        "README",
        "_log",
        "rules",
        "a/b/README",
        "a/_log",
        "c/AGENTS",
    ];
    let notes: Vec<(String, String)> = exempt
        .iter()
        .map(|name| ((*name).to_owned(), "# Exempt\n".to_owned()))
        .collect();
    assert_eq!(breaks(&notes), []);

    // Only the note `rules` at the root is exempt, and a folder of folders needs no index.
    assert_eq!(
        breaks(&[
            ("a/rules".to_owned(), FRONT.to_owned()),
            ("a/b/c".to_owned(), FRONT.to_owned()),
            ("a/b/_index".to_owned(), FRONT.to_owned()),
        ]),
        [broken("a/_index", &[Lack::Index])]
    );
}

/// A model of the project `orda` on `main` with a host that did not start, after a check that found the notes of
/// `fixture_notes`.
fn broken_model() -> Model {
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: "/tmp/orda".into(),
    };
    let mut model = Model::new(
        vec![project],
        0,
        Some("main".to_owned()),
        Zone::Fixed(0),
        NOW,
    );
    model.read("orda", Ok(Runs::default()));
    model.set_host(Link::Unstarted("no harness".to_owned()));
    assert!(model.checked("orda", breaks(&fixture_notes()), BTreeMap::new()));
    assert!(!model.checked("other", Vec::new(), BTreeMap::new()));
    assert!(!model.checked("orda", breaks(&fixture_notes()), BTreeMap::new()));
    model
}

/// Checks the screens `<name> (40|100|160 columns)` against `model`.
fn check(model: &Model, name: &str) {
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let expected = screen(&heading);
        assert_eq!(
            model_screen(model, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

#[test]
fn the_vault_line_opens_the_list_of_the_notes_that_break_the_structure_and_esc_goes_back() {
    let mut model = broken_model();
    check(&model, "Home with notes that break the structure");

    model.move_cursor(Move::Down);
    assert_eq!(model.home()[model.home_cursor()].key(), HomeKey::Vault);
    assert_eq!(model.open(), None);
    check(&model, "Notes that break the structure");

    model.move_cursor(Move::Down);
    let View::Store(view) = model.view() else {
        panic!("no list: {:?}", model.view());
    };
    let StoreView::Breaks(list) = view.top() else {
        panic!("no list: {view:?}");
    };
    assert_eq!(model.break_cursor(list), 1);

    model.back();
    assert_eq!(model.view(), &View::Home);
    assert_eq!(model.home()[model.home_cursor()].key(), HomeKey::Vault);
}
