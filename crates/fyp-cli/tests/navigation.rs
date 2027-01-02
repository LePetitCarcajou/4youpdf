//! `fyp outline` and `fyp links` on the navigation fixtures of
//! `tests/fixtures/`: the exact output, and what the commands refuse.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `fyp <args…>`, run from the root of the repository.
fn fyp(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fyp"))
        .current_dir(root())
        .env_remove("RUST_BACKTRACE")
        .args(args)
        .output()
        .expect("run fyp")
}

/// Standard output of a run that must succeed.
fn stdout(args: &[&str]) -> String {
    let out = fyp(args);
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn outline_prints_one_indented_line_per_bookmark() {
    assert_eq!(
        stdout(&["outline", "tests/fixtures/outline.pdf"]),
        "Chapitre 1 → page 1\n\
         \x20 Section 1.1 → page 2\n\
         \x20   Été ✓ → page 3\n\
         \x20 Section 1.2 • puce → https://example.org/\n\
         Chapitre 2 → page 3\n\
         Sans cible → non suivi (sans cible)\n"
    );
}

#[test]
fn outline_says_why_a_bookmark_is_not_followed() {
    assert_eq!(
        stdout(&["outline", "tests/fixtures/dest-missing-page.pdf"]),
        "Objet absent → non suivi (page introuvable)\n\
         Pas une page → non suivi (page introuvable)\n\
         Numero hors document → non suivi (page introuvable)\n\
         Numero valide → page 1\n"
    );
    assert_eq!(
        stdout(&["outline", "tests/fixtures/names-cycle.pdf"]),
        "Fin → page 1\nAbsent → non suivi (destination nommée introuvable)\n"
    );
    assert_eq!(
        stdout(&["outline", "tests/fixtures/minimal.pdf"]),
        "aucun signet\n"
    );
}

#[test]
fn links_prints_the_area_and_the_target_of_each_link() {
    let expected = "page 1\n\
         \x20 [72 700 300 720] → page 2\n\
         \x20 [72 630 300 650] → page 2\n\
         \x20 [72 600 300 620] → https://example.org/guide\n\
         \x20 [72 570 300 590] → non suivi (action /Launch)\n\
         \x20 [72 540 300 560] → non suivi (adresse javascript:)\n";
    // Over the whole document, page 2 has no link and is left out.
    assert_eq!(stdout(&["links", "tests/fixtures/links.pdf"]), expected);
    assert_eq!(
        stdout(&["links", "tests/fixtures/links.pdf", "--page", "1"]),
        expected
    );
    assert_eq!(
        stdout(&["links", "tests/fixtures/links.pdf", "--page", "2"]),
        "page 2 : aucun lien\n"
    );
    assert_eq!(
        stdout(&["links", "tests/fixtures/outline.pdf"]),
        "aucun lien\n"
    );
}

#[test]
fn links_never_prints_a_disguised_address_as_it_is() {
    let out = fyp(&["links", "tests/fixtures/link-disguised-uri.pdf"]);
    assert!(out.status.success());
    assert!(
        !out.stdout.windows(3).any(|w| w == [0xE2, 0x80, 0xAE]),
        "U+202E printed as it is"
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "page 1\n\
         \x20 [72 700 300 720] → https://exa%E2%80%AEgro.elpmaxe\n\
         \x20 [72 670 300 690] → http://x/%FF\n"
    );
}

#[test]
fn links_refuses_a_page_the_document_does_not_have() {
    for page in ["0", "3"] {
        let out = fyp(&["links", "tests/fixtures/links.pdf", "--page", page]);
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("le document a 2 pages"), "{stderr}");
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn both_commands_take_the_password_of_an_encrypted_file() {
    for command in ["outline", "links"] {
        let refused = fyp(&[command, "tests/fixtures/encrypted-user-password.pdf"]);
        assert!(!refused.status.success());
        assert!(String::from_utf8_lossy(&refused.stderr).contains("--password"));
    }
    assert_eq!(
        stdout(&[
            "outline",
            "tests/fixtures/encrypted-aes256.pdf",
            "--password",
            "owner"
        ]),
        "aucun signet\n"
    );
    assert_eq!(
        stdout(&[
            "links",
            "tests/fixtures/encrypted-aes256.pdf",
            "--password",
            "owner"
        ]),
        "aucun lien\n"
    );
}

/// 200 pages that take megabytes each to go through, in 3 kB: reading the
/// links of all of them took two minutes.
#[test]
fn links_of_many_pages_long_to_read_end_in_bounds() {
    let path = "tests/fixtures/pages-long-to-read.pdf";
    for args in [&["links", path][..], &["links", path, "--page", "1"]] {
        let out = fyp(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        let message = String::from_utf8(out.stderr).unwrap();
        assert!(
            message.contains("the text this operation reads would exceed the limit"),
            "{args:?}: {message}"
        );
    }
}
