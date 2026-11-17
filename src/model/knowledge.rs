//! The knowledge screen: one section at a time, the list of the notes of the vault, the rules, the messages or the
//! people of the store, each with a cursor that it keeps by key, and the threads of each person; the list of the notes
//! that break the structure of the vault; and the views of the store, with the view that `esc` goes back to.

use std::cmp::Reverse;

use super::map::Move;
use super::note_walk::NoteView;
use super::thread::{SourceView, ThreadAbove, ThreadView};
use super::wiki::{self, Entry};
use super::{Model, Open, Turn, View, step};
use crate::project::{Person, ProjectThread, Rule, RuleStatus};

/// A section of the knowledge screen, in the order of `tab`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Vault = 0,
    Rules = 1,
    Messages = 2,
    People = 3,
}

/// Every section, in the order of `tab`.
pub const SECTIONS: [Section; 4] = [
    Section::Vault,
    Section::Rules,
    Section::Messages,
    Section::People,
];

impl Section {
    /// The name of the section on the top line.
    pub fn name(self) -> &'static str {
        match self {
            Section::Vault => "vault",
            Section::Rules => "rules",
            Section::Messages => "messages",
            Section::People => "people",
        }
    }

    /// The section after it for `Turn::Next`, the section before it for `Turn::Back`, the first after the last.
    fn turn(self, turn: Turn) -> Section {
        let at = self as usize;
        let count = SECTIONS.len();

        SECTIONS[match turn {
            Turn::Next => (at + 1) % count,
            Turn::Back => (at + count - 1) % count,
        }]
    }
}

/// The key of a line of a section: the name of a note, or the ID of a rule, a thread or a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Note(String),
    Rule(u64),
    Thread(u64),
    Person(u64),
}

/// The knowledge screen: its section, the key of the cursor of each section until it moves, in the order of
/// `SECTIONS`, the sorted names of the notes of the vault, and the entries of its list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Knowledge {
    pub section: Section,
    cursors: [Option<Key>; 4],
    notes: Vec<String>,
    entries: Vec<Entry>,
}

impl Knowledge {
    /// The knowledge screen on the vault with the sorted names of the notes `notes` and the index `index`, with the
    /// cursor on the note `note`, when there is one. The list is the entries of the index, or with no index the notes.
    pub(super) fn vault(
        notes: Vec<String>,
        index: Option<&str>,
        note: Option<String>,
    ) -> Knowledge {
        let entries = entries(&notes, index);
        let mut cursors = <[Option<Key>; 4]>::default();
        cursors[Section::Vault as usize] = note.map(Key::Note);

        Knowledge {
            cursors,
            notes,
            entries,
            ..Knowledge::default()
        }
    }

    /// The sorted names of the notes of the vault.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    /// The entries of the list of the vault.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Whether `line` is the line of the cursor of the section that shows.
    fn holds(&self, line: KnowledgeLine) -> bool {
        self.cursors[self.section as usize] == Some(line.key())
    }
}

/// The entries of the list of the vault with the sorted names of the notes `notes` and the index `index`: the entries
/// of the index, or with no index the notes.
fn entries(notes: &[String], index: Option<&str>) -> Vec<Entry> {
    match index {
        Some(index) => wiki::index(index, notes),
        None => notes
            .iter()
            .map(|note| Entry {
                note: note.clone(),
                about: String::new(),
                found: true,
            })
            .collect(),
    }
}

/// A person of the store, with the number of its threads and the time of the newest last message of these threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PersonLine<'a> {
    pub person: &'a Person,
    pub threads: usize,
    pub last: Option<u64>,
}

/// A line of a section of the knowledge screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KnowledgeLine<'a> {
    Note(&'a Entry),
    Rule(&'a Rule),
    Thread(&'a ProjectThread),
    Person(PersonLine<'a>),
}

impl KnowledgeLine<'_> {
    /// The key that the cursor keeps for the line.
    pub fn key(&self) -> Key {
        match self {
            KnowledgeLine::Note(entry) => Key::Note(entry.note.clone()),
            KnowledgeLine::Rule(rule) => Key::Rule(rule.id),
            KnowledgeLine::Thread(thread) => Key::Thread(thread.thread.id),
            KnowledgeLine::Person(person) => Key::Person(person.person.id),
        }
    }
}

/// The list of the notes that break the structure of the vault, with the name of the note of its cursor until it
/// moves.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BreakList {
    cursor: Option<String>,
}

/// A view of the store: the knowledge screen, a note of the vault, a thread, the source of a rule, or the list of the
/// notes that break the structure of the vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreView {
    Knowledge(Knowledge),
    Note(NoteView),
    Thread(ThreadView),
    Source(SourceView),
    Breaks(BreakList),
}

impl StoreView {
    /// The knowledge screen, when the view is that screen.
    pub fn knowledge(&self) -> Option<&Knowledge> {
        match self {
            StoreView::Knowledge(knowledge) => Some(knowledge),
            StoreView::Note(_)
            | StoreView::Thread(_)
            | StoreView::Source(_)
            | StoreView::Breaks(_) => None,
        }
    }

    /// The knowledge screen, while it is the view, to change.
    pub(super) fn knowledge_mut(&mut self) -> Option<&mut Knowledge> {
        match self {
            StoreView::Knowledge(knowledge) => Some(knowledge),
            StoreView::Note(_)
            | StoreView::Thread(_)
            | StoreView::Source(_)
            | StoreView::Breaks(_) => None,
        }
    }

    /// The thread view, when the view is that view.
    pub(super) fn thread(&self) -> Option<&ThreadView> {
        match self {
            StoreView::Thread(view) => Some(view),
            StoreView::Knowledge(_)
            | StoreView::Note(_)
            | StoreView::Source(_)
            | StoreView::Breaks(_) => None,
        }
    }

    /// The thread view, while it is the view, to change.
    pub(super) fn thread_mut(&mut self) -> Option<&mut ThreadView> {
        match self {
            StoreView::Thread(view) => Some(view),
            StoreView::Knowledge(_)
            | StoreView::Note(_)
            | StoreView::Source(_)
            | StoreView::Breaks(_) => None,
        }
    }

    /// The list of the notes that break the structure, while it is the view, to change.
    fn breaks_mut(&mut self) -> Option<&mut BreakList> {
        match self {
            StoreView::Breaks(list) => Some(list),
            StoreView::Knowledge(_)
            | StoreView::Note(_)
            | StoreView::Thread(_)
            | StoreView::Source(_) => None,
        }
    }

    /// The error of the read of a thread or of the source of a rule.
    pub fn error(&self) -> Option<&str> {
        match self {
            StoreView::Knowledge(_) | StoreView::Note(_) | StoreView::Breaks(_) => None,
            StoreView::Thread(view) => view.read.error(),
            StoreView::Source(view) => view.read.error(),
        }
    }
}

impl Model {
    /// Opens the knowledge screen from home on the vault, and gives the read of the notes. It does nothing in another
    /// view.
    pub fn open_knowledge(&mut self) -> Option<Open> {
        if self.view != View::Home {
            return None;
        }
        self.view = View::Store(Box::new(StoreView::Knowledge(Knowledge::default())));

        Some(Open::Notes)
    }

    /// Opens the list of the notes that break the structure of the vault from home, with the cursor on the first one.
    pub(super) fn open_breaks(&mut self) -> Option<Open> {
        self.view = View::Store(Box::new(StoreView::Breaks(BreakList::default())));

        None
    }

    /// The index of the cursor of `list` in the notes that break the structure: the note of its name, else the first.
    pub fn break_cursor(&self, list: &BreakList) -> usize {
        self.breaks()
            .iter()
            .position(|note| list.cursor.as_ref() == Some(&note.note))
            .unwrap_or(0)
    }

    /// Opens the knowledge screen from home on the rules, with the cursor on the rule `id`, and gives the read of the
    /// notes.
    pub(super) fn show_rule(&mut self, id: u64) -> Open {
        let mut knowledge = Knowledge {
            section: Section::Rules,
            ..Knowledge::default()
        };
        knowledge.cursors[Section::Rules as usize] = Some(Key::Rule(id));
        self.view = View::Store(Box::new(StoreView::Knowledge(knowledge)));

        Open::Notes
    }

    /// Takes the sorted names of the notes of the vault and the text of its index, when it has one, while the
    /// knowledge screen shows. The cursors stay.
    pub fn set_notes(&mut self, notes: Vec<String>, index: Option<&str>) {
        if let Some(knowledge) = self.knowledge_mut() {
            knowledge.entries = entries(&notes, index);
            knowledge.notes = notes;
        }
    }

    /// The knowledge screen, while it is the view.
    pub(super) fn knowledge(&self) -> Option<&Knowledge> {
        match &self.view {
            View::Store(view) => view.knowledge(),
            _ => None,
        }
    }

    pub(super) fn knowledge_mut(&mut self) -> Option<&mut Knowledge> {
        match &mut self.view {
            View::Store(view) => view.knowledge_mut(),
            _ => None,
        }
    }

    /// The lines of the section of `knowledge`: the entries of the vault in their order; the rules that are not retired,
    /// the open rules first, each part in ID order; the threads as `threads` orders them; and the persons, the newest
    /// last message of their threads first, then those with no message in ID order.
    pub fn knowledge_lines<'a>(&'a self, knowledge: &'a Knowledge) -> Vec<KnowledgeLine<'a>> {
        match knowledge.section {
            Section::Vault => knowledge.entries.iter().map(KnowledgeLine::Note).collect(),
            Section::Rules => self.listed_rules().map(KnowledgeLine::Rule).collect(),
            Section::Messages => self
                .threads()
                .into_iter()
                .map(KnowledgeLine::Thread)
                .collect(),
            Section::People => self.people().map(KnowledgeLine::Person).collect(),
        }
    }

    /// The rules of the store that are not retired, the open rules first, each part in ID order.
    fn listed_rules(&self) -> impl Iterator<Item = &Rule> {
        let mut rules: Vec<&Rule> = self
            .store
            .watched()
            .map(|store| {
                store
                    .rules
                    .iter()
                    .filter(|rule| rule.status != RuleStatus::Retired)
                    .collect()
            })
            .unwrap_or_default();
        rules.sort_by_key(|rule| (rule.status != RuleStatus::Open, rule.id));
        rules.into_iter()
    }

    /// The persons of the store with their threads, the newest last message of their threads first, then those with no
    /// message in ID order.
    pub(super) fn people(&self) -> impl Iterator<Item = PersonLine<'_>> {
        let mut people: Vec<PersonLine> = self
            .persons()
            .iter()
            .map(|person| {
                let threads = self.threads_of(person.id);
                PersonLine {
                    person,
                    threads: threads.len(),
                    last: threads.iter().filter_map(|thread| thread.thread.last).max(),
                }
            })
            .collect();
        people.sort_by_key(|line| (Reverse(line.last), line.person.id));
        people.into_iter()
    }

    /// The threads of the person `id`, in the order of `threads`.
    pub(super) fn threads_of(&self, id: u64) -> Vec<&ProjectThread> {
        let mut threads = self.threads();
        threads.retain(|thread| thread.thread.persons.contains(&id));
        threads
    }

    /// The threads of the store: the newest last message first, then those with no message in ID order.
    fn threads(&self) -> Vec<&ProjectThread> {
        let mut threads: Vec<&ProjectThread> = self
            .store
            .watched()
            .map(|store| store.threads.iter().collect())
            .unwrap_or_default();

        threads.sort_by_key(|thread| (Reverse(thread.thread.last), thread.thread.id));
        threads
    }

    /// The index of the cursor of `knowledge` in the lines of its section: the line of its key, else the first line.
    pub fn knowledge_cursor(&self, knowledge: &Knowledge) -> usize {
        self.knowledge_lines(knowledge)
            .into_iter()
            .position(|line| knowledge.holds(line))
            .unwrap_or(0)
    }

    /// The line of the cursor of `knowledge`.
    pub fn knowledge_line<'a>(&'a self, knowledge: &'a Knowledge) -> Option<KnowledgeLine<'a>> {
        self.knowledge_lines(knowledge)
            .get(self.knowledge_cursor(knowledge))
            .copied()
    }

    /// Moves the cursor of the view of the store to the line above or below, if there is one: of the section of the
    /// knowledge screen, of the list of the notes that break the structure, or of the list of persons of a thread.
    pub(super) fn move_store(&mut self, to: Move) {
        let View::Store(view) = &self.view else {
            return;
        };
        match view.as_ref() {
            StoreView::Knowledge(_) => self.move_knowledge(to),
            StoreView::Breaks(list) => {
                let list = list.clone();
                self.move_breaks(&list, to);
            }
            StoreView::Thread(_) => self.move_person(to),
            StoreView::Note(_) | StoreView::Source(_) => {}
        }
    }

    /// Moves the cursor of the list of the notes that break the structure, `list`, to the note above or below, if there
    /// is one.
    fn move_breaks(&mut self, list: &BreakList, to: Move) {
        let Some(note) = step(self.break_cursor(list), to)
            .and_then(|at| self.breaks().get(at))
            .map(|note| note.note.clone())
        else {
            return;
        };

        if let View::Store(view) = &mut self.view
            && let Some(list) = view.breaks_mut()
        {
            list.cursor = Some(note);
        }
    }

    /// Moves the cursor of the section of the knowledge screen to the line above or below, if there is one.
    fn move_knowledge(&mut self, to: Move) {
        let Some(knowledge) = self.knowledge() else {
            return;
        };
        let lines = self.knowledge_lines(knowledge);
        let Some(key) = step(self.knowledge_cursor(knowledge), to)
            .and_then(|at| lines.get(at))
            .map(KnowledgeLine::key)
        else {
            return;
        };

        if let Some(knowledge) = self.knowledge_mut() {
            knowledge.cursors[knowledge.section as usize] = Some(key);
        }
    }

    /// `tab` and `shift tab` in a view of the store: on the knowledge screen the next or the section before, and on a
    /// note the next link or the link before, as `tab_note` says.
    pub(super) fn tab_store(&mut self, turn: Turn) {
        let View::Store(view) = &mut self.view else {
            return;
        };
        match view.as_mut() {
            StoreView::Knowledge(knowledge) => knowledge.section = knowledge.section.turn(turn),
            StoreView::Note(_) => self.tab_note(turn),
            StoreView::Thread(_) | StoreView::Source(_) | StoreView::Breaks(_) => {}
        }
    }

    /// `enter` in a view of the store: on the knowledge screen as `open_in_knowledge` says, on a note the selected link
    /// opens its note, as `follow_link` says, and on a thread the list of persons picks its person, as `pick` says. It
    /// does nothing on a source.
    pub(super) fn open_store(&mut self) -> Option<Open> {
        let View::Store(view) = &self.view else {
            return None;
        };
        match view.as_ref() {
            StoreView::Knowledge(_) => self.open_in_knowledge(),
            StoreView::Note(_) => self.follow_link(),
            StoreView::Thread(_) => self.pick(),
            StoreView::Source(_) | StoreView::Breaks(_) => None,
        }
    }

    /// `enter` on the knowledge screen: a note of the vault opens, a thread of the messages opens the thread view, a
    /// rule with a source opens the view of its source, and a person opens its person page. It gives what to read for
    /// it, and nothing on a rule with no source. A note that the vault does not have gives a hint.
    fn open_in_knowledge(&mut self) -> Option<Open> {
        let above = self.knowledge()?.clone();

        let (thread, title) = match self.knowledge_line(&above)? {
            KnowledgeLine::Rule(rule) => {
                let rule = rule.clone();
                return self.open_source(above, &rule);
            }
            KnowledgeLine::Thread(thread) => (thread.thread.id, self.thread_title(&thread.thread)),
            KnowledgeLine::Note(entry) if entry.found => {
                let note = entry.note.clone();
                return Some(self.open_note(above, note));
            }
            KnowledgeLine::Note(entry) => {
                let note = entry.note.clone();
                self.no_note(&note);
                return None;
            }
            KnowledgeLine::Person(line) => {
                let person = line.person.clone();
                return Some(self.open_person(above, person));
            }
        };

        Some(self.open_thread(ThreadAbove::Knowledge(above), thread, title))
    }

    /// `esc` in a view of the store: the knowledge screen and the list of the notes that break the structure go back to
    /// home, a note to the note before it, the first note to the knowledge screen, a thread with its list of persons
    /// open closes it, another thread goes to the view that opened it, and a source to the knowledge screen.
    pub(super) fn back_store(&mut self) {
        let View::Store(view) = &mut self.view else {
            return;
        };
        let above = match view.as_mut() {
            StoreView::Knowledge(_) | StoreView::Breaks(_) => None,
            StoreView::Note(view) => match view.back() {
                true => return,
                false => Some(StoreView::Knowledge(std::mem::take(&mut view.knowledge))),
            },
            StoreView::Thread(view) if view.list.is_some() => {
                view.list = None;
                return;
            }
            StoreView::Thread(view) => {
                match std::mem::replace(&mut view.above, ThreadAbove::Home) {
                    ThreadAbove::Home => None,
                    ThreadAbove::Knowledge(knowledge) => Some(StoreView::Knowledge(knowledge)),
                    ThreadAbove::Note(walk) => Some(StoreView::Note(*walk)),
                }
            }
            StoreView::Source(view) => {
                Some(StoreView::Knowledge(std::mem::take(&mut view.knowledge)))
            }
        };

        self.view = above.map_or(View::Home, |above| View::Store(Box::new(above)));
    }
}
