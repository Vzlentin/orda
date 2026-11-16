use std::fs;
use std::path::Path;
use std::process::Command;

use orda::model::agent::Note;
use orda::model::chain::{self, Link, Meta, Placement};
use orda::model::preview::{Script, Text, Usage};

use crate::support::{BAD, Sandbox, fixture, output, scripts};

/// The meta of `workflow` in the fixture of `workflows outline --json`.
fn recorded(workflow: &str) -> Meta {
    match scripts(&[workflow]).remove(0) {
        Script::Good(outline) => outline.meta,
        bad => panic!("{bad:?}"),
    }
}

fn link(workflow: &str, arg: &str, done: &str) -> Link {
    Link {
        workflow: workflow.to_owned(),
        arg: arg.to_owned(),
        done: done.to_owned(),
    }
}

/// Checks the syntax of `script` with `node --check`, in the body of an async function, as workflows runs a script
/// without its `export`.
pub fn node_check(script: &str, dir: &Path) {
    let body = script.replacen("export const meta", "const meta", 1);
    let path = dir.join("chain.cjs");
    fs::write(&path, format!("async function chain() {{\n{body}}}\n")).unwrap();
    let output = output(
        Command::new("node").arg("--check").arg(&path),
        "node --check",
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_meta_of_the_catalog_gives_their_usage() {
    let campaign = recorded("campaign");
    assert_eq!(campaign.placement, Placement::Worktree);
    assert_eq!(campaign.exit.get("done"), Some(&0));
    assert_eq!(
        campaign.usage(),
        Usage {
            repo: true,
            text: Some(Text::Positional)
        }
    );

    // thermoloop's positional argument is the change, a string, so the work item goes to --item.
    let thermoloop = recorded("thermoloop");
    assert_eq!(thermoloop.placement, Placement::Repo);
    assert_eq!(
        thermoloop.usage(),
        Usage {
            repo: true,
            text: Some(Text::Option("item".to_owned()))
        }
    );
    assert_eq!(recorded("implement").placement, Placement::Here);
    assert_eq!(
        recorded("implement").usage(),
        Usage {
            repo: false,
            text: Some(Text::Positional)
        }
    );
    assert_eq!(recorded("optimize").usage(), Usage::default());
}

#[test]
fn an_entry_of_the_catalog_is_a_good_meta_with_its_outline_or_the_error_of_a_bad_meta() {
    let catalog: Vec<Script> =
        serde_json::from_str(&fs::read_to_string(fixture("new/outline.json")).unwrap()).unwrap();
    let workflows: Vec<&str> = catalog.iter().map(Script::workflow).collect();
    assert_eq!(
        workflows,
        [
            "campaign",
            "fix",
            "implement",
            "judge",
            "optimize",
            "rpi",
            "ship",
            "thermoloop"
        ]
    );
    assert!(
        catalog
            .iter()
            .all(|script| matches!(script, Script::Good(_)))
    );

    let ship: Script =
        serde_json::from_str(&fs::read_to_string(fixture("new/outline-ship.json")).unwrap())
            .unwrap();
    let Script::Good(ship) = ship else {
        panic!("{ship:?}")
    };
    assert_eq!(ship.workflow, "ship");
    assert_eq!(
        ship.labels(),
        "research ─ plan ─ implement ─ review, in rounds ─ judge ─ commit"
    );
    assert_eq!(ship.meta.placement, Placement::Worktree);

    let bad: Script =
        serde_json::from_str(&fs::read_to_string(fixture("new/outline-bad.json")).unwrap())
            .unwrap();
    assert_eq!(
        bad,
        Script::Bad {
            workflow: "bad".to_owned(),
            error: BAD.to_owned(),
        }
    );
}

#[test]
fn a_workflow_is_in_a_chain_with_one_work_item_and_one_status_that_exits_0() {
    assert_eq!(
        chain::link("campaign", &recorded("campaign")),
        Ok(link("campaign", "goal", "done"))
    );
    assert_eq!(
        chain::link("thermoloop", &recorded("thermoloop")),
        Ok(link("thermoloop", "item", "approved"))
    );
    assert_eq!(
        chain::link("optimize", &recorded("optimize")),
        Err(Note::Hint("optimize takes no work item".to_owned()))
    );

    let mut two = recorded("ship");
    two.exit.insert("merged".to_owned(), 0);
    assert_eq!(
        chain::link("ship", &two),
        Err(Note::Hint("ship has 2 statuses that exit 0".to_owned()))
    );
    two.exit.clear();
    assert_eq!(
        chain::link("ship", &two),
        Err(Note::Hint("ship has no status that exits 0".to_owned()))
    );
    let mut texts = recorded("thermoloop");
    texts
        .args
        .insert("change".to_owned(), texts.args["item"].clone());
    assert_eq!(
        chain::link("thermoloop", &texts),
        Err(Note::Hint("thermoloop takes 2 work items".to_owned()))
    );
}

#[test]
fn the_script_of_a_chain_runs_each_workflow_and_stops_on_a_status_that_does_not_exit_0() {
    let sandbox = Sandbox::new();
    let script = chain::script(&[
        link("campaign", "goal", "done"),
        link("thermoloop", "item", "approved"),
    ]);
    assert_eq!(
        script,
        r#"export const meta = {
  args: { item: { type: "text", positional: true } },
  worktree: true,
}

log("chain [\"campaign\",\"thermoloop\"]")

const { item, start } = args

const step1 = await run("campaign", { goal: item, start })
if (step1.status !== "done") return step1

const step2 = await run("thermoloop", { item, start })
return { ...step2, subject: subjectOf(item) }
"#
    );
    node_check(&script, &sandbox.temp);

    // An argument that is not a name of JavaScript, and a name and a status with quotes, are quoted.
    let script = chain::script(&[
        link("a\"b", "the-item", "ok\""),
        link("ship", "item", "shipped"),
    ]);
    assert!(script.contains(r#"await run("a\"b", { "the-item": item, start })"#));
    assert!(script.contains(r#"if (step1.status !== "ok\"") return step1"#));
    assert!(script.contains(r#"log("chain [\"a\\\"b\",\"ship\"]")"#));
    node_check(&script, &sandbox.temp);
}
