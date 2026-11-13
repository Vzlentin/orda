//! The open todos of the list of the project, with the answers of the classifier about them, and their order on home.

use super::Mark;

/// What the classifier said of an open todo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    /// It needs a call that only the user can make.
    pub needs_you: bool,
    /// The ID of an earlier todo of its list that it repeats.
    pub repeats: Option<u64>,
}

/// An open todo of the list of the project, with the answer of the classifier about its text, if one came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Todo {
    pub id: u64,
    pub text: String,
    pub answer: Option<Answer>,
}

impl Todo {
    /// Its mark: `?` when the classifier said that it needs you, else open.
    pub fn mark(&self) -> Mark {
        if self.answer.is_some_and(|answer| answer.needs_you) {
            Mark::NeedsYou
        } else {
            Mark::Open
        }
    }
}

/// The todos of `todos` in their order: those that repeat another one left out, then those that need you first, each
/// in ID order.
pub fn sort(todos: &[Todo]) -> Vec<&Todo> {
    let mut sorted: Vec<&Todo> = todos
        .iter()
        .filter(|todo| todo.answer.is_none_or(|answer| answer.repeats.is_none()))
        .collect();

    sorted.sort_by_key(|todo| (todo.mark() != Mark::NeedsYou, todo.id));
    sorted
}

/// The state of the classifier of the todos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classifier {
    /// Its last request did not fail, or there was none.
    Working,
    /// Its last request failed, such as with no key for the classifier.
    Missing,
}
