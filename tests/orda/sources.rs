//! The source files: each one says what its module owns, because `AGENTS.md` sends the reader to these lines.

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
