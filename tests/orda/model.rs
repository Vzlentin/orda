use std::collections::HashMap;
use std::path::Path;

use orda::day::Zone;
use orda::host::VERSION;
use orda::model::agent::{Above, Leaf, Pick};
use orda::model::ask::Ask;
use orda::model::board::Slot;
use orda::model::home::News;
use orda::model::log::LogRead;
use orda::model::map::{self, Move, Phase, Session, Source, Tree};
use orda::model::read::Read;
use orda::model::store::StoreKey;
use orda::model::walk::Origin;
use orda::model::{
    self, Ended, HarnessHost, HomeKey, HomeLine, Host, Label, Mark, Model, Open, Place, Run,
    RunResult, Runs, Score, State, Status, Turn, View, Watch,
};

use orda::project::{ItemStage, ItemState, Served, Store, StoreItem};
use orda::watch::Link;

use crate::support::{NOW, fixture, model_screen, status};

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| line.to_string()).collect()
}

/// The status of a `done` run whose result has the status `status`, the exit code `code` and the score `score`.
fn done(status: Option<&str>, code: i64, score: Option<f64>) -> Status {
    Status {
        state: State::Done,
        result: Some(RunResult {
            status: status.map(String::from),
            code,
            score: score.map(Score),
        }),
    }
}

#[test]
fn each_state_has_its_mark() {
    let cases = [
        (State::Running, Mark::AtWork, "◉"),
        (State::Waiting, Mark::NeedsYou, "?"),
        (State::Failed, Mark::Failed, "✗"),
        (State::Aborted, Mark::Failed, "✗"),
        (State::Orphaned, Mark::Failed, "✗"),
        (State::EarlierVersion, Mark::Failed, "✗"),
        (State::LaterVersion, Mark::Failed, "✗"),
        (State::Done, Mark::EndedWell, "✓"),
    ];

    for (state, mark, symbol) in cases {
        let status = status(state);

        assert_eq!(status.as_str(), state.as_str());
        assert_eq!(status.mark(), mark, "{state:?}");
        assert_eq!(status.mark().symbol(), symbol, "{state:?}");
    }
}

#[test]
fn a_done_run_ended_well_when_its_result_exits_0_unless_it_ended_blocked() {
    let rejected = done(Some("rejected"), 1, None);
    assert_eq!(rejected.mark(), Mark::Failed);
    assert_eq!(rejected.as_str(), "rejected");

    let failed = done(Some("failed"), 1, None);
    assert_eq!(failed.mark(), Mark::Failed);
    assert_eq!(failed.as_str(), "failed");

    let judged = done(Some("judged"), 0, None);
    assert_eq!(judged.mark(), Mark::EndedWell);
    assert_eq!(judged.as_str(), "judged");

    let exit = done(None, 2, None);
    assert_eq!(exit.mark(), Mark::Failed);
    assert_eq!(exit.as_str(), "done");
}

#[test]
fn a_done_run_that_ended_blocked_stopped_whatever_its_exit_code() {
    for code in [1, 0] {
        let blocked = done(Some("blocked"), code, None);
        assert_eq!(blocked.mark(), Mark::Stopped, "code {code}");
        assert_eq!(blocked.mark().symbol(), "·", "code {code}");
        assert_eq!(blocked.as_str(), "blocked");
    }
}

#[test]
fn a_waiting_run_with_a_blocked_result_needs_you() {
    let mut blocked = done(Some("blocked"), 1, None);
    blocked.state = State::Waiting;
    assert_eq!(blocked.mark(), Mark::NeedsYou);
}

#[test]
fn the_score_of_a_result_has_two_decimals() {
    assert_eq!(done(None, 0, Some(0.83)).score().as_deref(), Some("0.83"));
    assert_eq!(done(None, 0, Some(1.0)).score().as_deref(), Some("1.00"));
    assert_eq!(done(None, 0, None).score(), None);
    assert_eq!(status(State::Done).score(), None);
}

#[test]
fn a_run_ended_when_it_is_done_failed_or_was_aborted_or_orphaned() {
    for state in [State::Failed, State::Aborted, State::Orphaned, State::Done] {
        assert!(status(state).ended(), "{state:?}");
    }

    for state in [
        State::Running,
        State::Waiting,
        State::EarlierVersion,
        State::LaterVersion,
    ] {
        assert!(!status(state).ended(), "{state:?}");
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
    let shipped = done(Some("shipped"), 0, Some(1.0));
    let steps = lines(&["◉ research"]);
    let waiting = status(State::Waiting);

    assert_eq!(
        model::place(&status(State::Running), None, &steps, false),
        Some(Place::Steps(vec!["research".to_owned()]))
    );
    assert_eq!(
        model::place(&status(State::Running), None, &[], false),
        Some(Place::Status)
    );
    assert_eq!(
        model::place(&waiting, None, &[], false),
        Some(Place::Status)
    );
    let place = model::place(&waiting, Some("question 3 of 4\nHow many?"), &[], false);
    assert_eq!(
        place,
        Some(Place::Question(Ask::new("question 3 of 4\nHow many?")))
    );
    let Some(Place::Question(ask)) = place else {
        panic!("no question");
    };
    assert_eq!(ask.line(), "question 3 of 4");
    assert_eq!(
        model::place(&waiting, Some("\nHow many?"), &[], false),
        Some(Place::Status)
    );
    assert_eq!(
        model::place(&status(State::EarlierVersion), None, &[], false),
        Some(Place::Status)
    );
    assert_eq!(model::place(&shipped, None, &[], false), None);
    assert_eq!(
        model::place(&shipped, None, &[], true),
        Some(Place::NotOnMain(Some("judge 1.00".to_owned())))
    );
    assert_eq!(
        model::place(&status(State::Failed), None, &steps, true),
        Some(Place::NotOnMain(None))
    );
}

fn run(id: &str) -> Run {
    Run {
        id: id.to_owned(),
        workflow: "ship".to_owned(),
        title: "Add it".to_owned(),
        status: status(State::Running),
        place: Place::Steps(vec!["research".to_owned()]),
        started: None,
        labels: Vec::new(),
        branch: None,
    }
}

fn ended(id: &str) -> Ended {
    Ended {
        id: id.to_owned(),
        when: None,
        workflow: "ship".to_owned(),
        title: "Add it".to_owned(),
        status: done(Some("shipped"), 0, None),
        folder: None,
        labels: Vec::new(),
    }
}

/// The runs of a read: home has the run `id`, and the library has it too.
fn read(id: &str) -> Runs {
    Runs {
        home: vec![run(id)],
        ended: vec![ended(id)],
    }
}

/// The runs of a read with only the runs that ended `ids`.
fn library(ids: &[&str]) -> Runs {
    Runs {
        home: Vec::new(),
        ended: ids.iter().map(|id| ended(id)).collect(),
    }
}

/// The model of the projects `orda` and `other`, on `orda`.
fn model() -> Model {
    let projects = ["orda", "other"].map(|name| HarnessHost {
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
    };
    model.read(
        "orda",
        Ok(with(
            status(State::Running),
            Place::Steps(lines(&["research"])),
        )),
    );

    model.read("orda", Ok(with(status(State::Running), Place::Status)));
    assert_eq!(model.runs()[0].place, Place::Steps(lines(&["research"])));

    model.read("orda", Ok(with(status(State::Waiting), Place::Status)));
    assert_eq!(model.runs()[0].place, Place::Status);

    // A run that waited and runs again has no steps to keep.
    model.read("orda", Ok(with(status(State::Running), Place::Status)));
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
    model.tab(Turn::Next);
    model.move_cursor(Move::Down);
    assert_eq!(cursor(&model).1, "2");

    model.read("orda", Ok(library(&["5", "4", "3", "2", "1"])));
    assert_eq!(cursor(&model).0, 3);
    assert_eq!(cursor(&model).1, "2");

    model.read("orda", Ok(library(&["5", "4", "3", "1"])));
    assert_eq!(cursor(&model).0, 0);
}

/// The model with the runs `1` and `2` on home, and an open work item in the inbox, which has no line of home.
fn home() -> Model {
    let mut model = model();
    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("2"), run("1")],
            ended: Vec::new(),
        }),
    );
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        children: Vec::new(),
        version: VERSION,
        live: 0,
        sessions: Vec::new(),
    }));
    model.set_store(Link::Watched(Served::Store(Store {
        items: vec![StoreItem {
            id: 7,
            title: "Give workflows the todo verbs".to_owned(),
            text: None,
            state: ItemState::Open,
            edges: vec![],
            at: 1,
            stage: ItemStage::Inbox,
            needs_you: false,
        }],
        ..Store::default()
    })));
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
    assert_eq!(model.home_cursor(), 1);

    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("3"), run("2"), run("1")],
            ended: Vec::new(),
        }),
    );
    assert_eq!(model.home_cursor(), 2);

    // The line of the start of the host comes above the run, and the cursor stays on it.
    model.set_host(Host::Absent);
    assert_eq!(model.home_cursor(), 3);

    // With its line gone, the cursor is on the first line that can be selected, below the line of the start of the host.
    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("3"), run("2")],
            ended: Vec::new(),
        }),
    );
    assert_eq!(model.home_cursor(), 1);

    // `↑` does not move it onto the line of the start of the host.
    model.move_cursor(Move::Up);
    assert_eq!(model.home_cursor(), 1);
    model.move_cursor(Move::Down);
    assert_eq!(model.home_cursor(), 2);
}

#[test]
fn the_cursor_of_home_starts_below_the_line_of_the_host_start_and_stays_there() {
    let mut model = model();
    model.set_host(Host::Absent);
    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("1")],
            ended: Vec::new(),
        }),
    );
    assert_eq!(model.home()[0].key(), HomeKey::HostStart);
    assert_eq!(model.home_cursor(), 1);

    model.move_cursor(Move::Up);
    assert_eq!(model.home_cursor(), 1);
    assert_eq!(model.pi(), Some(Pick::Run("1".to_owned())));
}

#[test]
fn the_start_of_the_host_gives_a_first_line_of_home_on_which_no_key_acts() {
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
    assert_eq!(line.key(), HomeKey::HostStart);
    assert_eq!(line.mark(), Mark::AtWork);
    assert_eq!(line.what(), "host");
    assert_eq!(line.title(), "starting host…");
    // The cursor stays on its run below the new line, and `↑` does not move it onto the new line.
    assert_eq!(model.home_cursor(), 1);
    model.move_cursor(Move::Up);
    assert_eq!(model.home_cursor(), 1);

    // A start that failed gives a line that needs you, with its error, in the same place.
    model.set_host(Host::Unstarted("no harness".to_owned()));
    let line = model.home()[0];
    assert_eq!(line.key(), HomeKey::HostFailed);
    assert_eq!(line.mark(), Mark::NeedsYou);
    assert_eq!(line.what(), "host");
    assert_eq!(line.title(), "host did not start: no harness");
    // The cursor stays on its run below the new line, and `↑` does not move it onto the new line.
    assert_eq!(model.home_cursor(), 1);
    model.move_cursor(Move::Up);
    assert_eq!(model.home_cursor(), 1);

    // With only the line of the start of the host, the cursor is on it, and no key acts.
    let mut model = self::model();
    model.set_host(Host::Absent);
    assert_eq!(model.home().len(), 1);
    assert_eq!(model.home()[0].key(), HomeKey::HostStart);
    assert_eq!(model.home_cursor(), 0);
    model.move_cursor(Move::Down);
    assert_eq!(model.home_cursor(), 0);

    assert_eq!(model.open(), None);
    assert_eq!(model.answer(), None);
    assert_eq!(model.draft(), None);
    assert_eq!(model.pi(), None);
    for key in [
        StoreKey::Yes,
        StoreKey::Done,
        StoreKey::Drop,
        StoreKey::Undo,
    ] {
        assert_eq!(model.store_key(key), None);
    }
    assert_eq!(*model.view(), View::Home);
}

#[test]
fn enter_opens_the_map_of_a_run_of_home() {
    let mut model = home();
    model.move_cursor(Move::Down);

    assert_eq!(model.pi(), Some(Pick::Run("1".to_owned())));
    assert_eq!(model.open(), Some(Open::Map("1".to_owned())));
    let View::Map(map) = model.view() else {
        panic!("no map");
    };
    assert_eq!(map.origin, Origin::Home);
    assert_eq!(map.walk.state, Read::Reading);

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
fn steps_tree(status: Status, steps: &[&str]) -> Tree {
    map::tree(&Source {
        step_names: Vec::new(),
        id: "2".to_owned(),
        workflow: "ship".to_owned(),
        status,
        steps: lines(steps),
        runs: 0,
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
        report: Vec::new(),
        items: HashMap::new(),
        error: None,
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
    let walk = map.walk.state.ready().unwrap();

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
            self::status(State::Running),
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
        Ok(steps_tree(
            status(State::Running),
            &["✓ research  1m", "◉ implement"]
        ))
    ));
    assert_eq!(map_of(&model), (1, 2, false));
    assert!(!model.opened(
        "orda",
        "2",
        Ok(steps_tree(status(State::Running), &["✓ research  1m"]))
    ));

    // The map under the agent view follows too, and the read of a run that ended is the last.
    assert!(matches!(model.open(), Some(Open::Agent(_))));
    assert_eq!(model.follow(), Some("2".to_owned()));
    assert!(model.opened(
        "orda",
        "2",
        Ok(steps_tree(
            done(Some("shipped"), 0, None),
            &["✓ research  1m", "✓ implement  3m"]
        ))
    ));
    assert_eq!(map_of(&model), (1, 2, true));
    assert_eq!(model.follow(), None);
}

#[test]
fn the_log_of_a_step_reads_again_after_its_reply_came_while_a_call_showed() {
    let mut model = home();
    assert_eq!(model.open(), Some(Open::Map("2".to_owned())));
    assert!(model.opened(
        "orda",
        "2",
        Ok(map::tree(&Source {
            id: "2".to_owned(),
            workflow: "ship".to_owned(),
            status: status(State::Running),
            steps: lines(&["✓ plan  1m", "◉ review"]),
            step_names: vec![Some("s1".to_owned()), Some("s2".to_owned())],
            runs: 0,
            phases: Vec::new(),
            report: Vec::new(),
            items: HashMap::new(),
            error: None,
        }))
    ));
    let step = LogRead {
        run: "2".to_owned(),
        name: "s1".to_owned(),
    };
    let call = LogRead {
        run: "2".to_owned(),
        name: "0123456789abcdef.1".to_owned(),
    };
    assert_eq!(model.open_log(), Some(Open::Log(step.clone())));
    assert!(model.logged("orda", &step, Ok(lines(&["plan  0123456789abcdef.1"]))));

    // The step log reads again, and its call opens before the reply comes.
    assert_eq!(model.reread_log(), Some(step.clone()));
    assert_eq!(model.open(), Some(Open::Log(call.clone())));
    assert!(model.logged(
        "orda",
        &step,
        Ok(lines(&["plan  0123456789abcdef.1", "more"]))
    ));
    assert!(model.logged("orda", &call, Ok(lines(&["call"]))));

    model.back();
    let View::Log(view) = model.view() else {
        panic!("no log view: {:?}", model.view());
    };
    assert_eq!(view.step.lines.state.ready().map(Vec::len), Some(2));
    assert_eq!(model.reread_log(), Some(step));
}

/// The recorded store of `stages` with the open items `done` moved to the done items, in the state `done`. With no
/// item, it is the recorded store with no change.
fn staged_store(done: &[u64]) -> Store {
    let line: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(fixture("stages/watch-project.jsonl")).unwrap(),
    )
    .unwrap();
    let mut store: Store = serde_json::from_value(line["value"].clone()).unwrap();
    let (gone, open): (Vec<StoreItem>, Vec<StoreItem>) = store
        .items
        .into_iter()
        .partition(|item| done.contains(&item.id));
    store.items = open;
    store.done = gone
        .into_iter()
        .map(|item| StoreItem {
            state: ItemState::Done,
            ..item
        })
        .collect();
    store
}

/// The model on the project `orda` with the recorded store of `stages`, a watched tree with no agent, and a read of the
/// runs with no run. Its open work items are 1 in the inbox, 2 ready and waiting for you, 3 shaping and 4 building.
fn staged_model() -> Model {
    let mut model = model();
    model.set_store(Link::Watched(Served::Store(staged_store(&[]))));
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        children: Vec::new(),
        version: VERSION,
        live: 0,
        sessions: Vec::new(),
    }));
    model.read(
        "orda",
        Ok(Runs {
            home: Vec::new(),
            ended: Vec::new(),
        }),
    );
    model
}

#[test]
fn home_has_no_line_for_a_work_item_or_a_contract() {
    let model = staged_model();
    let keys: Vec<HomeKey> = model.home().iter().map(|line| line.key()).collect();

    // The open parley `rename-the-stages` has no envoy. The contract `export-the-board` and the items have no line.
    assert_eq!(keys, [HomeKey::Parley("rename-the-stages".to_owned())]);
    // The key line has `b board` after `n new`, and `x drop` on the open parley.
    assert_eq!(
        model_screen(&model, 100, 6)[5].trim_end(),
        " enter open · n new · b board · K knowledge · t answer · x drop · tab library · q quit"
    );
}

#[test]
fn an_inbox_card_whose_run_waits_to_land_shows_not_on_main() {
    let mut model = staged_model();
    let run = Run {
        place: Place::NotOnMain(None),
        labels: vec![Label::Item(1)],
        ..run("5")
    };
    model.read(
        "orda",
        Ok(Runs {
            home: vec![run],
            ended: Vec::new(),
        }),
    );
    assert!(model.toggle_board());

    let columns = model.board_columns();
    let slots: Vec<(u64, Option<Slot>)> = columns
        .iter()
        .flat_map(|column| column.cards.iter().map(|card| (card.item.id, card.slot)))
        .collect();
    // Item 2, ready, needs you and has no run. Item 4 is building with no khan and no run of home.
    assert_eq!(
        slots,
        [(1, Some(Slot::NotOnMain)), (3, None), (2, None), (4, None)]
    );
    assert_eq!(
        model_screen(&model, 40, 14)[3],
        "   1  Show the items in Or…  not on main"
    );
}

/// The places of the runs of home of `model`, by run ID.
fn places(model: &Model) -> Vec<(String, Place)> {
    model
        .runs()
        .iter()
        .map(|run| (run.id.clone(), run.place.clone()))
        .collect()
}

#[test]
fn a_run_at_not_on_main_whose_work_item_is_done_is_at_item_done_and_has_no_land() {
    let mut model = staged_model();
    let landing = |id: &str, labels: Vec<Label>| Run {
        status: status(State::Done),
        place: Place::NotOnMain(None),
        labels,
        branch: Some(format!("ship/{id}")),
        ..run(id)
    };
    model.read(
        "orda",
        Ok(Runs {
            home: vec![
                landing("5", vec![Label::Item(1)]),
                landing("6", vec![Label::Item(99)]),
                landing("7", Vec::new()),
                landing("8", vec![Label::Parley("export-the-board".to_owned())]),
            ],
            ended: Vec::new(),
        }),
    );
    let not_on_main = |id: &str| (id.to_owned(), Place::NotOnMain(None));
    let item_done = |id: &str| (id.to_owned(), Place::ItemDone(None));
    assert_eq!(
        places(&model),
        [
            not_on_main("5"),
            not_on_main("6"),
            not_on_main("7"),
            not_on_main("8")
        ]
    );

    // Item 1 is done, and item 2, which the contract `export-the-board` shapes, is done.
    model.set_store(Link::Watched(Served::Store(staged_store(&[1, 2]))));
    assert_eq!(
        places(&model),
        [
            item_done("5"),
            not_on_main("6"),
            not_on_main("7"),
            item_done("8")
        ]
    );
    while !matches!(
        model.home().get(model.home_cursor()),
        Some(HomeLine::Run(run)) if run.id == "5"
    ) {
        model.move_cursor(Move::Down);
    }
    assert_eq!(model.landable(), None);

    // A later store with no done item, as after a new watch, keeps what Orda knows.
    let mut later = staged_store(&[1, 2]);
    later.done.clear();
    model.set_store(Link::Watched(Served::Store(later)));
    assert_eq!(places(&model)[0], item_done("5"));
    assert_eq!(places(&model)[3], item_done("8"));

    // Item 1 open again puts its run back at not on main.
    model.set_store(Link::Watched(Served::Store(staged_store(&[2]))));
    assert_eq!(places(&model)[0], not_on_main("5"));
    assert_eq!(places(&model)[3], item_done("8"));
}

/// The slots of the cards of the board of `staged_model`, with the runs of home `home`, as their words.
fn board_slots(home: Vec<Run>) -> Vec<(u64, Option<String>)> {
    let mut model = staged_model();
    model.read(
        "orda",
        Ok(Runs {
            home,
            ended: Vec::new(),
        }),
    );
    assert!(model.toggle_board());

    model
        .board_columns()
        .iter()
        .flat_map(|column| column.cards.iter())
        .map(|card| (card.item.id, card.slot.map(|slot| slot.text().to_owned())))
        .collect()
}

#[test]
fn a_run_at_work_that_serves_an_item_hides_not_on_main() {
    let serving = |id: &str, place: Place| Run {
        place,
        labels: vec![Label::Item(1)],
        ..run(id)
    };

    let slots = board_slots(vec![
        serving("5", Place::NotOnMain(None)),
        serving("6", Place::Steps(vec!["research".to_owned()])),
    ]);

    assert_eq!(slots[0], (1, None));
}

#[test]
fn a_run_that_serves_the_parley_that_shapes_an_item_puts_it_not_on_main() {
    let landing = Run {
        place: Place::NotOnMain(None),
        labels: vec![Label::Parley("export-the-board".to_owned())],
        ..run("5")
    };

    let slots = board_slots(vec![landing]);

    // Item 2, ready, is shaped by the contract `export-the-board`. Item 1 has no run.
    assert_eq!(
        slots,
        [
            (1, None),
            (3, None),
            (2, Some("not on main".to_owned())),
            (4, None)
        ]
    );
}

/// The store of `home` with the open asks `ids` with no parley.
fn store_with_asks(ids: &[u64]) -> Link<Served> {
    let asks = ids
        .iter()
        .map(|id| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": format!("Ask {id}?"),
                "asker": "31",
                "state": "open",
                "at": 1,
                "by": "orda",
            }))
            .unwrap()
        })
        .collect();

    Link::Watched(Served::Store(Store {
        asks,
        ..Store::default()
    }))
}

#[test]
fn the_asks_of_the_first_store_give_no_notice() {
    let mut model = model();
    model.read(
        "orda",
        Ok(Runs {
            home: vec![run("2"), run("1")],
            ended: Vec::new(),
        }),
    );
    model.set_host(Host::Watched(Watch {
        agents: Vec::new(),
        children: Vec::new(),
        version: VERSION,
        live: 0,
        sessions: Vec::new(),
    }));
    model.move_cursor(Move::Down);
    model.set_store(store_with_asks(&[5]));

    assert_eq!(model.news(), News::default());
}

#[test]
fn a_new_ask_above_the_cursor_of_home_counts_until_the_cursor_reaches_it() {
    let mut model = home();
    model.move_cursor(Move::Down);
    let cursor = model.home()[model.home_cursor()].key();
    assert_eq!(cursor, HomeKey::Run("1".to_owned()));

    model.set_store(store_with_asks(&[5]));
    assert_eq!(model.news(), News { above: 1, below: 0 });
    assert_eq!(model.home()[model.home_cursor()].key(), cursor);

    model.set_store(store_with_asks(&[5, 6]));
    assert_eq!(model.news(), News { above: 2, below: 0 });

    model.move_cursor(Move::Up);
    model.move_cursor(Move::Up);
    assert_eq!(model.news(), News { above: 1, below: 0 });
    model.move_cursor(Move::Up);
    assert_eq!(model.news(), News::default());

    // The notice stays gone when the cursor goes back down.
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    model.move_cursor(Move::Down);
    assert_eq!(model.news(), News::default());
}

#[test]
fn a_new_ask_that_goes_before_the_cursor_reaches_it_clears_the_notice() {
    let mut model = home();
    model.move_cursor(Move::Down);
    model.set_store(store_with_asks(&[5]));
    assert_eq!(model.news(), News { above: 1, below: 0 });

    model.set_store(store_with_asks(&[]));
    assert_eq!(model.news(), News::default());

    // An ask that comes back is new again.
    model.set_store(store_with_asks(&[5]));
    assert_eq!(model.news(), News { above: 1, below: 0 });
}

#[test]
fn a_new_ask_below_the_cursor_of_home_counts_below() {
    let mut model = home();
    model.move_cursor(Move::Down);
    model.set_store(store_with_asks(&[5]));
    model.move_cursor(Move::Up);
    model.move_cursor(Move::Up);
    assert_eq!(model.home()[model.home_cursor()].key(), HomeKey::Ask(5));
    assert_eq!(model.news(), News::default());

    model.set_store(store_with_asks(&[5, 6]));
    assert_eq!(model.home()[model.home_cursor()].key(), HomeKey::Ask(5));
    assert_eq!(model.news(), News { above: 0, below: 1 });
}
