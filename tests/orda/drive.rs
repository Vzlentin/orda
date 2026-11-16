//! The script of the drive, `.workflows/scripts/drive.js`: its syntax, the store that it seeds from
//! `tools/drive-store.json`, the syntax of its stack check `tools/stack-check.mjs`, the Pi agent folder that
//! `tools/pi-agent.sh` makes for it, and the folders of the drive that `tools/drive-folder.sh` makes and removes.

use std::fs;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::{Value, json};

use crate::chain::node_check;
use crate::support::{Sandbox, output, safe_path};

const SCRIPT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/.workflows/scripts/drive.js");
const PI_AGENT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/pi-agent.sh");
const STACK_CHECK: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/stack-check.mjs");
const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/drive-folder.sh");
const SEED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/drive-store.json");

#[test]
fn the_drive_script_parses() {
    let script = fs::read_to_string(SCRIPT).unwrap();
    node_check(&script, &Sandbox::new().temp);
}

#[test]
fn the_seed_store_of_the_drive_has_one_received_message() {
    let seed: Value = serde_json::from_str(&fs::read_to_string(SEED).unwrap()).unwrap();
    let keys = [
        "version",
        "persons",
        "threads",
        "rules",
        "lastRule",
        "held",
        "parleys",
        "asks",
        "todos",
        "callerTodos",
    ];
    let mut found: Vec<&str> = seed
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    found.sort_unstable();
    let mut wanted = keys.to_vec();
    wanted.sort_unstable();
    assert_eq!(found, wanted);
    assert_eq!(seed["version"], 1);
    assert_eq!(seed["lastRule"], 0);
    for list in ["rules", "held", "parleys", "asks", "todos", "callerTodos"] {
        assert_eq!(seed[list], json!([]), "{list}");
    }

    let persons = seed["persons"].as_array().unwrap();
    assert_eq!(persons.len(), 1);
    let person = &persons[0]["id"];
    let threads = seed["threads"].as_array().unwrap();
    assert_eq!(threads.len(), 1);
    let thread = &threads[0];
    assert_eq!(thread["persons"], json!([person]));
    let messages = thread["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    let message = &messages[0];
    assert_eq!(message["thread"], thread["id"]);
    assert_eq!(&message["from"], person);
    assert_eq!(message["direction"], "in");
    assert_eq!(message["state"], "received");
    assert!(message.get("changed").is_none());
}

#[test]
fn the_drive_seeds_the_store_before_the_stack_check() {
    let script = fs::read_to_string(SCRIPT).unwrap();
    assert!(script.contains("tools/drive-store.json"));
    let load = script
        .find("store load")
        .expect("drive.js runs no store load");
    let check = script
        .find("--project ${PROJECT} tree")
        .expect("drive.js starts no host");
    assert!(load < check, "the store load comes after the host starts");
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

/// A run ID of the drive that only the test `name` of this process uses.
fn run_id(name: &str) -> String {
    format!("orda-test-{}-{name}", std::process::id())
}

/// `tools/drive-folder.sh` with `args`, in the `HOME` of `sandbox`, and with `state` as `XDG_STATE_HOME` when given.
fn drive_folder(sandbox: &Sandbox, state: Option<&Path>, args: &[&str]) -> Output {
    let mut command = Command::new("sh");
    command
        .arg(FOLDER)
        .args(args)
        .env("HOME", &sandbox.home)
        .env("XDG_CONFIG_HOME", &sandbox.config)
        .env("PATH", safe_path());
    match state {
        Some(state) => command.env("XDG_STATE_HOME", state),
        None => command.env_remove("XDG_STATE_HOME"),
    };
    output(&mut command, "drive-folder.sh")
}

/// The stdout lines of `done`, which must have exited 0.
fn lines(done: &Output) -> Vec<String> {
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    String::from_utf8_lossy(&done.stdout)
        .lines()
        .map(str::to_owned)
        .collect()
}

/// The folders `S` and `T` that `open` prints for `run`.
fn open(sandbox: &Sandbox, state: Option<&Path>, run: &str) -> (PathBuf, PathBuf) {
    let printed = lines(&drive_folder(sandbox, state, &["open", run]));
    assert_eq!(printed.len(), 2, "{printed:?}");
    (PathBuf::from(&printed[0]), PathBuf::from(&printed[1]))
}

/// The names of the entries of `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Makes in `s` the answers of the tester and the other things of a drive.
fn fill(s: &Path) {
    fs::write(s.join("answer-path.md"), "## path\n").unwrap();
    fs::write(s.join("answer-contract.md"), "## findings\n").unwrap();
    fs::write(s.join("env.sh"), "export A=1\n").unwrap();
    fs::create_dir_all(s.join("repo/.git")).unwrap();
    fs::write(s.join("state/host.log"), "log\n").unwrap();
}

#[test]
fn the_drive_folder_is_in_the_folder_of_the_run_and_its_sockets_in_tmp() {
    let sandbox = Sandbox::new();
    let run = run_id("open");

    let (s, t) = open(&sandbox, Some(&sandbox.state), &run);
    assert_eq!(s, sandbox.state.join(format!("workflows/runs/{run}/drive")));
    assert_eq!(t, PathBuf::from(format!("/tmp/drive-{run}")));
    assert!(s.join("state").is_dir());
    assert_eq!(fs::read_link(t.join("state")).unwrap(), s.join("state"));
    lines(&drive_folder(
        &sandbox,
        Some(&sandbox.state),
        &["close", &run, "failed"],
    ));
    assert!(!t.exists());

    let (s, t) = open(&sandbox, None, &run);
    assert_eq!(
        s,
        sandbox
            .home
            .join(format!(".local/state/workflows/runs/{run}/drive"))
    );
    lines(&drive_folder(&sandbox, None, &["close", &run, "failed"]));
    assert!(!t.exists());
}

#[test]
fn the_sockets_of_the_drive_stay_short_with_a_long_state_folder() {
    let sandbox = Sandbox::new();
    let state = sandbox.temp.join("s".repeat(120));
    assert!(state.as_os_str().len() > 120);
    let run = run_id("long");

    let (s, t) = open(&sandbox, Some(&state), &run);
    let term = t.join("term.sock");
    let host = t.join("state/harness/qa/host.sock");
    fs::create_dir_all(host.parent().unwrap()).unwrap();
    for sock in [&term, &host] {
        assert!(sock.as_os_str().len() < 104, "{}", sock.display());
    }
    let _term = UnixListener::bind(&term).unwrap();
    let _host = UnixListener::bind(&host).unwrap();
    assert!(s.join("state/harness/qa/host.sock").exists());

    lines(&drive_folder(
        &sandbox,
        Some(&state),
        &["close", &run, "failed"],
    ));
    assert!(!t.exists());
}

#[test]
fn a_drive_that_passes_keeps_only_the_answers() {
    let sandbox = Sandbox::new();
    let run = run_id("passed");
    let (s, t) = open(&sandbox, Some(&sandbox.state), &run);
    fill(&s);

    let kept = lines(&drive_folder(
        &sandbox,
        Some(&sandbox.state),
        &["close", &run, "passed"],
    ));
    assert_eq!(names(&s), ["answer-contract.md", "answer-path.md"]);
    assert!(!t.exists());
    let answers = [s.join("answer-contract.md"), s.join("answer-path.md")];
    assert_eq!(kept, answers.map(|file| file.to_str().unwrap().to_owned()));
}

#[test]
fn a_drive_that_fails_keeps_all_of_its_state() {
    let sandbox = Sandbox::new();
    let run = run_id("failed");
    let (s, t) = open(&sandbox, Some(&sandbox.state), &run);
    fill(&s);

    let kept = lines(&drive_folder(
        &sandbox,
        Some(&sandbox.state),
        &["close", &run, "failed"],
    ));
    assert_eq!(
        names(&s),
        [
            "answer-contract.md",
            "answer-path.md",
            "env.sh",
            "repo",
            "state"
        ]
    );
    assert_eq!(
        fs::read_to_string(s.join("state/host.log")).unwrap(),
        "log\n"
    );
    assert!(!t.exists());
    let answers = [s.join("answer-contract.md"), s.join("answer-path.md")];
    assert_eq!(kept, answers.map(|file| file.to_str().unwrap().to_owned()));
}

#[test]
fn the_drive_folder_refuses_a_bad_run_and_removes_nothing() {
    let sandbox = Sandbox::new();
    let runs = sandbox.state.join("workflows/runs");
    // The folders that a bad run ID would name if the helper took it as a path.
    let marks = [
        runs.join("drive/keep"),
        sandbox.state.join("workflows/x/drive/keep"),
        runs.join("a/b/drive/keep"),
    ];
    for mark in &marks {
        fs::create_dir_all(mark.parent().unwrap()).unwrap();
        fs::write(mark, "").unwrap();
    }

    for run in ["", "../x", "a/b"] {
        for args in [vec!["open", run], vec!["close", run, "passed"]] {
            let done = drive_folder(&sandbox, Some(&sandbox.state), &args);
            assert!(!done.status.success(), "{args:?}");
            assert!(done.stdout.is_empty(), "{args:?}");
        }
    }
    for mark in &marks {
        assert!(mark.exists(), "{}", mark.display());
    }
    assert!(
        !sandbox
            .state
            .join("workflows/runs/a/b/drive/state")
            .exists()
    );
}
