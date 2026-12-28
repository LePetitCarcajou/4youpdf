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

fn holds(bytes: &[u8], marker: &str) -> bool {
    bytes.windows(marker.len()).any(|w| w == marker.as_bytes())
}

/// `leftovers.pdf` marks every piece of data with the page it holds to
/// (`tests/fixtures/README.md`).
#[test]
fn a_copy_of_some_pages_leaves_the_rest_out_and_says_so() {
    let dir = temp_dir("leftovers");
    let source = fixture("leftovers.pdf");
    let said = |output: &Output| String::from_utf8_lossy(&output.stderr).into_owned();

    let one = dir.join("one.pdf");
    let output = fyp(&[
        Path::new("pages"),
        Path::new("extract"),
        &source,
        Path::new("1"),
        Path::new("-o"),
        &one,
    ]);
    assert!(output.status.success(), "{}", said(&output));
    let bytes = std::fs::read(&one).unwrap();
    assert!(holds(&bytes, "MARK-P1-FIELD"));
    for marker in ["MARK-P2", "MARK-P3", "MARK-DOC"] {
        assert!(!holds(&bytes, marker), "{marker} was left in");
    }
    let text = said(&output);
    for line in [
        "non repris   3 champs de formulaire sans case sur une page gardée",
        "non repris   2 éléments de structure sans contenu sur une page gardée",
        "non repris   3 signets qui ne mènent à aucune page gardée",
        "non repris   les pièces jointes du document",
        "non repris   les scripts et actions du document",
        "non repris   des rubriques du document : /Names/Pages, /PieceInfo, /AcroForm/XFA",
    ] {
        assert!(text.contains(line), "« {line} » missing from:\n{text}");
    }

    let rest = dir.join("rest.pdf");
    let output = fyp(&[
        Path::new("pages"),
        Path::new("delete"),
        &source,
        Path::new("1"),
        Path::new("-o"),
        &rest,
    ]);
    assert!(output.status.success(), "{}", said(&output));
    let bytes = std::fs::read(&rest).unwrap();
    assert!(holds(&bytes, "MARK-P2-FIELD") && holds(&bytes, "MARK-P3-FIELD"));
    assert!(!holds(&bytes, "MARK-P1-") && !holds(&bytes, "MARK-DOC"));
    assert!(said(&output).contains("non repris"));

    let parts = dir.join("parts");
    let output = fyp(&[
        Path::new("split"),
        &source,
        Path::new("--every"),
        Path::new("1"),
        Path::new("-o"),
        &parts,
    ]);
    assert!(output.status.success(), "{}", said(&output));
    assert!(said(&output).contains("non repris"));
    let files = names(&parts);
    assert_eq!(files.len(), 3);
    for (i, name) in files.iter().enumerate() {
        let bytes = std::fs::read(parts.join(name)).unwrap();
        for page in 1..=3 {
            assert_eq!(
                holds(&bytes, &format!("MARK-P{page}-CONTENT")),
                page == i + 1,
                "{name}, page {page}"
            );
        }
        assert!(!holds(&bytes, "MARK-DOC"), "{name}");
    }

    // Every page: nothing is left, nothing is said.
    let whole = dir.join("whole.pdf");
    let output = fyp(&[
        Path::new("pages"),
        Path::new("extract"),
        &source,
        Path::new("1-3"),
        Path::new("-o"),
        &whole,
    ]);
    assert!(output.status.success(), "{}", said(&output));
    assert!(!said(&output).contains("non repris"), "{}", said(&output));
    assert!(holds(
        &std::fs::read(&whole).unwrap(),
        "MARK-DOC-ATTACHMENT"
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A split says what none of its parts holds, and only that.
#[test]
fn a_split_says_what_no_part_holds() {
    let dir = temp_dir("split-leftovers");
    let source = fixture("leftovers.pdf");
    let split = |ranges: &str, tag: &str| {
        let output = fyp(&[
            Path::new("split"),
            &source,
            Path::new("--ranges"),
            Path::new(ranges),
            Path::new("-o"),
            &dir.join(tag),
        ]);
        let text = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(output.status.success(), "{text}");
        text
    };
    // Pages 2 and 3 are in no part: what held to them is said.
    let text = split("1", "one");
    for line in [
        "non repris   3 champs de formulaire",
        "non repris   2 éléments de structure",
        "non repris   3 signets",
        "non repris   les pièces jointes du document",
    ] {
        assert!(text.contains(line), "« {line} » missing from:\n{text}");
    }
    // Every page is in a part: what belongs to no page is left, the
    // field that has no widget included.
    let text = split("1,2-3", "all");
    assert!(
        text.contains("non repris   les pièces jointes du document"),
        "{text}"
    );
    assert!(
        text.contains("non repris   1 champ de formulaire sans case"),
        "{text}"
    );
    for word in ["structure", "signet"] {
        assert!(!text.contains(word), "{text}");
    }
    // A part is the whole document: nothing is left.
    for (ranges, tag) in [("1-3,1", "whole"), ("1,1-3", "whole-last")] {
        let text = split(ranges, tag);
        assert!(!text.contains("non repris"), "{ranges}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A tree of attachments with nothing in it is not an attachment left.
#[test]
fn an_empty_tree_of_attachments_is_not_said_left() {
    let dir = temp_dir("empty-names");
    let source = dir.join("in.pdf");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Names << /EmbeddedFiles << /Names [] >> /JavaScript << >> >> >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 9 9] >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
    ];
    let mut file = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(file.len());
        file.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let startxref = file.len();
    file.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets {
        file.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    file.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{startxref}\n%%EOF\n").as_bytes(),
    );
    std::fs::write(&source, file).unwrap();
    let output = fyp(&[
        Path::new("pages"),
        Path::new("extract"),
        &source,
        Path::new("1"),
        Path::new("-o"),
        &dir.join("out.pdf"),
    ]);
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{text}");
    assert!(!text.contains("non repris"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_merge_of_some_pages_says_what_it_left() {
    let dir = temp_dir("merge-leftovers");
    let output = fyp(&[
        Path::new("merge"),
        &fixture("minimal.pdf"),
        &fixture("leftovers.pdf"),
        Path::new("--pages"),
        Path::new("all"),
        Path::new("--pages"),
        Path::new("2"),
        Path::new("-o"),
        &dir.join("out.pdf"),
    ]);
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(output.status.success(), "{text}");
    assert!(text.contains("non repris   "), "{text}");
    let bytes = std::fs::read(dir.join("out.pdf")).unwrap();
    assert!(holds(&bytes, "MARK-P2-FIELD") && !holds(&bytes, "MARK-P1-FIELD"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every command that rewrites a signed file warns on the standard error,
/// and still succeeds; an empty signature field is not a signature.
#[test]
fn rewriting_a_signed_file_warns_and_goes_on() {
    let dir = temp_dir("signed");
    let warning = "est signé électroniquement";
    for (name, expected) in [
        ("signed.pdf", true),
        ("signature-empty.pdf", false),
        ("fields-loop.pdf", false),
    ] {
        let input = fixture(name);
        let input = input.as_path();
        let out = dir.join("out.pdf");
        let plain = fixture("minimal.pdf");
        let p = Path::new;
        let mut commands: Vec<Vec<&Path>> = vec![
            vec![p("rewrite"), input, &out],
            vec![p("pages"), p("extract"), input, p("1"), p("-o"), &out],
            vec![p("pages"), p("delete"), input, p("1"), p("-o"), &out],
            vec![
                p("pages"),
                p("rotate"),
                input,
                p("1"),
                p("--degrees"),
                p("90"),
                p("-o"),
                &out,
            ],
            vec![p("split"), input, p("--every"), p("1"), p("-o"), &out],
            vec![p("merge"), &plain, input, p("-o"), &out],
        ];
        if modules_built() {
            commands.push(vec![
                p("run"),
                p("--allow-unsigned"),
                p("merge"),
                &plain,
                input,
                p("-o"),
                &out,
            ]);
        }
        for args in commands {
            let _ = std::fs::remove_file(&out);
            let _ = std::fs::remove_dir_all(&out);
            let result = fyp(&args);
            let said = String::from_utf8_lossy(&result.stderr);
            assert!(result.status.success(), "{args:?}: {said}");
            assert_eq!(
                said.matches(warning).count(),
                usize::from(expected),
                "{args:?}: {said}"
            );
        }
        let info = fyp(&[Path::new("info"), input]);
        let said = String::from_utf8_lossy(&info.stdout);
        let line = if expected {
            "signé        oui (signature présente, validité non vérifiée)"
        } else {
            "signé        non"
        };
        assert!(said.lines().any(|l| l == line), "{name}: {said}");
        assert!(info.stderr.is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The images and forms that only other pages draw are counted, and a page
/// that could not be read to its end is named: it kept them.
#[test]
fn a_copy_says_what_became_of_the_shared_resources() {
    let dir = temp_dir("shared");
    let source = fixture("shared-resources.pdf");
    let said = |output: &Output| String::from_utf8_lossy(&output.stderr).into_owned();
    let extract = |source: &Path, pages: &str, to: &str| {
        let to = dir.join(to);
        let output = fyp(&[
            Path::new("pages"),
            Path::new("extract"),
            source,
            Path::new(pages),
            Path::new("-o"),
            &to,
        ]);
        assert!(output.status.success(), "{}", said(&output));
        (std::fs::read(&to).unwrap(), said(&output))
    };
    let (bytes, text) = extract(&source, "2", "two.pdf");
    assert!(holds(&bytes, "MARK-P2-FORM") && !holds(&bytes, "MARK-P1"));
    assert!(text.contains(
        "non repris   6 ressources (images, polices, dessins) qu'aucune page gardée n'emploie"
    ));
    assert!(!text.contains("attention"), "{text}");

    // The same length, and a string that never closes on page 2.
    let mut damaged = std::fs::read(&source).unwrap();
    let at = damaged
        .windows(8)
        .position(|w| w == b"(Page 2)")
        .expect("the text of page 2");
    damaged[at + 7] = b' ';
    let source = dir.join("damaged.pdf");
    std::fs::write(&source, &damaged).unwrap();
    let (bytes, text) = extract(&source, "2-3", "damaged-two.pdf");
    assert!(holds(&bytes, "MARK-P1-FORM"));
    assert!(
        text.contains("attention    la page 2 n'a pas pu être lue en entier"),
        "{text}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
