use std::path::Path;

use orda::model::{self, Mark, Model, Place, Project, Run, Status};

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

fn status(text: &str) -> Status {
    Status::from(text.to_owned())
}

#[test]
fn each_status_has_its_mark() {
    let cases = [
        ("running", Mark::AtWork, "◉"),
        ("waiting", Mark::NeedsYou, "?"),
        ("failed", Mark::Failed, "✗"),
        ("aborted", Mark::Failed, "✗"),
        ("orphaned", Mark::Failed, "✗"),
        ("earlier-version", Mark::Failed, "✗"),
        ("later-version", Mark::Failed, "✗"),
        ("blocked", Mark::Failed, "✗"),
        ("stopped", Mark::Failed, "✗"),
        ("unjudged", Mark::Failed, "✗"),
        ("shipped", Mark::EndedWell, "✓"),
        ("done", Mark::EndedWell, "✓"),
        ("judged", Mark::EndedWell, "✓"),
        ("approved", Mark::EndedWell, "✓"),
        ("unstarted", Mark::Open, "○"),
    ];

    for (text, mark, symbol) in cases {
        let status = status(text);

        assert_eq!(status.as_str(), text);
        assert_eq!(status.mark(), mark, "{text}");
        assert_eq!(status.mark().symbol(), symbol, "{text}");
    }

    assert_eq!(status("shipped"), Status::Finished("shipped".to_owned()));
    assert_eq!(status("later-version"), Status::LaterVersion);
}

#[test]
fn a_run_ended_when_it_finished_failed_or_was_aborted_or_orphaned() {
    for text in ["failed", "aborted", "orphaned", "shipped", "blocked"] {
        assert!(status(text).ended(), "{text}");
    }

    for text in [
        "running",
        "waiting",
        "earlier-version",
        "later-version",
        "unstarted",
    ] {
        assert!(!status(text).ended(), "{text}");
    }
}

#[test]
fn the_judge_score_is_the_first_one_of_the_report() {
    let cases: [(&[&str], Option<&str>); 8] = [
        (
            &[
                "judge failed",
                "shipped Add it in 2 rounds, judge 0.83, 4f2a9c1",
                "judge 1.00",
            ],
            Some("judge 0.83"),
        ),
        (&["judge 1.00: the title"], Some("judge 1.00")),
        (&["  item, judge 12.5"], Some("judge 12.5")),
        (&["prejudge 1.00", "judge 1."], None),
        (&["judge .50", "judge 1"], None),
        (&["judge failed"], None),
        (&["judge  1.00"], None),
        (&[], None),
    ];

    for (report, score) in cases {
        assert_eq!(model::judge(&lines(report)).as_deref(), score, "{report:?}");
    }
}

#[test]
fn the_branch_is_the_last_branch_line_else_the_workflow_and_the_run() {
    let cases: [(&[&str], &str); 6] = [
        (&["branch one", "branch two"], "two"),
        (&["branch feat/a-b", "lesson x"], "feat/a-b"),
        (
            &["branch ship/x is in conflict with main; kept ship/1"],
            "ship/20261110T100002-a1b2c302",
        ),
        (&[" branch one", "branch "], "ship/20261110T100002-a1b2c302"),
        (&["branches one"], "ship/20261110T100002-a1b2c302"),
        (&[], "ship/20261110T100002-a1b2c302"),
    ];

    for (report, branch) in cases {
        assert_eq!(
            model::branch(&lines(report), "ship", "20261110T100002-a1b2c302"),
            branch,
            "{report:?}"
        );
    }
}

#[test]
fn the_question_is_the_first_line_of_the_report() {
    let cases: [(&[&str], Option<&str>); 4] = [
        (
            &["question 3 of 4\nHow many levels get a shade in the map?"],
            Some("question 3 of 4"),
        ),
        (&["one", "two"], Some("one")),
        (&["\nHow many?"], None),
        (&[], None),
    ];

    for (report, question) in cases {
        assert_eq!(
            model::question(&lines(report)).as_deref(),
            question,
            "{report:?}"
        );
    }
}

#[test]
fn the_chain_has_the_steps_that_run_outermost_first() {
    let steps = lines(&[
        "✓ split  59s",
        "  2 items",
        "✓ item 1/2: Add the todo tool  30m12s",
        "◉ item 2/2: Add the view",
        "  ✓ research  6m40s",
        "  ◉ round 1/3: review",
        "    ◉ judge",
    ]);

    assert_eq!(
        model::chain(&steps),
        ["item 2/2: Add the view", "round 1/3: review", "judge"]
    );
    assert!(model::chain(&lines(&["✓ research  1m"])).is_empty());
}

#[test]
fn where_a_run_is_follows_its_status() {
    let report = lines(&["shipped Add it in 2 rounds, judge 1.00, 4f2a9c1"]);
    let steps = lines(&["◉ research"]);
    let unused = || -> bool { panic!("on_main of a run that did not end") };

    assert_eq!(model::place(&status("unstarted"), &[], &[], unused), None);
    assert_eq!(
        model::place(&status("running"), &[], &steps, unused),
        Some(Place::Steps(vec!["research".to_owned()]))
    );
    assert_eq!(
        model::place(&status("running"), &[], &[], unused),
        Some(Place::Status)
    );
    assert_eq!(
        model::place(&status("waiting"), &[], &[], unused),
        Some(Place::Status)
    );
    assert_eq!(
        model::place(&status("earlier-version"), &[], &[], unused),
        Some(Place::Status)
    );
    assert_eq!(
        model::place(&status("shipped"), &report, &[], || true),
        None
    );
    assert_eq!(
        model::place(&status("shipped"), &report, &[], || false),
        Some(Place::NotOnMain(Some("judge 1.00".to_owned())))
    );
    assert_eq!(
        model::place(&status("failed"), &[], &steps, || false),
        Some(Place::NotOnMain(None))
    );
}

#[test]
fn the_show_is_read_for_a_run_that_runs_or_waits_or_ended_with_a_repository() {
    let cases = [
        ("running", [true, true]),
        ("waiting", [true, true]),
        ("failed", [false, true]),
        ("aborted", [false, true]),
        ("orphaned", [false, true]),
        ("shipped", [false, true]),
        ("blocked", [false, true]),
        ("earlier-version", [false, false]),
        ("later-version", [false, false]),
        ("unstarted", [false, false]),
    ];

    for (text, needs) in cases {
        for (repository, needs) in [false, true].into_iter().zip(needs) {
            assert_eq!(
                model::needs_show(&status(text), repository),
                needs,
                "{text}, repository {repository}"
            );
        }
    }
}

fn run(id: &str) -> Run {
    Run {
        id: id.to_owned(),
        workflow: "ship".to_owned(),
        title: "Add it".to_owned(),
        status: Status::Running,
        place: Place::Steps(vec!["research".to_owned()]),
    }
}

#[test]
fn a_read_keeps_the_runs_on_an_error_and_a_project_change_empties_them() {
    let projects = ["orda", "other"].map(|name| Project {
        name: name.to_owned(),
        dir: Path::new("/").join(name),
    });
    let mut model = Model::new(projects.to_vec(), 0, |_| None);

    assert!(model.read("orda", Ok(vec![run("1")])));
    assert!(!model.read("other", Ok(vec![run("2")])));
    assert_eq!(model.runs(), [run("1")]);

    assert!(model.read("orda", Err("workflows: locked".to_owned())));
    assert_eq!(model.runs(), [run("1")]);
    assert_eq!(model.error(), Some("workflows: locked"));

    assert!(model.read("orda", Ok(vec![run("3")])));
    assert_eq!(model.runs(), [run("3")]);
    assert_eq!(model.error(), None);

    assert!(!model.select(0, |_| None));
    assert_eq!(model.runs(), [run("3")]);

    model.read("orda", Err("workflows: locked".to_owned()));
    assert!(model.select(1, |_| None));
    assert!(model.runs().is_empty());
    assert_eq!(model.error(), None);
}
