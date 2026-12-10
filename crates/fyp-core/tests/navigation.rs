//! `navigation`: the bookmarks and links of the fixtures of
//! `tests/fixtures/` (see its README), read exactly; hostile outlines and
//! name trees built in memory, read within the caps and without a loop.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use fyp_core::document::Document;
use fyp_core::navigation::{
    self, links, outline, Link, OutlineItem, Rect, Target, View, MALFORMED, MISSING_PAGE,
    NO_TARGET, UNKNOWN_NAME,
};
use fyp_core::Error;

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(common::tests_dir().join("fixtures").join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn item(title: &str, level: usize, target: Target) -> OutlineItem {
    OutlineItem {
        title: title.into(),
        level,
        target,
    }
}

fn page(index: usize, view: View) -> Target {
    Target::Page { index, view }
}

fn unsupported(reason: &str) -> Target {
    Target::Unsupported(reason.into())
}

const KEEP: View = View::Xyz {
    left: None,
    top: None,
    zoom: None,
};

fn rect(left: f64, bottom: f64, right: f64, top: f64) -> Rect {
    Rect {
        left,
        bottom,
        right,
        top,
    }
}

#[test]
fn the_outline_fixture_gives_its_three_levels_and_every_kind_of_target() {
    let bytes = fixture("outline.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        outline(&doc).unwrap(),
        vec![
            item("Chapitre 1", 0, page(0, View::Fit)),
            item(
                "Section 1.1",
                1,
                page(
                    1,
                    View::Xyz {
                        left: Some(72.0),
                        top: Some(720.0),
                        zoom: None
                    }
                )
            ),
            item("Été ✓", 2, page(2, View::FitH { top: Some(500.0) })),
            item(
                "Section 1.2 • puce",
                1,
                Target::Uri("https://example.org/".into())
            ),
            item(
                "Chapitre 2",
                0,
                page(
                    2,
                    View::FitR {
                        rect: rect(10.0, 20.0, 300.0, 400.0)
                    }
                )
            ),
            item("Sans cible", 0, unsupported(NO_TARGET)),
        ]
    );
    // No page of this file has a link.
    for i in 0..3 {
        assert_eq!(links(&doc, i).unwrap(), vec![]);
    }
}

#[test]
fn the_links_fixture_gives_each_link_of_the_first_page() {
    let bytes = fixture("links.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        links(&doc, 0).unwrap(),
        vec![
            Link {
                rect: rect(72.0, 700.0, 300.0, 720.0),
                target: page(1, View::Fit),
            },
            // Corners given in reverse, normalised.
            Link {
                rect: rect(72.0, 630.0, 300.0, 650.0),
                target: page(
                    1,
                    View::Xyz {
                        left: None,
                        top: Some(400.0),
                        zoom: Some(1.5)
                    }
                ),
            },
            Link {
                rect: rect(72.0, 600.0, 300.0, 620.0),
                target: Target::Uri("https://example.org/guide".into()),
            },
            Link {
                rect: rect(72.0, 570.0, 300.0, 590.0),
                target: unsupported("/Launch"),
            },
            Link {
                rect: rect(72.0, 540.0, 300.0, 560.0),
                target: unsupported("javascript:"),
            },
        ]
    );
    assert_eq!(links(&doc, 1).unwrap(), vec![]);
    assert_eq!(
        links(&doc, 2),
        Err(Error::NoSuchPage { index: 2, count: 2 })
    );
    assert_eq!(outline(&doc).unwrap(), vec![]);
}

#[test]
fn a_disguised_address_is_rendered_percent_encoded() {
    let bytes = fixture("link-disguised-uri.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        links(&doc, 0).unwrap(),
        vec![
            Link {
                rect: rect(72.0, 700.0, 300.0, 720.0),
                target: Target::Uri("https://exa%E2%80%AEgro.elpmaxe".into()),
            },
            Link {
                rect: rect(72.0, 670.0, 300.0, 690.0),
                target: Target::Uri("http://x/%FF".into()),
            },
        ]
    );
    assert_eq!(outline(&doc).unwrap(), vec![]);
}

#[test]
fn a_loop_of_next_gives_each_item_once() {
    let bytes = fixture("outline-next-loop.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        outline(&doc).unwrap(),
        vec![
            item("Un", 0, page(0, View::Fit)),
            item("Deux", 0, page(0, View::Fit)),
        ]
    );
}

#[test]
fn an_item_that_is_its_own_first_child_is_taken_once() {
    let bytes = fixture("outline-first-self.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        outline(&doc).unwrap(),
        vec![
            item("Moi-meme", 0, page(0, View::Fit)),
            item("Suivant", 0, page(0, View::Fit)),
        ]
    );
}

#[test]
fn a_destination_outside_the_document_is_kept_unsupported() {
    let bytes = fixture("dest-missing-page.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        outline(&doc).unwrap(),
        vec![
            item("Objet absent", 0, unsupported(MISSING_PAGE)),
            item("Pas une page", 0, unsupported(MISSING_PAGE)),
            item("Numero hors document", 0, unsupported(MISSING_PAGE)),
            item(
                "Numero valide",
                0,
                page(
                    0,
                    View::Xyz {
                        left: Some(0.0),
                        top: Some(842.0),
                        zoom: None
                    }
                )
            ),
        ]
    );
}

#[test]
fn a_cyclic_name_tree_still_gives_the_names_it_holds() {
    let bytes = fixture("names-cycle.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        outline(&doc).unwrap(),
        vec![
            item("Fin", 0, page(0, View::Fit)),
            item("Absent", 0, unsupported(UNKNOWN_NAME)),
        ]
    );
}

#[test]
fn files_without_navigation_give_nothing() {
    let bytes = fixture("minimal.pdf");
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(outline(&doc).unwrap(), vec![]);
    assert_eq!(links(&doc, 0).unwrap(), vec![]);
}

#[test]
fn every_fixture_is_read_without_panic() {
    for path in common::pdf_files(&common::tests_dir().join("fixtures")) {
        let bytes = std::fs::read(&path).unwrap();
        let Ok(doc) = Document::open(&bytes) else {
            continue;
        };
        let _ = outline(&doc);
        let count = doc.page_count().unwrap_or(0).min(64);
        for i in 0..count {
            let _ = links(&doc, i);
        }
    }
}

// ---------------------------------------------------------------------------
// Hostile files built in memory
// ---------------------------------------------------------------------------

/// A PDF 1.7 file of `objects` (numbered from 1), one page as object 3,
/// with a classic table: offsets computed here.
fn build(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let table = out.len();
    let mut text = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for offset in offsets {
        let _ = writeln!(text, "{offset:010} 00000 n ");
    }
    let _ = write!(
        text,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n",
        objects.len() + 1
    );
    out.extend_from_slice(text.as_bytes());
    out
}

/// Catalog, page tree and page, the outline root as object 4 with its
/// first item at object 5.
fn head(catalog_extra: &str) -> Vec<String> {
    vec![
        format!("<< /Type /Catalog /Pages 2 0 R /Outlines 4 0 R {catalog_extra} >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>".into(),
        "<< /Type /Outlines /First 5 0 R >>".into(),
    ]
}

#[test]
fn nesting_past_the_depth_cap_is_left_out() {
    let mut objects = head("");
    // The 10 000 levels of the brief: read without panic, cut at the cap.
    let levels = 10_000;
    for i in 0..levels {
        let num = 5 + i;
        objects.push(format!(
            "<< /Title (L{i}) /First {} 0 R /Dest [3 0 R /Fit] >>",
            num + 1
        ));
    }
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let items = outline(&doc).unwrap();
    assert_eq!(items.len(), navigation::MAX_OUTLINE_DEPTH);
    assert_eq!(
        items.last().unwrap().level,
        navigation::MAX_OUTLINE_DEPTH - 1
    );
}

#[test]
fn siblings_past_the_item_cap_are_left_out_quickly() {
    let mut objects = head("");
    let count = navigation::MAX_OUTLINE_ITEMS + 10;
    for i in 0..count {
        objects.push(format!(
            "<< /Title (S) /Next {} 0 R /Dest [3 0 R] >>",
            6 + i
        ));
    }
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let start = Instant::now();
    let items = outline(&doc).unwrap();
    assert_eq!(items.len(), navigation::MAX_OUTLINE_ITEMS);
    assert_eq!(items[0], item("S", 0, page(0, KEEP)));
    assert!(
        start.elapsed() < Duration::from_secs(30),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_back_link_to_the_root_or_a_parent_is_not_followed() {
    let mut objects = head("");
    // 5 → First 6; 6 → Next 4 (the root), First 5 (its parent).
    objects.push("<< /Title (A) /First 6 0 R /Next 4 0 R >>".into());
    objects.push("<< /Title (B) /First 5 0 R /Next 4 0 R /Prev 5 0 R >>".into());
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let titles: Vec<(String, usize)> = outline(&doc)
        .unwrap()
        .into_iter()
        .map(|i| (i.title, i.level))
        .collect();
    assert_eq!(titles, vec![("A".into(), 0), ("B".into(), 1)]);
}

#[test]
fn a_deep_name_tree_is_cut_at_its_depth_cap() {
    // Object 5: the item; 6: the tree root; then a chain of kids, the
    // name at the bottom, too deep to be read; a second name near the top.
    let depth = navigation::MAX_NAME_TREE_DEPTH + 10;
    let mut objects = head("/Names << /Dests 6 0 R >>");
    objects[3] = "<< /Type /Outlines /First 5 0 R >>".into();
    objects.push("<< /Title (Profond) /Dest (bas) /Next 7 0 R >>".into());
    objects.push("<< /Kids [8 0 R] /Names [(haut) [3 0 R /Fit]] >>".into());
    objects.push("<< /Title (Haut) /Dest (haut) >>".into());
    for i in 0..depth {
        objects.push(format!("<< /Kids [{} 0 R] >>", 9 + i));
    }
    objects.push("<< /Names [(bas) [3 0 R /Fit]] >>".into());
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    assert_eq!(
        outline(&doc).unwrap(),
        vec![
            item("Profond", 0, unsupported(UNKNOWN_NAME)),
            item("Haut", 0, page(0, View::Fit)),
        ]
    );
}

#[test]
fn malformed_actions_and_destinations_are_kept_unsupported() {
    let mut objects = head("");
    let cases = [
        "/A << /S /GoTo >>",
        "/A << /URI (https://x) >>",
        "/A 42",
        "/A << /S /URI /URI 7 >>",
        "/Dest 12",
        "/Dest << /D 3 >>",
        "/A << /S /#01bad >>",
    ];
    for (i, case) in cases.iter().enumerate() {
        let next = if i + 1 < cases.len() {
            format!("/Next {} 0 R", 6 + i)
        } else {
            String::new()
        };
        objects.push(format!("<< /Title (C{i}) {case} {next} >>"));
    }
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let targets: Vec<Target> = outline(&doc)
        .unwrap()
        .into_iter()
        .map(|i| i.target)
        .collect();
    assert_eq!(targets, vec![unsupported(MALFORMED); cases.len()]);
}

#[test]
fn absurd_rectangles_are_left_out_and_huge_ones_kept() {
    let objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Annots [4 0 R 5 0 R 6 0 R 4 0 R 7 0 R] >>".into(),
        "<< /Subtype /Link /Rect [0 0 1000000000 1] /Dest [3 0 R /Fit] >>".into(),
        format!("<< /Subtype /Link /Rect [0 0 {} 1] /Dest [3 0 R] >>", "9".repeat(400)),
        "<< /Subtype /Link /Rect [0 0 1] /Dest [3 0 R] >>".into(),
        "<< /Subtype /Link /Rect [-9223372036854775808 0 9223372036854775807 1] >>".into(),
    ];
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let found = links(&doc, 0).unwrap();
    // 400 nines overflow to infinity: left out. Three numbers are not a
    // rectangle. Object 4 is listed twice, taken once. The extreme
    // integers are kept as they are.
    assert_eq!(
        found,
        vec![
            Link {
                rect: rect(0.0, 0.0, 1e9, 1.0),
                target: page(0, View::Fit),
            },
            Link {
                rect: rect(-9223372036854775808.0, 0.0, 9223372036854775807.0, 1.0),
                target: unsupported(NO_TARGET),
            },
        ]
    );
}

/// Three hostile sizes, timed: a million sibling bookmarks and an extreme
/// title (from "Pour le testeur" in the brief), and a large name tree.
/// The 10 000 levels are read by `nesting_past_the_depth_cap_is_left_out`.
/// Too slow for every run in debug; replay with
/// `cargo test --release -p fyp-core --test navigation -- --ignored --nocapture`.
#[test]
#[ignore = "builds files of up to 100 MB; run in release"]
fn hostile_sizes_are_read_within_seconds() {
    let time = |name: &str, objects: Vec<String>| {
        let bytes = build(&objects);
        let doc = Document::open(&bytes).unwrap();
        let start = Instant::now();
        let items = outline(&doc).unwrap();
        let elapsed = start.elapsed();
        eprintln!(
            "{name}: {} Mo, {} signets, {elapsed:?}",
            bytes.len() / 1_000_000,
            items.len()
        );
        assert!(elapsed < Duration::from_secs(5), "{name}: {elapsed:?}");
        items
    };
    // A million siblings, each with a /Prev back: cut at the item cap.
    let mut objects = head("");
    for i in 0..1_000_000 {
        objects.push(format!(
            "<< /Title (S) /Next {} 0 R /Prev {} 0 R /Dest [3 0 R] >>",
            6 + i,
            5 + i
        ));
    }
    let items = time("un million de frères", objects);
    assert_eq!(items.len(), navigation::MAX_OUTLINE_ITEMS);
    // A title of 20 MB, kept whole.
    let mut objects = head("");
    objects.push(format!("<< /Title ({}) >>", "a".repeat(20_000_000)));
    let items = time("titre de 20 Mo", objects);
    assert_eq!(items[0].title.len(), 20_000_000);
    // A leaf of 200 000 names, the last one looked up.
    let mut names = String::new();
    for i in 0..200_000 {
        let _ = write!(names, "(n{i}) [3 0 R /Fit] ");
    }
    let mut objects = head("/Names << /Dests 6 0 R >>");
    objects.push("<< /Title (x) /Dest (n199999) >>".into());
    objects.push(format!("<< /Names [{names}] >>"));
    let items = time("arbre de 200 000 noms", objects);
    assert_eq!(items[0].target, page(0, View::Fit));
}
