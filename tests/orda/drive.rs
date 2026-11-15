//! The script of the drive, `.workflows/scripts/drive.js`: its syntax, the command line that its `meta` gives, the
//! syntax of its stack check `tools/stack-check.mjs`, and the Pi agent folder that `tools/pi-agent.sh` makes for it.

use std::collections::BTreeMap;
use std::fs;
use std::process::Command;

use orda::meta;
use serde_json::{Value, json};

use crate::chain::node_check;
use crate::support::{Sandbox, output, safe_path};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/scripts/drive.js");
const PI_AGENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/pi-agent.sh");
const STACK_CHECK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/stack-check.mjs");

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

#[test]
fn the_stack_check_of_the_drive_parses() {
    let checked = output(
        Command::new("node").arg("--check").arg(STACK_CHECK),
        "node --check",
    );
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
}

#[test]
fn the_pi_agent_folder_of_the_drive_links_the_credentials_and_lists_no_package() {
    let sandbox = Sandbox::new();
    let user = sandbox.home.join(".pi/agent");
    fs::create_dir_all(&user).unwrap();
    fs::write(
        user.join("auth.json"),
        "{\"claude-pool\":{\"key\":\"secret\"}}\n",
    )
    .unwrap();
    let settings = json!({
        "defaultProvider": "claude-pool",
        "packages": ["npm:@vzlentin/pi-workflows", "npm:@vzlentin/pi-agents", "git:github.com/Vzlentin/pi-black"],
    });
    fs::write(user.join("settings.json"), settings.to_string()).unwrap();
    let folder = sandbox.temp.join("pi-agent");
    let env_file = sandbox.temp.join("env.sh");
    fs::write(&env_file, "export XDG_STATE_HOME=/tmp/state\n").unwrap();

    let made = output(
        Command::new("sh")
            .arg(PI_AGENT)
            .arg(&folder)
            .arg(&env_file)
            .env("HOME", &sandbox.home)
            .env("XDG_CONFIG_HOME", &sandbox.config)
            .env("XDG_STATE_HOME", &sandbox.state)
            .env("PATH", safe_path())
            .env_remove("PI_CODING_AGENT_DIR"),
        "pi-agent.sh",
    );
    assert!(
        made.status.success(),
        "{}",
        String::from_utf8_lossy(&made.stderr)
    );

    let sourced = output(
        Command::new("sh")
            .arg("-c")
            .arg(". \"$1\" && printf '%s' \"$PI_CODING_AGENT_DIR\"")
            .arg("sh")
            .arg(&env_file)
            .env("HOME", &sandbox.home)
            .env("PATH", safe_path())
            .env_remove("PI_CODING_AGENT_DIR"),
        "sh",
    );
    assert_eq!(
        String::from_utf8_lossy(&sourced.stdout),
        folder.to_str().unwrap()
    );

    let written: Value =
        serde_json::from_str(&fs::read_to_string(folder.join("settings.json")).unwrap()).unwrap();
    assert_eq!(written["packages"], json!([]));
    assert_eq!(written["defaultProvider"], "claude-pool");

    let auth = folder.join("auth.json");
    assert!(
        fs::symlink_metadata(&auth)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&auth).unwrap(), user.join("auth.json"));
    let models = folder.join("models.json");
    assert!(
        fs::symlink_metadata(&models)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!models.exists());
}
