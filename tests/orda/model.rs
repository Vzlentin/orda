use std::collections::HashMap;
use std::path::Path;

use orda::day::Zone;
use orda::host::VERSION;
use orda::model::agent::{Above, Leaf, Pick};
use orda::model::map::{self, Move, Phase, Session, Source, Tree};
use orda::model::read::Read;
use orda::model::store::StoreKey;
use orda::model::todo::{Classifier, Todo};
use orda::model::walk::Origin;
use orda::model::{
    self, Ended, HomeKey, HomeLine, Host, Mark, Model, Open, Place, Project, Run, Runs, Status,
    View, Watch,
};

use crate::support::NOW;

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

fn ended(id: &str) -> Ended {
    Ended {
        id: id.to_owned(),
        when: None,
        workflow: "ship".to_owned(),
        title: "Add it".to_owned(),
        status: status("shipped"),
        folder: None,
    }
}

/// The runs of a read: home has the run `id`, and the library has it too.
fn read(id: &str) -> Runs {
    Runs {
        home: vec![run(id)],
        ended: vec![ended(id)],
        works: Vec::new(),
    }
}

/// The runs of a read with only the runs that ended `ids`.
fn library(ids: &[&str]) -> Runs {
    Runs {
        home: Vec::new(),
        ended: ids.iter().map(|id| ended(id)).collect(),
        works: Vec::new(),
    }
}

/// The model of the projects `orda` and `other`, on `orda`.
fn model() -> Model {
    let projects = ["orda", "other"].map(|name| Project {
        name: name.to_owned(),
        dir: Path::new("/").join(name),
    });

    Model::new(projects.to_vec(), 0, None, Zone::Fixed(0), NOW)
}

#[test]
fn a_read_keeps_the_runs_on_an_error_and_a_project_change_empties_them() {
    let mut model = model();

    assert!(model.read("orda", Ok(read("1"))));
    assert!(!model.read("other", Ok(read("2"))));
    assert_eq!(model.runs(), [run("1")]);
    assert_eq!(model.ended(), [ended("1")]);

    assert!(model.read("orda", Err("workflows: locked".to_owned())));
    assert_eq!(model.runs(), [run("1")]);
    assert_eq!(model.ended(), [ended("1")]);
    assert_eq!(model.error(), Some("workflows: locked"));

    assert!(model.read("orda", Ok(read("3"))));
    assert_eq!(model.runs(), [run("3")]);
    assert_eq!(model.error(), None);

    assert!(!model.select(0, None));
    assert_eq!(model.runs(), [run("3")]);

    model.read("orda", Err("workflows: locked".to_owned()));
    assert!(model.select(1, None));
    assert!(model.runs().is_empty());
    assert!(model.ended().is_empty());
    assert_eq!(model.error(), None);
}

#[test]
fn a_running_run_keeps_its_last_steps_while_a_read_has_none() {
    let mut model = model();
    let with = |status: Status, place: Place| Runs {
        home: vec![Run {
            status,
            place,
            ..run("1")
        }],
        ended: Vec::new(),
        works: Vec::new(),
    };
    model.read(
        "orda",
        Ok(with(Status::Running, Place::Steps(lines(&["research"])))),
    );

    model.read("orda", Ok(with(Status::Running, Place::Status)));
    assert_eq!(model.runs()[0].place, Place::Steps(lines(&["research"])));

    model.read("orda", Ok(with(Status::Waiting, Place::Status)));
    assert_eq!(model.runs()[0].place, Place::Status);

    // A run that waited and runs again has no steps to keep.
    model.read("orda", Ok(with(Status::Running, Place::Status)));
    assert_eq!(model.runs()[0].place, Place::Status);
}

/// The index of the cursor in the lines of the library of `model`, and the run ID of its line.
fn cursor(model: &Model) -> (usize, &str) {
    let View::Library(library) = model.view() else {
        panic!("the library is not open");
    };
    let lines = library.lines(model.ended());
    let cursor = library.cursor(&lines);

    (cursor, &lines[cursor].id)
}

#[test]
fn a_read_keeps_the_cursor_on_its_run() {
    let mut model = model();
    model.read("orda", Ok(library(&["3", "2", "1"])));
    model.tab();
    model.move_cursor(Move::Down);
    assert_eq!(cursor(&model).1, "2");

    model.read("orda", Ok(library(&["5", "4", "3", "2", "1"])));
    assert_eq!(cursor(&model).0, 3);
    assert_eq!(cursor(&model).1, "2");

    model.read("orda", Ok(library(&["5", "4", "3", "1"])));
    assert_eq!(cursor(&model).0, 0);
}

/// The model with the runs `1` and `2` on home, and an open todo after them.
fn home() -> Model {
    let mut model = model();
    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("2"), run("1")],
            ended: Vec::new(),
            works: Vec::new(),
        }),
    );
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        todos: vec![Todo {
            id: 7,
            text: "Give workflows the todo verbs".to_owned(),
            answer: None,
        }],
        classifier: Classifier::Working,
        parleys: Vec::new(),
        version: VERSION,
        live: 0,
    }));
    model
}

#[test]
fn the_cursor_of_home_stays_on_its_line_and_stops_at_the_ends() {
    let mut model = home();
    assert_eq!(model.home_cursor(), 0);

    model.move_cursor(Move::Up);
    assert_eq!(model.home_cursor(), 0);

    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    assert_eq!(model.home_cursor(), 2);

    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("3"), run("2"), run("1")],
            ended: Vec::new(),
            works: Vec::new(),
        }),
    );
    assert_eq!(model.home_cursor(), 3);

    model.set_host(Host::Absent);
    assert_eq!(model.home_cursor(), 0);
}

#[test]
fn no_host_gives_a_first_line_of_home_on_which_no_key_acts() {
    let mut model = home();
    // A watched tree with no store gives no line of the host.
    assert!(
        model
            .home()
            .iter()
            .all(|line| !matches!(line, HomeLine::Host(_)))
    );

    model.set_host(Host::Absent);
    let line = model.home()[0];
    assert_eq!(line.key(), HomeKey::NoHost);
    assert_eq!(line.mark(), Mark::NeedsYou);
    assert_eq!(line.what(), "host");
    assert_eq!(line.title(), "no host: start an agent with n");
    assert_eq!(model.home_cursor(), 0);

    assert_eq!(model.open(), None);
    assert_eq!(model.answer(), None);
    assert_eq!(model.draft(), None);
    assert_eq!(model.pi(), None);
    for key in [StoreKey::Yes, StoreKey::Drop, StoreKey::Undo] {
        assert_eq!(model.store_key(key), None);
    }
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn enter_opens_the_map_of_a_run_of_home_and_enter_and_o_do_nothing_on_a_todo() {
    let mut model = home();
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);

    assert_eq!(model.open(), None);
    assert_eq!(model.pi(), None);
    assert_eq!(*model.view(), View::Home);

    model.move_cursor(Move::Up);
    assert_eq!(model.pi(), Some(Pick::Run("1".to_owned())));
    assert_eq!(model.open(), Some(Open::Map("1".to_owned())));
    let View::Map(map) = model.view() else {
        panic!("no map");
    };
    assert_eq!(map.origin, Origin::Home);
    assert_eq!(map.state, Read::Reading);

    // A read of another run, or of another project, does not go to the map.
    assert!(!model.opened("orda", "2", Err("no".to_owned())));
    assert!(!model.opened("other", "1", Err("no".to_owned())));
    assert!(model.opened("orda", "1", Err("workflows: no run 1".to_owned())));
    assert_eq!(model.alert(), Some("workflows: no run 1"));
    assert!(!model.opened("orda", "1", Err("again".to_owned())));

    model.back();
    assert_eq!(*model.view(), View::Home);
    assert_eq!(model.home_cursor(), 1);
}

/// The levels of a run of `status` with the steps `steps`, each with no step under it, and `implement` with one agent.
fn steps_tree(status: &str, steps: &[&str]) -> Tree {
    map::tree(&Source {
        id: "2".to_owned(),
        workflow: "ship".to_owned(),
        status: self::status(status),
        steps: lines(steps),
        phases: vec![Phase {
            text: "implement".to_owned(),
            child: None,
            sessions: vec![Session {
                mark: Mark::AtWork,
                took: None,
                leaf: Leaf {
                    conversation: "7".to_owned(),
                    role: "implementer".to_owned(),
                    prompt: None,
                    model: String::new(),
                    answer: None,
                },
            }],
            elapsed: None,
        }],
        items: HashMap::new(),
    })
}

/// The column of the cursor, the boxes and whether the run ended, of the map of `model`, under the agent view or not.
fn map_of(model: &Model) -> (usize, usize, bool) {
    let map = match model.view() {
        View::Map(map) => map,
        View::Agent(view) => match &view.above {
            Above::Map(map) => map,
            Above::Home => panic!("no map"),
        },
        view => panic!("no map: {view:?}"),
    };
    let walk = map.state.ready().unwrap();

    (
        walk.cursor().column,
        walk.tree.level.row.len(),
        walk.tree.ended,
    )
}

#[test]
fn a_map_follows_its_run_once_at_a_time_keeps_its_cursor_and_stops_when_the_run_ended() {
    let mut model = home();
    assert_eq!(model.open(), Some(Open::Map("2".to_owned())));
    // The first read runs: a read of the runs asks no other.
    assert_eq!(model.follow(), None);
    assert!(model.opened(
        "orda",
        "2",
        Ok(steps_tree(
            "running",
            &["✓ research  1m", "✓ plan  2m", "◉ review"]
        ))
    ));
    model.move_cursor(Move::Right);
    model.move_cursor(Move::Right);
    assert_eq!(map_of(&model), (2, 3, false));

    assert_eq!(model.follow(), Some("2".to_owned()));
    assert_eq!(model.follow(), None);
    // A new read that fails keeps the map, with no error.
    assert!(model.opened("orda", "2", Err("locked".to_owned())));
    assert_eq!(model.alert(), None);
    assert_eq!(map_of(&model), (2, 3, false));

    // A smaller tree keeps the cursor on its last box.
    assert_eq!(model.follow(), Some("2".to_owned()));
    assert!(model.opened(
        "orda",
        "2",
        Ok(steps_tree("running", &["✓ research  1m", "◉ implement"]))
    ));
    assert_eq!(map_of(&model), (1, 2, false));
    assert!(!model.opened("orda", "2", Ok(steps_tree("running", &["✓ research  1m"]))));

    // The map under the agent view follows too, and the read of a run that ended is the last.
    assert!(matches!(model.open(), Some(Open::Agent(_))));
    assert_eq!(model.follow(), Some("2".to_owned()));
    assert!(model.opened(
        "orda",
        "2",
        Ok(steps_tree(
            "shipped",
            &["✓ research  1m", "✓ implement  3m"]
        ))
    ));
    assert_eq!(map_of(&model), (1, 2, true));
    assert_eq!(model.follow(), None);
}
