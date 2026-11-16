//! A chain of workflows on one work item: the `meta` of their scripts, what a workflow needs to be in a chain, the
//! script `chain.js` that runs them in order, and the plan line that the script logs first.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::agent::Note;
use super::preview::{Text, Usage};

/// The checked `meta` of a workflow script, from its entry of `workflows outline --json`: its arguments, where it runs,
/// and the exit code of each status.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Meta {
    pub args: BTreeMap<String, Arg>,
    pub placement: Placement,
    pub exit: BTreeMap<String, i64>,
}

/// Where a run of a script runs: in the directory of the command, in the repository of `--repo`, or in a new worktree
/// of the repository of `--repo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Placement {
    Here,
    Repo,
    Worktree,
}

/// An argument of a script.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Arg {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub positional: bool,
}

/// The type of the argument that takes a work item.
const TEXT: &str = "text";

impl Meta {
    /// The names of the text arguments.
    fn texts(&self) -> Vec<&str> {
        self.args
            .iter()
            .filter(|(_, arg)| arg.kind == TEXT)
            .map(|(name, _)| name.as_str())
            .collect()
    }

    /// The usage of the command line of the script: `--repo` with a worktree or a repository, and its text argument, the
    /// positional one first.
    pub fn usage(&self) -> Usage {
        let positional = self
            .args
            .values()
            .any(|arg| arg.kind == TEXT && arg.positional);
        let text = if positional {
            Some(Text::Positional)
        } else {
            self.texts()
                .first()
                .map(|name| Text::Option((*name).to_owned()))
        };

        Usage {
            repo: self.placement != Placement::Here,
            text,
        }
    }
}

/// The workflow of the script of a chain of two or more workflows, `.workflows/scripts/chain.js` of the folder of the
/// map before the run.
pub const CHAIN: &str = "chain";

/// The usage of the script of a chain: its meta has a worktree and the positional text argument `item`.
pub fn usage() -> Usage {
    Usage {
        repo: true,
        text: Some(Text::Positional),
    }
}

/// A workflow of a chain: its name, the name of its text argument, and the status of its result that exits 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub workflow: String,
    pub arg: String,
    pub done: String,
}

/// The link of `workflow` with the meta `meta`. A workflow is in a chain when it takes one work item and has one status
/// that exits 0. Else the note says why.
pub fn link(workflow: &str, meta: &Meta) -> Result<Link, Note> {
    let texts = meta.texts();
    let done: Vec<&str> = meta
        .exit
        .iter()
        .filter(|(_, code)| **code == 0)
        .map(|(status, _)| status.as_str())
        .collect();
    let hint = |text: String| Err(Note::Hint(text));

    match (&texts[..], &done[..]) {
        ([arg], [done]) => Ok(Link {
            workflow: workflow.to_owned(),
            arg: (*arg).to_owned(),
            done: (*done).to_owned(),
        }),
        ([], _) => hint(format!("{workflow} takes no work item")),
        ([_], []) => hint(format!("{workflow} has no status that exits 0")),
        ([_], done) => hint(format!(
            "{workflow} has {} statuses that exit 0",
            done.len()
        )),
        (texts, _) => hint(format!("{workflow} takes {} work items", texts.len())),
    }
}

/// The start of the plan line of a chain: `chain ` and the JSON array of the names of its workflows, in order.
const PLAN: &str = "chain ";

/// The script `chain.js` of `links`, whose meta `usage` gives. After the meta, it logs the plan line, the names of the
/// workflows of the chain. Then one block for each workflow runs it on the work item and the start commit, and stops
/// the chain when its status is not the one that exits 0. The last block gives its result, with the subject of the work
/// item.
pub fn script(links: &[Link]) -> String {
    let names: Vec<&str> = links.iter().map(|link| link.workflow.as_str()).collect();
    let plan = format!("{PLAN}{}", serde_json::Value::from(names));
    let mut text = format!(
        "export const meta = {{\n  args: {{ item: {{ type: \"text\", positional: true }} }},\n  worktree: true,\n}}\n\nlog({})\n\nconst {{ item, start }} = args\n",
        quote(&plan)
    );

    for (index, link) in links.iter().enumerate() {
        let step = format!("step{}", index + 1);
        let arg = if link.arg == "item" {
            "item".to_owned()
        } else {
            format!("{}: item", key(&link.arg))
        };
        text.push_str(&format!(
            "\nconst {step} = await run({}, {{ {arg}, start }})\n",
            quote(&link.workflow)
        ));

        if index + 1 < links.len() {
            text.push_str(&format!(
                "if ({step}.status !== {}) return {step}\n",
                quote(&link.done)
            ));
        } else {
            text.push_str(&format!(
                "return {{ ...{step}, subject: subjectOf(item) }}\n"
            ));
        }
    }

    text
}

/// The names of the workflows of a chain, from the plan line that its script logs first, when `steps[0]` is one.
pub fn planned(steps: &[String]) -> Option<Vec<String>> {
    let names = steps.first()?.strip_prefix(PLAN)?;
    serde_json::from_str(names).ok()
}

/// `name` as a key of an object literal: as it is when it is a name of JavaScript, else quoted.
fn key(name: &str) -> String {
    let mut chars = name.chars();
    let word = chars
        .next()
        .is_some_and(|char| char.is_ascii_alphabetic() || char == '_' || char == '$')
        && chars.all(|char| char.is_ascii_alphanumeric() || char == '_' || char == '$');

    if word { name.to_owned() } else { quote(name) }
}

/// `text` as a JSON string, which is also a string of JavaScript.
fn quote(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}
