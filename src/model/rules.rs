//! The rules section of the knowledge screen: the keys that decide, retire, edit, create and delete a rule, and the
//! edit field of a rule on the draft line.

use super::Model;
use super::agent::Note;
use super::confirm::Confirming;
use super::knowledge::{Knowledge, KnowledgeLine, Section};
use super::reply::{Draft, To};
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
}

impl Model {
    /// The knowledge screen, while it shows the rules.
    pub(super) fn rules_shown(&self) -> Option<&Knowledge> {
        self.knowledge()
            .filter(|knowledge| knowledge.section == Section::Rules)
    }

    /// The rule of the cursor of the rules, while they show.
    pub fn cursor_rule(&self) -> Option<&Rule> {
        match self.knowledge_line(self.rules_shown()?)? {
            KnowledgeLine::Rule(rule) => Some(rule),
            KnowledgeLine::Note(_) | KnowledgeLine::Thread(_) | KnowledgeLine::Person(_) => None,
        }
    }

    /// `key` on the rules of the knowledge screen. `y` decides an open rule and `x` retires a rule. `t` opens the edit
    /// field of the rule of the cursor, with its kind as the prompt and `<name>: <value>` as its text; a rule of a kind
    /// that Orda does not know starts as `conduct`. `c` opens an empty edit field of a new `conduct` rule. `d` makes the
    /// delete of the rule of the cursor wait for the confirm. It gives a request only for a decide and a retire, and does
    /// nothing while the rules do not show.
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
                self.rules_shown()?;
                self.draft = Some(Draft::rule(None, WriteKind::Conduct, String::new()));
                return None;
            }
            RuleKey::Delete => {
                let rule = self.cursor_rule()?;
                self.confirming = Some(Confirming::Delete {
                    id: rule.id,
                    name: rule.name.clone(),
                });
                return None;
            }
        };
        Some(Request::Rule(change))
    }

    /// `tab` and `shift tab` on the edit field of a rule: it sets the other kind. It does nothing on another draft.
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
