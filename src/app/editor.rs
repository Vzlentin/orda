//! The editor of the app: a prompt or a script of the folder of the map before a run, or the note of a person page,
//! beside Orda in hc or in the terminal of Orda, and the read again of the note of a person page after a change; and a
//! thread as one file in the terminal of Orda, whose changes go to the store at the end of the editor.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use super::App;
use crate::edit::{self, Beside, File};
use crate::env::{self, Program};
use crate::model::Project;
use crate::model::agent::Note;
use crate::model::edit::Part;
use crate::model::message::file::ThreadFile;
use crate::vault;

/// What the editor of `Flow::Edit` opens: a file of the folder of a map before a run, a note of the vault, with the
/// folder of the vault, or the temporary file `path` of a thread.
#[derive(Debug)]
pub(super) enum Editing {
    Map(File),
    Note {
        folder: PathBuf,
        path: PathBuf,
    },
    Thread {
        file: Box<ThreadFile>,
        path: PathBuf,
    },
}

impl Editing {
    fn path(&self) -> &PathBuf {
        match self {
            Editing::Map(file) => &file.path,
            Editing::Note { path, .. } | Editing::Thread { path, .. } => path,
        }
    }
}

impl App {
    /// Runs the editor of `Flow::Edit` in the terminal. A change of a file of a map is read on a thread, and the note
    /// of a person page is read again. The file of a thread is read and removed: its changes go to the store on the
    /// thread of the queue, and the field of a message whose text it took closes, else its error shows.
    pub fn edit(&mut self) {
        let Some((editing, editor)) = self.editing.take() else {
            return;
        };
        let project = self.model.project().clone();

        match editing {
            Editing::Map(File { id, part, path }) => {
                let Some(folder) = self.folder(id).cloned() else {
                    return;
                };
                match edit::here(&self.env, &editor, &folder.path, &path) {
                    Ok(true) => {
                        let thread = edit::changed(
                            self.env.clone(),
                            project,
                            id,
                            folder,
                            part,
                            self.sender.clone(),
                        );
                        self.keep(thread);
                    }
                    Ok(false) => {}
                    Err(error) => {
                        self.model.noted(&project.name, Note::Failed(error));
                    }
                }
            }
            Editing::Note { folder, path } => {
                match edit::here(&self.env, &editor, &folder, &path) {
                    Ok(_) => {
                        self.reread_person();
                    }
                    Err(error) => {
                        self.model.noted(&project.name, Note::Failed(error));
                    }
                }
            }
            Editing::Thread { file, path } => {
                let saved = edit::here(&self.env, &editor, &self.env.temp, &path).and_then(|_| {
                    fs::read_to_string(&path)
                        .map_err(|error| format!("{}: {error}", path.display()))
                });
                // A file that is already gone needs nothing.
                let _ = fs::remove_file(&path);

                let request = self.model.thread_saved(&file, saved);
                self.change(request);
            }
        }
    }

    /// Opens `editing` in `editor` in the folder `folder`: beside Orda in hc, and then gives true, else in the terminal
    /// at the next `edit`.
    fn launch(
        &mut self,
        project: &str,
        editor: Program,
        folder: PathBuf,
        editing: Editing,
    ) -> bool {
        let Some(terminal) = self.env.hc_terminal.clone() else {
            self.editing = Some((editing, editor));
            return false;
        };
        let thread = edit::beside(
            self.env.clone(),
            project.to_owned(),
            Beside { editor, terminal },
            folder,
            editing.path().clone(),
            self.sender.clone(),
        );
        self.keep(thread);

        true
    }

    /// Opens `part` of the folder of the map `id` in the editor, as `launch` says. Beside Orda, a thread reads each
    /// change of the file. A part that no folder has gives a hint.
    pub(super) fn open_editor(&mut self, project: Project, id: u64, part: Part) {
        let Some(folder) = self.folder(id).cloned() else {
            return;
        };
        let Some(editor) = self.env.editor.clone() else {
            self.model
                .noted(&project.name, Note::Hint(edit::UNSET.to_owned()));
            return;
        };
        let path = match edit::prepare(&self.env, &folder, &part) {
            Ok(Some(path)) => path,
            Ok(None) => {
                self.model.noted(&project.name, Note::Hint(part.missing()));
                return;
            }
            Err(error) => {
                self.model.noted(&project.name, Note::Failed(error));
                return;
            }
        };
        let file = File { id, part, path };
        let beside = self.launch(
            &project.name,
            editor,
            folder.path.clone(),
            Editing::Map(file.clone()),
        );

        if beside && self.watched.insert(file.path.clone()) {
            let thread = edit::poll(
                self.env.clone(),
                project,
                Arc::downgrade(&folder),
                file,
                self.sender.clone(),
            );
            self.keep(thread);
        }
    }

    /// Opens the note `name` of the vault in the editor, as `launch` says, in the folder of the vault, and first makes
    /// it with `text` when the vault does not have it. With no `EDITOR`, it gives a hint and makes no note.
    pub(super) fn open_note_editor(&mut self, project: &str, name: &str, text: &str) {
        let Some(editor) = self.env.editor.clone() else {
            self.model
                .noted(project, Note::Hint(edit::UNSET.to_owned()));
            return;
        };
        match vault::make_note(&self.env, project, name, text) {
            Ok(path) => {
                let folder = vault::folder(&self.env, project);
                let editing = Editing::Note {
                    folder: folder.clone(),
                    path,
                };
                self.launch(project, editor, folder, editing);
            }
            Err(error) => {
                self.model.noted(project, Note::Failed(error));
            }
        }
    }

    /// Writes `file` in the temporary directory, to open it in the editor in the terminal at the next `edit`: a file
    /// changes the store only at the end of its editor. With no `EDITOR`, it gives a hint and writes no file.
    pub(super) fn open_thread_editor(&mut self, project: &str, file: Box<ThreadFile>) {
        let Some(editor) = self.env.editor.clone() else {
            self.model
                .noted(project, Note::Hint(edit::UNSET.to_owned()));
            return;
        };
        let path = self
            .env
            .temp
            .join(format!("thread-{}-{}.md", file.thread, env::unique()));

        match fs::write(&path, file.text()) {
            Ok(()) => self.editing = Some((Editing::Thread { file, path }, editor)),
            Err(error) => {
                let error = format!("{}: {error}", path.display());
                self.model.noted(project, Note::Failed(error));
            }
        }
    }

    /// Reads the note of the person page of the walk again, while the walk on a person shows, and gives whether it
    /// read it.
    pub(super) fn reread_person(&mut self) -> bool {
        let Some(name) = self.model.person_note() else {
            return false;
        };
        let project = self.model.project().name.clone();
        let text = vault::read_optional(&self.env, &project, &name).map(Option::unwrap_or_default);
        self.model.reread_person(text);

        true
    }
}
