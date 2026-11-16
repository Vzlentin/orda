//! The rules screen: the keys of the list of the rules that decide, retire, edit, create and delete a rule, the edit
//! field of a rule on the draft line, and the confirm of a delete.

use super::agent::Note;
use super::page::{List, ListKind, ListLine};
use super::reply::{Draft, To};
use super::{Model, View};
use crate::project::{Request, Rule, RuleChange, RuleStatus, WriteKind};

/// The note of a text of the edit field that is not a rule.
const NOT_A_RULE: &str = "a rule is <name>: <value>";

/// A key of the rules screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKey {
    /// `y`: decide the open rule of the cursor.
    Decide,
    /// `x`: retire the rule of the cursor.
    Retire,
    /// `t`: open the edit field of the rule of the cursor.
    Edit,
    /// `c`: open the edit field of a new rule.
    New,
    /// `d`: ask to delete the rule of the cursor.
    Delete,
    /// `y` while a delete waits: delete its rule.
    Confirm,
    /// Another key while a delete waits: do not delete.
    Cancel,
}

impl Model {
    /// The list of the rules, while it is open.
    pub(super) fn rules_list(&self) -> Option<&List> {
        let View::Store(view) = &self.view else {
            return None;
        };

        view.page()?
            .list()
            .filter(|list| list.kind == ListKind::Rules)
    }

    fn rules_list_mut(&mut self) -> Option<&mut List> {
        let View::Store(view) = &mut self.view else {
            return None;
        };

        view.page_mut()?
            .list_mut()
            .filter(|list| list.kind == ListKind::Rules)
    }

    /// The rule of the cursor of the list of the rules, while it is open.
    fn cursor_rule(&self) -> Option<&Rule> {
        match self.list_line(self.rules_list()?)? {
            ListLine::Rule(rule) => Some(rule),
            ListLine::Thread(_) => None,
        }
    }

    /// `key` on the list of the rules. `y` decides an open rule and `x` retires a rule. `t` opens the edit field of the
    /// rule of the cursor, with its kind as the prompt and `<name>: <value>` as its text; a rule of a kind that Orda does
    /// not know starts as `conduct`. `c` opens an empty edit field of a new `conduct` rule. `d` makes the delete of the
    /// rule of the cursor wait, `Confirm` gives that delete, and `Cancel` drops it. It gives a request only for a decide,
    /// a retire and a delete, and does nothing while the list of the rules is not open.
    pub fn rule_key(&mut self, key: RuleKey) -> Option<Request> {
        let change = match key {
            RuleKey::Decide => {
                let rule = self.cursor_rule()?;
                if rule.status != RuleStatus::Open {
                    return None;
                }
                RuleChange::Decide { id: rule.id }
            }
            RuleKey::Retire => RuleChange::Retire {
                id: self.cursor_rule()?.id,
            },
            RuleKey::Edit => {
                let rule = self.cursor_rule()?;
                let text = format!("{}: {}", rule.name, rule.value);
                self.draft = Some(Draft::rule(Some(rule.id), WriteKind::from(rule.kind), text));
                return None;
            }
            RuleKey::New => {
                self.rules_list()?;
                self.draft = Some(Draft::rule(None, WriteKind::Conduct, String::new()));
                return None;
            }
            RuleKey::Delete => {
                let rule = self.cursor_rule()?;
                let asked = (rule.id, rule.name.clone());
                self.rules_list_mut()?.confirm = Some(asked);
                return None;
            }
            RuleKey::Confirm => {
                let (id, _) = self.rules_list_mut()?.confirm.take()?;
                RuleChange::Delete { id }
            }
            RuleKey::Cancel => {
                self.rules_list_mut()?.confirm = None;
                return None;
            }
        };
        Some(Request::Rule(change))
    }

    /// `tab` on the edit field of a rule: it sets the other kind. It does nothing on another draft.
    pub(super) fn switch_kind(&mut self) {
        if let Some(draft) = &mut self.draft
            && let To::Rule { kind, .. } = &mut draft.to
        {
            *kind = kind.other();
            draft.prompt = kind.as_str().to_owned();
        }
    }

    /// `enter` on the edit field of a rule, with `text` split on its first `: ` into the name and the value: the edit
    /// of the rule `id`, or with no `id` the create of a rule. A text that does not give a name and a value sets a failed
    /// note and gives nothing.
    pub(super) fn submit_rule(
        &mut self,
        id: Option<u64>,
        kind: WriteKind,
        text: &str,
    ) -> Option<Request> {
        let parts = text
            .split_once(": ")
            .map(|(name, value)| (name.trim(), value.trim()))
            .filter(|(name, value)| !name.is_empty() && !value.is_empty());
        let Some((name, value)) = parts else {
            self.note = Some(Note::Failed(NOT_A_RULE.to_owned()));
            return None;
        };
        let (name, value) = (name.to_owned(), value.to_owned());

        Some(Request::Rule(match id {
            Some(id) => RuleChange::Edit {
                id,
                name,
                kind,
                value,
            },
            None => RuleChange::Create { name, kind, value },
        }))
    }
}
