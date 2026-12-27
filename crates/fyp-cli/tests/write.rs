//! Every `fyp` command that writes: an existing file is refused without
//! `--force` and keeps its bytes and its date; with `--force` it is
//! replaced; no temporary file is ever left beside it. Goes through the
//! binary.
//!
//! `fyp run` needs `plugins/merge/module.wasm` (`python
//! tools/build_modules.py`); its case is skipped without it unless
//! `FYP_REQUIRE_MODULES` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use fyp_core::document::Document;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> PathBuf {
    root().join("tests/fixtures").join(name)
}

/// An empty directory of this test run, removed by the caller.
fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fyp-write-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn fyp(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fyp"))
        .current_dir(root())
        .args(args)
        .output()
        .expect("run fyp")
}

/// Every name in `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn modules_built() -> bool {
    if root().join("plugins/merge/module.wasm").is_file() {
        return true;
    }
    assert!(
        std::env::var_os("FYP_REQUIRE_MODULES").is_none(),
        "plugins/merge/module.wasm missing: run python tools/build_modules.py"
    );
    eprintln!(
        "plugins/merge/module.wasm not built (python tools/build_modules.py): fyp run skipped"
    );
    false
}

/// What is written by `command`, run with `output` as its file: refused
/// while `output` exists, unless `--force` is added.
fn refuses_then_replaces(why: &str, command: &[&Path], output: &Path) {
    let dir = output.parent().unwrap();
    let old = b"%PDF-1.7 not mine to replace".to_vec();
    std::fs::write(output, &old).unwrap();
    let date = std::fs::metadata(output).unwrap().modified().unwrap();
    let before = names(dir);

    let result = fyp(command);
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    assert!(!result.status.success(), "{why}: written over");
    assert!(
        stderr.contains(&output.display().to_string()),
        "{why}: {stderr}"
    );
    assert!(stderr.contains("--force"), "{why}: {stderr}");
    assert_eq!(std::fs::read(output).unwrap(), old, "{why}");
    assert_eq!(
        std::fs::metadata(output).unwrap().modified().unwrap(),
        date,
        "{why}"
    );
    assert_eq!(names(dir), before, "{why}");

    let mut forced = command.to_vec();
    forced.push(Path::new("--force"));
    let result = fyp(&forced);
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    assert!(result.status.success(), "{why} --force: {stderr}");
    let written = std::fs::read(output).unwrap();
    let doc = Document::open(&written).unwrap();
    assert_eq!(doc.reconstructed(), None, "{why}");
    assert_eq!(doc.relocated_startxref(), None, "{why}");
    assert_eq!(names(dir), before, "{why}: a temporary file is left");
}

#[test]
fn every_writing_command_refuses_an_existing_file_without_force() {
    let dir = temp_dir("force");
    let out = dir.join("sortie.pdf");
    let (minimal, mixed) = (fixture("minimal.pdf"), fixture("mixed12.pdf"));
    let p = Path::new;
    let cases: Vec<(&str, Vec<&Path>)> = vec![
        ("rewrite", vec![p("rewrite"), &minimal, &out]),
        ("merge", vec![p("merge"), &minimal, &mixed, p("-o"), &out]),
        (
            "pages extract",
            vec![p("pages"), p("extract"), &mixed, p("1-3"), p("-o"), &out],
        ),
        (
            "pages delete",
            vec![p("pages"), p("delete"), &mixed, p("2"), p("-o"), &out],
        ),
        (
            "pages rotate",
            vec![
                p("pages"),
                p("rotate"),
                &mixed,
                p("2"),
                p("--degrees"),
                p("90"),
                p("-o"),
                &out,
            ],
        ),
    ];
    for (why, command) in &cases {
        refuses_then_replaces(why, command, &out);
    }
    if modules_built() {
        refuses_then_replaces(
            "run merge",
            &[
                p("run"),
                p("merge"),
                p("--allow-unsigned"),
                &minimal,
                &mixed,
                p("-o"),
                &out,
            ],
            &out,
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// `fyp split` checks every part before it writes the first: one part
/// that exists stops the whole split, and no other part is written.
#[test]
fn split_refuses_an_existing_part_before_writing_any() {
    let dir = temp_dir("split");
    let parts = dir.join("parties");
    std::fs::create_dir_all(&parts).unwrap();
    let second = parts.join("mixed12-005-008.pdf");
    std::fs::write(&second, b"old part").unwrap();
    let mixed = fixture("mixed12.pdf");
    let p = Path::new;
    let command = [p("split"), &mixed, p("--every"), p("4"), p("-o"), &parts];

    let result = fyp(&command);
    let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
    assert!(!result.status.success());
    assert!(stderr.contains("mixed12-005-008.pdf"), "{stderr}");
    assert!(stderr.contains("--force"), "{stderr}");
    assert_eq!(names(&parts), ["mixed12-005-008.pdf"]);
    assert_eq!(std::fs::read(&second).unwrap(), b"old part");

    let mut forced = command.to_vec();
    forced.push(p("--force"));
    let result = fyp(&forced);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_eq!(
        names(&parts),
        [
            "mixed12-001-004.pdf",
            "mixed12-005-008.pdf",
            "mixed12-009-012.pdf"
        ]
    );
    let written = std::fs::read(&second).unwrap();
    assert_eq!(Document::open(&written).unwrap().page_count().unwrap(), 4);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two equal ranges would name one part twice: the split is refused
/// before anything is written, with or without `--force`.
#[test]
fn split_refuses_two_ranges_giving_the_same_part_before_writing_any() {
    let dir = temp_dir("same-part");
    let parts = dir.join("parties");
    let mixed = fixture("mixed12.pdf");
    let p = Path::new;
    for force in [false, true] {
        let mut command = vec![
            p("split"),
            &mixed,
            p("--ranges"),
            p("1-3,4,1-3"),
            p("-o"),
            &parts,
        ];
        if force {
            command.push(p("--force"));
        }
        let result = fyp(&command);
        let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
        assert!(!result.status.success(), "force {force}");
        assert!(
            stderr.contains("la plage 1-3 est demandée deux fois"),
            "{stderr}"
        );
        assert!(!parts.exists(), "force {force}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A page typed twice is refused by the command line itself, in French
/// and from 1, before the core is called; nothing is written.
#[test]
fn a_page_typed_twice_is_refused_from_one_and_nothing_is_written() {
    let dir = temp_dir("twice");
    let out = dir.join("sortie.pdf");
    let mixed = fixture("mixed12.pdf");
    let p = Path::new;
    for command in [
        vec![p("pages"), p("extract"), &mixed, p("3,3"), p("-o"), &out],
        vec![p("pages"), p("delete"), &mixed, p("3,3"), p("-o"), &out],
        vec![
            p("pages"),
            p("rotate"),
            &mixed,
            p("3,3"),
            p("--degrees"),
            p("90"),
            p("-o"),
            &out,
        ],
    ] {
        let result = fyp(&command);
        let stderr = String::from_utf8_lossy(&result.stderr).into_owned();
        assert!(!result.status.success(), "{command:?}");
        assert!(
            stderr.contains("la page 3 est demandée deux fois"),
            "{command:?}: {stderr}"
        );
        assert!(!stderr.contains("more than once"), "{command:?}: {stderr}");
        assert!(names(&dir).is_empty(), "{command:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
