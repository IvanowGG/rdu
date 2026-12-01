//! End-to-end tests that run the `rdu` binary against temporary directory trees.

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

fn write(root: &Path, rel: &str, bytes: usize) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![b'x'; bytes]).unwrap();
}

/// project/
///   big.iso          100 KiB
///   src/main.rs       20 KiB
///   src/util/a.rs      4 KiB
///   logs/app.log      30 KiB
///   logs/old.log      10 KiB
///   .cache/blob       50 KiB
///   notes.txt        100 B
fn fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "big.iso", 100 * 1024);
    write(root, "src/main.rs", 20 * 1024);
    write(root, "src/util/a.rs", 4 * 1024);
    write(root, "logs/app.log", 30 * 1024);
    write(root, "logs/old.log", 10 * 1024);
    write(root, ".cache/blob", 50 * 1024);
    write(root, "notes.txt", 100);
    dir
}

fn rdu() -> Command {
    let mut cmd = Command::cargo_bin("rdu").unwrap();
    cmd.env_remove("NO_COLOR");
    cmd
}

fn stdout_of(cmd: &mut Command) -> String {
    let out = cmd.assert().success().get_output().stdout.clone();
    String::from_utf8(out).unwrap()
}

#[test]
fn tree_is_sorted_by_size_with_totals() {
    let dir = fixture();
    let out = stdout_of(rdu().arg(dir.path()).args(["--color", "never"]));
    let lines: Vec<&str> = out.lines().collect();

    assert!(
        lines[0].contains("214 KiB") && lines[0].contains("100.0%"),
        "{out}"
    );
    assert!(lines[1].ends_with("├── big.iso"), "{out}");
    assert!(lines[2].ends_with("├── .cache/"), "{out}");
    assert!(lines[4].ends_with("├── logs/"), "{out}");
    assert!(out.contains("│   └── util/"), "{out}");
    assert!(out.contains("└── notes.txt"), "{out}");
    assert!(out.contains("in 7 files"), "{out}");
    assert!(!out.contains('\x1b'), "no ANSI codes with --color never");
}

#[test]
fn depth_limits_the_tree() {
    let dir = fixture();
    let out = stdout_of(rdu().arg(dir.path()).args(["-d", "1", "--color", "never"]));
    assert!(out.contains("src/"));
    assert!(!out.contains("main.rs"), "{out}");
}

#[test]
fn limit_folds_remaining_entries() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-d", "1", "-n", "2", "--color", "never"]),
    );
    assert!(out.contains("… 3 more entries"), "{out}");
}

#[test]
fn exclude_globs_and_hidden() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-e", "*.log", "-e", "big.iso", "--color", "never"]),
    );
    assert!(
        !out.contains("app.log") && !out.contains("big.iso"),
        "{out}"
    );
    assert!(out.contains("3 excluded"), "{out}");

    let out = stdout_of(rdu().arg(dir.path()).args(["-H", "--color", "never"]));
    assert!(!out.contains(".cache"), "{out}");

    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-e", "src/util", "--color", "never"]),
    );
    assert!(
        out.contains("main.rs") && !out.contains("a.rs"),
        "relative path globs: {out}"
    );
}

#[test]
fn top_files_lists_largest_files() {
    let dir = fixture();
    let out =
        stdout_of(
            rdu()
                .arg(dir.path())
                .args(["--files-only", "--top", "3", "--color", "never"]),
        );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "Largest 3 files:");
    assert!(lines[1].ends_with("big.iso"), "{out}");
    assert!(lines[2].ends_with(".cache/blob"), "{out}");
    assert!(lines[3].ends_with("logs/app.log"), "{out}");
    assert!(!out.contains("├──"), "--files-only hides the tree");
}

#[test]
fn min_size_hides_small_entries() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-m", "15K", "--color", "never"]),
    );
    assert!(
        !out.contains("notes.txt") && !out.contains("old.log"),
        "{out}"
    );
    assert!(out.contains("main.rs"));
}

#[test]
fn json_output_is_valid_and_pruned() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["--json", "-d", "1", "--top", "2"]),
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["size"], 219_236);
    assert_eq!(v["files"], 7);
    assert_eq!(v["tree"]["kind"], "dir");
    let children = v["tree"]["children"].as_array().unwrap();
    assert_eq!(children[0]["name"], "big.iso");
    assert!(
        children.iter().all(|c| c.get("children").is_none()),
        "depth 1 prunes grandchildren"
    );
    let top = v["top"].as_array().unwrap();
    assert_eq!(top.len(), 2);
    assert_eq!(top[1]["path"], ".cache/blob");
}

#[test]
fn colors_when_forced() {
    let dir = fixture();
    let out = stdout_of(rdu().arg(dir.path()).args(["--color", "always"]));
    assert!(out.contains("\x1b[1;34m"), "directories should be blue");
}

#[test]
fn single_file_argument() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path().join("big.iso"))
            .args(["--color", "never"]),
    );
    assert!(
        out.contains("100 KiB") && out.contains("in 1 file,"),
        "{out}"
    );
}

#[test]
fn errors_are_reported() {
    rdu()
        .arg("definitely/not/here")
        .assert()
        .failure()
        .stderr(predicate::str::contains("no such file or directory"));

    rdu()
        .args([".", "-e", "a{b"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid --exclude pattern"));

    rdu()
        .args([".", "-m", "lots"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("invalid size"));
}

#[test]
fn threads_option_gives_same_result() {
    let dir = fixture();
    let one = stdout_of(rdu().arg(dir.path()).args(["-j", "1", "--json"]));
    let many = stdout_of(rdu().arg(dir.path()).args(["-j", "8", "--json"]));
    assert_eq!(one, many);
}

#[test]
fn version_flag() {
    rdu()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("rdu 1."));
}

#[test]
fn sort_by_name_and_files() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-d", "1", "--sort", "name", "--color", "never"]),
    );
    let names: Vec<&str> = out
        .lines()
        .skip(1)
        .take_while(|l| !l.is_empty())
        .map(|l| l.rsplit(' ').next().unwrap())
        .collect();
    assert_eq!(
        names,
        [".cache/", "big.iso", "logs/", "notes.txt", "src/"],
        "{out}"
    );

    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-d", "1", "-s", "files", "--color", "never"]),
    );
    let second = out.lines().nth(1).unwrap();
    assert!(
        second.ends_with("logs/") || second.ends_with("src/"),
        "{out}"
    );
}

#[test]
fn by_extension_breakdown() {
    let dir = fixture();
    let out = stdout_of(
        rdu()
            .arg(dir.path())
            .args(["-d", "0", "-x", "--color", "never"]),
    );
    assert!(out.contains("Size by file type:"), "{out}");
    let ext_lines: Vec<&str> = out
        .lines()
        .skip_while(|l| !l.starts_with("Size by file type"))
        .skip(1)
        .take_while(|l| !l.is_empty())
        .collect();
    assert!(
        ext_lines[0].contains(".iso") && ext_lines[0].ends_with("1 file"),
        "{out}"
    );
    assert!(
        ext_lines
            .iter()
            .any(|l| l.contains(".log") && l.ends_with("2 files")),
        "{out}"
    );

    let json = stdout_of(rdu().arg(dir.path()).args(["--json", "--by-ext", "2"]));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let exts = v["extensions"].as_array().unwrap();
    assert_eq!(exts.len(), 2);
    assert_eq!(exts[0]["ext"], ".iso");
    assert_eq!(exts[1]["ext"], "(none)"); // .cache/blob, 50 KiB
}

#[cfg(unix)]
#[test]
fn hard_links_are_counted_once() {
    let dir = fixture();
    fs::hard_link(dir.path().join("big.iso"), dir.path().join("big-copy.iso")).unwrap();
    let json = stdout_of(rdu().arg(dir.path()).arg("--json"));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["size"], 219_236, "the second link must not add 100 KiB");
    assert_eq!(v["hardlinks"], 1);
    assert_eq!(v["files"], 8);
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_followed() {
    let dir = fixture();
    std::os::unix::fs::symlink(dir.path().join("src"), dir.path().join("src-link")).unwrap();
    let out = stdout_of(rdu().arg(dir.path()).args(["-d", "1", "--color", "never"]));
    assert!(out.contains("src-link@"), "{out}");
    assert!(
        out.contains("214 KiB 100.0%"),
        "symlinked tree must not be counted: {out}"
    );
}
