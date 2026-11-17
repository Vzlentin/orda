//! The people of the knowledge screen: the edit field of a new person, the note of a person in the vault,
//! `persons/<slug>`, with the text of a new note and the description that its line shows, the person page that `enter`
//! opens, the one take of its note, at the open and after a change, and the open of its note in the editor for `e`.

use super::agent::Note;
use super::knowledge::{Knowledge, Section};
use super::new::slug;
use super::reply::{Draft, To};
use super::wiki::NoteText;
use super::{Model, Open};
use crate::project::Person;

/// The folder of the notes of the persons in the vault.
const FOLDER: &str = "persons";

/// The prompt of the edit field of a new person.
const PROMPT: &str = "name";

/// The name of the note of `person`: `persons/<slug of its name>`, or `persons/person-<id>` when its name gives an
/// empty slug.
pub fn note_name(person: &Person) -> String {
    match slug(&person.name) {
        slug if slug.is_empty() => format!("{FOLDER}/person-{}", person.id),
        slug => format!("{FOLDER}/{slug}"),
    }
}

/// The text of a new note of `person`: the type `person` and the description `Notes about <name>.` in its front
/// matter, then its name as a heading.
pub fn note_text(person: &Person) -> String {
    let name = &person.name;

    format!("---\ntype: person\ndescription: Notes about {name}.\n---\n# {name}\n")
}

/// `e` on the person page of `person`: the open of its note in the editor, with the text of a new note for the vault
/// that does not have it.
pub(super) fn edit_note(person: &Person) -> Open {
    Open::EditNote {
        name: note_name(person),
        text: note_text(person),
    }
}

impl Model {
    /// `c` on the people of the knowledge screen: opens the empty edit field of a new person on the draft line, with
    /// the prompt `name`. It does nothing elsewhere.
    pub fn open_person_line(&mut self) {
        let people = self
            .knowledge()
            .is_some_and(|knowledge| knowledge.section == Section::People);

        if people && self.draft.is_none() {
            self.draft = Some(Draft::new(To::Person, PROMPT, String::new()));
        }
    }

    /// Opens the person page of `person` above `knowledge`, and gives the read of its note.
    pub(super) fn open_person(&mut self, knowledge: Knowledge, person: Person) -> Open {
        self.open_page(knowledge, note_name(&person), Some(person));

        Open::Person
    }

    /// The name of the note of the person page of the walk, while the walk on a person shows, to read it again.
    pub fn person_note(&self) -> Option<String> {
        Some(self.walk()?.person_first()?.name.clone())
    }

    /// Takes the text of the note of the person page of the walk, as the vault has it now: an empty text when the vault
    /// does not have it. A read that failed keeps the text, and with no text yet goes back as `esc` does, with the
    /// error as a failed note.
    pub fn reread_person(&mut self, text: Result<String, String>) {
        let Some(view) = self.walk_mut() else {
            return;
        };

        match text {
            Ok(text) => view.set_person_text(NoteText::read(&text)),
            Err(error) => {
                if view.person_first().is_some_and(|page| page.text.is_none()) {
                    self.back_store();
                    let project = self.project().name.clone();
                    self.noted(&project, Note::Failed(error));
                }
            }
        }
    }

    /// The description of the note of `person` in the vault, from its last check.
    pub fn person_description(&self, person: &Person) -> Option<&str> {
        self.vault.description(&note_name(person))
    }
}
