use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use orda::day::Zone;
use orda::env::Env;
use orda::model::{HarnessHost, HomeKey, Mark, Model, Runs};
use orda::vault::{self, Lists};
use orda::watch::Link;
use serde_json::json;

use crate::support::{
    NOW, Sandbox, fixture, knowledge_app, knowledge_store, model_screen, output, screen, start,
    start_on, store_event, wait_until,
};

/// The error of `git init` with no `git` on `PATH`.
const NO_GIT: &str = "git init: No such file or directory (os error 2)";

/// The messages of the commits of the repository of `dir`, the newest first: none when it has no commit.
fn commits(env: &Env, dir: &Path) -> Vec<String> {
    if !dir.join(".git").exists() {
        return Vec::new();
    }
    let output = output(
        env.command("git")
            .args(["log", "--format=%B%x00"])
            .current_dir(dir),
        "git log",
    );
    if !output.status.success() {
        return Vec::new();
    }

    String::from_utf8_lossy(&output.stdout)
        .split('\0')
        .map(str::trim)
        .filter(|message| !message.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The title of the Git line of home of `model`, if it has one, after a check of its mark.
fn git_line(model: &Model) -> Option<String> {
    let line = model
        .home()
        .into_iter()
        .find(|line| line.key() == HomeKey::VaultGit)?;
    assert_eq!(line.mark(), Mark::NeedsYou);
    assert_eq!(line.what(), "host");

    Some(line.title().into_owned())
}

#[test]
fn the_first_make_gives_a_repository_with_one_commit_and_no_change_gives_no_commit() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let directory = vault::directory(&env, "orda");

    vault::make(&env, "orda").unwrap();
    vault::commit(&env, "orda").unwrap();

    assert!(directory.join(".git").is_dir());
    assert_eq!(commits(&env, &directory), ["init"]);

    vault::commit(&env, "orda").unwrap();
    assert_eq!(commits(&env, &directory), ["init"]);
}

#[test]
fn a_write_gives_a_commit_that_names_rules_md() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let directory = vault::directory(&env, "orda");

    vault::write(&env, "orda", &Lists::of(&knowledge_store())).unwrap();
    vault::commit(&env, "orda").unwrap();

    assert_eq!(commits(&env, &directory), ["A  vault/rules.md"]);
}

#[test]
fn the_folder_in_a_repository_gets_its_own_repository() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    sandbox.repo(&sandbox.state, "main");
    let directory = vault::directory(&env, "orda");

    vault::make(&env, "orda").unwrap();
    vault::commit(&env, "orda").unwrap();
    assert!(directory.join(".git").is_dir());
    fs::write(directory.join("vault/notes.md"), "mine").unwrap();
    vault::commit(&env, "orda").unwrap();

    assert_eq!(commits(&env, &directory), ["A  vault/notes.md", "init"]);
    assert_eq!(commits(&env, &sandbox.state), ["start"]);
}

/// Started by `a_git_dir_of_the_caller_gets_no_commit`, with the `GIT_DIR` of another repository. Its `git` is the
/// real one, which keeps the Git variables of the caller.
#[test]
#[ignore = "started by a_git_dir_of_the_caller_gets_no_commit"]
fn commit_in_the_caller_git_dir() {
    let sandbox = Sandbox::new();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let dirs = std::iter::once(fixture("browser")).chain(std::env::split_paths(&path));
    let env = Env {
        path: Some(std::env::join_paths(dirs).unwrap()),
        ..sandbox.env(&sandbox.home)
    };
    let directory = vault::directory(&env, "orda");

    vault::make(&env, "orda").unwrap();
    vault::commit(&env, "orda").unwrap();
    fs::write(directory.join("vault/notes.md"), "mine").unwrap();
    vault::commit(&env, "orda").unwrap();

    let checked = sandbox.env(&sandbox.home);
    assert_eq!(commits(&checked, &directory), ["A  vault/notes.md", "init"]);
}

#[test]
fn a_git_dir_of_the_caller_gets_no_commit() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let other = sandbox.dir("other");
    sandbox.repo(&other, "main");

    let child = output(
        Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "vault_git::commit_in_the_caller_git_dir",
                "--ignored",
            ])
            .env("GIT_DIR", other.join(".git"))
            .env("GIT_WORK_TREE", &other),
        "the child test",
    );
    let stdout = String::from_utf8_lossy(&child.stdout);

    assert!(
        child.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(stdout.contains("1 passed"), "{stdout}");
    assert_eq!(commits(&env, &other), ["start"]);
}

#[test]
fn the_commits_do_not_depend_on_the_git_config_of_the_machine() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let directory = vault::directory(&env, "orda");
    let hooks = sandbox.temp.join("hooks");
    let marker = sandbox.temp.join("hook-ran");
    fs::create_dir_all(&hooks).unwrap();
    let hook = hooks.join("post-commit");
    fs::write(&hook, format!("#!/bin/sh\ntouch '{}'\n", marker.display())).unwrap();
    fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        sandbox.home.join(".gitconfig"),
        format!(
            "[status]\n\tshowUntrackedFiles = no\n[core]\n\thooksPath = {}\n",
            hooks.display()
        ),
    )
    .unwrap();

    vault::make(&env, "orda").unwrap();
    vault::commit(&env, "orda").unwrap();
    fs::write(directory.join("vault/notes.md"), "mine").unwrap();
    vault::commit(&env, "orda").unwrap();

    assert_eq!(commits(&env, &directory), ["A  vault/notes.md", "init"]);
    assert!(!marker.exists(), "the post-commit hook ran");
}

#[test]
fn the_start_gives_one_commit_and_a_file_of_the_vault_a_commit_at_the_next_read() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let directory = vault::directory(&env, "orda");
    let mut app = start(&sandbox);

    wait_until(&mut app, "the init commit", |_| {
        commits(&env, &directory) == ["init"]
    });
    fs::write(directory.join("vault/notes.md"), "mine").unwrap();

    wait_until(&mut app, "the commit of notes.md", |_| {
        commits(&env, &directory) == ["A  vault/notes.md", "init"]
    });
    assert_eq!(git_line(app.model()), None);
}

#[test]
fn an_event_of_the_store_gives_a_commit_that_names_rules_md() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let directory = vault::directory(&env, "orda");
    let (host, mut app) = knowledge_app(&sandbox);
    wait_until(&mut app, "the commit of rules.md", |_| {
        commits(&env, &directory).first().map(String::as_str) == Some("A  vault/rules.md")
    });

    host.push(
        "watch-project",
        &json!({ "event": store_event(json!({ "rules": [{
            "id": 1, "name": "no-push", "kind": "conduct", "value": "Never push.", "status": "decided",
            "saidBy": "user", "source": 16, "thread": 8, "at": 1794575553325u64, "by": "orda"
        }] })) })
        .to_string(),
    );

    wait_until(&mut app, "the commit of the new rules.md", |_| {
        commits(&env, &directory).first().map(String::as_str) == Some("M  vault/rules.md")
    });
}

#[test]
fn no_git_gives_a_line_of_home_and_the_reads_go_on() {
    let sandbox = Sandbox::new();
    let mut app = start_on(&sandbox, Some(sandbox.temp.clone().into_os_string()));

    wait_until(&mut app, "the Git line", |model| {
        git_line(model).is_some_and(|title| title == format!("vault git: {NO_GIT}"))
    });
    wait_until(&mut app, "a read", |model| !model.reading());
}

#[test]
fn a_bad_git_file_gives_a_line_that_goes_once_git_works() {
    let sandbox = Sandbox::new();
    let directory = sandbox.state.join("orda/projects/orda");
    fs::create_dir_all(&directory).unwrap();
    let git = directory.join(".git");
    fs::write(
        &git,
        format!("gitdir: {}\n", sandbox.temp.join("none").display()),
    )
    .unwrap();
    let mut app = start(&sandbox);

    wait_until(&mut app, "the Git line", |model| {
        git_line(model)
            .is_some_and(|title| title.starts_with("vault git: fatal: ") && !title.contains(NO_GIT))
    });
    fs::remove_file(&git).unwrap();

    wait_until(&mut app, "no Git line", |model| git_line(model).is_none());
}

#[test]
fn home_with_a_git_failure_shows_the_line_after_the_host_line() {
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
    assert!(model.vault_git("orda", Some(NO_GIT.to_owned())));
    assert!(!model.vault_git("other", None));

    for width in [40, 100, 160] {
        let heading = format!("Home with a Git failure ({width} columns)");
        assert_eq!(
            model_screen(&model, width, 7),
            screen(&heading),
            "{heading}"
        );
    }
}
