//! The map of a run: the levels of its steps as boxes in rows, with the tries and the rounds of each step, and the
//! workflows of a chain that ended that it did not start, and the rule that opens a map one level down while its level
//! has one box. The walk down and up the levels is in `walk`.

use std::collections::{BTreeMap, HashMap};

use super::agent::Leaf;
use super::chain;
use super::{Mark, State, Status};

/// A duration, in whole seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Took(pub u64);

impl Took {
    /// The duration of a step line: `[Nh][Nm][Ns]` in this order, not empty, such as `12s`, `3m05s` or `1h02m`.
    pub fn parse(text: &str) -> Option<Took> {
        let mut rest = text;
        let mut seconds = 0;

        for (unit, scale) in [('h', 3_600), ('m', 60), ('s', 1)] {
            let digits = rest.bytes().take_while(u8::is_ascii_digit).count();

            if digits > 0 && rest[digits..].starts_with(unit) {
                seconds += rest[..digits].parse::<u64>().ok()? * scale;
                rest = &rest[digits + 1..];
            }
        }

        (!text.is_empty() && rest.is_empty()).then_some(Took(seconds))
    }

    /// The long form: `59s`, `5m 24s`, or from 1 h the minutes rounded half up, `2h 14m`.
    pub fn long(self) -> String {
        let Took(seconds) = self;

        match seconds {
            0..60 => format!("{seconds}s"),
            60..3_600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
            _ => {
                let minutes = (seconds + 30) / 60;
                format!("{}h {:02}m", minutes / 60, minutes % 60)
            }
        }
    }

    /// The short form of a try: `59s`, the minutes rounded half up, such as `30m`, or from 1 h the long form.
    pub fn short(self) -> String {
        let Took(seconds) = self;

        match seconds {
            0..60 => format!("{seconds}s"),
            60..3_600 => format!("{}m", (seconds + 30) / 60),
            _ => self.long(),
        }
    }
}

/// The lines added and deleted by a step, and the files it changed, from its log line `+<added> -<deleted> in <n>
/// file(s)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diff {
    pub added: u64,
    pub deleted: u64,
    pub files: u64,
}

impl Diff {
    fn parse(line: &str) -> Option<Diff> {
        let mut words = line.split(' ');
        let added = words.next()?.strip_prefix('+')?.parse().ok()?;
        let deleted = words.next()?.strip_prefix('-')?.parse().ok()?;
        let files = words
            .next()
            .filter(|word| *word == "in")
            .and(words.next())?
            .parse()
            .ok()?;
        let unit = words.next()?;

        (matches!(unit, "file" | "files") && words.next().is_none()).then_some(Diff {
            added,
            deleted,
            files,
        })
    }

    /// `+<added> −<deleted>`, with the minus sign U+2212.
    pub fn text(self) -> String {
        format!("+{} \u{2212}{}", self.added, self.deleted)
    }

    /// `+<added> −<deleted> in <n> files`, or `in 1 file`.
    pub fn long(self) -> String {
        let unit = if self.files == 1 { "file" } else { "files" };
        format!("{} in {} {unit}", self.text(), self.files)
    }
}

/// What the map of a run reads: its show, with the phases of its agents and the items of its runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: String,
    pub workflow: String,
    pub status: Status,
    /// The step and log lines of the progress of the run.
    pub steps: Vec<String>,
    /// The name of the log of each line of `steps`, none for a log line. It pairs with `steps`, or is empty when the
    /// show gives no names.
    pub step_names: Vec<Option<String>>,
    /// The count of the `run` calls of the run itself, not of its child runs.
    pub runs: usize,
    /// The phases of the agents of the run and of its child runs, in order.
    pub phases: Vec<Phase>,
    /// The texts of the todos that each run set to `doing`, in order, by run ID: the work items of its item steps.
    pub items: HashMap<String, Vec<String>>,
    /// The lines of the report of the run, when it has one.
    pub report: Vec<String>,
    /// The error of a run that failed.
    pub error: Option<String>,
}

/// A phase of the tree of the agents: the whole text of its step, the child run that it started first, if any, and the
/// sessions of its step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phase {
    pub text: String,
    pub child: Option<Child>,
    /// The agents of the phase, and of the child runs under it, that are not summarizers, in order.
    pub sessions: Vec<Session>,
    /// The time from the first start of its agents to the read, when it has an agent.
    pub elapsed: Option<Took>,
}

/// An agent of a step, with its mark and how long it took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub mark: Mark,
    pub took: Option<Took>,
    pub leaf: Leaf,
}

/// A child run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Child {
    pub workflow: String,
    pub run: String,
}

/// The levels of a run, from the root level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub level: Level,
    /// The outcome of the run: the mark of its status, the judge score of its result, how long it took and its last
    /// commit.
    pub outcome: Outcome,
    /// Whether the run ended, so that its map is not read again.
    pub ended: bool,
    /// When `R` resumes the run, from its state.
    pub resume: Resume,
    /// The status word of the run: the status of its result, else its state.
    pub word: String,
    /// The lines of the report of a run that ended with a result whose exit code is not 0, else none.
    pub report: Vec<String>,
    /// The workflows of a chain that ended that it did not start, in order, from its plan line, else none.
    pub unstarted: Vec<String>,
    /// The error of a run that failed.
    pub error: Option<String>,
}

/// Why `R` does not resume a run of another version.
const ANOTHER_VERSION: &str = "R does not resume a run of another version";
/// Why `R` does not resume a waiting run.
const WAITING: &str = "R does not resume a waiting run: answer it with t";
/// Why `R` does not resume a done run.
const DONE: &str = "R does not resume a done run";
/// Why `R` does not resume a running run while the watch of the tree runs.
const HOSTED: &str = "R does not resume a run that its host runs";

/// When `R` resumes a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resume {
    /// Never, for the reason that the key line shows after an `R` that waited for the read: `workflows resume`
    /// refuses a run of another version, a waiting run takes its answer with `t`, and `workflows resume` only prints
    /// the result of a done run.
    Never(&'static str),
    /// Only while the watch of the tree does not run: a running run goes on by itself while its host runs, and
    /// `workflows resume` starts the host of a run whose host ended.
    NoHost,
    /// Always: `workflows resume` starts a failed, aborted or orphaned run again.
    Always,
}

impl Resume {
    /// Why `R` does not resume a run that resumes as this says, `hosted` when the watch of the tree runs, else none.
    pub fn refusal(self, hosted: bool) -> Option<&'static str> {
        match self {
            Resume::Never(why) => Some(why),
            Resume::NoHost if hosted => Some(HOSTED),
            Resume::NoHost | Resume::Always => None,
        }
    }
}

/// One level of a run: the boxes of its main row, the rows of its higher rounds, and the workflow that ran it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Level {
    /// The steps in no round, and the steps of the lowest round.
    pub row: Vec<Stage>,
    /// The rows of the higher rounds, in order.
    pub rounds: Vec<Round>,
    /// The index in `row` of the first box of the lowest round, else 0.
    pub anchor: usize,
    /// The workflow of the run of the level, when it is known.
    pub workflow: Option<String>,
}

impl Level {
    /// The boxes of the row `row`: the main row at 0, then the rows of the rounds.
    pub fn stages(&self, row: usize) -> &[Stage] {
        match row {
            0 => &self.row,
            _ => self
                .rounds
                .get(row - 1)
                .map_or(&[][..], |round| &round.stages),
        }
    }
}

/// The row of a higher round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub number: u32,
    pub stages: Vec<Stage>,
}

/// A box: the steps of one key in a row, one try for each.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub key: String,
    pub label: String,
    /// The work item of an item step.
    pub title: Option<String>,
    /// It has at least one try: `level()` makes each box from a step, as one try.
    pub tries: Vec<Try>,
}

impl Stage {
    /// Whether the box shows its tries: it has more than one, or a try with a level under it.
    pub fn shows_tries(&self) -> bool {
        self.tries.len() > 1
            || self
                .tries
                .iter()
                .any(|attempt| matches!(attempt.below, Some(Below::Level(_))))
    }

    /// Its last try.
    fn last(&self) -> &Try {
        &self.tries[self.tries.len() - 1]
    }

    /// The name of the log of the step of its last try, when the show names it.
    pub fn step(&self) -> Option<&str> {
        self.last().step.as_deref()
    }

    /// The mark of its last try.
    pub fn mark(&self) -> Mark {
        self.last().mark
    }

    /// The facts of a box that shows no tries, from its last try: the verdict, else the judge score, else the long
    /// duration, then the diff. A box at work has its time since its start first.
    pub fn facts(&self) -> Vec<String> {
        if self.shows_tries() {
            return Vec::new();
        }
        let last = self.last();
        let first = match last.mark {
            Mark::AtWork => last.took.map(Took::long),
            _ => last
                .verdict
                .clone()
                .or_else(|| last.score.clone())
                .or_else(|| last.took.map(Took::long)),
        };

        first.into_iter().chain(last.diff.map(Diff::text)).collect()
    }
}

/// One run of a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Try {
    pub mark: Mark,
    pub took: Option<Took>,
    /// `SHIP` or `FIX`, from its own log lines.
    pub verdict: Option<String>,
    /// The judge score of its own log lines, such as `1.00`.
    pub score: Option<String>,
    pub diff: Option<Diff>,
    /// The last judge score of the lines of the step and its subtree.
    pub last_score: Option<String>,
    /// The last commit of the lines of the step and its subtree.
    pub head: Option<String>,
    /// What is under it: the level of its steps or of its sessions, or its one agent.
    pub below: Option<Below>,
    /// The name of the log of its step, such as `s3` or `<child>/s1`, when the show names it.
    pub step: Option<String>,
}

/// What is under a try.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Below {
    /// The level of the steps under its step, or of the sessions of its step when it has more than one.
    Level(Level),
    /// The one session of its step.
    Agent(Box<Leaf>),
}

impl Try {
    /// The facts of a try line: its last judge score and its short duration.
    pub fn facts(&self) -> Vec<String> {
        self.last_score
            .clone()
            .into_iter()
            .chain(self.took.map(Took::short))
            .collect()
    }

    pub(super) fn outcome(&self) -> Outcome {
        Outcome {
            mark: self.mark,
            score: self.last_score.clone(),
            took: self.took,
            head: self.head.clone(),
        }
    }
}

/// The right part of the top line of a level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub mark: Mark,
    pub score: Option<String>,
    pub took: Option<Took>,
    pub head: Option<String>,
}

/// A line of the progress of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Step(Step),
    Log(String),
}

/// A step line, with the lines under it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    mark: Mark,
    text: String,
    took: Option<Took>,
    /// The name of its log, from the name of its line in `names`.
    name: Option<String>,
    lines: Vec<Line>,
}

/// The lines of `steps` from `at` that are at `indent` or deeper, as a tree, each step with its name in `names`, the
/// names of the lines of `steps`. A log line at indent k belongs to the step above it at indent k - 1.
fn parse(steps: &[String], names: &[Option<String>], at: &mut usize, indent: usize) -> Vec<Line> {
    let mut lines = Vec::new();

    while let Some(line) = steps.get(*at) {
        let rest = line.trim_start_matches(' ');
        let depth = (line.len() - rest.len()) / 2;

        if depth < indent {
            break;
        }
        let name = names.get(*at).cloned().flatten();
        *at += 1;

        let step = rest.split_once(' ').and_then(|(symbol, text)| {
            let mark = Mark::from_symbol(symbol)?;
            let (text, took) = match text.rsplit_once("  ") {
                Some((text, took)) if Took::parse(took).is_some() => (text, Took::parse(took)),
                _ => (text, None),
            };
            Some((mark, text.to_owned(), took))
        });

        lines.push(match step {
            Some((mark, text, took)) => Line::Step(Step {
                mark,
                text,
                took,
                name,
                lines: parse(steps, names, at, depth + 1),
            }),
            None => Line::Log(rest.to_owned()),
        });
    }

    lines
}

/// The log lines of `lines` and of the steps under them, in line order.
fn logs(lines: &[Line]) -> Vec<&str> {
    let mut all = Vec::new();

    for line in lines {
        match line {
            Line::Log(log) => all.push(log.as_str()),
            Line::Step(step) => all.extend(logs(&step.lines)),
        }
    }

    all
}

/// The score of a log line `judge <d>.<d>`, such as `1.00`.
fn score(line: &str) -> Option<String> {
    let number = line.strip_prefix("judge ")?;
    let (whole, fraction) = number.split_once('.')?;
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());

    (digits(whole) && digits(fraction)).then(|| number.to_owned())
}

/// The commit of a log line `commit <sha> <subject>`.
fn commit(line: &str) -> Option<String> {
    let sha = line.strip_prefix("commit ")?.split(' ').next()?;
    (!sha.is_empty()).then(|| sha.to_owned())
}

/// The last judge score of `logs`.
fn last_score(logs: &[&str]) -> Option<String> {
    logs.iter().rev().find_map(|line| score(line))
}

/// The last commit of `logs`.
fn head(logs: &[&str]) -> Option<String> {
    logs.iter().rev().find_map(|line| commit(line))
}

/// The phases, paired with the steps in the order of a walk of the steps.
struct Pairing<'a> {
    phases: &'a [Phase],
    next: usize,
}

impl<'a> Pairing<'a> {
    /// The next phase with the text `text`. The phases before it stay unpaired.
    fn phase(&mut self, text: &str) -> Option<&'a Phase> {
        let offset = self.phases[self.next..]
            .iter()
            .position(|phase| phase.text == text)?;
        let phase = &self.phases[self.next + offset];
        self.next += offset + 1;

        Some(phase)
    }
}

/// What is under a step with no steps under it, from its sessions: the agent of its one session, or the level of its
/// sessions, each a box of one try with the diff `diff` of the step. A step with no session has nothing under it.
fn sessions(sessions: &[Session], diff: Option<Diff>) -> Option<Below> {
    match sessions {
        [] => None,
        [session] => Some(Below::Agent(Box::new(session.leaf.clone()))),
        _ => Some(Below::Level(Level {
            row: sessions
                .iter()
                .map(|session| Stage {
                    key: format!("conversation {}", session.leaf.conversation),
                    label: session.leaf.role.clone(),
                    title: None,
                    tries: vec![Try {
                        mark: session.mark,
                        took: session.took,
                        verdict: None,
                        score: None,
                        diff,
                        last_score: None,
                        head: None,
                        below: Some(Below::Agent(Box::new(session.leaf.clone()))),
                        step: None,
                    }],
                })
                .collect(),
            rounds: Vec::new(),
            anchor: 0,
            workflow: None,
        })),
    }
}

/// What a step text names.
enum Name<'a> {
    /// `item k/n: subject`.
    Item { k: u32, subject: &'a str },
    /// `round r/n: label`, in the row of round `number`.
    Round {
        text: &'a str,
        number: u32,
        label: &'a str,
    },
    /// Another step.
    Step(&'a str),
}

impl<'a> Name<'a> {
    /// What the step text `text` names.
    fn of(text: &'a str) -> Name<'a> {
        let counted = |prefix: &str| -> Option<(u32, Option<&'a str>)> {
            let rest = text.strip_prefix(prefix)?;
            let (count, subject) = match rest.split_once(": ") {
                Some((count, subject)) => (count, Some(subject)),
                None => (rest, None),
            };
            let (k, n) = count.split_once('/')?;
            n.parse::<u32>().ok()?;
            Some((k.parse().ok()?, subject))
        };

        if let Some((k, subject)) = counted("item ") {
            return Name::Item {
                k,
                subject: subject.unwrap_or_default(),
            };
        }

        if let Some((number, Some(label))) = counted("round ") {
            return Name::Round {
                text,
                number,
                label,
            };
        }

        Name::Step(text)
    }

    /// The key of its box: `item k` for an item, else the step text.
    fn key(&self) -> String {
        match self {
            Name::Item { k, .. } => format!("item {k}"),
            Name::Round { text, .. } | Name::Step(text) => (*text).to_owned(),
        }
    }

    /// The label of its box: `item k` for an item, the label of a round, else the step text.
    fn label(&self) -> String {
        match self {
            Name::Item { k, .. } => format!("item {k}"),
            Name::Round { label, .. } => (*label).to_owned(),
            Name::Step(text) => (*text).to_owned(),
        }
    }
}

/// Adds the tries of `stage` to the box of its key in `stages`, or adds it at the end, and gives the index of the box.
fn add(stages: &mut Vec<Stage>, stage: Stage) -> usize {
    match stages.iter().position(|other| other.key == stage.key) {
        Some(index) => {
            stages[index].tries.extend(stage.tries);
            index
        }
        None => {
            stages.push(stage);
            stages.len() - 1
        }
    }
}

/// The level of the steps of `lines`, of the run `run` of `workflow`, with the work items of its item steps from
/// `items`.
fn level(
    lines: &[Line],
    workflow: Option<String>,
    run: Option<&str>,
    pairing: &mut Pairing,
    items: &HashMap<String, Vec<String>>,
) -> Level {
    let titles = run.and_then(|run| items.get(run));
    // Each step as a box of one try, with its round.
    let mut placed: Vec<(Option<u32>, Stage)> = Vec::new();
    let mut item = 0;

    for line in lines {
        let Line::Step(step) = line else { continue };
        let phase = pairing.phase(&step.text);
        let name = Name::of(&step.text);
        let (round, subject) = match name {
            Name::Item { subject, .. } => (None, Some(subject)),
            Name::Round { number, .. } => (Some(number), None),
            Name::Step(_) => (None, None),
        };
        let title = subject.map(|subject| {
            let title = titles
                .and_then(|titles| titles.get(item))
                .cloned()
                .unwrap_or_else(|| subject.to_owned());
            item += 1;
            title
        });
        let own: Vec<&str> = step
            .lines
            .iter()
            .filter_map(|line| match line {
                Line::Log(log) => Some(log.as_str()),
                Line::Step(_) => None,
            })
            .collect();
        let logs = logs(&step.lines);
        let (last_score, head) = (last_score(&logs), head(&logs));
        let diff = own.iter().find_map(|line| Diff::parse(line));
        let has_steps = step.lines.iter().any(|line| matches!(line, Line::Step(_)));
        let below = if has_steps {
            let (workflow, run) = phase
                .and_then(|phase| phase.child.clone())
                .map(|child| (Some(child.workflow), Some(child.run)))
                .unwrap_or_default();
            Some(Below::Level(level(
                &step.lines,
                workflow,
                run.as_deref(),
                pairing,
                items,
            )))
        } else {
            sessions(phase.map_or(&[], |phase| &phase.sessions), diff)
        };

        let attempt = Try {
            mark: step.mark,
            took: step.took.or_else(|| {
                (step.mark == Mark::AtWork)
                    .then(|| phase.and_then(|phase| phase.elapsed))
                    .flatten()
            }),
            verdict: own
                .iter()
                .find(|line| matches!(**line, "SHIP" | "FIX"))
                .map(|line| (*line).to_owned()),
            score: own.iter().find_map(|line| score(line)),
            diff,
            last_score,
            head,
            below,
            step: step.name.clone(),
        };

        placed.push((
            round,
            Stage {
                key: name.key(),
                label: name.label(),
                title,
                tries: vec![attempt],
            },
        ));
    }

    let lowest = placed.iter().filter_map(|(round, ..)| *round).min();
    let mut row = Vec::new();
    let mut anchor = None;
    let mut higher: BTreeMap<u32, Vec<Stage>> = BTreeMap::new();

    for (round, stage) in placed {
        match round {
            Some(number) if Some(number) != lowest => {
                add(higher.entry(number).or_default(), stage);
            }
            _ => {
                let index = add(&mut row, stage);

                if round.is_some() {
                    anchor.get_or_insert(index);
                }
            }
        }
    }

    Level {
        row,
        rounds: higher
            .into_iter()
            .map(|(number, stages)| Round { number, stages })
            .collect(),
        anchor: anchor.unwrap_or(0),
        workflow,
    }
}

/// The sum of the durations of the step lines of `lines`, not of the steps under them: every try of every step of
/// the level, also in its rounds. `None` when no step line has a duration.
fn total(lines: &[Line]) -> Option<Took> {
    lines
        .iter()
        .filter_map(|line| match line {
            Line::Step(step) => step.took,
            Line::Log(_) => None,
        })
        .map(|took| took.0)
        .reduce(|sum, seconds| sum + seconds)
        .map(Took)
}

/// The levels of the run of `source`. The time of its top line is the sum of the durations of its top-level step
/// lines, when the run ended, so that it agrees with the times of its boxes. It keeps the report only of a run that
/// ended with a result whose exit code is not 0.
pub fn tree(source: &Source) -> Tree {
    let lines = parse(&source.steps, &source.step_names, &mut 0, 0);
    let mut pairing = Pairing {
        phases: &source.phases,
        next: 0,
    };
    let level = level(
        &lines,
        Some(source.workflow.clone()),
        Some(&source.id),
        &mut pairing,
        &source.items,
    );
    let head = head(&logs(&lines));
    let ended = source.status.ended();

    Tree {
        level,
        outcome: Outcome {
            mark: source.status.mark(),
            score: source.status.score(),
            took: ended.then(|| total(&lines)).flatten(),
            head,
        },
        ended,
        resume: match source.status.state {
            State::EarlierVersion | State::LaterVersion => Resume::Never(ANOTHER_VERSION),
            State::Waiting => Resume::Never(WAITING),
            State::Done => Resume::Never(DONE),
            State::Running => Resume::NoHost,
            State::Failed | State::Aborted | State::Orphaned => Resume::Always,
        },
        word: source.status.as_str().to_owned(),
        report: if source.status.exited_non_zero() {
            source.report.clone()
        } else {
            Vec::new()
        },
        unstarted: unstarted(source),
        error: source.error.clone(),
    }
}

/// The workflows of the plan line of `source` after its first `runs`, when it is a chain that ended, else none.
fn unstarted(source: &Source) -> Vec<String> {
    let plan = (source.status.ended() && source.workflow == chain::CHAIN)
        .then(|| chain::planned(&source.steps))
        .flatten()
        .unwrap_or_default();

    plan.into_iter().skip(source.runs).collect()
}

/// A move of a cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
}

/// A map of levels of boxes: the map of a run, and the map before a run.
pub trait Levels {
    /// Whether the level that shows has one box, and the box one try.
    fn one_box(&self) -> bool;

    /// Goes down to the level under the box of the cursor, and gives whether there is one.
    fn enter(&mut self) -> bool;
}

/// Opens `map` one level down while its level has one box with one try and a level under it, so that `esc` goes up to
/// that box.
pub fn open_down(map: &mut impl Levels) {
    while map.one_box() && map.enter() {}
}

impl Move {
    /// The first row of a view that shows from the row `at` after this move: `↑` and `↓` move it by a row, from the top
    /// to `overflow`, the rows that do not fit.
    pub fn scroll(self, at: usize, overflow: usize) -> usize {
        match self {
            Move::Up => at.min(overflow).saturating_sub(1),
            Move::Down => at.saturating_add(1).min(overflow),
            Move::Left | Move::Right => at,
        }
    }
}
