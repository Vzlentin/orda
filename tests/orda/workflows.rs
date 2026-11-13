use std::fs;
use std::path::{Path, PathBuf};

use orda::env::{Env, Program};
use orda::model::agent::Answer;
use orda::model::{self, Mark, Project, Status};
use orda::runs;
use orda::workflows::{self, Call, Entry, Listed, Time};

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
fn parses_the_recorded_detail_and_agents() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("recorded"));
    let orda = project("orda", &sandbox.dir("orda"));
    let id = "20261109T074611-83f4987b";

    let detail = workflows::detail(&env, &orda, id).unwrap();
    assert_eq!(detail.run_id, id);
    assert_eq!(detail.workflow, "campaign");
    assert_eq!(detail.status, Status::Finished("done".to_owned()));
    assert_eq!(detail.steps.len(), 71);
    assert!(detail.todos.is_empty());
    let ship = &detail.calls[5];
    assert_eq!(ship.kind, "run");
    assert_eq!(ship.label, "ship 20261109T074712-bc380d7d");
    // 2026-11-09T08:11:06.258Z and 2026-11-09T08:33:39.496Z, with the fractions dropped.
    assert_eq!(ship.started_at, Time(1_794_211_866));
    assert_eq!(ship.ended_at, Some(Time(1_794_213_219)));
    assert_eq!(ship.calls.len(), 5);

    let agents = workflows::agents(&env, &orda, id).unwrap();
    assert_eq!(agents.run_id, id);
    assert!(agents.ended);
    assert_eq!(
        agents.agents[0],
        Entry::Phase {
            depth: 0,
            text: "split".to_owned()
        }
    );
    let Entry::Agent {
        depth,
        mark,
        phase,
        model,
        asks,
        conversation,
        started_at,
        ended_at,
        facts,
        ..
    } = &agents.agents[1]
    else {
        panic!("no agent");
    };
    assert_eq!(*depth, 0);
    assert_eq!(*mark, Mark::EndedWell);
    assert_eq!(phase.as_deref(), Some("split"));
    assert_eq!(model, "");
    assert_eq!(*asks, 1);
    assert_eq!(*conversation, Some(253));
    assert_eq!(ended_at.unwrap().0 - started_at.0, 59);
    assert_eq!(facts, "1 ask  59s");
    assert_eq!(
        agents.agents[3],
        Entry::Run {
            depth: 0,
            mark: Mark::EndedWell,
            text: "run ship 20261109T074712-bc380d7d".to_owned()
        }
    );

    let ee = workflows::agents(&env, &orda, "20261111T035447-ee47717c").unwrap();
    assert_eq!(ee.workflow, "campaign");
}

#[test]
fn the_map_reads_both_shows_in_the_project_directory() {
    let sandbox = Sandbox::new();
    let dir = sandbox.dir("orda");
    let env = sandbox.fake(&sandbox.state, &fixture("recorded"));

    runs::tree(
        &env,
        &project("orda", &dir),
        "20261109T074611-83f4987b",
        Time::now(),
    )
    .unwrap();

    let dirs = format!("{} {}", sandbox.state.display(), sandbox.config.display());
    assert_eq!(
        sandbox.log(),
        [
            format!(
                "{} orda {dirs} show 20261109T074611-83f4987b --json",
                dir.display()
            ),
            format!(
                "{} orda {dirs} show 20261109T074611-83f4987b --agents --json",
                dir.display()
            ),
        ]
    );
}

#[test]
fn a_time_is_an_iso_time_with_z_in_whole_seconds() {
    for text in [
        "2026-11-09T07:46:13.298Z",
        "1970-01-01T00:00:00Z",
        "2024-02-29T23:59:59Z",
    ] {
        let time: Result<Time, String> = Time::try_from(text.to_owned());
        assert!(time.is_ok(), "{text}");
    }
    assert_eq!(
        Time::try_from("1970-01-01T00:00:00Z".to_owned()),
        Ok(Time(0))
    );
    assert_eq!(
        Time::try_from("2000-03-01T00:00:01Z".to_owned()),
        Ok(Time(951_868_801))
    );

    for text in [
        "2026-11-09T07:46:13.298",
        "2026-11-09 07:46:13Z",
        "2026-13-09T07:46:13Z",
        "2026-11-09T07:46Z",
        "2026-11-+9T07:46:13Z",
        "",
    ] {
        assert!(Time::try_from(text.to_owned()).is_err(), "{text}");
    }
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

#[test]
fn a_call_gives_the_role_of_its_session_and_the_answer_of_its_ask() {
    let call = |args: serde_json::Value, result: serde_json::Value| -> Call {
        serde_json::from_value(serde_json::json!({
            "kind": "ask",
            "label": "planner",
            "startedAt": "2026-11-09T07:46:13.327Z",
            "args": args,
            "result": result,
        }))
        .unwrap()
    };

    let session = call(
        serde_json::json!({ "profile": "planner" }),
        serde_json::json!(253),
    );
    assert_eq!(session.role(), Some("planner"));

    let text = call(
        serde_json::json!({ "conversation": 253 }),
        serde_json::json!("Done."),
    );
    assert_eq!(text.conversation().as_deref(), Some("253"));
    assert_eq!(text.answer(), Some(Answer::Text("Done.".to_owned())));

    let object = call(
        serde_json::json!({ "conversation": "253" }),
        serde_json::json!({ "text": "Done.", "notes": ["a note"] }),
    );
    assert_eq!(object.conversation().as_deref(), Some("253"));
    assert_eq!(object.answer(), Some(Answer::Text("Done.".to_owned())));

    let other = call(
        serde_json::json!({}),
        serde_json::json!({ "subject": "feat: a", "items": [1] }),
    );
    assert_eq!(
        other.answer(),
        Some(Answer::Json(
            serde_json::json!({ "subject": "feat: a", "items": [1] })
        ))
    );
    assert_eq!(other.role(), None);
}
