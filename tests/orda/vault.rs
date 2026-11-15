use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use orda::model::agent::Note;
use orda::vault::{self, Lists};
use serde_json::json;

use crate::support::{
    Host, Sandbox, fixture, fixtures_with, page_store, start, store_event, wait_until,
};

/// The rules file of the store of the fixtures of `page`, written by hand.
const RULES: &str = "\
Orda writes this file from the store of the project orda. An edit by hand is lost at the next write.

# Rules

## Decided conduct

- **no-push**: Do not push without asking. (user, 2026-11-12, message 16)
- **read-the-mr**: Read the text of a merge request before you merge it. (user, 2026-11-12, message 14)
- **no-squash**: Do not squash a merge without asking. (user, 2026-11-13, message 16)

## Decided domain

- **send-window**: Daily, sales that start in J+1 to J+35. (Benoit, 2026-11-12, message 18)

## Open

- **go-for-shared**: Get the go of the user before a write that another person sees. (user, 2026-11-13, message 17)
- **own-brand**: Own brand is C+P. (Sam, 2026-11-13, message 99)
";

/// The glossary of the store of the fixtures of `page`, written by hand.
const GLOSSARY: &str = "\
Orda writes this file from the store of the project orda. An edit by hand is lost at the next write.

# Glossary

- **store**: The lists of the project. Avoid: db.
- **held action**: A command that the gate stopped.
";

fn page_lists() -> Lists {
    Lists::of(&page_store())
}

/// The files of `dir`, by name, in order.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn make_gives_the_missing_folders_and_keeps_the_files_of_a_folder_that_exists() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let directory = vault::directory(&env, "orda");
    assert_eq!(directory, sandbox.state.join("orda/projects/orda"));
    fs::create_dir_all(directory.join("vault")).unwrap();
    fs::write(directory.join("vault/notes.md"), "mine").unwrap();

    vault::make(&env, "orda").unwrap();

    assert_eq!(names(&directory), [".workflows", "memory", "vault"]);
    assert_eq!(
        fs::read_to_string(directory.join("vault/notes.md")).unwrap(),
        "mine"
    );
}

#[test]
fn the_rules_are_in_their_groups_in_id_order_without_the_retired_rule() {
    assert_eq!(vault::rules("orda", &page_lists()).as_deref(), Some(RULES));
}

#[test]
fn the_glossary_has_each_term_and_the_words_to_avoid_only_when_there_are_some() {
    assert_eq!(
        vault::glossary("orda", &page_lists()).as_deref(),
        Some(GLOSSARY)
    );
}

#[test]
fn no_rule_that_is_not_retired_and_no_term_give_no_text() {
    let mut lists = page_lists();
    lists.rules.retain(|rule| rule.id == 4);
    lists.terms.clear();

    assert_eq!(vault::rules("orda", &lists), None);
    assert_eq!(vault::glossary("orda", &lists), None);
}

#[test]
fn a_write_leaves_read_only_files_and_no_temporary_file() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let vault_dir = vault::directory(&env, "orda").join("vault");

    vault::write(&env, "orda", &page_lists()).unwrap();

    assert_eq!(names(&vault_dir), ["glossary.md", "rules.md"]);
    for (name, text) in [("rules.md", RULES), ("glossary.md", GLOSSARY)] {
        let path = vault_dir.join(name);
        assert_eq!(fs::read_to_string(&path).unwrap(), text);
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
    }
}

#[test]
fn the_same_store_keeps_the_file_and_a_change_replaces_the_read_only_file() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let rules = vault::directory(&env, "orda").join("vault/rules.md");
    let mut lists = page_lists();
    vault::write(&env, "orda", &lists).unwrap();
    let inode = fs::metadata(&rules).unwrap().ino();

    vault::write(&env, "orda", &lists).unwrap();
    assert_eq!(fs::metadata(&rules).unwrap().ino(), inode);

    lists.rules[0].value = "Never push.".to_owned();
    vault::write(&env, "orda", &lists).unwrap();
    assert_ne!(fs::metadata(&rules).unwrap().ino(), inode);
    assert!(
        fs::read_to_string(&rules)
            .unwrap()
            .contains("- **no-push**: Never push. (user, 2026-11-12, message 16)")
    );
}

#[test]
fn an_event_of_the_store_writes_the_vault_and_the_last_term_removes_the_glossary() {
    let sandbox = Sandbox::new();
    let reply = fs::read_to_string(fixture("project/watch-project.jsonl")).unwrap();
    let host = Host::serve(
        &sandbox,
        "orda",
        &fixtures_with(&sandbox, "watch-project", &reply),
    );
    let mut app = start(&sandbox);
    let vault_dir = sandbox.state.join("orda/projects/orda/vault");
    let rules = vault_dir.join("rules.md");
    let glossary = vault_dir.join("glossary.md");
    wait_until(&mut app, "rules.md", |_| {
        fs::read_to_string(&rules).is_ok_and(|text| text.contains("Do not push without asking."))
            && glossary.exists()
    });
    fs::write(vault_dir.join("notes.md"), "mine").unwrap();

    host.push(
        "watch-project",
        &json!({ "event": store_event(json!({ "rules": [{
            "id": 1, "name": "no-push", "kind": "conduct", "value": "Never push.", "status": "decided",
            "saidBy": "user", "source": 16, "at": 1794575553325u64, "by": "orda"
        }] })) })
        .to_string(),
    );
    wait_until(&mut app, "new rules.md", |_| {
        fs::read_to_string(&rules).is_ok_and(|text| text.contains("- **no-push**: Never push."))
    });

    host.push(
        "watch-project",
        &json!({ "event": store_event(json!({ "removed": {
            "persons": [], "rules": [], "terms": [1], "threads": [], "parts": [], "held": [], "parleys": [], "asks": []
        } })) })
        .to_string(),
    );
    wait_until(&mut app, "removed glossary.md", |_| !glossary.exists());

    assert_eq!(names(&vault_dir), ["notes.md", "rules.md"]);
    assert_eq!(
        fs::read_to_string(vault_dir.join("notes.md")).unwrap(),
        "mine"
    );
}

#[test]
fn a_vault_that_is_a_file_gives_a_failed_note_with_its_path() {
    let sandbox = Sandbox::new();
    let directory = sandbox.state.join("orda/projects/orda");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("vault"), "").unwrap();
    let path = directory.join("vault").display().to_string();

    let mut app = start(&sandbox);
    wait_until(
        &mut app,
        "failed note",
        |model| matches!(model.note(), Some(Note::Failed(error)) if error.starts_with(&format!("{path}: "))),
    );
}

#[test]
fn a_decided_rule_of_a_kind_that_orda_does_not_know_has_its_section_after_the_decided_domain_rules()
{
    let mut store = page_store();
    store.rules[0].kind = orda::project::RuleKind::Unknown;
    let rules = vault::rules("orda", &Lists::of(&store)).unwrap();

    let no_push = "- **no-push**: Do not push without asking. (user, 2026-11-12, message 16)\n";
    let expected = RULES.replace(no_push, "").replace(
        "\n## Open\n",
        &format!("\n## Decided other\n\n{no_push}\n## Open\n"),
    );
    assert_eq!(rules, expected);
}
