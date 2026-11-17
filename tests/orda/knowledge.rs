use std::fs;
use std::path::PathBuf;

use orda::app::App;
use orda::model::agent::Note;
use orda::model::knowledge::{KnowledgeLine, Section};
use orda::model::map::Move;
use orda::model::{HomeKey, Mode, Open, Turn, View};
use orda::vault;
use orda::watch::Link;
use ratatui::crossterm::event::KeyCode;
use serde_json::{Value, json};

use crate::support::{
    Sandbox, fixture, knowledge_app, knowledge_model, knowledge_store, model_screen, open_section,
    press, presses, screen, screen_of, shift_tab, shown_knowledge, shown_section, store_event,
    until,
};

/// Checks the screens `<name> (40|100|160 columns)` against the app.
fn check_screens(app: &App, name: &str) {
    for width in [40, 100, 160] {
        let heading = format!("{name} ({width} columns)");
        let expected = screen(&heading);

        assert_eq!(
            screen_of(app, width, expected.len() as u16),
            expected,
            "{heading}"
        );
    }
}

/// The vault of the project `orda` of `sandbox`.
fn vault_dir(sandbox: &Sandbox) -> PathBuf {
    vault::directory(&sandbox.env(&sandbox.home), "orda").join("vault")
}

/// The app of `knowledge_app`, once Orda wrote `rules.md`, with the note `decisions/knowledge` in its vault, and a
/// hidden note and a text file that are no notes.
fn vault_app(sandbox: &Sandbox) -> App {
    let (_host, app) = knowledge_app(sandbox);
    let vault = vault_dir(sandbox);
    until(
        || vault.join("rules.md").is_file().then_some(()),
        || "no rules.md".to_owned(),
    );
    fs::create_dir_all(vault.join("decisions")).unwrap();
    fs::create_dir_all(vault.join(".drafts")).unwrap();
    fs::write(vault.join("decisions/knowledge.md"), "# Knowledge\n").unwrap();
    fs::write(vault.join(".drafts/hidden.md"), "hidden").unwrap();
    fs::write(vault.join("notes.txt"), "no note").unwrap();
    app
}

#[test]
fn draws_each_section_of_knowledge_at_40_100_and_160_columns() {
    let sandbox = Sandbox::new();
    let mut app = vault_app(&sandbox);

    press(&mut app, KeyCode::Char('K'));
    check_screens(&app, "Vault");
    for name in ["Rules", "Messages", "People"] {
        press(&mut app, KeyCode::Tab);
        check_screens(&app, name);
    }
}

#[test]
fn notes_are_the_md_files_of_the_vault_with_no_dot_entry_sorted() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    assert_eq!(vault::notes(&env, "orda"), Ok(Vec::new()));

    let vault = vault_dir(&sandbox);
    for file in [
        "b.md",
        "a/z.md",
        "a/c.md",
        ".hidden.md",
        ".git/x.md",
        "a/.d/y.md",
        "t.txt",
    ] {
        let path = vault.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    assert_eq!(
        vault::notes(&env, "orda"),
        Ok(vec!["a/c".to_owned(), "a/z".to_owned(), "b".to_owned()])
    );
}

#[test]
fn a_vault_that_is_not_a_folder_gives_a_failed_note() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = knowledge_app(&sandbox);
    let vault = vault_dir(&sandbox);
    until(
        || vault.join("rules.md").is_file().then_some(()),
        || "no rules.md".to_owned(),
    );
    let env = sandbox.env(&sandbox.home);
    fs::rename(&vault, vault.with_extension("old")).unwrap();
    fs::write(&vault, "a file").unwrap();

    let error = vault::notes(&env, "orda").expect_err("an error");
    assert!(error.starts_with(&vault.display().to_string()), "{error}");

    press(&mut app, KeyCode::Char('K'));
    assert_eq!(app.model().note(), Some(&Note::Failed(error)));
    assert_eq!(shown_section(app.model()), Some(Section::Vault));
}

#[test]
fn tab_and_shift_tab_turn_the_sections_and_esc_goes_back_to_home() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = knowledge_app(&sandbox);

    press(&mut app, KeyCode::Char('K'));
    let mut seen = Vec::new();
    for _ in 0..5 {
        seen.extend(shown_section(app.model()));
        press(&mut app, KeyCode::Tab);
    }
    assert_eq!(
        seen,
        [
            Section::Vault,
            Section::Rules,
            Section::Messages,
            Section::People,
            Section::Vault,
        ]
    );

    let mut seen = Vec::new();
    for _ in 0..4 {
        shift_tab(&mut app);
        seen.extend(shown_section(app.model()));
    }
    assert_eq!(
        seen,
        [
            Section::Vault,
            Section::People,
            Section::Messages,
            Section::Rules,
        ]
    );

    press(&mut app, KeyCode::Esc);
    assert_eq!(*app.model().view(), View::Home);

    // `shift tab` opens the library and goes back to home, as `tab` does.
    shift_tab(&mut app);
    assert!(matches!(app.model().view(), View::Library(_)));
    shift_tab(&mut app);
    assert_eq!(*app.model().view(), View::Home);
}

#[test]
fn shift_tab_sets_the_other_kind_of_the_edit_field_of_a_rule() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = knowledge_app(&sandbox);
    presses(
        &mut app,
        &[KeyCode::Char('K'), KeyCode::Tab, KeyCode::Char('c')],
    );
    assert_eq!(app.model().mode(), Mode::Draft);

    shift_tab(&mut app);
    assert_eq!(app.model().draft().unwrap().prompt, "domain");
    shift_tab(&mut app);
    assert_eq!(app.model().draft().unwrap().prompt, "conduct");
}

#[test]
fn k_opens_knowledge_only_from_home_and_p_r_and_c_open_nothing() {
    let sandbox = Sandbox::new();
    let (_host, mut app) = knowledge_app(&sandbox);

    presses(
        &mut app,
        &[KeyCode::Char('P'), KeyCode::Char('r'), KeyCode::Char('c')],
    );
    assert_eq!(*app.model().view(), View::Home);

    press(&mut app, KeyCode::Tab);
    press(&mut app, KeyCode::Char('K'));
    assert!(matches!(app.model().view(), View::Library(_)));
    press(&mut app, KeyCode::Tab);

    presses(
        &mut app,
        &[
            KeyCode::Char('K'),
            KeyCode::Tab,
            KeyCode::Tab,
            KeyCode::Char('t'),
            KeyCode::Char('o'),
            KeyCode::Char('n'),
            KeyCode::Char('K'),
        ],
    );
    assert_eq!(shown_section(app.model()), Some(Section::Messages));
    assert_eq!(app.model().draft(), None);
    assert_eq!(app.model().note(), None);
}

#[test]
fn each_section_keeps_its_cursor_across_tab_and_a_thread() {
    let mut model = knowledge_model();
    open_section(&mut model, Section::Rules);
    model.move_cursor(Move::Down);
    model.tab(Turn::Next);
    model.move_cursor(Move::Down);
    model.tab(Turn::Next);
    model.move_cursor(Move::Down);
    model.tab(Turn::Back);

    // Messages: threads 9, 8, 10 and 11. The cursor on thread 8 opens it, and `esc` comes back to it.
    assert_eq!(model.open(), Some(Open::Thread(8)));
    model.back();
    assert_eq!(shown_section(&model), Some(Section::Messages));
    let line = |model: &orda::model::Model| {
        let knowledge = shown_knowledge(model).unwrap();
        match model.knowledge_line(knowledge) {
            Some(KnowledgeLine::Rule(rule)) => rule.id,
            Some(KnowledgeLine::Thread(thread)) => thread.thread.id,
            Some(KnowledgeLine::Person(person)) => person.person.id,
            Some(KnowledgeLine::Note(_)) | None => 0,
        }
    };
    assert_eq!(line(&model), 8);

    // Rules: 5, then 6. People, two sections back: Benoit (2), then Sam (1).
    model.tab(Turn::Back);
    assert_eq!(line(&model), 6);
    model.tab(Turn::Back);
    model.tab(Turn::Back);
    assert_eq!(shown_section(&model), Some(Section::People));
    assert_eq!(line(&model), 1);
}

#[test]
fn people_have_their_threads_and_the_day_of_the_last_message() {
    let mut model = knowledge_model();
    let mut store = knowledge_store();
    store.persons.push(orda::project::Person {
        id: 3,
        name: "Ana".to_owned(),
    });
    store.threads.retain(|thread| thread.thread.id != 10);
    model.set_store(Link::Watched(store));
    open_section(&mut model, Section::People);

    let rows: Vec<String> = model_screen(&model, 100, 8)[2..5]
        .iter()
        .map(|row| row.trim_end().to_owned())
        .collect();
    assert_eq!(
        rows,
        [
            format!(" {:<75}{}", "Benoit", "2 threads · last 13 Nov"),
            format!(" {:<75}{}", "Sam", "2 threads · last 13 Nov"),
            format!(" {:<89}{}", "Ana", "0 threads"),
        ]
    );
}

#[test]
fn each_empty_section_says_so_and_messages_have_no_enter() {
    let mut model = knowledge_model();
    model.set_store(Link::Watched(
        serde_json::from_value(json!({
            "persons": [], "rules": [], "threads": [], "held": [], "parleys": [], "asks": [], "degraded": []
        }))
        .unwrap(),
    ));
    open_section(&mut model, Section::Vault);

    for (text, keys) in [
        ("No notes.", "tab · esc back"),
        ("No rules.", "c new · tab · esc back"),
        ("No messages.", "tab · esc back"),
        ("No people.", "tab · esc back"),
    ] {
        let rows = model_screen(&model, 100, 6);
        assert_eq!(rows[2].trim(), text);
        assert_eq!(rows[5].trim(), keys);
        model.tab(Turn::Next);
    }
}

#[test]
fn knowledge_shows_no_host_and_the_error_of_the_store() {
    let mut model = knowledge_model();
    open_section(&mut model, Section::People);

    model.set_store(Link::Absent);
    assert_eq!(
        model_screen(&model, 100, 5)[4].trim_end(),
        " tab · esc back · no host"
    );

    model.set_store(Link::Error("The store broke".to_owned()));
    assert_eq!(
        model_screen(&model, 100, 5)[4].trim_end(),
        " The store broke"
    );
}

#[test]
fn a_project_change_goes_back_to_home_from_knowledge() {
    let mut model = knowledge_model();
    open_section(&mut model, Section::Rules);

    assert!(model.select(1, None));
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn the_cursor_of_the_rules_moves_scrolls_and_keeps_its_rule() {
    let mut model = knowledge_model();
    open_section(&mut model, Section::Rules);

    for _ in 0..4 {
        model.move_cursor(Move::Down);
    }
    // 2 rows of the view: the line of the cursor, rule 3, is on the last one.
    let screen = model_screen(&model, 100, 5);
    assert!(
        screen[2].starts_with(" ✓  conduct   read-the-mr · "),
        "{screen:?}"
    );
    assert!(
        screen[3].starts_with(" ✓  domain    send-window · "),
        "{screen:?}"
    );

    let mut store = knowledge_store();
    store.apply(
        serde_json::from_value(store_event(json!({
            "removed": { "persons": [], "rules": [1], "threads": [], "held": [], "parleys": [], "asks": [] }
        })))
        .unwrap(),
    );
    model.set_store(Link::Watched(store));
    let knowledge = shown_knowledge(&model).unwrap();
    assert_eq!(model.knowledge_cursor(knowledge), 3);
}

/// The model of `knowledge_model` with the store of `knowledge_store` that `change` changed.
fn model_with(change: impl FnOnce(&mut Value)) -> orda::model::Model {
    let line: Value = serde_json::from_str(
        &fs::read_to_string(fixture("knowledge/watch-project.jsonl")).unwrap(),
    )
    .unwrap();
    let mut store = line["value"].clone();
    change(&mut store);
    let mut model = knowledge_model();
    model.set_store(Link::Watched(serde_json::from_value(store).unwrap()));
    model
}

#[test]
fn a_rule_of_a_kind_or_a_status_that_orda_does_not_know_shows_as_other_and_open() {
    let mut model = model_with(|store| {
        let mut draft = store["rules"][0].clone();
        draft["id"] = json!(8);
        draft["name"] = json!("draft-rule");
        draft["kind"] = json!("policy");
        draft["status"] = json!("draft");
        let mut decided = draft.clone();
        decided["id"] = json!(9);
        decided["name"] = json!("decided-rule");
        decided["status"] = json!("decided");
        store["rules"]
            .as_array_mut()
            .unwrap()
            .extend([draft, decided]);
    });
    open_section(&mut model, Section::Rules);

    // A rule of an unknown status comes with the open rules, with the mark `○` and the kind `other`, and a decided
    // rule of an unknown kind with the decided rules, each in ID order.
    let knowledge = shown_knowledge(&model).unwrap();
    let ids: Vec<u64> = model
        .knowledge_lines(knowledge)
        .iter()
        .map(|line| match line {
            KnowledgeLine::Rule(rule) => rule.id,
            KnowledgeLine::Note(_) | KnowledgeLine::Thread(_) | KnowledgeLine::Person(_) => 0,
        })
        .collect();
    assert_eq!(ids, [5, 6, 8, 1, 2, 3, 7, 9]);
    let rows = model_screen(&model, 100, 12);
    let words: Vec<&str> = rows[4].split_whitespace().take(3).collect();
    assert_eq!(words, ["○", "other", "draft-rule"], "{}", rows[4]);
}

#[test]
fn a_held_action_or_a_message_of_a_state_that_orda_does_not_know_has_no_line() {
    let model = model_with(|store| {
        store["held"][0]["state"] = json!("expired");
        store["threads"][1]["waits"][0]["state"] = json!("queued");
    });

    let home: Vec<HomeKey> = model.home().iter().map(|line| line.key()).collect();
    assert!(!home.contains(&HomeKey::Held(1)), "{home:?}");
    assert!(!home.contains(&HomeKey::Message(19)), "{home:?}");
    assert!(home.contains(&HomeKey::Message(17)), "{home:?}");
}
