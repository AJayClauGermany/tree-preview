//! Compares `/F` and `/A` with the `tree` command of Windows.

#![cfg(windows)]

use std::fs;
use std::path::Path;
use std::process::Command;

/// Runs in `dir` and returns the lines below the root, without trailing spaces.
fn run(program: &str, args: &[&str], dir: &Path, headers: usize) -> Vec<String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .skip(headers)
        .map(|line| line.trim_end().to_owned())
        .collect()
}

#[test]
fn matches_the_tree_of_windows() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    for d in ["a/deep/er", "B", "empty", ".dot", "z/only"] {
        fs::create_dir_all(root.join(d)).unwrap();
    }
    for f in [
        "one.txt",
        "Two.txt",
        ".hidden",
        "a/x",
        "a/Y",
        "a/deep/file",
        "B/b",
        "z/only/child",
    ] {
        fs::write(root.join(f), "").unwrap();
    }
    // Found in the system directory, so not whatever else is called tree.
    let system = std::env::var("SystemRoot").unwrap();
    let theirs = format!("{system}\\System32\\tree.com");
    for args in [&["/A"][..], &["/F", "/A"], &["/f", "/a"]] {
        // It starts with the name and the serial number of the volume.
        let expected = run(&theirs, args, &root, 3);
        let actual = run(env!("CARGO_BIN_EXE_tree-preview"), args, &root, 1);
        assert!(!expected.is_empty());
        assert_eq!(expected.join("\n"), actual.join("\n"), "{args:?}");
    }
}

#[test]
fn hidden_files_are_left_out() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["shown", "secret"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    let status = Command::new("attrib")
        .args(["+h", "secret"])
        .current_dir(dir.path())
        .status();
    assert!(status.unwrap().success());
    let list = |args: &[&str]| run(env!("CARGO_BIN_EXE_tree-preview"), args, dir.path(), 1);
    assert!(!list(&["/F"]).join("\n").contains("secret"));
    assert!(!list(&[]).join("\n").contains("secret"));
    assert!(list(&["-a"]).join("\n").contains("secret"));
}

#[test]
fn unix_metadata_is_refused() {
    let output = Command::new(env!("CARGO_BIN_EXE_tree-preview"))
        .arg("-u")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
}
