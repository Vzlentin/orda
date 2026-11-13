use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;

use orda::env::Program;
use orda::meta;
use orda::model::agent::Note;
use orda::model::chain::{self, Link, Meta};
use orda::model::preview::{Text, Usage};

use crate::support::{Sandbox, fixture, output};

/// The meta of the recorded script of `workflow`.
fn recorded(workflow: &str) -> Meta {
    let script = fs::read_to_string(fixture(&format!("scripts/{workflow}.js"))).unwrap();
    meta::parse(&script).unwrap()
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
fn the_meta_of_the_recorded_scripts_gives_their_usage() {
    let campaign = recorded("campaign");
    assert!(campaign.worktree && !campaign.repo);
    assert_eq!(campaign.exit.get("done"), Some(&0));
    assert_eq!(
        campaign.usage(),
        Usage {
            repo: true,
            text: Some(Text::Positional)
        }
    );

    // thermoloop's positional argument is the change, a string, so the work item goes to --item.
    assert_eq!(
        recorded("thermoloop").usage(),
        Usage {
            repo: true,
            text: Some(Text::Option("item".to_owned()))
        }
    );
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
fn the_literal_takes_comments_quotes_escapes_and_trailing_commas() {
    let meta = meta::parse(
        "// a script\nexport const meta = {\n  /* the args */ args: { 'the-item': { type: `text`, label: \"a \\\"b\\\" \\u00e9\", }, n: { type: \"number\", default: -1.5e2 } },\n  exit: { \"done\": 0, stopped: 1, }, // the end\n}\n",
    )
    .unwrap();
    assert_eq!(meta.usage().text, Some(Text::Option("the-item".to_owned())));
    assert_eq!(meta.exit.len(), 2);

    // A script without meta takes no arguments, and a meta that computes is not a literal.
    assert_eq!(meta::parse("return 1").unwrap(), Meta::default());
    assert_eq!(
        meta::parse("// meta\nexport const meta = { args: makeArgs() }"),
        Err("meta: `makeArgs` is not a literal on line 2".to_owned())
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
    node_check(&script, &sandbox.temp);
}

#[test]
fn the_package_is_the_parent_of_the_parent_of_the_real_path_of_the_last_word() {
    let sandbox = Sandbox::new();
    let package = sandbox.home.join("workflows");
    fs::create_dir_all(package.join("src")).unwrap();
    fs::create_dir_all(package.join("dist")).unwrap();
    fs::write(package.join("src/cli.ts"), "").unwrap();
    fs::write(package.join("dist/cli.js"), "").unwrap();
    let mut env = sandbox.env(&sandbox.home);

    // A checkout: node <package>/src/cli.ts.
    env.workflows = Program {
        name: "node".to_owned(),
        args: vec![package.join("src/cli.ts").display().to_string()],
    };
    assert_eq!(meta::package(&env), Some(package.clone()));

    // An install: the link bin/workflows on PATH to <package>/dist/cli.js.
    let bin = sandbox.home.join("bin");
    fs::create_dir(&bin).unwrap();
    symlink(package.join("dist/cli.js"), bin.join("workflows")).unwrap();
    env.workflows = Program::parse(None, "workflows");
    env.path = Some(sandbox.temp.clone().into());
    assert_eq!(meta::package(&env), None);
    env.path = Some(format!("{}:{}", sandbox.temp.display(), bin.display()).into());
    assert_eq!(meta::package(&env), Some(package.clone()));

    // The script of the folder wins over the script of the package.
    let scripts = package.join("workflows/scripts");
    fs::create_dir_all(&scripts).unwrap();
    fs::copy(fixture("scripts/ship.js"), scripts.join("ship.js")).unwrap();
    let folder = sandbox.temp.join("folder");
    fs::create_dir_all(folder.join(".workflows/scripts")).unwrap();
    assert_eq!(
        meta::read(&env, &folder, "ship").unwrap().usage().text,
        Some(Text::Positional)
    );
    fs::copy(
        fixture("scripts/thermoloop.js"),
        folder.join(".workflows/scripts/ship.js"),
    )
    .unwrap();
    assert_eq!(
        meta::read(&env, &folder, "ship").unwrap().usage().text,
        Some(Text::Option("item".to_owned()))
    );
    assert_eq!(
        meta::read(&env, &folder, "rpi"),
        Err("rpi: no script rpi.js".to_owned())
    );
}
