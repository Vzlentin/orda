//! The view state of the map of a run: the walk of its levels with a cursor on each, the view that it goes back to,
//! the reads that follow its run, and whether `R` resumes its run.

use super::agent::{Above, AgentView, Leaf, Note};
use super::library::Library;
use super::map::{self, Below, Level, Levels, Move, Outcome, Stage, Tree, Try};
use super::read::Reread;
use super::{Model, Open, View};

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

impl Level {
    /// The boxes in the order of the list of the map: each box of the main row, and right after the round anchor, the
    /// boxes of the rows of the rounds, as `(row, column, stage)`.
    pub fn order(&self) -> Vec<(usize, usize, &Stage)> {
        self.row
            .iter()
            .enumerate()
            .flat_map(|(column, stage)| {
                let rounds = if column == self.anchor {
                    self.rounds
                        .iter()
                        .enumerate()
                        .flat_map(|(index, round)| {
                            round
                                .stages
                                .iter()
                                .enumerate()
                                .map(move |(column, stage)| (index + 1, column, stage))
                        })
                        .collect()
                } else {
                    Vec::new()
                };

                [(0, column, stage)].into_iter().chain(rounds)
            })
            .collect()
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
    /// The walk on the first box of the root level, opened down as `map::open_down()` says.
    pub fn new(tree: Tree) -> Walk {
        let mut walk = Walk {
            tree,
            above: Vec::new(),
            cursor: Cursor::default(),
        };
        map::open_down(&mut walk);

        walk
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

    /// The muted boxes of the workflows that a chain did not start, in the level that shows: none below the root level.
    pub fn unstarted(&self) -> &[String] {
        if self.above.is_empty() {
            &self.tree.unstarted
        } else {
            &[]
        }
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

    /// The box of the cursor.
    pub fn stage(&self) -> Option<&Stage> {
        self.level().stages(self.cursor.row).get(self.cursor.column)
    }

    /// The box and the try of the cursor, with the agent under the try, when it has one.
    pub fn leaf(&self) -> Option<(&Stage, &Try, &Leaf)> {
        let stage = self.stage()?;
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

    /// Moves the cursor on the map as a list. `↑` and `↓` select the line before or after, a try or a box with one try,
    /// in the order of the list, and stop at the ends. `←` and `→` move as `go()`.
    pub fn go_list(&mut self, to: Move) {
        let level = self.level();
        let stops: Vec<Cursor> = level
            .order()
            .into_iter()
            .flat_map(|(row, column, stage)| {
                (0..stage.tries.len().max(1)).map(move |attempt| Cursor {
                    row,
                    column,
                    attempt,
                })
            })
            .collect();
        let at = stops.iter().position(|&stop| stop == self.cursor);
        let next = match (to, at) {
            (Move::Down, Some(at)) => stops.get(at + 1),
            (Move::Up, Some(at)) => at.checked_sub(1).and_then(|at| stops.get(at)),
            _ => return self.go(to),
        };

        if let Some(&cursor) = next {
            self.cursor = cursor;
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

    /// Takes `tree`, a new read of the same run, and keeps the cursors: each cursor above while the new tree has the level
    /// under it, and the cursor of the level that shows, on the last row, box and try that the level has.
    fn renew(&mut self, tree: Tree) {
        self.tree = tree;
        let kept = self.path().count();

        if let Some(&cursor) = self.above.get(kept) {
            self.cursor = cursor;
            self.above.truncate(kept);
        }
        let level = self.level();
        let row = self.cursor.row.min(level.rounds.len());
        let column = self
            .cursor
            .column
            .min(level.stages(row).len().saturating_sub(1));
        let tries = level
            .stages(row)
            .get(column)
            .map_or(0, |stage| stage.tries.len());

        self.cursor = Cursor {
            row,
            column,
            attempt: self.cursor.attempt.min(tries.saturating_sub(1)),
        };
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

impl Levels for Walk {
    /// The boxes of the level count the muted boxes of the workflows that a chain did not start, at the root.
    fn one_box(&self) -> bool {
        self.level().order().len() + self.unstarted().len() == 1
            && self.stage().is_some_and(|stage| stage.tries.len() == 1)
    }

    fn enter(&mut self) -> bool {
        self.down()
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
    pub walk: Reread<Walk>,
}

impl Map {
    /// The map of the run `id` that `origin` opened, while its first read runs.
    pub(super) fn open(origin: Origin, id: String, workflow: String, title: String) -> Map {
        Map {
            origin,
            id,
            workflow,
            title,
            walk: Reread::reading(),
        }
    }

    /// Whether `R` resumes its run, `hosted` when the watch of the tree runs: none until the map read its run, else
    /// `Ok` when `R` resumes it, or the reason why not.
    fn resume(&self, hosted: bool) -> Option<Result<(), &'static str>> {
        let walk = self.walk.state.ready()?;
        Some(walk.tree.resume.refusal(hosted).map_or(Ok(()), Err))
    }

    /// The name of the log of the step of the box of the cursor, when the map read its run and the box has one.
    pub fn step(&self) -> Option<&str> {
        self.walk.state.ready()?.stage()?.step()
    }
}

impl Model {
    /// On a map that read its run, goes down to the level under the selected try, else opens the view of the agent
    /// under it, and gives that agent to look at.
    pub(super) fn descend(&mut self) -> Option<Open> {
        let View::Map(map) = &mut self.view else {
            return None;
        };
        let walk = map.walk.state.ready_mut()?;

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

    /// On a map of a run that `R` resumes, the resume of that run, at any level of the map.
    pub fn resume(&self) -> Option<Open> {
        match &self.view {
            View::Map(map) if map.resume(self.host.watched().is_some()) == Some(Ok(())) => {
                Some(Open::Resume(map.id.clone()))
            }
            _ => None,
        }
    }

    /// On a map that read its run, a note on the key line that says why `R` does not resume that run, when it does
    /// not.
    pub fn refuse_resume(&mut self) {
        let hosted = self.host.watched().is_some();
        if let View::Map(map) = &self.view
            && let Some(Err(why)) = map.resume(hosted)
        {
            self.note = Some(Note::Hint(why.to_owned()));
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

    /// Moves the cursor of the map that shows as a list, as `Walk::go_list()` says.
    pub fn move_list(&mut self, to: Move) {
        if let View::Map(map) = &mut self.view
            && let Some(walk) = map.walk.state.ready_mut()
        {
            walk.go_list(to);
        }
    }

    /// The map that shows, or the map under the agent view or the log view.
    fn followed(&mut self) -> Option<&mut Map> {
        match &mut self.view {
            View::Map(map) => Some(map),
            View::Log(view) => Some(&mut view.above),
            View::Agent(view) => match &mut view.above {
                Above::Map(map) => Some(map),
                Above::Home => None,
            },
            _ => None,
        }
    }

    /// At a read of the runs, the run of the map that shows, or of the map under the agent view or the log view, to read again: while
    /// its run has not ended, and no read of the map runs.
    pub fn follow(&mut self) -> Option<String> {
        let map = self.followed()?;

        if map.walk.state.ready()?.tree.ended || !map.walk.reread() {
            return None;
        }

        Some(map.id.clone())
    }

    /// Takes the read of the map of the run `id` of `project`: its levels, or its error. It takes it only while that map
    /// shows, or is under the agent view or the log view, and reads, and gives whether it took it. A new read of a map keeps its cursors,
    /// and a new read that fails keeps the map. A read of a run that ended is the last.
    pub fn opened(&mut self, project: &str, id: &str, tree: Result<Tree, String>) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let Some(map) = self.followed() else {
            return false;
        };

        map.id == id && map.walk.take(tree, Walk::new, Walk::renew)
    }
}
