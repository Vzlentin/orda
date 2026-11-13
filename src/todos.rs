//! The open todos of the project, and the answers of the classifier that sort them.

use std::collections::HashMap;

use crate::env::Env;
use crate::host::{self, PROJECT_AGENT, TodoState, Tree};
use crate::model::todo::{Answer, Classifier, Todo};

/// The open todos of the list of the project, which is the list of the project agent, in ID order.
pub fn open(tree: &Tree) -> Vec<host::Todo> {
    tree.nodes()
        .iter()
        .find(|node| node.id == PROJECT_AGENT)
        .map_or_else(Vec::new, |node| {
            node.todos
                .iter()
                .filter(|todo| todo.state == TodoState::Open)
                .cloned()
                .collect()
        })
}

/// The answers of the classifier during one watch of the tree.
#[derive(Debug)]
pub struct Sorter {
    /// The answers by the ID and the text of the todo that they are about.
    answers: HashMap<(u64, String), Answer>,
    /// The open todos that the last request asked about and that got no answer. Orda does not ask about the same todos
    /// again.
    asked: Vec<(u64, String)>,
    classifier: Classifier,
}

/// The key of the answer of `todo`.
fn key(todo: &host::Todo) -> (u64, String) {
    (todo.id, todo.text.clone())
}

impl Default for Sorter {
    fn default() -> Sorter {
        Sorter {
            answers: HashMap::new(),
            asked: Vec::new(),
            classifier: Classifier::Working,
        }
    }
}

impl Sorter {
    /// The state of the classifier after the last request.
    pub fn classifier(&self) -> Classifier {
        self.classifier
    }

    /// The todos of `open`, with their answers.
    pub fn todos(&self, open: &[host::Todo]) -> Vec<Todo> {
        open.iter()
            .map(|todo| Todo {
                id: todo.id,
                text: todo.text.clone(),
                answer: self.answers.get(&key(todo)).copied(),
            })
            .collect()
    }

    /// Drops the answers of the todos that are not in `open` with the same text, then asks the classifier about the
    /// todos of `open` that have no answer, unless there is none or the last request asked about the same todos, and
    /// gives whether it asked. A failed request keeps the answers.
    pub fn ask(&mut self, env: &Env, project: &str, open: &[host::Todo]) -> bool {
        let keys: Vec<(u64, String)> = open.iter().map(key).collect();
        self.answers.retain(|key, _| keys.contains(key));

        let unanswered: Vec<(u64, String)> = keys
            .into_iter()
            .filter(|key| !self.answers.contains_key(key))
            .collect();

        if unanswered.is_empty() || unanswered == self.asked {
            return false;
        }

        let ids: Vec<u64> = unanswered.iter().map(|(id, _)| *id).collect();

        match host::classify(env, project, &ids) {
            Ok(answers) => {
                for answer in answers {
                    if let Some(key) = unanswered.iter().find(|(id, _)| *id == answer.id) {
                        let answer_of = Answer {
                            needs_you: answer.needs_you,
                            repeats: answer.repeats,
                        };
                        self.answers.insert(key.clone(), answer_of);
                    }
                }
                self.classifier = Classifier::Working;
            }
            Err(_) => self.classifier = Classifier::Missing,
        }

        self.asked = unanswered
            .into_iter()
            .filter(|key| !self.answers.contains_key(key))
            .collect();

        true
    }
}
