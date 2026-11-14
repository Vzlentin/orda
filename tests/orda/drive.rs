//! The script of the drive, `.workflows/scripts/drive.js`: its syntax and the command line that its `meta` gives.

use std::collections::BTreeMap;
use std::fs;

use orda::meta;

use crate::chain::node_check;
use crate::support::Sandbox;

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/scripts/drive.js");

#[test]
fn the_drive_script_parses_and_takes_its_options_with_no_repo() {
    let script = fs::read_to_string(SCRIPT).unwrap();
    node_check(&script, &Sandbox::new().temp);

    let meta = meta::parse(&script).unwrap();
    let kinds: Vec<(&str, &str)> = meta
        .args
        .iter()
        .map(|(name, arg)| (name.as_str(), arg.kind.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("budget", "number"),
            ("contract", "string"),
            ("harness", "string"),
            ("repo", "string"),
            ("workflows", "string"),
        ]
    );
    assert!(meta.args.values().all(|arg| !arg.positional));
    assert!(!meta.repo && !meta.worktree);
    assert_eq!(
        meta.exit,
        BTreeMap::from([("failed".to_owned(), 1), ("passed".to_owned(), 0)])
    );
}
