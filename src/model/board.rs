//! The board: the work items of the store in the columns of their stages, inbox, shaping, ready, building and done,
//! each card with what serves it, `not on main` or the commit that landed it; the done items that a read gives; the
//! cursor and its moves; and what `enter`, `d`, `x` and `o` do on a card.

use std::cmp::Reverse;

use super::agent::{AgentView, Note, Pick, Target};
use super::confirm::Confirming;
use super::contract::Parley;
use super::map::Move;
use super::store::StoreKey;
use super::walk::Origin;
use super::{Agent, Label, Model, Open, Place, Role, Run, View};
use crate::project::{ItemEnd, ItemStage, StoreItem};

/// The stages of the columns of the board, in order.
pub const STAGES: [ItemStage; 5] = [
    ItemStage::Inbox,
    ItemStage::Shaping,
    ItemStage::Ready,
    ItemStage::Building,
    ItemStage::Done,
];

/// The digits of a commit that a done card shows.
const SHORT_SHA: usize = 7;

/// The view state of the board: the work item of the cursor, until it moves, and the done items of the last read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Board {
    cursor: Option<u64>,
    read: Vec<StoreItem>,
}

/// What the slot at the right of a card shows: the name of what serves a building item, `not on main` for an item whose
/// run waits to land, or the short commit that landed a done item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot<'a> {
    Serves(&'a str),
    NotOnMain,
    Commit(&'a str),
}

impl<'a> Slot<'a> {
    /// The words of the slot.
    pub fn text(self) -> &'a str {
        match self {
            Slot::Serves(name) | Slot::Commit(name) => name,
            Slot::NotOnMain => "not on main",
        }
    }
}

/// A card of the board: the stage of its column, its work item, and its slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card<'a> {
    pub stage: ItemStage,
    pub item: &'a StoreItem,
    pub slot: Option<Slot<'a>>,
}

/// A column of the board: its stage and its cards, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column<'a> {
    pub stage: ItemStage,
    pub cards: Vec<Card<'a>>,
}

/// Whether a label of `labels` names `item`, by its ID or by a parley that shapes it.
pub(super) fn serves_item(labels: &[Label], item: &StoreItem) -> bool {
    labels.iter().any(|label| match label {
        Label::Item(id) => *id == item.id,
        Label::Parley(slug) => item.shaped_by().any(|of| of == slug),
        Label::Text(_) => false,
    })
}

/// What a building item opens: the khan that serves it, or a run of home that serves it.
#[derive(Clone, Copy, Debug)]
enum Builder<'a> {
    Khan(&'a Agent),
    Run(&'a Run),
}

impl Model {
    /// The board while it shows.
    fn board(&self) -> Option<&Board> {
        match &self.view {
            View::Board(board) => Some(board),
            _ => None,
        }
    }

    /// `b`: opens the board from home, with no cursor and no done items read, and gives true, so that the app reads
    /// them. It goes back to home from the board, and gives false. It does nothing in another view.
    pub fn toggle_board(&mut self) -> bool {
        match self.view {
            View::Home => {
                self.view = View::Board(Board::default());
                true
            }
            View::Board(_) => {
                self.view = View::Home;
                false
            }
            _ => false,
        }
    }

    /// Takes the read of the done work items of `project`, while the board of that project shows, and gives whether it
    /// took it. A read that fails leaves its error on the key line.
    pub fn read_done(&mut self, project: &str, read: Result<Vec<StoreItem>, String>) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let View::Board(board) = &mut self.view else {
            return false;
        };

        match read {
            Ok(items) => board.read = items,
            Err(error) => self.note = Some(Note::Failed(error)),
        }

        true
    }

    /// The done work items: those that the watch gave as done, then those of the read with no ID of these, the newest
    /// first by the time of their last change. An item that the store has open again is not done.
    fn done_items(&self) -> Vec<&StoreItem> {
        let watched = self.watched_store();
        let open = self.store_items();
        let kept = watched.map_or(&[][..], |store| &store.done[..]);
        let read = self.board().map_or(&[][..], |board| &board.read[..]);
        let mut done: Vec<&StoreItem> = kept
            .iter()
            .chain(
                read.iter()
                    .filter(|item| !kept.iter().any(|of| of.id == item.id)),
            )
            .filter(|item| !open.iter().any(|of| of.id == item.id))
            .collect();
        done.sort_by_key(|item| (Reverse(item.at), Reverse(item.id)));

        done
    }

    /// The columns of the board, in the order of `STAGES`: in each column of an open stage, the cards that need you
    /// first, then the others, each in ID order; in the done column, the newest first.
    pub fn board_columns(&self) -> Vec<Column<'_>> {
        let open = self.store_items();
        let done = self.done_items();

        STAGES
            .into_iter()
            .map(|stage| {
                let mut items: Vec<&StoreItem> = match stage {
                    ItemStage::Done => done.clone(),
                    _ => open.iter().filter(|item| item.stage == stage).collect(),
                };
                if stage != ItemStage::Done {
                    items.sort_by_key(|item| (!item.needs_you, item.id));
                }
                let cards = items
                    .into_iter()
                    .map(|item| Card {
                        stage,
                        item,
                        slot: self.slot(stage, item),
                    })
                    .collect();

                Column { stage, cards }
            })
            .collect()
    }

    /// The number of the work items of the board: the open items in a column, and the done items.
    pub fn board_count(&self) -> usize {
        self.board_columns()
            .iter()
            .map(|column| column.cards.len())
            .sum()
    }

    /// The slot of `item` in the column of `stage`: on a building item, `khan` when khan serves it, else the workflow of a run of home that
    /// serves it; on an inbox or ready item, `not on main` when each run of home that serves it waits to land; on a done
    /// item, the first digits of the commit of its last `landed` edge.
    fn slot<'a>(&'a self, stage: ItemStage, item: &'a StoreItem) -> Option<Slot<'a>> {
        match stage {
            ItemStage::Building => match self.builder(item)? {
                Builder::Khan(_) => Some(Slot::Serves(Role::Khan.name())),
                Builder::Run(run) => Some(Slot::Serves(&run.workflow)),
            },
            ItemStage::Inbox | ItemStage::Ready => {
                self.not_on_main(item).then_some(Slot::NotOnMain)
            }
            ItemStage::Done => item
                .landed()
                .map(|sha| Slot::Commit(sha.get(..SHORT_SHA).unwrap_or(sha))),
            ItemStage::Shaping | ItemStage::Dropped | ItemStage::Unknown => None,
        }
    }

    /// Whether `item` waits to land: one or more runs of home serve it, and each of them is at `Place::NotOnMain`.
    fn not_on_main(&self, item: &StoreItem) -> bool {
        let mut serving = self
            .runs()
            .iter()
            .filter(|run| serves_item(&run.labels, item))
            .peekable();

        serving.peek().is_some() && serving.all(|run| matches!(run.place, Place::NotOnMain(_)))
    }

    /// What builds `item`: the khan of home whose work item is `item`, else the first run of home that serves it.
    fn builder<'a>(&'a self, item: &StoreItem) -> Option<Builder<'a>> {
        let khan = self.agents.iter().find(|agent| {
            agent.role == Role::Khan
                && agent
                    .labels
                    .iter()
                    .any(|label| matches!(label, Label::Item(id) if *id == item.id))
        });

        khan.map(Builder::Khan).or_else(|| {
            self.runs()
                .iter()
                .find(|run| serves_item(&run.labels, item))
                .map(Builder::Run)
        })
    }

    /// The place of the cursor of the board in `columns`: the column and the row of its card, else the first card of
    /// the first column that has one. None on a board with no card.
    pub fn board_cursor(&self, columns: &[Column]) -> Option<(usize, usize)> {
        let cursor = self.board().and_then(|board| board.cursor);
        let at = |id: u64| {
            columns.iter().enumerate().find_map(|(column, of)| {
                of.cards
                    .iter()
                    .position(|card| card.item.id == id)
                    .map(|row| (column, row))
            })
        };

        cursor.and_then(at).or_else(|| {
            columns
                .iter()
                .position(|column| !column.cards.is_empty())
                .map(|column| (column, 0))
        })
    }

    /// The card of the cursor of the board.
    fn board_card(&self) -> Option<Card<'_>> {
        let columns = self.board_columns();
        let (column, row) = self.board_cursor(&columns)?;

        Some(columns[column].cards[row])
    }

    /// Puts the cursor of the board on the card of the item `id`, when there is one.
    fn set_board_cursor(&mut self, id: Option<u64>) {
        if let (Some(id), View::Board(board)) = (id, &mut self.view) {
            board.cursor = Some(id);
        }
    }

    /// `↑` and `↓` on the columns of the board select the card before or after the cursor in its column, and stop at
    /// the first and the last card. `←` and `→` select the column before or after it that has a card, on the card at
    /// the same row, or on its last card.
    pub fn move_board(&mut self, to: Move) {
        let columns = self.board_columns();
        let Some((column, row)) = self.board_cursor(&columns) else {
            return;
        };
        let card = |column: usize, row: usize| -> Option<u64> {
            let cards = &columns.get(column)?.cards;
            cards
                .get(row.min(cards.len().checked_sub(1)?))
                .map(|card| card.item.id)
        };

        let id = match to {
            Move::Up => row.checked_sub(1).and_then(|row| card(column, row)),
            Move::Down => columns[column].cards.get(row + 1).map(|card| card.item.id),
            Move::Left => (0..column).rev().find_map(|column| card(column, row)),
            Move::Right => (column + 1..columns.len()).find_map(|column| card(column, row)),
        };
        self.set_board_cursor(id);
    }

    /// The moves of the board as one list, below 100 columns: `↑` and `↓` select the card before or after the cursor
    /// across the stages, and stop at the first and the last card. `←` and `→` select the first card of the stage
    /// before or after it that has a card.
    pub fn move_board_list(&mut self, to: Move) {
        let columns = self.board_columns();
        let Some((column, row)) = self.board_cursor(&columns) else {
            return;
        };
        let list: Vec<u64> = columns
            .iter()
            .flat_map(|column| column.cards.iter().map(|card| card.item.id))
            .collect();
        let at = columns[..column]
            .iter()
            .map(|column| column.cards.len())
            .sum::<usize>()
            + row;
        let first = |column: &Column| column.cards.first().map(|card| card.item.id);

        let id = match to {
            Move::Up => at.checked_sub(1).and_then(|at| list.get(at).copied()),
            Move::Down => list.get(at + 1).copied(),
            Move::Left => columns[..column].iter().rev().find_map(first),
            Move::Right => columns[column + 1..].iter().find_map(first),
        };
        self.set_board_cursor(id);
    }

    /// The parley of the store that shapes `item`, open or a contract.
    fn shaping(&self, item: &StoreItem) -> Option<&Parley> {
        item.shaped_by().find_map(|slug| self.parley(slug))
    }

    /// `enter` on the card of the cursor of the board. An inbox card gives the new screen on its item. A shaping card
    /// opens the parley view of the envoy that asks its parley and gives it to watch, else gives the start of an envoy
    /// that takes the parley. A ready card opens the contract screen of its contract. A building card opens the view of
    /// the khan that serves it, else the map of a run of home that serves it. A done card opens the map of the newest
    /// run that ended and serves it. It gives nothing when there is nothing to open.
    pub(super) fn board_open(&mut self) -> Option<Open> {
        let card = self.board_card()?;
        let item = card.item.clone();

        match card.stage {
            ItemStage::Inbox => Some(Open::Item(item.id)),
            ItemStage::Shaping => {
                let parley = self.shaping(&item)?.clone();
                let envoy = self.agents.iter().find(|agent| {
                    agent.role == Role::Parley && self.envoy_slug(&agent.id) == Some(&parley.slug)
                });
                match envoy {
                    Some(envoy) => {
                        let (handle, title) = (envoy.id.clone(), envoy.title.clone());
                        Some(self.show_envoy(handle, title))
                    }
                    None => self.take(parley),
                }
            }
            ItemStage::Ready => {
                let parley = self.shaping(&item)?.clone();
                self.show_contract(parley);
                None
            }
            ItemStage::Building => match self.builder(&item)? {
                Builder::Khan(agent) => {
                    let view = AgentView::home(agent);
                    Some(self.show_agent(view))
                }
                Builder::Run(run) => {
                    let run = run.clone();
                    Some(self.open_map(Origin::Home, run.id, run.workflow, run.title))
                }
            },
            ItemStage::Done => {
                let run = self
                    .ended()
                    .iter()
                    .find(|run| serves_item(&run.labels, &item))?
                    .clone();
                Some(self.open_map(Origin::Home, run.id, run.workflow, run.title))
            }
            ItemStage::Dropped | ItemStage::Unknown => None,
        }
    }

    /// `d` or `x` on the card of the cursor of the board: makes the end of its work item as done or as dropped wait for
    /// the confirm. It does nothing on a done card and for another key.
    pub(super) fn board_key(&mut self, key: StoreKey) {
        let state = match key {
            StoreKey::Done => ItemEnd::Done,
            StoreKey::Drop => ItemEnd::Dropped,
            StoreKey::Yes | StoreKey::Undo => return,
        };
        let Some(card) = self.board_card() else {
            return;
        };
        if card.stage == ItemStage::Done {
            return;
        }
        self.confirming = Some(Confirming::Item {
            id: card.item.id,
            title: card.item.title.clone(),
            state,
        });
    }

    /// What `o` opens in Pi on the card of the cursor of the board: on a building card, the khan that serves it, else
    /// the agent of a run of home that serves it.
    pub(super) fn board_pi(&self) -> Option<Pick> {
        let card = self.board_card()?;
        if card.stage != ItemStage::Building {
            return None;
        }

        match self.builder(card.item)? {
            Builder::Khan(agent) => Some(Pick::Agent(Target::Handle(agent.id.clone()))),
            Builder::Run(run) => Some(Pick::Run(run.id.clone())),
        }
    }

    /// The stage of the column of the card of the cursor of the board, none on a board with no card.
    pub fn board_stage(&self) -> Option<ItemStage> {
        self.board_card().map(|card| card.stage)
    }

    /// Puts the board back on its first card and drops its done items, after a change of the project.
    pub(super) fn reset_board(&mut self) {
        if let View::Board(board) = &mut self.view {
            *board = Board::default();
        }
    }
}
