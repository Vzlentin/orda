use std::fs;
use std::path::{Path, PathBuf};

use orda::env::Env;
use orda::hosts;
use orda::model::HarnessHost;

use crate::support::{Sandbox, write};

fn host(name: &str, dir: &str) -> HarnessHost {
    HarnessHost {
        name: name.to_owned(),
        dir: PathBuf::from(dir),
    }
}

fn names(hosts: &[HarnessHost]) -> Vec<&str> {
    hosts.iter().map(|host| host.name.as_str()).collect()
}

#[test]
fn reads_the_hosts_in_file_order_then_main() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    sandbox.write_hosts(r#"{ "zeta": "/z", "alpha": "/a/b", "a-1": "/c" }"#);

    assert_eq!(
        hosts::read(&env).unwrap(),
        [
            host("zeta", "/z"),
            host("alpha", "/a/b"),
            host("a-1", "/c"),
            HarnessHost {
                name: "main".to_owned(),
                dir: sandbox.home.clone(),
            },
        ]
    );
}

#[test]
fn reads_only_main_without_a_file() {
    let sandbox = Sandbox::new();
    let hosts = hosts::read(&sandbox.env(&sandbox.home)).unwrap();

    assert_eq!(names(&hosts), ["main"]);
    assert_eq!(hosts[0].dir, sandbox.home);
}

#[test]
fn reads_only_main_beside_a_projects_file() {
    let sandbox = Sandbox::new();
    let old = sandbox.config.join("harness").join("projects.json");
    fs::create_dir_all(old.parent().unwrap()).unwrap();

    for text in [r#"{ "orda": "/orda" }"#, "[]"] {
        fs::write(&old, text).unwrap();

        assert_eq!(
            names(&hosts::read(&sandbox.env(&sandbox.home)).unwrap()),
            ["main"],
            "{text}"
        );
    }
}

#[test]
fn reads_the_file_under_the_home_directory_without_xdg_config_home() {
    let sandbox = Sandbox::new();
    sandbox.write_hosts(r#"{ "other": "/other" }"#);
    let path = write(&sandbox.home.join(".config"), r#"{ "home": "/home" }"#);

    let env = Env {
        config_home: None,
        ..sandbox.env(&sandbox.home)
    };

    assert_eq!(hosts::path(&env), path);
    assert_eq!(names(&hosts::read(&env).unwrap()), ["home", "main"]);
}

#[test]
fn refuses_a_file_that_is_not_an_object_of_valid_names_to_absolute_directories() {
    let long = "a".repeat(33);

    let cases = [
        (
            "[]".to_owned(),
            "is not an object of host names to directories",
        ),
        (
            "null".to_owned(),
            "is not an object of host names to directories",
        ),
        (
            r#""orda""#.to_owned(),
            "is not an object of host names to directories",
        ),
        (r#"{ "Bad": "/x" }"#.to_owned(), "has an invalid host: Bad"),
        (r#"{ "1x": "/x" }"#.to_owned(), "has an invalid host: 1x"),
        (r#"{ "a_b": "/x" }"#.to_owned(), "has an invalid host: a_b"),
        (
            format!(r#"{{ "{long}": "/x" }}"#),
            &format!("has an invalid host: {long}"),
        ),
        (
            r#"{ "main": "/x" }"#.to_owned(),
            "has an invalid host: main",
        ),
        (
            r#"{ "number": 1 }"#.to_owned(),
            "has an invalid host: number",
        ),
        (
            r#"{ "relative": "a/b" }"#.to_owned(),
            "has an invalid host: relative",
        ),
        (
            r#"{ "ok": "/ok", "empty": "" }"#.to_owned(),
            "has an invalid host: empty",
        ),
    ];

    for (text, error) in cases {
        let sandbox = Sandbox::new();
        let path = sandbox.write_hosts(&text);
        let message = hosts::read(&sandbox.env(&sandbox.home))
            .unwrap_err()
            .to_string();

        assert_eq!(message, format!("{} {error}", path.display()), "{text}");
    }
}

#[test]
fn accepts_a_name_of_32_characters() {
    let sandbox = Sandbox::new();
    let name = format!("a{}", "-0".repeat(15) + "z");
    sandbox.write_hosts(&format!(r#"{{ "{name}": "/x" }}"#));

    assert_eq!(name.len(), 32);
    assert_eq!(
        names(&hosts::read(&sandbox.env(&sandbox.home)).unwrap()),
        [name.as_str(), "main"]
    );
}

#[test]
fn gives_the_path_in_the_error_of_a_file_that_does_not_read() {
    let sandbox = Sandbox::new();
    let path = sandbox.write_hosts("{ \"orda\": ");
    let message = hosts::read(&sandbox.env(&sandbox.home))
        .unwrap_err()
        .to_string();
    assert!(
        message.starts_with(&format!("{}: EOF", path.display())),
        "{message}"
    );

    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    let message = hosts::read(&sandbox.env(&sandbox.home))
        .unwrap_err()
        .to_string();
    assert!(
        message.starts_with(&format!("{}: ", path.display())),
        "{message}"
    );
}

#[test]
fn resolves_the_argument_then_harness_host_then_the_longest_directory_then_main() {
    let sandbox = Sandbox::new();

    sandbox.write_hosts(
        r#"{ "foo": "/a/foo", "foo-bar": "/a/foo-bar", "inner": "/a/foo/inner", "same": "/a/foo" }"#,
    );

    let list = hosts::read(&sandbox.env(&sandbox.home)).unwrap();

    let cases = [
        (None, None, "/a/foo", "foo"),
        (None, None, "/a/foo/src", "foo"),
        (None, None, "/a/foo/inner/src", "inner"),
        (None, None, "/a/foo-bar/src", "foo-bar"),
        (None, None, "/a/foobar", "main"),
        (None, None, "/elsewhere", "main"),
        (None, Some("foo-bar"), "/a/foo/inner", "foo-bar"),
        (None, Some("main"), "/a/foo", "main"),
        (Some("inner"), None, "/a/foo-bar", "inner"),
        (Some("inner"), Some("foo-bar"), "/a/foo", "inner"),
        (Some("main"), None, "/a/foo", "main"),
    ];

    for (arg, harness_host, cwd, name) in cases {
        let env = Env {
            harness_host: harness_host.map(String::from),
            ..sandbox.env(cwd.as_ref())
        };

        let index = hosts::resolve(&list, arg, &env).unwrap().current;
        assert_eq!(list[index].name, name, "{arg:?} {harness_host:?} {cwd}");
    }
}

#[test]
fn resolves_the_directory_through_a_symbolic_link_on_either_side() {
    let sandbox = Sandbox::new();
    let real = sandbox.dir("real");
    let inside = real.join("src");
    fs::create_dir(&inside).unwrap();
    let link = sandbox.home.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    for (dir, cwd) in [(&link, inside.clone()), (&real, link.join("src"))] {
        sandbox.write_hosts(
            &serde_json::json!({ "other": sandbox.dir("other"), "proj": dir }).to_string(),
        );
        let list = hosts::read(&sandbox.env(&sandbox.home)).unwrap();

        let index = hosts::resolve(&list, None, &sandbox.env(&cwd))
            .unwrap()
            .current;
        assert_eq!(
            list[index].name,
            "proj",
            "{} in {}",
            cwd.display(),
            dir.display()
        );
    }
}

#[test]
fn refuses_an_unknown_host() {
    let sandbox = Sandbox::new();
    sandbox.write_hosts(r#"{ "foo": "/a/foo" }"#);
    let list = hosts::read(&sandbox.env(&sandbox.home)).unwrap();

    let from_harness = Env {
        harness_host: Some("nope".to_owned()),
        ..sandbox.env(&sandbox.home)
    };

    for (arg, env) in [
        (Some("nope"), sandbox.env(&sandbox.home)),
        (None, from_harness),
    ] {
        let message = hosts::resolve(&list, arg, &env).unwrap_err().to_string();
        assert_eq!(message, "Unknown harness host: nope");
    }
}

#[test]
fn reads_the_branch_of_the_host_directory() {
    let sandbox = Sandbox::new();
    let env = sandbox.env(&sandbox.home);
    let repo = sandbox.dir("repo");
    let outside = sandbox.dir("outside");
    sandbox.repo(&repo, "main");

    let branch = |name: &str, dir: &Path| {
        hosts::branch(
            &HarnessHost {
                name: name.to_owned(),
                dir: dir.to_owned(),
            },
            &env,
        )
    };

    assert_eq!(branch("repo", &repo).as_deref(), Some("main"));
    assert_eq!(branch("outside", &outside), None);
    assert_eq!(branch("missing", &sandbox.home.join("missing")), None);

    sandbox.git(&repo, &["checkout", "-q", "--detach"]);
    assert_eq!(branch("repo", &repo).as_deref(), Some("HEAD"));

    sandbox.repo(&sandbox.home, "home");
    assert_eq!(branch("main", &sandbox.home), None);
    assert_eq!(branch("home", &sandbox.home).as_deref(), Some("home"));
}
