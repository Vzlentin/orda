use std::fs;
use std::path::PathBuf;

use orda::model::contract::Parleys;
use orda::model::{Ended, Place, Project, Run, Runs, Status};
use orda::runs::{self, Cache};
use serde_json::json;

use crate::support::{Sandbox, copy, fixture, replace};

fn orda(dir: PathBuf) -> Project {
    Project {
        name: "orda".to_owned(),
        dir,
    }
}

fn run(id: &str, workflow: &str, title: &str, status: Status, place: Place) -> Run {
    Run {
        id: id.to_owned(),
        workflow: workflow.to_owned(),
        title: title.to_owned(),
        status,
        place,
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

    let runs = runs::read(
        &env,
        &orda(repo),
        &Parleys::default(),
        &mut Cache::default(),
    )
    .unwrap();

    assert_eq!(
        runs.home,
        [
            run(
                "20261110T100001-a1b2c301",
                "parley",
                "Decide the levels and shades",
                Status::Waiting,
                Place::Question("question 3 of 4".to_owned()),
            ),
            run(
                "20261110T100004-a1b2c304",
                "khan",
                "orda: agents, a todo and a view",
                Status::Running,
                Place::Steps(vec![
                    "item 2/2: Add the view".to_owned(),
                    "implement".to_owned(),
                ]),
            ),
            run(
                "20261110T100003-a1b2c303",
                "ship",
                "Fix the flaky lock test of harness",
                Status::Running,
                Place::Steps(vec!["research".to_owned()]),
            ),
            run(
                "20261110T100002-a1b2c302",
                "ship",
                "Add the todo verbs to a script",
                Status::Finished("shipped".to_owned()),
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

    let runs = runs::read(
        &env,
        &orda(repo),
        &Parleys::default(),
        &mut Cache::default(),
    )
    .unwrap();

    let ended = |id: &str, workflow: &str, title: &str, folder: Option<&str>| Ended {
        id: id.to_owned(),
        when: Some("11-10 10:00".to_owned()),
        workflow: workflow.to_owned(),
        title: title.to_owned(),
        status: Status::from(
            if workflow == "judge" {
                "judged"
            } else {
                "shipped"
            }
            .to_owned(),
        ),
        folder: folder.map(String::from),
    };

    assert_eq!(
        runs.ended,
        [
            ended(
                "20261110T100007-a1b2c307",
                "judge",
                "Judge the todo verbs",
                None
            ),
            ended(
                "20261110T100006-a1b2c306",
                "ship",
                "Remove the old todo file",
                Some("orda")
            ),
            ended(
                "20261110T100005-a1b2c305",
                "ship",
                "Rename the todo states",
                Some("orda")
            ),
            ended(
                "20261110T100002-a1b2c302",
                "ship",
                "Add the todo verbs to a script",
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
    fs::rename(
        fixtures.join("show-20261110T100005-a1b2c305.json"),
        fixtures.join("show-20261110T100009-a1b2c309.json"),
    )
    .unwrap();

    let runs = runs::read(
        &env,
        &orda(repo),
        &Parleys::default(),
        &mut Cache::default(),
    )
    .unwrap();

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
fn reads_the_show_of_a_run_that_ended_once() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let env = sandbox.fake(&repo, &fixture("home"));
    let project = orda(repo);
    let mut cache = Cache::default();

    let first = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    let log = sandbox.log();
    assert_eq!(
        shows(&log),
        [
            "20261110T100001-a1b2c301",
            "20261110T100002-a1b2c302",
            "20261110T100003-a1b2c303",
            "20261110T100004-a1b2c304",
            "20261110T100005-a1b2c305",
            "20261110T100006-a1b2c306",
        ]
    );

    let second = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    assert_eq!(second, first);
    assert_eq!(
        shows(&sandbox.log()[log.len()..]),
        [
            "20261110T100001-a1b2c301",
            "20261110T100003-a1b2c303",
            "20261110T100004-a1b2c304",
        ]
    );
}

#[test]
fn a_project_change_keeps_the_shows_of_the_runs_that_ended() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let env = sandbox.fake(&repo, &fixture("home"));
    let project = orda(repo.clone());
    let main = Project {
        name: "main".to_owned(),
        dir: sandbox.home.clone(),
    };
    let mut cache = Cache::default();

    let first = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    // The `workflows` command of `sandbox.env` prints no run, for every project.
    assert_eq!(
        runs::read(&sandbox.env(&repo), &main, &Parleys::default(), &mut cache).unwrap(),
        Runs::default()
    );
    let log = sandbox.log().len();

    let third = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    assert_eq!(third, first);
    assert_eq!(
        shows(&sandbox.log()[log..]),
        [
            "20261110T100001-a1b2c301",
            "20261110T100003-a1b2c303",
            "20261110T100004-a1b2c304",
        ]
    );
}

#[test]
fn reads_again_the_show_of_a_run_that_ended_with_another_status() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);
    let project = orda(repo);
    let mut cache = Cache::default();

    runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    let log = sandbox.log().len();

    for file in ["list.json", "show-20261110T100002-a1b2c302.json"] {
        replace(
            &fixtures.join(file),
            r#""title":"Add the todo verbs to a script","status":"shipped""#,
            r#""title":"Add the todo verbs to a script","status":"blocked""#,
        );
    }

    let runs = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    assert_eq!(
        shows(&sandbox.log()[log..]),
        [
            "20261110T100001-a1b2c301",
            "20261110T100002-a1b2c302",
            "20261110T100003-a1b2c303",
            "20261110T100004-a1b2c304",
        ]
    );
    assert_eq!(runs.home[3].status, Status::Finished("blocked".to_owned()));
}

#[test]
fn reads_again_the_show_of_a_run_that_ended_again_after_a_resume() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let id = "20261110T100002-a1b2c302";
    // The default branch of the run, with a commit that `main` does not have.
    sandbox.git(&repo, &["switch", "-q", "-c", &format!("ship/{id}")]);
    sandbox.commit(&repo, "start the todo verbs");
    sandbox.git(&repo, &["switch", "-q", "main"]);
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);
    let project = orda(repo);
    let mut cache = Cache::default();
    let list = fixtures.join("list.json");
    let show = fixtures.join(format!("show-{id}.json"));
    let listed =
        |status: &str| format!(r#""title":"Add the todo verbs to a script","status":"{status}""#);

    replace(&list, &listed("shipped"), &listed("failed"));
    let failed = json!({ "status": "failed", "steps": ["✗ implement  1m"] });
    fs::write(&show, failed.to_string()).unwrap();
    let first = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    assert_eq!(place(&first.home, id), Some(&Place::NotOnMain(None)));

    replace(&list, &listed("failed"), &listed("running"));
    let running = json!({ "status": "running", "steps": ["◉ implement"] });
    fs::write(&show, running.to_string()).unwrap();
    let second = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    assert_eq!(
        place(&second.home, id),
        Some(&Place::Steps(vec!["implement".to_owned()]))
    );

    replace(&list, &listed("running"), &listed("failed"));
    let failed_again = json!({
        "status": "failed",
        "report": ["fix failed, judge 0.40", "branch ship/add-the-todo-verbs"],
        "steps": ["✓ implement  2m", "✗ fix  1m"],
    });
    fs::write(&show, failed_again.to_string()).unwrap();
    let log = sandbox.log().len();
    let third = runs::read(&env, &project, &Parleys::default(), &mut cache).unwrap();
    assert!(shows(&sandbox.log()[log..]).contains(&id));
    assert_eq!(
        place(&third.home, id),
        Some(&Place::NotOnMain(Some("judge 0.40".to_owned())))
    );
}

#[test]
fn a_run_that_runs_has_the_status_of_its_show() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);

    replace(
        &fixtures.join("show-20261110T100003-a1b2c303.json"),
        r#""status":"running","todos":[],"steps":["◉ research"]"#,
        r#""status":"shipped","report":["branch ship/gone"],"todos":[],"steps":["✓ research  2m"]"#,
    );

    let runs = runs::read(
        &env,
        &orda(repo),
        &Parleys::default(),
        &mut Cache::default(),
    )
    .unwrap();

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
    assert_eq!(runs.ended[3].status, Status::Finished("shipped".to_owned()));
}

#[test]
fn a_run_is_on_main_when_its_branch_is_merged_or_gone() {
    let sandbox = Sandbox::new();
    let repo = sandbox.dir("repo");
    sandbox.repo(&repo, "main");
    sandbox.git(&repo, &["branch", "merged"]);
    sandbox.git(&repo, &["switch", "-q", "-c", "ahead"]);
    sandbox.commit(&repo, "ahead");
    sandbox.git(&repo, &["switch", "-q", "main"]);
    let env = sandbox.env(&repo);

    assert!(runs::on_main(&env, Some(&repo), "merged"));
    assert!(runs::on_main(&env, Some(&repo), "gone"));
    assert!(!runs::on_main(&env, Some(&repo), "ahead"));
    assert!(runs::on_main(&env, None, "ahead"));
}

#[test]
fn a_failed_show_fails_the_read() {
    let sandbox = Sandbox::new();
    let repo = sandbox.home_project();
    let fixtures = copy(&sandbox, "home");
    let env = sandbox.fake(&repo, &fixtures);
    fs::remove_file(fixtures.join("show-20261110T100003-a1b2c303.json")).unwrap();

    let error = runs::read(
        &env,
        &orda(repo),
        &Parleys::default(),
        &mut Cache::default(),
    )
    .unwrap_err();

    assert_eq!(
        error.to_string(),
        "workflows: no run 20261110T100003-a1b2c303"
    );
}
