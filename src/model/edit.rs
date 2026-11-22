//! The changes of a map before a run, for this run: the model of a role that `m` sets, and the prompts and the scripts
//! that the editor changes in the folder of the map, until `s` saves them.

use std::collections::BTreeSet;

use super::agent::Note;
use super::chain::CHAIN;
use super::note_walk::NoteView;
use super::people;
use super::preview::{self, Chain, Fields, Preview, Script};
use super::reply::Draft;
use super::{Model, Open, View};

/// A file of the folder of a map before a run that the editor opens.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The prompt of the step with this label.
    Prompt(String),
    /// The script of this workflow.
    Script(String),
}

impl Part {
    /// Its path in `.workflows`: `prompts/<label>.md` or `scripts/<workflow>.js`.
    pub fn path(&self) -> String {
        match self {
            Part::Prompt(label) => format!("prompts/{label}.md"),
            Part::Script(workflow) => format!("scripts/{workflow}.js"),
        }
    }

    /// The hint when no folder has it.
    pub fn missing(&self) -> String {
        match self {
            Part::Prompt(label) => format!("no prompt {label}.md"),
            Part::Script(workflow) => format!("no script {workflow}.js"),
        }
    }
}

/// What changed in the folder of a map before a run: the roles that `m` set, and the parts that the editor changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub roles: BTreeSet<String>,
    pub parts: BTreeSet<Part>,
}

impl Changes {
    pub fn is_empty(&self) -> bool {
        self.roles.is_empty() && self.parts.is_empty()
    }
}

/// The hint of a line of `m` that does not parse.
const MODEL_HINT: &str = "write the model as <provider>/<id>:<thinking>";

/// The fields of the line of `m`, `<provider>/<id>:<thinking>`, split on its last `:`. The model needs a provider and
/// an ID around a `/`, and the thinking level is not empty.
fn fields(text: &str) -> Option<Fields> {
    let (model, thinking) = text.trim().rsplit_once(':')?;

    if preview::split(model).is_none() || thinking.is_empty() {
        return None;
    }

    Some(Fields {
        model: Some(model.to_owned()),
        thinking: Some(thinking.to_owned()),
    })
}

/// What a key of a change gives: the draft line to open, the file to open or save, or the note that says why not.
enum Asked {
    Draft(Draft),
    Open(Open),
    Note(Note),
}

impl Model {
    /// The map before a run that shows, once it read, while no start of `R` runs and the list of `+` is closed.
    fn editable(&self) -> Option<(&Preview, &Chain)> {
        let View::Preview(preview) = &self.view else {
            return None;
        };
        let chain = preview.state.ready()?;

        (!preview.running && chain.adding().is_none()).then_some((preview, chain))
    }

    /// Takes what a key of a change asked: it opens the draft line, gives the open, or shows the note.
    fn ask(&mut self, asked: Option<Asked>) -> Option<Open> {
        match asked? {
            Asked::Draft(draft) => self.draft = Some(draft),
            Asked::Open(open) => return Some(open),
            Asked::Note(note) => self.note = Some(note),
        }

        None
    }

    /// `m` on a box under the chain: opens the draft line of the model of its role, with the role as its prompt, and
    /// `<model>:<thinking>` of the tables as its text. A box with no role gives the hint `<label> has no role`.
    pub fn open_model_line(&mut self) {
        let asked = self.editable().and_then(|(preview, chain)| {
            Some(match chain.role()? {
                Ok(role) => {
                    Asked::Draft(Draft::role(preview.id, role, chain.plan.roles.text(role)))
                }
                Err(note) => Asked::Note(note),
            })
        });
        self.ask(asked);
    }

    /// `enter` on the draft line of `m`: sets the model of `role` in the table of the folder of the map `id`, and gives
    /// the write of that table, when the entry changed. A line that does not parse gives a hint.
    pub(super) fn set_role(&mut self, id: u64, role: String, text: &str) -> Option<Open> {
        let Some(fields) = fields(text) else {
            self.note = Some(Note::Hint(MODEL_HINT.to_owned()));
            return None;
        };
        let View::Preview(preview) = &mut self.view else {
            return None;
        };
        let chain = preview.state.ready_mut().filter(|_| preview.id == id)?;

        if !chain.plan.roles.set(&role, fields.clone()) {
            return None;
        }
        preview.changes.roles.insert(role.clone());

        Some(Open::Role { id, role, fields })
    }

    /// `p` on a box under the chain: gives the prompt of its label to open in the editor.
    pub fn prompt(&mut self) -> Option<Open> {
        let asked = self.editable().and_then(|(preview, chain)| {
            let label = chain.label()?.to_owned();
            let slash = label.contains('/');
            let part = Part::Prompt(label);

            Some(if slash {
                Asked::Note(Note::Hint(part.missing()))
            } else {
                Asked::Open(Open::Edit {
                    id: preview.id,
                    part,
                })
            })
        });
        self.ask(asked)
    }

    /// `e`: on a map before a run, gives the script to open in the editor: of the workflow of the level under the
    /// chain, and on the chain, of its one workflow, or `chain.js` for two or more. On a person page, gives its note
    /// to open in the editor. On the thread view, and with a field open, gives the thread file as `thread_file` says.
    /// It gives nothing elsewhere.
    pub fn editor(&mut self) -> Option<Open> {
        if self.draft.is_some() || self.thread_view().is_some() {
            return self.thread_file();
        }
        if let Some(person) = self.walk().and_then(NoteView::person_page) {
            return Some(people::edit_note(person));
        }
        let asked = self
            .editable()
            .map(|(preview, chain)| match chain.script() {
                Ok(workflow) => Asked::Open(Open::Edit {
                    id: preview.id,
                    part: Part::Script(workflow),
                }),
                Err(note) => Asked::Note(note),
            });
        self.ask(asked)
    }

    /// `s`: gives the changes of the map to save, when it has some.
    pub fn save(&mut self) -> Option<Open> {
        let (preview, _) = self.editable()?;

        (!preview.changes.is_empty()).then(|| Open::Save {
            id: preview.id,
            changes: preview.changes.clone(),
        })
    }

    /// Takes the change of `part` by the editor in the folder of the map `id` of `project`, while it shows, and gives
    /// whether it took it. A script gives its new entry of `outline`, which replaces that of the map, and an entry with
    /// a bad meta shows its error. `chain.js` is no change, as Orda writes it again at each change of the chain. A read
    /// that failed shows its error.
    pub fn edited(
        &mut self,
        project: &str,
        id: u64,
        part: Part,
        read: Result<Option<Script>, String>,
    ) -> bool {
        if project != self.selected_host().name {
            return false;
        }
        let View::Preview(preview) = &mut self.view else {
            return false;
        };
        if preview.id != id {
            return false;
        }

        match read {
            Ok(Some(script)) => {
                if let Err(error) = script.outline() {
                    self.note = Some(Note::Failed(error.to_owned()));
                }
                if let Some(chain) = preview.state.ready_mut() {
                    chain.reread(script);
                }
            }
            Ok(None) => {}
            Err(error) => self.note = Some(Note::Failed(error)),
        }
        if part != Part::Script(CHAIN.to_owned()) {
            preview.changes.parts.insert(part);
        }

        true
    }

    /// The changes of the map `id` went into the saved folder: the map has none.
    pub fn saved(&mut self, id: u64) {
        if let View::Preview(preview) = &mut self.view
            && preview.id == id
        {
            preview.changes = Changes::default();
        }
    }
}
