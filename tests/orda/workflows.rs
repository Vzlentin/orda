use std::fs;
use std::path::{Path, PathBuf};

use orda::env::{Env, Program};
use orda::model::{self, Project, Status};
use orda::workflows::{self, Listed};

use crate::support::{Sandbox, fixture};

fn project(name: &str, dir: &Path) -> Project {
    Project {
        name: name.to_owned(),
        dir: dir.to_owned(),
    }
}

/// The environment of `sandbox` with the `workflows` command `sh -c <script>`.
fn script(sandbox: &Sandbox, script: &str) -> Env {
    Env {
        workflows: Program {
            name: "sh".to_owned(),
            args: vec!["-c".to_owned(), script.to_owned()],
        },
        ..sandbox.env(&sandbox.home)
    }
}

#[test]
fn parses_the_recorded_list() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("recorded"));
    let listed = workflows::list(&env, &project("orda", &sandbox.dir("orda"))).unwrap();

    assert_eq!(listed.len(), 14);
    assert_eq!(
        listed[1],
        Listed {
            run_id: "20261111T080954-93273ab7".to_owned(),
            workflow: "campaign".to_owned(),
            title: "Orda: the Rust terminal app of the design, in place of the web page".to_owned(),
            status: Status::Running,
            repository: Some(PathBuf::from("/home/vzl/Dev/orda")),
        }
    );
    assert_eq!(
        listed[4],
        Listed {
            run_id: "20261111T035517-c535672c".to_owned(),
            workflow: "judge".to_owned(),
            title: "orda: the prompts of khan and of the parley agent".to_owned(),
            status: Status::Finished("judged".to_owned()),
            repository: None,
        }
    );
    assert_eq!(listed[13].workflow, "stdin");
    assert_eq!(listed[13].status, Status::Finished("approved".to_owned()));
}

#[test]
fn parses_the_recorded_shows() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("recorded"));
    let orda = project("orda", &sandbox.dir("orda"));

    let ship = workflows::show(&env, &orda, "20261111T013051-f7407333").unwrap();
    assert_eq!(ship.status, Status::Finished("shipped".to_owned()));
    assert_eq!(ship.steps.len(), 17);
    assert_eq!(ship.steps[16], "  judge 0.00");
    assert_eq!(model::judge(&ship.report).as_deref(), Some("judge 0.00"));
    assert_eq!(
        model::branch(&ship.report, "ship", "20261111T013051-f7407333"),
        "feat/add-the-khan-and-parley-role-prompts"
    );

    let judge = workflows::show(&env, &orda, "20261111T035517-c535672c").unwrap();
    assert_eq!(judge.status, Status::Finished("judged".to_owned()));
    assert_eq!(
        judge.report,
        ["judge 1.00: orda: the prompts of khan and of the parley agent"]
    );
    assert_eq!(judge.steps, ["✓ judge  3m49s", "  judge 1.00"]);
    assert_eq!(model::judge(&judge.report).as_deref(), Some("judge 1.00"));

    let campaign = workflows::show(&env, &orda, "20261111T080954-93273ab7").unwrap();
    assert_eq!(campaign.status, Status::Running);
    assert!(campaign.report.is_empty());
    assert_eq!(
        model::chain(&campaign.steps),
        [
            "item 2/13: Show the workflow runs of the project on home, from `workflows list --json` and \
             `workflows show --json`",
            "implement",
        ]
    );

    let main = project("main", &sandbox.home);
    let done = workflows::show(&env, &main, "20261109T074611-83f4987b").unwrap();
    assert_eq!(done.status, Status::Finished("done".to_owned()));
    assert_eq!(done.steps.len(), 71);
    assert_eq!(model::judge(&done.report).as_deref(), Some("judge 1.00"));
    assert_eq!(
        model::branch(&done.report, "campaign", "20261109T074611-83f4987b"),
        "feat/move-orda-to-vite-and-build-the-page-on-vite"
    );
}

#[test]
fn runs_in_the_project_directory_with_its_name_and_the_test_directories() {
    let sandbox = Sandbox::new();
    let dir = sandbox.dir("orda");
    let env = sandbox.fake(&sandbox.state, &fixture("recorded"));

    workflows::list(&env, &project("orda", &dir)).unwrap();
    workflows::show(
        &env,
        &project("main", &sandbox.home),
        "20261109T074611-83f4987b",
    )
    .unwrap();

    let dirs = format!("{} {}", sandbox.state.display(), sandbox.config.display());
    assert_eq!(
        sandbox.log(),
        [
            format!("{} orda {dirs} list --json", dir.display()),
            format!(
                "{} main {dirs} show 20261109T074611-83f4987b --json",
                sandbox.home.display()
            ),
        ]
    );
}

#[test]
fn a_failed_command_gives_its_stderr_lines_on_one_line() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("recorded"));
    fs::write(
        sandbox.home.join("workflows.fail"),
        "workflows: the store needs a schema update\n\n  start the host once\n",
    )
    .unwrap();

    assert_eq!(
        workflows::list(&env, &project("main", &sandbox.home))
            .unwrap_err()
            .to_string(),
        "workflows: the store needs a schema update start the host once"
    );
}

#[test]
fn a_failed_command_with_no_stderr_gives_its_exit_code() {
    let sandbox = Sandbox::new();
    let env = script(&sandbox, "exit 3");
    let main = project("main", &sandbox.home);

    assert_eq!(
        workflows::list(&env, &main).unwrap_err().to_string(),
        "workflows list --json exited with 3"
    );
    assert_eq!(
        workflows::show(&env, &main, "20261110T100001-a1b2c301")
            .unwrap_err()
            .to_string(),
        "workflows show 20261110T100001-a1b2c301 --json exited with 3"
    );
}

#[test]
fn output_that_does_not_parse_is_an_error() {
    let sandbox = Sandbox::new();
    let main = project("main", &sandbox.home);

    for output in ["nope", r#"[{"runId":"20261110T100001-a1b2c301"}]"#] {
        let env = script(&sandbox, &format!("printf '%s' '{output}'"));
        let error = workflows::list(&env, &main).unwrap_err().to_string();

        assert!(error.starts_with("workflows list --json: "), "{error}");
    }
}

#[test]
fn a_command_that_does_not_start_is_an_error() {
    let sandbox = Sandbox::new();
    let env = Env {
        workflows: Program::parse(Some("/nonexistent/workflows"), "workflows"),
        ..sandbox.env(&sandbox.home)
    };

    let error = workflows::list(&env, &project("main", &sandbox.home))
        .unwrap_err()
        .to_string();

    assert!(error.starts_with("workflows list --json: "), "{error}");
}

#[test]
fn the_command_line_is_split_on_spaces() {
    assert_eq!(
        Program::parse(Some(" node  /a/cli.ts --b "), "workflows"),
        Program {
            name: "node".to_owned(),
            args: vec!["/a/cli.ts".to_owned(), "--b".to_owned()],
        }
    );

    for line in [None, Some(""), Some("  ")] {
        assert_eq!(
            Program::parse(line, "workflows"),
            Program {
                name: "workflows".to_owned(),
                args: Vec::new(),
            }
        );
    }
}
