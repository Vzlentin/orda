use std::collections::HashMap;
use std::fs;

use orda::model::agent::{Answer, Leaf};
use orda::model::map::{
    self, Below, Child, Level, Phase, Resume, Session, Source, Stage, Took, Tree,
};
use orda::model::{HarnessHost, Mark, RunResult, Score, State, Status};
use orda::runs;
use orda::workflows::Time;

use crate::support::{Sandbox, copy, fixture, replace, status};

/// The levels of the run `id` of the fixtures of `dir`, read with the fake `workflows`.
fn read(dir: &str, id: &str) -> Tree {
    let sandbox = Sandbox::new();
    let env = sandbox.fake(&sandbox.home, &fixture(dir));
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: sandbox.dir("orda"),
    };

    runs::tree(&env, &project, id, Time::now()).unwrap()
}

fn labels(stages: &[Stage]) -> Vec<&str> {
    stages.iter().map(|stage| stage.label.as_str()).collect()
}

/// The level under the try `attempt` of the box `label` of the main row of `level`.
fn under<'a>(level: &'a Level, label: &str, attempt: usize) -> &'a Level {
    let stage = level.row.iter().find(|stage| stage.label == label).unwrap();
    let Some(Below::Level(level)) = &stage.tries[attempt].below else {
        panic!("no level under {label}");
    };
    level
}

fn facts(level: &Level, label: &str) -> Vec<String> {
    level
        .row
        .iter()
        .find(|stage| stage.label == label)
        .unwrap()
        .facts()
}

/// The right part of the top line of an outcome.
fn outcome(outcome: &map::Outcome) -> String {
    [
        Some(format!(
            "{} {}",
            outcome.mark.symbol(),
            outcome.score.as_deref().unwrap_or_default()
        )),
        outcome.took.map(Took::long),
        outcome.head.clone(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

#[test]
fn the_levels_of_the_recorded_campaign() {
    let tree = read("recorded", "20261109T074611-83f4987b");
    let level = &tree.level;

    assert_eq!(level.workflow.as_deref(), Some("campaign"));
    assert_eq!(
        labels(&level.row),
        [
            "split",
            "item 1",
            "item 2",
            "item 3",
            "item 4",
            "item 5",
            "all 3 items"
        ]
    );
    assert!(level.rounds.is_empty());

    let split: Vec<String> = level.row[0]
        .tries
        .iter()
        .map(|attempt| attempt.took.unwrap().long())
        .collect();
    assert_eq!(split, ["59s", "50s", "52s"]);
    assert!(level.row[0].shows_tries());
    assert_eq!(
        level.row[1].title.as_deref(),
        Some(
            "Move the toolchain to Vite+, and add the Vite app of the page with its top bar and task list"
        )
    );

    let ship = under(level, "item 1", 0);
    assert_eq!(ship.workflow.as_deref(), Some("ship"));
    assert_eq!(
        labels(&ship.row),
        ["research", "plan", "implement", "review", "judge"]
    );
    assert_eq!(ship.rounds.len(), 1);
    assert_eq!(ship.rounds[0].number, 2);
    assert_eq!(labels(&ship.rounds[0].stages), ["implement", "review"]);
    assert_eq!(ship.anchor, 3);
    assert_eq!(level.row[1].tries[0].head.as_deref(), Some("577d120"));
    assert_eq!(facts(ship, "implement"), ["10m 29s", "+3115 \u{2212}736"]);
    assert_eq!(facts(ship, "review"), ["FIX"]);
    assert_eq!(facts(ship, "judge"), ["0.00"]);
    assert!(!ship.row[2].shows_tries());

    assert!(under(level, "item 2", 0).rounds.is_empty());
    assert_eq!(
        under(level, "all 3 items", 0).workflow.as_deref(),
        Some("judge")
    );
    assert_eq!(outcome(&tree.outcome), "✓ 1.00 · 2h 02m · 9e03423");
}

#[test]
fn the_levels_of_a_recorded_campaign_with_rounds_in_some_items() {
    let tree = read("recorded", "20261111T035447-ee47717c");
    let rounds: Vec<bool> = (1..=6)
        .map(|item| {
            !under(&tree.level, &format!("item {item}"), 0)
                .rounds
                .is_empty()
        })
        .collect();

    assert_eq!(rounds, [false, true, true, true, false, false]);
    assert_eq!(outcome(&tree.outcome), "✓ 1.00 · 4h 13m · 91d05e7");
}

#[test]
fn the_tries_of_an_item_and_the_titles_of_its_todos() {
    let tree = read("map", "20261109T074611-83f4987b");
    let level = &tree.level;

    assert_eq!(
        labels(&level.row),
        ["split", "item 1", "item 2", "item 3", "judge"]
    );
    let marks: Vec<Mark> = level.row[1]
        .tries
        .iter()
        .map(|attempt| attempt.mark)
        .collect();
    assert_eq!(marks, [Mark::Failed, Mark::Failed, Mark::EndedWell]);
    assert_eq!(level.row[1].mark(), Mark::EndedWell);

    let titles: Vec<Option<&str>> = level
        .row
        .iter()
        .map(|stage| stage.title.as_deref())
        .collect();
    assert_eq!(
        titles,
        [
            None,
            Some("toolchain, shell"),
            Some("board, keys"),
            Some("detail pane"),
            None
        ]
    );
    assert_eq!(level.row[1].tries[1].facts(), ["0.00", "12m"]);
    assert_eq!(facts(level, "split"), ["59s"]);
    assert_eq!(facts(level, "judge"), ["1.00"]);
}

#[test]
fn steps_with_no_phases_have_rounds_and_the_head_of_the_root_commit() {
    let text = fs::read_to_string(fixture("recorded/show-20261111T013051-f7407333.json")).unwrap();
    let show: serde_json::Value = serde_json::from_str(&text).unwrap();
    let steps = show["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| line.as_str().unwrap().to_owned())
        .collect();

    let tree = map::tree(&Source {
        step_names: Vec::new(),
        id: "20261111T013051-f7407333".to_owned(),
        workflow: "ship".to_owned(),
        status: serde_json::from_value(show.clone()).unwrap(),
        steps,
        runs: 0,
        phases: Vec::new(),
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    });
    let level = &tree.level;

    assert_eq!(
        labels(&level.row),
        ["research", "plan", "implement", "review", "judge"]
    );
    let rounds: Vec<u32> = level.rounds.iter().map(|round| round.number).collect();
    assert_eq!(rounds, [2, 3]);
    assert_eq!(level.anchor, 3);
    assert_eq!(level.workflow.as_deref(), Some("ship"));
    // The score comes from the result, and the head from the last commit of the steps.
    assert_eq!(outcome(&tree.outcome), "✓ 0.00 · 44m 55s · 8aabe63");
}

#[test]
fn the_items_of_a_child_run_take_the_texts_of_its_todos() {
    let tree = map::tree(&Source {
        step_names: Vec::new(),
        id: "root".to_owned(),
        workflow: "chain".to_owned(),
        status: status(State::Running),
        steps: [
            "✓ campaign  3m05s",
            "  ✓ item 1/2: the first subject  1m",
            "  ◉ item 2/2: the second subject",
            "· stopped",
        ]
        .map(String::from)
        .to_vec(),
        runs: 0,
        phases: vec![
            Phase {
                text: "campaign".to_owned(),
                child: Some(Child {
                    workflow: "campaign".to_owned(),
                    run: "child".to_owned(),
                }),
                sessions: Vec::new(),
                elapsed: None,
            },
            Phase {
                text: "item 1/2: the first subject".to_owned(),
                child: None,
                sessions: Vec::new(),
                elapsed: None,
            },
        ],
        report: Vec::new(),
        items: HashMap::from([("child".to_owned(), vec!["first todo".to_owned()])]),
        error: None,
    });

    let child = under(&tree.level, "campaign", 0);
    assert_eq!(child.workflow.as_deref(), Some("campaign"));
    let titles: Vec<Option<&str>> = child
        .row
        .iter()
        .map(|stage| stage.title.as_deref())
        .collect();
    assert_eq!(titles, [Some("first todo"), Some("the second subject")]);
    assert_eq!(child.row[1].mark(), Mark::AtWork);
    assert_eq!(child.row[0].tries[0].took, Some(Took(60)));
    assert_eq!(tree.level.row[1].mark(), Mark::Stopped);
    assert_eq!(tree.level.row[0].tries[0].took, Some(Took(185)));
    assert_eq!(tree.outcome.took, None);
}

#[test]
fn a_duration_parses_in_order_and_has_a_long_and_a_short_form() {
    for (text, seconds) in [
        ("12s", 12),
        ("3m05s", 185),
        ("1h02m", 3_720),
        ("1h", 3_600),
        ("2h3s", 7_203),
    ] {
        assert_eq!(Took::parse(text), Some(Took(seconds)), "{text}");
    }

    for text in ["", "12", "s", "5s3m", "1m1m", "1d", "1.5s", " 1s", "-1s"] {
        assert_eq!(Took::parse(text), None, "{text}");
    }

    for (seconds, long, short) in [
        (59, "59s", "59s"),
        (60, "1m 00s", "1m"),
        (324, "5m 24s", "5m"),
        (1_774, "29m 34s", "30m"),
        (3_599, "59m 59s", "60m"),
        (3_629, "1h 00m", "1h 00m"),
        (3_630, "1h 01m", "1h 01m"),
        (8_029, "2h 14m", "2h 14m"),
    ] {
        assert_eq!(Took(seconds).long(), long, "{seconds}");
        assert_eq!(Took(seconds).short(), short, "{seconds}");
    }
}

/// The text of `answer`.
fn text(answer: &Option<Answer>) -> &str {
    match answer {
        Some(Answer::Text(text)) => text,
        answer => panic!("no text answer: {answer:?}"),
    }
}

/// The agent under the try `attempt` of the box `label` of the main row of `level`.
fn agent<'a>(level: &'a Level, label: &str, attempt: usize) -> &'a Leaf {
    let stage = level.row.iter().find(|stage| stage.label == label).unwrap();
    let Some(Below::Agent(leaf)) = &stage.tries[attempt].below else {
        panic!("no agent under {label}");
    };
    leaf
}

#[test]
fn a_step_with_one_session_that_is_no_summarizer_has_its_agent_under_it() {
    let tree = read("recorded", "20261109T074611-83f4987b");
    let ship = under(&tree.level, "item 1", 0);

    let implement = agent(ship, "implement", 0);
    assert_eq!(
        (implement.conversation.as_str(), implement.role.as_str()),
        ("769", "implementer")
    );
    // The prompt is that of its last ask, not the first line of its agent line.
    assert!(
        implement
            .prompt
            .as_deref()
            .unwrap()
            .starts_with("## memory\n#0 item 1 planner: Do not call mountInspect")
    );
    assert!(
        text(&implement.answer)
            .starts_with("Item 1 is done in the worktree, and nothing is committed.")
    );

    // The plan has 9 summarizers after its planner, and its last ask gave an object with a text.
    let plan = agent(ship, "plan", 0);
    assert_eq!(
        (plan.conversation.as_str(), plan.role.as_str()),
        ("413", "planner")
    );
    assert!(text(&plan.answer).starts_with("# Handoff: Vite+ toolchain"));
    assert!(
        plan.prompt
            .as_deref()
            .unwrap()
            .starts_with("Write a handoff document")
    );

    // The judge of the whole campaign has its judge, and not the summarizer that distils the lessons.
    let judge = under(&tree.level, "all 3 items", 0);
    assert_eq!(agent(judge, "judge", 0).conversation, "5094");
}

#[test]
fn a_step_with_two_sessions_has_a_level_of_their_agents() {
    let session = |conversation: &str, role: &str, seconds: u64| Session {
        mark: Mark::EndedWell,
        took: Some(Took(seconds)),
        leaf: Leaf {
            conversation: conversation.to_owned(),
            role: role.to_owned(),
            prompt: Some(format!("the prompt of {conversation}")),
            model: String::new(),
            answer: None,
        },
    };
    let tree = map::tree(&Source {
        step_names: Vec::new(),
        id: "root".to_owned(),
        workflow: "fleet".to_owned(),
        status: status(State::Done),
        steps: ["✓ work  3m05s", "  +5 -1 in 1 file"]
            .map(String::from)
            .to_vec(),
        runs: 0,
        phases: vec![Phase {
            text: "work".to_owned(),
            child: None,
            sessions: vec![session("7", "worker", 65), session("9", "reviewer", 30)],
            elapsed: None,
        }],
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    });

    let work = &tree.level.row[0];
    assert!(work.shows_tries());
    let sessions = under(&tree.level, "work", 0);
    assert_eq!(labels(&sessions.row), ["worker", "reviewer"]);
    assert_eq!(sessions.row[0].key, "conversation 7");
    assert_eq!(facts(sessions, "worker"), ["1m 05s", "+5 \u{2212}1"]);
    assert_eq!(
        sessions.row[0].tries[0].diff.unwrap().long(),
        "+5 \u{2212}1 in 1 file"
    );
    assert_eq!(agent(sessions, "reviewer", 0).conversation, "9");
}

#[test]
fn an_agent_with_no_session_call_has_the_role_of_its_conversation() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#"{"kind":"session","phase":"split","#,
        r#"{"kind":"sh","phase":"split","#,
    );
    let env = sandbox.fake(&sandbox.home, &fixtures);
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: sandbox.dir("orda"),
    };
    let tree = runs::tree(&env, &project, "20261109T074611-83f4987b", Time::now()).unwrap();

    assert_eq!(agent(&tree.level, "split", 0).role, "conversation 253");
}

#[test]
fn a_step_at_work_has_the_time_since_the_first_start_of_its_agents_and_an_agent_at_work_its_time_to_now()
 {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""✓ judge  1m51s","  judge 1.00"]"#,
        r#""◉ judge"]"#,
    );
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r###"{"kind":"agent","depth":1,"mark":"✓","text":"## Vocabulary","phase":"judge","asks":1,"conversation":5094,"startedAt":"2026-11-09T09:58:05.574Z","facts":"1 ask  1m51s","endedAt":"2026-11-09T09:59:57.143Z"}"###,
        r###"{"kind":"agent","depth":1,"mark":"◉","text":"## Vocabulary","phase":"judge","asks":1,"conversation":5094,"startedAt":"2026-11-09T09:58:05.574Z","facts":"1 ask"},{"kind":"agent","depth":1,"mark":"✓","text":"Check","phase":"judge","asks":1,"conversation":5095,"startedAt":"2026-11-09T09:58:40.000Z","facts":"1 ask  20s","endedAt":"2026-11-09T09:59:00.000Z"}"###,
    );
    let env = sandbox.fake(&sandbox.home, &fixtures);
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: sandbox.dir("orda"),
    };
    let now = Time::try_from("2026-11-09T10:00:10Z".to_owned()).unwrap();
    let tree = runs::tree(&env, &project, "20261109T074611-83f4987b", now).unwrap();

    let judge = tree.level.row.last().unwrap();
    assert_eq!(judge.label, "judge");
    assert_eq!(judge.tries[0].took, Some(Took(125)));
    let sessions = under(&tree.level, "judge", 0);
    assert_eq!(facts(sessions, "judge"), ["2m 05s"]);
    assert_eq!(facts(sessions, "conversation 5095"), ["20s"]);
}

#[test]
fn a_box_at_work_has_its_time_first_and_then_its_diff() {
    let tree = map::tree(&Source {
        step_names: Vec::new(),
        id: "root".to_owned(),
        workflow: "ship".to_owned(),
        status: status(State::Running),
        steps: [
            "✓ research  59s",
            "◉ implement",
            "  FIX",
            "  +5 -1 in 1 file",
        ]
        .map(String::from)
        .to_vec(),
        runs: 0,
        phases: vec![Phase {
            text: "implement".to_owned(),
            child: None,
            sessions: Vec::new(),
            elapsed: Some(Took(3_725)),
        }],
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    });

    assert_eq!(facts(&tree.level, "implement"), ["1h 02m", "+5 \u{2212}1"]);
    assert_eq!(facts(&tree.level, "research"), ["59s"]);
    assert!(!tree.ended);
}

/// The levels of a run of `status` with the steps `steps`, with no phases and no items.
fn bare(status: Status, steps: &[&str]) -> Tree {
    map::tree(&Source {
        step_names: Vec::new(),
        id: "root".to_owned(),
        workflow: "ship".to_owned(),
        status,
        steps: steps.iter().map(|step| (*step).to_owned()).collect(),
        runs: 0,
        phases: Vec::new(),
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    })
}

#[test]
fn the_time_of_the_top_line_is_the_sum_of_the_top_level_steps_when_the_run_ended() {
    let steps = [
        "✓ research  1m",
        "✗ implement  2m",
        "  +1 -1 in 1 file",
        "✓ implement  3m",
        "  ✓ item 1/1: a subject  20m",
        "    ✓ nested  30m",
        "✓ round 1/2: review  4m",
        "  FIX",
        "✓ round 2/2: review  5m",
        "  SHIP",
        "commit 1234567 a commit",
        "✓ judge",
    ];

    let ended = bare(status(State::Done), &steps);
    assert_eq!(ended.outcome.took, Some(Took(15 * 60)));

    let running = bare(status(State::Running), &steps);
    assert_eq!(running.outcome.took, None);

    let untimed = bare(
        status(State::Done),
        &["✓ research", "commit 1234567 a commit"],
    );
    assert_eq!(untimed.outcome.took, None);
}

#[test]
fn the_score_of_the_top_line_comes_from_the_result_of_the_run() {
    let steps = ["✓ judge  1m", "  judge 1.00", "commit 1234567 a commit"];
    let scored = Status {
        state: State::Done,
        result: Some(RunResult {
            status: Some("shipped".to_owned()),
            code: 0,
            score: Some(Score(0.83)),
        }),
    };

    assert_eq!(
        outcome(&bare(scored, &steps).outcome),
        "✓ 0.83 · 1m 00s · 1234567"
    );
    // A run with no score in its result has none, whatever its log lines say.
    assert_eq!(bare(status(State::Running), &steps).outcome.score, None);
}

#[test]
fn an_agent_has_the_model_of_its_agent_row_else_none() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join("show-20261109T074611-83f4987b.json"),
        r#""phase":"split","asks":1,"conversation":253,"#,
        r#""phase":"split","model":{"provider":"anthropic","model":"claude-opus-4-5","thinking":"high"},"asks":1,"conversation":253,"#,
    );
    let env = sandbox.fake(&sandbox.home, &fixtures);
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: sandbox.dir("orda"),
    };
    let tree = runs::tree(&env, &project, "20261109T074611-83f4987b", Time::now()).unwrap();

    assert_eq!(agent(&tree.level, "split", 0).model, "claude-opus-4-5");
    assert_eq!(agent(&tree.level, "judge", 0).model, "");
}

/// The levels of a chain of `state` with the plan line of rpi then judge and `runs` root `run` calls.
fn planned(state: State, runs: usize) -> Tree {
    map::tree(&Source {
        step_names: Vec::new(),
        id: "root".to_owned(),
        workflow: "chain".to_owned(),
        status: status(state),
        steps: [r#"chain ["rpi","judge"]"#, "✓ research  13s"]
            .map(String::from)
            .to_vec(),
        runs,
        phases: Vec::new(),
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
    })
}

#[test]
fn a_chain_that_ended_before_its_last_workflow_has_the_workflows_that_it_did_not_start() {
    let tree = read("map", "20261116T150000-7c0d1e2f");
    assert_eq!(labels(&tree.level.row), ["research", "plan", "implement"]);
    assert_eq!(tree.unstarted, ["judge"]);

    // A chain that started each workflow of its plan has none.
    assert!(planned(State::Done, 2).unstarted.is_empty());
    // A chain that runs may still start them.
    assert!(planned(State::Running, 1).unstarted.is_empty());
    assert_eq!(planned(State::Done, 1).unstarted, ["judge"]);
    // A run with no plan line has none.
    assert!(read("map", "20261116T133947-9f34716b").unstarted.is_empty());
}

const RESUMED: &str = "20261116T175218-927f0fc2";

#[test]
fn a_resumed_ship_has_one_try_for_each_step_with_the_times_of_workflows() {
    // The host of this ship was killed while implement worked, and the run went on with `workflows resume`: the
    // step `implement` went on, as its `continues` phase line says, and the start of its unfinished `run` call moved.
    let tree = read("map", RESUMED);
    let level = &tree.level;

    assert_eq!(
        labels(&level.row),
        ["research", "plan", "implement", "review", "judge"]
    );
    assert!(level.row.iter().all(|stage| stage.tries.len() == 1));
    assert_eq!(facts(level, "implement"), ["39s", "+29 \u{2212}1"]);
}

#[test]
fn r_does_not_resume_a_ship_that_ended_done_after_a_resume() {
    // `workflows resume` of a done run only prints its result, so its map offers no `R resume`.
    assert_eq!(
        read("map", RESUMED).resume,
        Resume::Never("R does not resume a done run")
    );

    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "map");
    replace(
        &fixtures.join(format!("show-{RESUMED}.json")),
        r#""state":"done","result":{"status":"shipped","code":0,"score":1}"#,
        r#""state":"running""#,
    );
    let env = sandbox.fake(&sandbox.home, &fixtures);
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: sandbox.dir("orda"),
    };
    assert_eq!(
        runs::tree(&env, &project, RESUMED, Time::now())
            .unwrap()
            .resume,
        Resume::Never("R does not resume a running run")
    );
}

#[test]
fn the_time_of_a_box_at_work_keeps_the_first_start_of_its_agents_after_a_resume() {
    let sandbox = Sandbox::new();
    let fixtures = copy(&sandbox, "map");
    let show = fixtures.join(format!("show-{RESUMED}.json"));
    // The same ship while implement works: the resume moved the start of the call `run implement` to 17:53:19, and
    // the agent line of the implementer keeps its start, 17:52:56.
    replace(
        &show,
        r#""state":"done","result":{"status":"shipped","code":0,"score":1}"#,
        r#""state":"running""#,
    );
    replace(
        &show,
        r#""✓ implement  39s","  +29 -1 in 3 files""#,
        r#""◉ implement""#,
    );
    replace(
        &show,
        r###""mark":"✓","text":"## memory","phase":null,"asks":1,"conversation":277"###,
        r###""mark":"◉","text":"## memory","phase":null,"asks":1,"conversation":277"###,
    );
    replace(&show, r#","endedAt":"2026-11-16T17:53:24.812Z""#, "");
    let env = sandbox.fake(&sandbox.home, &fixtures);
    let project = HarnessHost {
        name: "orda".to_owned(),
        dir: sandbox.dir("orda"),
    };
    // 17:53:10, before the kill, and 17:53:22, after the resume.
    let before = runs::tree(&env, &project, RESUMED, Time(1_794_851_590)).unwrap();
    let after = runs::tree(&env, &project, RESUMED, Time(1_794_851_602)).unwrap();

    assert_eq!(facts(&before.level, "implement"), ["14s"]);
    assert_eq!(facts(&after.level, "implement"), ["26s"]);
}
