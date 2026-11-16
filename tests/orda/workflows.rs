use std::fs;
use std::path::{Path, PathBuf};

use orda::env::{Env, Program};
use orda::model::agent::Answer;
use orda::model::{self, Mark, Project, RunResult, Score, Serves, State, Status};
use orda::runs;
use orda::workflows::{self, Call, CallEnd, Entry, Kind, Listed, ListedRun, Swept, Time};

use crate::support::{Sandbox, fixture, status};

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

/// The run with a task of `listed`.
fn run(listed: &Listed) -> &ListedRun {
    match listed {
        Listed::Run(run) => run,
        Listed::Unstarted(unstarted) => panic!("unstarted: {unstarted:?}"),
    }
}

/// The status of a `done` run with a result of `status`, the exit code `code` and the score `score`.
fn done(status: &str, code: i64, score: Option<f64>) -> Status {
    Status {
        state: State::Done,
        result: Some(RunResult {
            status: Some(status.to_owned()),
            code,
            score: score.map(Score),
        }),
    }
}

#[test]
fn parses_the_recorded_list() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("recorded"));
    let listed = workflows::list(&env, &project("orda", &sandbox.dir("orda"))).unwrap();

    assert_eq!(listed.len(), 14);
    let campaign = run(&listed[1]);
    assert_eq!(campaign.steps.len(), 20);
    assert_eq!(
        model::chain(&campaign.steps),
        [
            "item 2/13: Show the workflow runs of the project on home, from `workflows list --json` and \
             `workflows show --json`",
            "implement",
        ]
    );
    assert_eq!(
        ListedRun {
            steps: Vec::new(),
            ..campaign.clone()
        },
        ListedRun {
            run_id: "20261111T080954-93273ab7".to_owned(),
            workflow: "campaign".to_owned(),
            title: "Orda: the Rust terminal app of the design, in place of the web page".to_owned(),
            status: status(State::Running),
            question: None,
            started_at: Some(Time(1_794_384_594)),
            serves: None,
            item: None,
            swept: None,
            repository: Some(PathBuf::from("/home/vzl/Dev/orda")),
            steps: Vec::new(),
        }
    );
    let judge = run(&listed[4]);
    assert_eq!(judge.run_id, "20261111T035517-c535672c");
    assert_eq!(judge.status, done("judged", 0, Some(1.0)));
    assert_eq!(judge.status.score().as_deref(), Some("1.00"));
    assert_eq!(judge.repository, None);
    assert_eq!(judge.steps, ["✓ judge  3m49s", "  judge 1.00"]);
    let ship = run(&listed[7]);
    assert_eq!(ship.status.score().as_deref(), Some("0.00"));
    assert_eq!(ship.steps.len(), 17);
    assert_eq!(ship.steps[16], "  judge 0.00");
    assert_eq!(run(&listed[13]).workflow, "stdin");
    assert_eq!(run(&listed[13]).status, done("approved", 0, None));
}

#[test]
fn parses_an_unstarted_run_and_what_a_run_serves() {
    let sandbox = Sandbox::new();
    let env = script(
        &sandbox,
        r#"printf '%s' '[{"runId":"r-2","state":"unstarted","repository":null},{"runId":"r-1","workflow":"ship","title":"t","state":"done","serves":{"todo":7},"repository":null,"steps":[]},{"runId":"r-0","workflow":"ship","title":"t","state":"done","serves":{"parley":"fix-the-map"},"repository":null,"steps":[]}]'"#,
    );
    let listed = workflows::list(&env, &project("main", &sandbox.home)).unwrap();

    assert!(matches!(&listed[0], Listed::Unstarted(unstarted) if unstarted.run_id == "r-2"));
    assert_eq!(run(&listed[1]).serves, Some(Serves::Todo(7)));
    assert_eq!(
        run(&listed[2]).serves,
        Some(Serves::Parley("fix-the-map".to_owned()))
    );
    // A done run with no result ended well, with the text `done`.
    assert_eq!(run(&listed[1]).status.mark(), Mark::EndedWell);
    assert_eq!(run(&listed[1]).status.as_str(), "done");
}

#[test]
fn parses_the_item_file_of_a_run() {
    let sandbox = Sandbox::new();
    let env = script(
        &sandbox,
        r#"printf '%s' '[{"runId":"r-1","workflow":"ship","title":"t","state":"running","item":"/state/orda/items/c.md","repository":null,"steps":[]},{"runId":"r-0","workflow":"ship","title":"t","state":"running","repository":null,"steps":[]}]'"#,
    );
    let listed = workflows::list(&env, &project("main", &sandbox.home)).unwrap();

    assert_eq!(
        run(&listed[0]).item,
        Some(PathBuf::from("/state/orda/items/c.md"))
    );
    assert_eq!(run(&listed[1]).item, None);
}

#[test]
fn parses_how_a_run_was_swept() {
    let sandbox = Sandbox::new();
    let env = script(
        &sandbox,
        r#"printf '%s' '[{"runId":"r-2","workflow":"ship","title":"t","state":"done","swept":"landed","repository":"/r","steps":[]},{"runId":"r-1","workflow":"ship","title":"t","state":"done","swept":"dropped","repository":"/r","steps":[]},{"runId":"r-0","workflow":"ship","title":"t","state":"done","repository":"/r","steps":[]}]'"#,
    );
    let listed = workflows::list(&env, &project("main", &sandbox.home)).unwrap();

    assert_eq!(run(&listed[0]).swept, Some(Swept::Landed));
    assert_eq!(run(&listed[1]).swept, Some(Swept::Dropped));
    assert_eq!(run(&listed[2]).swept, None);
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
    assert_eq!(detail.status.state, State::Done);
    assert_eq!(detail.steps.len(), 71);
    assert!(detail.todos.is_empty());
    let ship = &detail.calls[5];
    assert_eq!(ship.label, "ship 20261109T074712-bc380d7d");
    // 2026-11-09T08:33:39.496Z, with the fraction dropped.
    assert!(matches!(
        ship.end,
        Some(CallEnd::Done {
            at: Time(1_794_213_219),
            ..
        })
    ));
    let Kind::Run { child: Some(child) } = &ship.kind else {
        panic!("no child run: {ship:?}");
    };
    assert_eq!(child.calls.len(), 5);

    assert_eq!(detail.agent, None);
    assert_eq!(
        detail.agents[0],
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
    } = &detail.agents[1]
    else {
        panic!("no agent");
    };
    assert_eq!(*depth, 0);
    assert_eq!(*mark, Mark::EndedWell);
    assert_eq!(phase.as_deref(), Some("split"));
    assert_eq!(*model, None);
    assert_eq!(*asks, 1);
    assert_eq!(*conversation, 253);
    assert_eq!(ended_at.unwrap().0 - started_at.0, 59);
    assert_eq!(facts, "1 ask  59s");
    assert_eq!(
        detail.agents[3],
        Entry::Run {
            depth: 0,
            mark: Mark::EndedWell,
            text: "run ship 20261109T074712-bc380d7d".to_owned()
        }
    );

    let ee = workflows::detail(&env, &orda, "20261111T035447-ee47717c").unwrap();
    assert_eq!(ee.agents.len(), 283);
}

#[test]
fn parses_each_recorded_show_as_a_detail() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("recorded"));
    let orda = project("orda", &sandbox.dir("orda"));

    for (id, steps) in [
        ("20261111T013051-f7407333", 17),
        ("20261111T035517-c535672c", 2),
        ("20261111T080954-93273ab7", 20),
    ] {
        let detail = workflows::detail(&env, &orda, id).unwrap();
        assert_eq!(detail.run_id, id);
        assert_eq!(detail.steps.len(), steps, "{id}");
    }
}

#[test]
fn parses_the_report_of_the_recorded_blocked_show() {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture("map"));
    let orda = project("orda", &sandbox.dir("orda"));

    let detail = workflows::detail(&env, &orda, "20261116T133947-9f34716b").unwrap();
    assert_eq!(detail.report.len(), 2);
    assert_eq!(detail.report[0], "blocked {");
    assert_eq!(detail.error, None);
}

#[test]
fn a_call_of_an_unknown_kind_fails_the_detail() {
    let sandbox = Sandbox::new();
    let env = script(
        &sandbox,
        r#"printf '%s' '{"runId":"r-1","workflow":"ship","title":"t","state":"running","todos":[],"steps":[],"calls":[{"kind":"later","args":{},"runId":"r-1","label":"x","phase":null,"state":"done","mark":"✓","startedAt":"2026-11-10T10:00:00Z"}],"agents":[]}'"#,
    );

    let error = workflows::detail(&env, &project("main", &sandbox.home), "r-1")
        .unwrap_err()
        .to_string();

    assert!(error.starts_with("workflows show r-1 --json: "), "{error}");
}

#[test]
fn the_map_reads_one_show_in_the_project_directory() {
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
        [format!(
            "{} orda {dirs} show 20261109T074611-83f4987b --json",
            dir.display()
        )]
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
    workflows::detail(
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
        workflows::detail(&env, &main, "20261110T100001-a1b2c301")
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
fn a_call_gives_the_answer_of_its_done_end() {
    let call = |end: serde_json::Value| -> Call {
        serde_json::from_value(serde_json::json!({
            "kind": "ask",
            "label": "planner",
            "runId": "r-1",
            "phase": null,
            "state": "done",
            "mark": "✓",
            "startedAt": "2026-11-09T07:46:13.327Z",
            "args": { "conversation": 253, "prompt": "Plan.", "schema": null },
            "end": end,
        }))
        .unwrap()
    };
    let done = |result: serde_json::Value| {
        call(serde_json::json!({ "kind": "done", "at": "2026-11-09T07:47:13Z", "result": result }))
    };

    assert_eq!(
        done(serde_json::json!("Done.")).answer(),
        Some(Answer::Text("Done.".to_owned()))
    );
    assert_eq!(
        done(serde_json::json!({ "text": "Done.", "notes": ["a note"] })).answer(),
        Some(Answer::Text("Done.".to_owned()))
    );
    assert_eq!(
        done(serde_json::json!({ "subject": "feat: a", "items": [1] })).answer(),
        Some(Answer::Json(
            serde_json::json!({ "subject": "feat: a", "items": [1] })
        ))
    );
    let failed =
        call(serde_json::json!({ "kind": "failed", "at": "2026-11-09T07:47:13Z", "error": "no" }));
    assert_eq!(failed.answer(), None);
}

#[test]
fn a_detail_keeps_the_step_names_only_when_they_pair_with_its_steps() {
    let sandbox = Sandbox::new();
    for (names, kept) in [
        (
            r#","stepNames":["s1",null]"#,
            vec![Some("s1".to_owned()), None],
        ),
        (r#","stepNames":["s1"]"#, Vec::new()),
        (r#","stepNames":["s1",null,"s2"]"#, Vec::new()),
        ("", Vec::new()),
    ] {
        let env = script(
            &sandbox,
            &format!(
                r#"printf '%s' '{{"runId":"r-1","workflow":"ship","title":"t","state":"running","todos":[],"steps":["✓ plan","  log"]{names},"calls":[],"agents":[]}}'"#
            ),
        );
        let detail = workflows::detail(&env, &project("main", &sandbox.home), "r-1").unwrap();

        assert_eq!(detail.step_names, kept, "{names}");
    }
}
