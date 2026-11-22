//! The Git of the tests gets no Git variable of the caller of the tests.

use std::fs;
use std::process::Command;

use orda::hosts;
use orda::model::HarnessHost;

use crate::support::{Sandbox, output};

/// Started by `caller_git_variables_reach_no_git`, with the Git variables of another repository.
#[test]
#[ignore = "started by caller_git_variables_reach_no_git"]
fn git_in_the_caller_variables() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("repo");
    let other = sandbox.dir("other");

    sandbox.repo(&repo, "main");
    sandbox.commit(&repo, "next");

    assert!(repo.join(".git/refs/heads/main").is_file());

    let project = HarnessHost {
        name: "other".to_owned(),
        dir: other.clone(),
    };
    assert_eq!(hosts::branch(&project, &sandbox.env(&other)), None);
}

#[test]
fn caller_git_variables_reach_no_git() {
    let sandbox = Sandbox::new();
    let second = sandbox.dir("second");
    sandbox.repo(&second, "main");

    let git = second.join(".git");
    let files = ["HEAD", "refs/heads/main", "config"].map(|name| git.join(name));
    let before = files.clone().map(|file| fs::read(file).unwrap());

    let child = output(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "git::git_in_the_caller_variables", "--ignored"])
            .env("GIT_DIR", &git)
            .env("GIT_WORK_TREE", &second)
            .env("GIT_INDEX_FILE", git.join("index")),
        "the child test",
    );
    let stdout = String::from_utf8_lossy(&child.stdout);

    assert!(
        child.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&child.stderr)
    );
    assert!(stdout.contains("1 passed"), "{stdout}");
    assert_eq!(files.map(|file| fs::read(file).unwrap()), before);
}
