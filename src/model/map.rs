//! The map of a run: the levels of its steps as boxes in rows, with the tries and the rounds of each step, and the walk
//! down and up the levels.

use std::collections::{BTreeMap, HashMap};

use super::agent::{AgentView, Leaf};
use super::library::Library;
use super::read::Read;
use super::{Mark, Model, Open, Status, View};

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
    /// How long the run took, when it ended.
    pub took: Option<Took>,
    /// The phases of the agents of the run and of its child runs, in order.
    pub phases: Vec<Phase>,
    /// The texts of the todos that each run set to `doing`, in order, by run ID: the work items of its item steps.
    pub items: HashMap<String, Vec<String>>,
}

/// A phase of the tree of the agents: the whole text of its step, the child run that it started first, if any, and the
/// sessions of its step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phase {
    pub text: String,
    pub child: Option<Child>,
    /// The agents of the phase, and of the child runs under it, that are not summarizers, in order.
    pub sessions: Vec<Session>,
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
    /// The outcome of the run: the mark of its status, its last judge score, how long it took and its last commit.
    pub outcome: Outcome,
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

    /// The step down from this level at `cursor`, when the try at `cursor` has a level under it.
    fn down(&self, cursor: Cursor) -> Option<Down<'_>> {
        let stage = self.stages(cursor.row).get(cursor.column)?;
        let attempt = stage.tries.get(cursor.attempt)?;
        let Some(Below::Level(under)) = &attempt.below else {
            return None;
        };

        Some(Down {
            level: self,
            cursor,
            stage,
            attempt,
            under,
        })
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

    /// The mark of its last try.
    pub fn mark(&self) -> Mark {
        self.last().mark
    }

    /// The facts of a box that shows no tries, from its last try: the verdict, else the judge score, else the long
    /// duration, then the diff.
    pub fn facts(&self) -> Vec<String> {
        if self.shows_tries() {
            return Vec::new();
        }
        let last = self.last();
        let first = last
            .verdict
            .clone()
            .or_else(|| last.score.clone())
            .or_else(|| last.took.map(Took::long));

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

    fn outcome(&self) -> Outcome {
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
    lines: Vec<Line>,
}

/// The lines of `steps` from `at` that are at `indent` or deeper, as a tree. A log line at indent k belongs to the
/// step above it at indent k - 1.
fn parse(steps: &[String], at: &mut usize, indent: usize) -> Vec<Line> {
    let mut lines = Vec::new();

    while let Some(line) = steps.get(*at) {
        let rest = line.trim_start_matches(' ');
        let depth = (line.len() - rest.len()) / 2;

        if depth < indent {
            break;
        }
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
                lines: parse(steps, at, depth + 1),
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

/// The last judge score and the last commit of `logs`.
fn last(logs: &[&str]) -> (Option<String>, Option<String>) {
    (
        logs.iter().rev().find_map(|line| score(line)),
        logs.iter().rev().find_map(|line| commit(line)),
    )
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
        let (last_score, head) = last(&logs(&step.lines));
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
            took: step.took,
            verdict: own
                .iter()
                .find(|line| matches!(**line, "SHIP" | "FIX"))
                .map(|line| (*line).to_owned()),
            score: own.iter().find_map(|line| score(line)),
            diff,
            last_score,
            head,
            below,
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

/// The levels of the run of `source`.
pub fn tree(source: &Source) -> Tree {
    let lines = parse(&source.steps, &mut 0, 0);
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
    let (score, head) = last(&logs(&lines));

    Tree {
        level,
        outcome: Outcome {
            mark: source.status.mark(),
            score,
            took: source.took,
            head,
        },
    }
}

/// A place on a level: a row (the main row at 0, then the rows of the rounds), a box of the row and a try of the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub row: usize,
    pub column: usize,
    pub attempt: usize,
}

impl Cursor {
    /// Whether it is on the box `column` of the row `row`.
    pub fn on(self, row: usize, column: usize) -> bool {
        (self.row, self.column) == (row, column)
    }
}

/// A move of a cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Up,
    Down,
    Left,
    Right,
}

impl Move {
    /// The first row of a view that shows from the row `at` after this move: `↑` and `↓` move it by a row, from the top
    /// to `overflow`, the rows that do not fit.
    pub fn scroll(self, at: usize, overflow: usize) -> usize {
        match self {
            Move::Up => at.min(overflow).saturating_sub(1),
            Move::Down => (at + 1).min(overflow),
            Move::Left | Move::Right => at,
        }
    }
}

/// A step down from `level` at `cursor`, on the box `stage` and the try `attempt`, to the level `under`.
struct Down<'a> {
    level: &'a Level,
    cursor: Cursor,
    stage: &'a Stage,
    attempt: &'a Try,
    under: &'a Level,
}

/// The walk of the levels of a run: the cursor of each level above, and the cursor of the level that shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Walk {
    pub tree: Tree,
    above: Vec<Cursor>,
    cursor: Cursor,
}

impl Walk {
    /// The walk on the first box of the root level.
    pub fn new(tree: Tree) -> Walk {
        Walk {
            tree,
            above: Vec::new(),
            cursor: Cursor::default(),
        }
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// The steps down from the root level to the level that shows, one for each cursor above. `down()` pushes a cursor
    /// only on a try with a level under it, so the path goes down to the level that shows.
    fn path(&self) -> impl Iterator<Item = Down<'_>> {
        self.above.iter().scan(&self.tree.level, |level, &cursor| {
            let down = level.down(cursor)?;
            *level = down.under;

            Some(down)
        })
    }

    /// The level that shows.
    pub fn level(&self) -> &Level {
        self.path()
            .last()
            .map_or(&self.tree.level, |down| down.under)
    }

    /// The place of the level that shows, under the workflow of the run: for each step down, `round <r>` when the box
    /// is in the row of a round, the label of the box, `try <n>`, and the workflow of the level under it when it is
    /// known. It is empty at the root level.
    pub fn here(&self) -> Vec<String> {
        self.path()
            .flat_map(|down| {
                let round = (down.cursor.row > 0)
                    .then(|| format!("round {}", down.level.rounds[down.cursor.row - 1].number));

                round
                    .into_iter()
                    .chain([
                        down.stage.label.clone(),
                        format!("try {}", down.cursor.attempt + 1),
                    ])
                    .chain(down.under.workflow.clone())
            })
            .collect()
    }

    /// The box and the try of the cursor, with the agent under the try, when it has one.
    pub fn leaf(&self) -> Option<(&Stage, &Try, &Leaf)> {
        let stage = self
            .level()
            .stages(self.cursor.row)
            .get(self.cursor.column)?;
        let attempt = stage.tries.get(self.cursor.attempt)?;
        let Some(Below::Agent(leaf)) = &attempt.below else {
            return None;
        };

        Some((stage, attempt, leaf))
    }

    /// The outcome of the level that shows: of the run at the root, else of the try above it.
    pub fn outcome(&self) -> Outcome {
        self.path()
            .last()
            .map_or_else(|| self.tree.outcome.clone(), |down| down.attempt.outcome())
    }

    /// Moves the cursor. `←` and `→` move between the boxes of a row, and select the first try. `↓` selects the next
    /// try, and from the last try of the round anchor or of a box in the row of a round, the first box of the next
    /// round row. `↑` selects the try before, and from the first try, the last try of the first box of the round row
    /// above, or of the anchor from the first round row.
    pub fn go(&mut self, to: Move) {
        let level = self.level();
        let Cursor {
            row,
            column,
            attempt,
        } = self.cursor;
        let tries = |row: usize, column: usize| {
            level
                .stages(row)
                .get(column)
                .map_or(0, |stage| stage.tries.len())
        };

        let cursor = match to {
            Move::Left if column > 0 => Some((row, column - 1, 0)),
            Move::Right if column + 1 < level.stages(row).len() => Some((row, column + 1, 0)),
            Move::Down if attempt + 1 < tries(row, column) => Some((row, column, attempt + 1)),
            Move::Down if (row > 0 || column == level.anchor) && row < level.rounds.len() => {
                Some((row + 1, 0, 0))
            }
            Move::Up if attempt > 0 => Some((row, column, attempt - 1)),
            Move::Up if row > 1 => Some((row - 1, 0, tries(row - 1, 0).saturating_sub(1))),
            Move::Up if row == 1 => {
                Some((0, level.anchor, tries(0, level.anchor).saturating_sub(1)))
            }
            _ => None,
        };

        if let Some((row, column, attempt)) = cursor {
            self.cursor = Cursor {
                row,
                column,
                attempt,
            };
        }
    }

    /// Goes down to the level under the selected try, and gives whether there is one.
    pub fn down(&mut self) -> bool {
        let has = self.level().down(self.cursor).is_some();

        if has {
            self.above.push(self.cursor);
            self.cursor = Cursor::default();
        }

        has
    }

    /// Goes up a level, back on the box and the try that it went down from, and gives whether there is a level above.
    pub fn up(&mut self) -> bool {
        match self.above.pop() {
            Some(cursor) => {
                self.cursor = cursor;
                true
            }
            None => false,
        }
    }
}

/// The view that a map goes back to from its root level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Home,
    Library(Library),
}

/// The map of a run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Map {
    pub origin: Origin,
    pub id: String,
    pub workflow: String,
    pub title: String,
    pub state: Read<Walk>,
}

impl Model {
    /// On a map that read its run, goes down to the level under the selected try, else opens the view of the agent
    /// under it, and gives that agent to look at.
    pub(super) fn descend(&mut self) -> Option<Open> {
        let View::Map(map) = &mut self.view else {
            return None;
        };
        let walk = map.state.ready_mut()?;

        if walk.down() {
            return None;
        }
        let (stage, attempt, leaf) = walk.leaf()?;
        let mut path = vec![map.workflow.clone()];
        path.extend(walk.here());
        path.push(stage.label.clone());

        if stage.tries.len() > 1 {
            path.push(format!("try {}", walk.cursor().attempt + 1));
        }
        let (attempt, leaf) = (attempt.clone(), leaf.clone());

        match std::mem::replace(&mut self.view, View::Home) {
            View::Map(map) => Some(self.show_agent(AgentView::leaf(map, path, &attempt, &leaf))),
            view => {
                self.view = view;
                None
            }
        }
    }

    /// Goes back from a map to the view that opened it.
    pub(super) fn close_map(&mut self) {
        if let View::Map(map) = &self.view {
            self.view = match &map.origin {
                Origin::Home => View::Home,
                Origin::Library(library) => View::Library(library.clone()),
            };
        }
    }

    /// Takes the read of the map of the run `id` of `project`: its levels, or its error. It takes it only while that map
    /// shows and reads, and gives whether it took it.
    pub fn opened(&mut self, project: &str, id: &str, tree: Result<Tree, String>) -> bool {
        if project != self.project().name {
            return false;
        }
        let View::Map(map) = &mut self.view else {
            return false;
        };

        if map.id != id || map.state != Read::Reading {
            return false;
        }

        map.state = tree.map(Walk::new).into();

        true
    }
}
