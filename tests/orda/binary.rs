//! The binary as a child process. Only exits before the terminal: a start in raw mode would take the terminal of the
//! test run.

use std::process::Output;

use crate::support::{Sandbox, write};

fn assert_exit(output: &Output, code: i32, stderr: &str) {
    assert_eq!(output.status.code(), Some(code));
    assert_eq!(String::from_utf8_lossy(&output.stderr), stderr);
    assert!(output.stdout.is_empty(), "the terminal changed");
}

#[test]
fn exits_1_for_an_unknown_project_argument() {
    let sandbox = Sandbox::new();
    let output = sandbox.orda(&sandbox.home).arg("nope").output().unwrap();

    assert_exit(&output, 1, "orda: Unknown harness project: nope\n");
}

#[test]
fn exits_1_for_an_unknown_harness_project() {
    let sandbox = Sandbox::new();

    let output = sandbox
        .orda(&sandbox.home)
        .env("HARNESS_PROJECT", "nope")
        .output()
        .unwrap();

    assert_exit(&output, 1, "orda: Unknown harness project: nope\n");
}

#[test]
fn exits_1_for_a_bad_projects_file_at_the_default_path() {
    let sandbox = Sandbox::new();
    let path = write(&sandbox.home.join(".config"), "[]");

    let output = sandbox
        .orda(&sandbox.home)
        .env("XDG_CONFIG_HOME", "")
        .output()
        .unwrap();

    assert_exit(
        &output,
        1,
        &format!(
            "orda: {} is not an object of project names to directories\n",
            path.display()
        ),
    );
}

#[test]
fn exits_2_with_the_usage_for_two_arguments() {
    let sandbox = Sandbox::new();

    let output = sandbox
        .orda(&sandbox.home)
        .args(["orda", "main"])
        .output()
        .unwrap();

    assert_exit(&output, 2, "usage: orda [<project>]\n");
}
