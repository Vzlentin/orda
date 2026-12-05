//! The source files: each one says what its module owns, because `AGENTS.md` sends the reader to these lines, only
//! `src/hosts.rs` names `hosts.json`, which it reads and never writes, and no source, test or doc names a multiplexer
//! or its variables, because `harness place` finds the multiplexer for Orda.

use std::fs;
use std::path::{Path, PathBuf};

/// The Rust files in `dir` and in its folders.
fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
    files
}

#[test]
fn each_source_file_starts_with_what_its_module_owns() {
    let files = rust_files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(!files.is_empty(), "src/ has no Rust file");

    let without: Vec<_> = files
        .iter()
        .filter(|file| !fs::read_to_string(file).unwrap().starts_with("//! "))
        .collect();

    assert!(
        without.is_empty(),
        "these files do not start with a //! line: {without:?}"
    );
}

#[test]
fn only_the_hosts_module_names_hosts_json_and_it_never_writes_a_file() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let hosts = src.join("hosts.rs");

    let text = fs::read_to_string(&hosts).unwrap();
    let writes: Vec<_> = ["fs::write", "File::create", "OpenOptions"]
        .into_iter()
        .filter(|write| text.contains(write))
        .collect();
    assert!(writes.is_empty(), "src/hosts.rs writes with {writes:?}");

    let others: Vec<_> = rust_files(&src)
        .into_iter()
        .filter(|file| *file != hosts)
        .filter(|file| {
            let text = fs::read_to_string(file).unwrap();
            text.contains("\"hosts.json\"") || text.contains("hosts::path(")
        })
        .collect();
    assert!(
        others.is_empty(),
        "these files name hosts.json outside src/hosts.rs: {others:?}"
    );
}

/// The files in `path` and in its folders, or `path` when it is a file.
fn all_files(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return vec![path.to_owned()];
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(path).unwrap() {
        files.extend(all_files(&entry.unwrap().path()));
    }
    files
}

/// Whether `text` has `word` with no letter, digit or `_` just before or after it.
fn has_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(part)
            && !text[at + word.len()..].chars().next().is_some_and(part)
    })
}

#[test]
fn no_source_test_or_doc_names_a_multiplexer_or_its_variables() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let upper = ["MULTI", "PLEXER"].concat();
    // The fake harness prints the error of the real one when no multiplexer is known.
    let allowed = format!("No multiplexer is known: set {upper}");
    let names = [
        ["her", "dr"].concat(),
        ["HC_", "TERMINAL_ID"].concat(),
        ["REX_", "BLOCK"].concat(),
        upper.clone(),
    ];
    let word = ["h", "c"].concat();
    let files: Vec<_> = [
        "src",
        "tests/orda",
        "tests/fixtures/bin",
        "AGENTS.md",
        "README.md",
        "docs/spec.md",
    ]
    .into_iter()
    .flat_map(|path| all_files(&root.join(path)))
    .collect();
    assert!(files.len() > 3, "no files: {files:?}");

    let naming: Vec<_> = files
        .iter()
        .filter(|file| {
            let text = String::from_utf8_lossy(&fs::read(file).unwrap()).replace(&allowed, "");
            names.iter().any(|name| text.contains(name.as_str())) || has_word(&text, &word)
        })
        .collect();
    assert!(
        naming.is_empty(),
        "these files name a multiplexer or its variables: {naming:?}"
    );
}
