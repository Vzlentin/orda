use std::fs;
use std::path::PathBuf;

use orda::model::{Ended, HomeLine, Mark, Place, Project, Run, RunResult, Score, State, Status};
use orda::runs;

use crate::support::{Sandbox, copy, fixture, replace, status};

fn orda(dir: PathBuf) -> Project {
    Project {
        name: "orda".to_owned(),
        dir,
    }
}

/// The epoch milliseconds of 2026-11-10T10:00:00Z.
const TEN: u64 = 1_794_304_800_000;

fn run(id: &str, workflow: &str, title: &str, status: Status, place: Place) -> Run {
    let second: u64 = id[13..15].parse().unwrap();

    Run {
        id: id.to_owned(),
        workflow: workflow.to_owned(),
        title: title.to_owned(),
        status,
        place,
        started: Some(TEN + second * 1000),
        serves: None,
    }
}

/// The status of a run of `state` with a result of `status`, the exit code 0, and the score `score`.
fn result(state: State, status: Option<&str>, score: Option<f64>) -> Status {
    Status {
        state,
        result: Some(RunResult {
            status: status.map(String::from),
            code: 0,
            score: score.map(Score),
        }),
    }
}

/// The place of the run `id` of `runs`, if it is there.
fn place<'a>(runs: &'a [Run], id: &str) -> Option<&'a Place> {
    runs.iter().find(|run| run.id == id).map(|run| &run.place)
}

fn ids(runs: &[Run]) -> Vec<&str> {
    runs.iter().map(|run| run.id.as_str()).collect()
}

fn ended_ids(runs: &[Ended]) -> Vec<&str> {
    runs.iter().map(|run| run.id.as_str()).collect()
}

/// The run IDs of the `show` calls of the log, sorted, as the shows run at the same time.
fn shows(log: &[String]) -> Vec<&str> {
    let mut ids: Vec<&str> = log
        .iter()
        .filter_map(|line| line.split_once(" show ")?.1.split(' ').next())
        .collect();
    ids.sort_unstable();
    ids
}

#[test]
fn reads_the_runs_of_home() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let env = sandbox.fake(&repo, &fixture("home"));

    let runs = runs::read(&env, &orda(repo)).unwrap();

    assert_eq!(
        runs.home,
        [
            run(
                "20261110T100001-a1b2c301",
                "parley",
                "Decide the levels and shades",
                result(State::Waiting, None, None),
                Place::Question("question 3 of 4".to_owned()),
            ),
            run(
                "20261110T100004-a1b2c304",
                "khan",
                "orda: agents, a todo and a view",
                status(State::Running),
                Place::Steps(vec![
                    "item 2/2: Add the view".to_owned(),
                    "implement".to_owned(),
                ]),
            ),
            run(
                "20261110T100003-a1b2c303",
                "ship",
                "Fix the flaky lock test of harness",
                status(State::Running),
                Place::Steps(vec!["research".to_owned()]),
            ),
            run(
                "20261110T100002-a1b2c302",
                "ship",
                "Add the todo verbs to a script",
                result(State::Done, Some("shipped"), Some(1.0)),
                Place::NotOnMain(Some("judge 1.00".to_owned())),
            ),
        ]
    );
}

#[test]
fn reads_the_runs_that_ended_the_newest_first() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let env = sandbox.fake(&repo, &fixture("home"));

    let runs = runs::read(&env, &orda(repo)).unwrap();

    let ended =
        |id: &str, workflow: &str, title: &str, score: Option<f64>, folder: Option<&str>| Ended {
            id: id.to_owned(),
            when: Some("11-10 10:00".to_owned()),
            workflow: workflow.to_owned(),
            title: title.to_owned(),
            status: result(
                State::Done,
                Some(if workflow == "judge" {
                    "judged"
                } else {
                    "shipped"
                }),
                score,
            ),
            folder: folder.map(String::from),
            serves: None,
        };

    assert_eq!(
        runs.ended,
        [
            ended(
                "20261110T100007-a1b2c307",
                "judge",
                "Judge the todo verbs",
                None,
                None
            ),
            ended(
                "20261110T100006-a1b2c306",
                "ship",
                "Remove the old todo file",
                Some(1.0),
                Some("orda")
            ),
            ended(
                "20261110T100005-a1b2c305",
                "ship",
                "Rename the todo states",
                Some(0.83),
                Some("orda")
            ),
            ended(
                "20261110T100002-a1b2c302",
                "ship",
                "Add the todo verbs to a script",
                Some(1.0),
                Some("orda")
            ),
        ]
    );
}

#[test]
fn sorts_the_runs_that_ended_by_run_id() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);
    replace(
        &fixtures.join("list.json"),
        "20261110T100005-a1b2c305",
        "20261110T100009-a1b2c309",
    );

    let runs = runs::read(&env, &orda(repo)).unwrap();

    assert_eq!(
        ended_ids(&runs.ended),
        [
            "20261110T100009-a1b2c309",
            "20261110T100007-a1b2c307",
            "20261110T100006-a1b2c306",
            "20261110T100002-a1b2c302",
        ]
    );
}

#[test]
fn reads_the_show_of_the_runs_that_run_only() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let env = sandbox.fake(&repo, &fixture("home"));
    let project = orda(repo);

    let first = runs::read(&env, &project).unwrap();
    let log = sandbox.log();
    assert_eq!(
        shows(&log),
        ["20261110T100003-a1b2c303", "20261110T100004-a1b2c304"]
    );

    let second = runs::read(&env, &project).unwrap();
    assert_eq!(second, first);
    assert_eq!(
        shows(&sandbox.log()[log.len()..]),
        ["20261110T100003-a1b2c303", "20261110T100004-a1b2c304"]
    );
}

#[test]
fn the_place_of_a_run_comes_from_its_question_its_branch_and_its_score() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);
    let list = fixtures.join("list.json");

    // A waiting run with a new question that its steps do not have: the place comes from `question`.
    replace(
        &list,
        r#""question":"question 3 of 4\nHow many levels get a shade in the map?""#,
        r#""question":"Which shade?\nThe map has 3 levels.""#,
    );
    // The merged branch of `...05` becomes the branch that `main` does not have.
    replace(
        &list,
        r#""branch":"ship/rename-the-todo-states""#,
        r#""branch":"ship/add-the-todo-verbs""#,
    );

    let runs = runs::read(&env, &orda(repo)).unwrap();

    assert_eq!(
        place(&runs.home, "20261110T100001-a1b2c301"),
        Some(&Place::Question("Which shade?".to_owned()))
    );
    assert_eq!(
        place(&runs.home, "20261110T100005-a1b2c305"),
        Some(&Place::NotOnMain(Some("judge 0.83".to_owned())))
    );
}

#[test]
fn a_run_with_any_run_id_has_its_start_from_started_at() {
    let sandbox = Sandbox::new();
    let fixtures = sandbox.dir("fixtures");
    let env = sandbox.fake(&sandbox.home, &fixtures);
    fs::write(
        fixtures.join("list.json"),
        r#"[{"runId":"r-2","workflow":"parley","title":"a","state":"waiting","question":"Which?","resumable":true,"startedAt":"2026-11-10T10:00:02.500Z","repository":null,"steps":[]},{"runId":"r-1","workflow":"ship","title":"b","state":"done","resumable":false,"startedAt":"2026-11-10T10:00:00Z","repository":null,"steps":[]},{"runId":"r-0","workflow":"ship","title":"c","state":"done","resumable":false,"repository":null,"steps":[]}]"#,
    )
    .unwrap();

    let runs = runs::read(&env, &orda(sandbox.home.clone())).unwrap();

    assert_eq!(runs.home[0].started, Some(TEN + 2000));
    assert_eq!(HomeLine::Run(&runs.home[0]).since(), Some(TEN + 2000));
    assert_eq!(runs.ended[0].when.as_deref(), Some("11-10 10:00"));
    assert_eq!(runs.ended[1].when, None);
    // A done run with no result ended well, with the text `done`.
    assert_eq!(runs.ended[0].status.mark(), Mark::EndedWell);
    assert_eq!(runs.ended[0].status.as_str(), "done");
}

#[test]
fn a_run_that_runs_has_the_status_of_its_show() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);

    replace(
        &fixtures.join("show-20261110T100003-a1b2c303.json"),
        r#""state":"running""#,
        r#""state":"done","result":{"status":"shipped","code":0}"#,
    );

    let runs = runs::read(&env, &orda(repo)).unwrap();

    assert_eq!(
        ids(&runs.home),
        [
            "20261110T100001-a1b2c301",
            "20261110T100004-a1b2c304",
            "20261110T100002-a1b2c302",
        ]
    );
    assert_eq!(
        ended_ids(&runs.ended),
        [
            "20261110T100007-a1b2c307",
            "20261110T100006-a1b2c306",
            "20261110T100005-a1b2c305",
            "20261110T100003-a1b2c303",
            "20261110T100002-a1b2c302",
        ]
    );
    assert_eq!(
        runs.ended[3].status,
        result(State::Done, Some("shipped"), None)
    );
}

#[test]
fn a_run_is_on_main_when_its_branch_is_merged_or_gone_or_missing() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("repo");
    sandbox.repo(&repo, "main");
    sandbox.git(&repo, &["branch", "merged"]);
    sandbox.git(&repo, &["switch", "-q", "-c", "ahead"]);
    sandbox.commit(&repo, "ahead");
    sandbox.git(&repo, &["switch", "-q", "main"]);
    let env = sandbox.env(&repo);

    assert!(runs::on_main(&env, Some(&repo), Some("merged")));
    assert!(runs::on_main(&env, Some(&repo), Some("gone")));
    assert!(!runs::on_main(&env, Some(&repo), Some("ahead")));
    assert!(runs::on_main(&env, Some(&repo), None));
    assert!(runs::on_main(&env, None, Some("ahead")));
}

#[test]
fn a_failed_show_fails_the_read() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);
    fs::remove_file(fixtures.join("show-20261110T100003-a1b2c303.json")).unwrap();

    let error = runs::read(&env, &orda(repo)).unwrap_err();

    assert_eq!(
        error.to_string(),
        "workflows: no run 20261110T100003-a1b2c303"
    );
}
