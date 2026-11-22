//! The log view: the log of the step of a box of a map, from `workflows log`, with a cursor on its lines, and the log
//! of the call of a line of it, with its scroll; and the reads that follow its run.

use super::map::Move;
use super::read::{Read, Reread};
use super::scroll::Scroll;
use super::walk::Map;
use super::{Model, Open, View};

/// The log of a step, by its name in `workflows log`, with its lines and the line of its cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepPage {
    pub name: String,
    pub lines: Reread<Vec<String>>,
    /// The line of the cursor.
    pub cursor: usize,
}

impl StepPage {
    fn open(name: String) -> StepPage {
        StepPage {
            name,
            lines: Reread::reading(),
            cursor: 0,
        }
    }

    /// Takes the reply of a read of the page, as `Reread::take()` says, and gives whether it took it. The first read
    /// puts the cursor on its last call line, else on its first line. A new read keeps the cursor, in the range of the
    /// lines.
    fn take(&mut self, lines: Result<Vec<String>, String>) -> bool {
        let first = self.lines.state.ready().is_none();

        if !self
            .lines
            .take(lines, |lines| lines, |old, lines| *old = lines)
        {
            return false;
        }
        let lines = self.lines.state.ready().map_or(&[][..], Vec::as_slice);
        self.cursor = if first {
            lines
                .iter()
                .rposition(|line| call(line).is_some())
                .unwrap_or(0)
        } else {
            self.cursor.min(lines.len().saturating_sub(1))
        };

        true
    }
}

/// The log of a call, by its name in `workflows log`, with its lines and the rows that show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallPage {
    pub name: String,
    pub lines: Reread<Vec<String>>,
    /// The rows that show: from its first row when it opens, and its last rows, which follow its end, once they show.
    pub scroll: Scroll,
}

impl CallPage {
    fn open(name: String) -> CallPage {
        CallPage {
            name,
            lines: Reread::reading(),
            scroll: Scroll::Row(0),
        }
    }

    /// Takes the reply of a read of the page, as `Reread::take()` says, and gives whether it took it.
    fn take(&mut self, lines: Result<Vec<String>, String>) -> bool {
        self.lines
            .take(lines, |lines| lines, |old, lines| *old = lines)
    }
}

/// The log view of the step of a box, above the map that opened it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogView {
    pub above: Box<Map>,
    /// The label of the box.
    pub label: String,
    /// The log of the step.
    pub step: StepPage,
    /// The log of a call of the step, while it shows.
    pub call: Option<CallPage>,
}

impl LogView {
    /// The read of the page that shows: the log of the call when it shows, else the log of the step.
    pub fn lines(&self) -> &Read<Vec<String>> {
        match &self.call {
            Some(call) => &call.lines.state,
            None => &self.step.lines.state,
        }
    }

    /// The words of the top line after `log`: the workflow, the label of the box, and the call when its log shows.
    pub fn path(&self) -> Vec<String> {
        [self.above.workflow.clone(), self.label.clone()]
            .into_iter()
            .chain(self.call.as_ref().map(|call| call.name.clone()))
            .collect()
    }

    /// The call of the line of the cursor of the log of the step, while that log shows.
    pub fn selected_call(&self) -> Option<&str> {
        if self.call.is_some() {
            return None;
        }
        let lines = self.step.lines.state.ready()?;

        call(lines.get(self.step.cursor)?)
    }
}

/// The call that a line of the log of a step names: its last field after two spaces, `<16 hex digits>.<n>`, with the
/// child run before a `/` for a call of a child run.
pub fn call(line: &str) -> Option<&str> {
    let (_, last) = line.rsplit_once("  ")?;
    let id = match last.split_once('/') {
        Some((run, id)) if !run.is_empty() && !run.contains(' ') => id,
        Some(_) => return None,
        None => last,
    };
    let (hex, n) = id.split_once('.')?;
    let hex_ok = hex.len() == 16
        && hex
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    let n_ok = !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit());

    (hex_ok && n_ok).then_some(last)
}

/// What a read of the log view reads: the log `name` of the run `run`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRead {
    pub run: String,
    pub name: String,
}

impl Model {
    /// On a map that read its run, opens the log view of the step of the last try of the box of the cursor, and gives
    /// the read of that log. A box whose step has no name gives nothing.
    pub fn open_log(&mut self) -> Option<Open> {
        let View::Map(map) = &self.view else {
            return None;
        };
        let name = map.step()?.to_owned();
        let label = map.walk.state.ready()?.stage()?.label.clone();
        let run = map.id.clone();

        let View::Map(map) = std::mem::replace(&mut self.view, View::Home) else {
            return None;
        };
        self.view = View::Log(Box::new(LogView {
            above: map,
            label,
            step: StepPage::open(name.clone()),
            call: None,
        }));

        Some(Open::Log(LogRead { run, name }))
    }

    /// On the log of a step, opens the log of the call of the line of the cursor, and gives its read.
    pub(super) fn open_call(&mut self) -> Option<Open> {
        let View::Log(view) = &mut self.view else {
            return None;
        };
        let name = view.selected_call()?.to_owned();
        view.call = Some(CallPage::open(name.clone()));

        Some(Open::Log(LogRead {
            run: view.above.id.clone(),
            name,
        }))
    }

    /// Goes back from the log of a call to the log of its step, and from the log of a step to its map.
    pub(super) fn close_log(&mut self) {
        if let View::Log(view) = &mut self.view
            && view.call.take().is_some()
        {
            return;
        }
        self.leave_log();
    }

    /// Goes back from the log view to its map, from either page.
    pub(super) fn leave_log(&mut self) {
        let view = std::mem::replace(&mut self.view, View::Home);

        self.view = match view {
            View::Log(view) => View::Map(view.above),
            view => view,
        };
    }

    /// `↑` or `↓` on the log of a step: moves its cursor between its lines.
    pub fn move_step(&mut self, to: Move) {
        if let View::Log(view) = &mut self.view {
            let step = &mut view.step;
            let last = step
                .lines
                .state
                .ready()
                .map_or(0, Vec::len)
                .saturating_sub(1);
            step.cursor = to.scroll(step.cursor, last);
        }
    }

    /// `↑` or `↓` on the log of a call: scrolls it by a row from `first`, the first row that shows, from the top to
    /// `overflow`, the rows that do not fit. When its last row shows, the page follows its end.
    pub fn scroll_call(&mut self, to: Move, first: usize, overflow: usize) {
        if let View::Log(view) = &mut self.view
            && let Some(call) = &mut view.call
        {
            call.scroll = Scroll::moved(to, first, overflow);
        }
    }

    /// At a read of the runs or of the tree, the page of the log view to read again: while the run of its map has not
    /// ended, and no read of the page runs.
    pub fn reread_log(&mut self) -> Option<LogRead> {
        let View::Log(view) = &mut self.view else {
            return None;
        };
        if view
            .above
            .walk
            .state
            .ready()
            .is_none_or(|walk| walk.tree.ended)
        {
            return None;
        }
        let (name, lines) = match &mut view.call {
            Some(call) => (&call.name, &mut call.lines),
            None => (&view.step.name, &mut view.step.lines),
        };

        lines.reread().then(|| LogRead {
            run: view.above.id.clone(),
            name: name.clone(),
        })
    }

    /// Takes the read of the log `name` of the run `run` of `project`: its lines, or its error. It gives the read to the
    /// page of the log view that it names, the log of the step or the log of the call that shows, while that page reads,
    /// and gives whether that page took it, as `StepPage::take()` and `CallPage::take()` say.
    pub fn logged(
        &mut self,
        project: &str,
        read: &LogRead,
        lines: Result<Vec<String>, String>,
    ) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let View::Log(view) = &mut self.view else {
            return false;
        };
        if view.above.id != read.run {
            return false;
        }
        if view.step.name == read.name {
            return view.step.take(lines);
        }

        match &mut view.call {
            Some(call) if call.name == read.name => call.take(lines),
            _ => false,
        }
    }
}
