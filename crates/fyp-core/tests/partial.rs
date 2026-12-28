//! Partial copies (`fyp_core::ops`): a file made of some pages of a
//! document holds nothing that belonged to the pages left out, nor what
//! describes the whole document without being on a page, and loses nothing
//! of the pages it keeps. Checked on `tests/fixtures/leftovers.pdf`, where
//! every piece of data carries a marker that says which page it holds to.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{build, dangling_references, stream, tests_dir};
use fyp_core::document::Document;
use fyp_core::ops::{self, Leftovers, Selection};

/// The objects of `leftovers.pdf`, three pages. A marker `MARK-Pn-…` holds
/// to page n alone, `MARK-P1P2-…` to pages 1 and 2, `MARK-DOC-…` to the
/// document as a whole.
fn leftovers() -> Vec<u8> {
    let s = str::to_string;
    let objects = vec![
        // 1: the catalog.
        s("<< /Type /Catalog /Pages 2 0 R /Lang (fr) /StructTreeRoot 10 0 R /MarkInfo << /Marked true >> /AcroForm 20 0 R /Outlines 40 0 R /Metadata 50 0 R /OpenAction 51 0 R /AA << /WC 51 0 R >> /AF [52 0 R] /PieceInfo << /App << /Private (MARK-DOC-PIECEINFO) >> >> /Names << /Dests << /Names [(d1) [3 0 R /Fit] (d2) [4 0 R /Fit]] >> /EmbeddedFiles << /Names [(piece.txt) 52 0 R] >> /JavaScript << /Names [(boot) 51 0 R] >> /Pages << /Names [(MARK-DOC-TEMPLATE) 3 0 R] >> >> >>"),
        // 2 to 5: the page tree.
        s("<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 200 200] >>"),
        s("<< /Type /Page /Parent 2 0 R /Contents 6 0 R /StructParents 0 /Annots [21 0 R 24 0 R 30 0 R] >>"),
        s("<< /Type /Page /Parent 2 0 R /Contents 7 0 R /StructParents 1 /Annots [22 0 R 25 0 R 31 0 R 32 0 R] >>"),
        s("<< /Type /Page /Parent 2 0 R /Contents 8 0 R /StructParents 2 /Annots [26 0 R] >>"),
        // 6 to 8: their content.
        stream("", "BT (MARK-P1-CONTENT) Tj ET"),
        stream("", "BT (MARK-P2-CONTENT) Tj ET"),
        stream("", "BT (MARK-P3-CONTENT) Tj ET"),
        s("null"),
        // 10 to 17: the logical structure. Element 17 has content on
        // pages 1 and 2.
        s("<< /Type /StructTreeRoot /K 11 0 R /ParentTree 15 0 R /IDTree 16 0 R >>"),
        s("<< /Type /StructElem /S /Document /P 10 0 R /K [12 0 R 13 0 R 14 0 R 17 0 R] >>"),
        s("<< /Type /StructElem /S /P /P 11 0 R /Pg 3 0 R /K 0 /ID (e1) /ActualText (MARK-P1-STRUCT) >>"),
        s("<< /Type /StructElem /S /P /P 11 0 R /Pg 4 0 R /K [0 << /Type /MCR /Pg 4 0 R /MCID 1 >>] /ID (e2) /ActualText (MARK-P2-STRUCT) /Alt (MARK-P2-ALT) >>"),
        s("<< /Type /StructElem /S /P /P 11 0 R /Pg 5 0 R /K 0 /ActualText (MARK-P3-STRUCT) >>"),
        s("<< /Nums [0 [12 0 R 17 0 R] 1 [13 0 R 13 0 R 17 0 R] 2 [14 0 R]] >>"),
        s("<< /Names [(e1) 12 0 R (e2) 13 0 R] >>"),
        s("<< /Type /StructElem /S /P /P 11 0 R /Pg 3 0 R /K [1 << /Type /MCR /Pg 4 0 R /MCID 2 >> << /Type /OBJR /Pg 4 0 R /Obj 31 0 R >>] /ActualText (MARK-P1P2-STRUCT) >>"),
        s("null"),
        s("null"),
        // 20 to 29: the form. Field 23 has a widget on pages 1 and 2,
        // field 27 holds the widget of page 3, field 28 has no widget.
        s("<< /Fields [21 0 R 22 0 R 23 0 R 27 0 R 28 0 R] /CO [22 0 R 21 0 R] /XFA 29 0 R /DA (/Helv 0 Tf) >>"),
        s("<< /Type /Annot /Subtype /Widget /FT /Tx /T (one) /V (MARK-P1-FIELD) /Rect [10 10 90 30] /P 3 0 R >>"),
        s("<< /Type /Annot /Subtype /Widget /FT /Tx /T (two) /V (MARK-P2-FIELD) /Rect [10 10 90 30] /P 4 0 R >>"),
        s("<< /FT /Tx /T (shared) /V (MARK-P1P2-FIELD) /Kids [24 0 R 25 0 R] >>"),
        s("<< /Type /Annot /Subtype /Widget /Parent 23 0 R /Rect [10 40 90 60] /P 3 0 R >>"),
        s("<< /Type /Annot /Subtype /Widget /Parent 23 0 R /Rect [10 40 90 60] /P 4 0 R >>"),
        s("<< /Type /Annot /Subtype /Widget /Parent 27 0 R /Rect [10 10 90 30] /P 5 0 R >>"),
        s("<< /FT /Tx /T (group) /V (MARK-P3-FIELD) /Kids [26 0 R] >>"),
        s("<< /FT /Tx /T (hidden) /V (MARK-DOC-FIELD) >>"),
        stream("", "<xfa>MARK-DOC-XFA</xfa>"),
        // 30 to 33: notes, and a file attached on page 2.
        s("<< /Type /Annot /Subtype /Text /Rect [100 100 120 120] /P 3 0 R /Contents (MARK-P1-NOTE) >>"),
        s("<< /Type /Annot /Subtype /Text /Rect [100 100 120 120] /P 4 0 R /Contents (MARK-P2-NOTE) >>"),
        s("<< /Type /Annot /Subtype /FileAttachment /Rect [130 100 150 120] /P 4 0 R /FS << /Type /Filespec /F (page.txt) /EF << /F 33 0 R >> >> >>"),
        stream("/Type /EmbeddedFile", "MARK-P2-PAGEFILE"),
        s("null"),
        s("null"),
        s("null"),
        s("null"),
        s("null"),
        s("null"),
        // 40 to 45: the outline. Item 42 goes to page 2 by name, item 43
        // is a heading over item 44, item 45 never led anywhere.
        s("<< /Type /Outlines /First 41 0 R /Last 45 0 R /Count 5 >>"),
        s("<< /Title (MARK-P1-BOOKMARK) /Parent 40 0 R /Next 42 0 R /Dest [3 0 R /Fit] >>"),
        s("<< /Title (MARK-P2-BOOKMARK) /Parent 40 0 R /Prev 41 0 R /Next 43 0 R /Dest (d2) >>"),
        s("<< /Title (MARK-P3-HEADING) /Parent 40 0 R /Prev 42 0 R /Next 45 0 R /First 44 0 R /Last 44 0 R /Count 1 >>"),
        s("<< /Title (MARK-P3-BOOKMARK) /Parent 43 0 R /A << /S /GoTo /D [5 0 R /Fit] >> >>"),
        s("<< /Title (MARK-ANY-BOOKMARK) /Parent 40 0 R /Prev 43 0 R >>"),
        s("null"),
        s("null"),
        s("null"),
        s("null"),
        // 50 to 53: what belongs to the document as a whole.
        stream("/Type /Metadata /Subtype /XML", "<x:xmpmeta>MARK-ANY-XMP</x:xmpmeta>"),
        s("<< /Type /Action /S /JavaScript /JS (MARK-DOC-SCRIPT) >>"),
        s("<< /Type /Filespec /F (piece.txt) /EF << /F 53 0 R >> >>"),
        stream("/Type /EmbeddedFile", "MARK-DOC-ATTACHMENT"),
    ];
    build(&objects)
}

fn fixture_path() -> std::path::PathBuf {
    tests_dir().join("fixtures").join("leftovers.pdf")
}

/// Writes `tests/fixtures/leftovers.pdf`.
#[test]
#[ignore = "rewrites tests/fixtures/leftovers.pdf"]
fn generate_leftovers() {
    std::fs::write(fixture_path(), leftovers()).unwrap();
}

fn fixture() -> Vec<u8> {
    let bytes = std::fs::read(fixture_path()).unwrap();
    assert_eq!(bytes, leftovers(), "leftovers.pdf is not what generates it");
    bytes
}

/// Every marker of the fixture, and the pages it holds to: empty for what
/// belongs to no page, `None` for what any copy keeps.
const MARKERS: [(&str, Option<&[usize]>); 21] = [
    ("MARK-P1-CONTENT", Some(&[0])),
    ("MARK-P2-CONTENT", Some(&[1])),
    ("MARK-P3-CONTENT", Some(&[2])),
    ("MARK-P1-STRUCT", Some(&[0])),
    ("MARK-P2-STRUCT", Some(&[1])),
    ("MARK-P2-ALT", Some(&[1])),
    ("MARK-P3-STRUCT", Some(&[2])),
    ("MARK-P1P2-STRUCT", Some(&[0, 1])),
    ("MARK-P1-FIELD", Some(&[0])),
    ("MARK-P2-FIELD", Some(&[1])),
    ("MARK-P1P2-FIELD", Some(&[0, 1])),
    ("MARK-P3-FIELD", Some(&[2])),
    ("MARK-P1-NOTE", Some(&[0])),
    ("MARK-P2-NOTE", Some(&[1])),
    ("MARK-P2-PAGEFILE", Some(&[1])),
    ("MARK-P1-BOOKMARK", Some(&[0])),
    ("MARK-P2-BOOKMARK", Some(&[1])),
    ("MARK-P3-HEADING", Some(&[2])),
    ("MARK-P3-BOOKMARK", Some(&[2])),
    ("MARK-ANY-BOOKMARK", None),
    ("MARK-ANY-XMP", None),
];

/// Markers of what belongs to no page: in a whole copy only.
const WHOLE_ONLY: [&str; 6] = [
    "MARK-DOC-PIECEINFO",
    "MARK-DOC-TEMPLATE",
    "MARK-DOC-FIELD",
    "MARK-DOC-XFA",
    "MARK-DOC-SCRIPT",
    "MARK-DOC-ATTACHMENT",
];

fn holds(bytes: &[u8], marker: &str) -> bool {
    bytes
        .windows(marker.len())
        .any(|window| window == marker.as_bytes())
}

/// `out`, a copy of the pages `kept` of the fixture, opens as it is, holds
/// those pages, points at nothing missing, and has the markers of the kept
/// pages and no other.
fn check(what: &str, out: &[u8], kept: &[usize]) {
    let doc = Document::open(out).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(doc.reconstructed().is_none(), "{what}: reconstructed");
    assert_eq!(ops::pages(&doc).unwrap().len(), kept.len(), "{what}");
    assert_eq!(dangling_references(&doc), Vec::<String>::new(), "{what}");
    let whole = kept.len() == 3;
    for (marker, pages) in MARKERS {
        let expected = pages.is_none_or(|pages| pages.iter().any(|page| kept.contains(page)));
        assert_eq!(
            holds(out, marker),
            expected,
            "{what}: {marker} {}",
            if expected { "was lost" } else { "was left in" }
        );
    }
    for marker in WHOLE_ONLY {
        assert_eq!(holds(out, marker), whole, "{what}: {marker}");
    }
}

const PARTS: [&[usize]; 9] = [
    &[0],
    &[1],
    &[2],
    &[0, 1],
    &[0, 2],
    &[1, 2],
    &[2, 0],
    &[1, 0],
    &[2, 1],
];

#[test]
fn an_extraction_keeps_nothing_of_the_pages_left_out() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    for kept in PARTS {
        let out = ops::extract_pages(&doc, kept).unwrap();
        check(&format!("extract {kept:?}"), &out, kept);
    }
}

#[test]
fn a_deletion_keeps_nothing_of_the_pages_deleted() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    for (deleted, kept) in [
        (&[0][..], &[1, 2][..]),
        (&[1], &[0, 2]),
        (&[2], &[0, 1]),
        (&[0, 1], &[2]),
        (&[1, 2], &[0]),
    ] {
        let out = ops::delete_pages(&doc, deleted).unwrap();
        check(&format!("delete {deleted:?}"), &out, kept);
    }
}

#[test]
fn a_cut_gives_each_part_its_pages_and_no_more() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    let parts = ops::split(&doc, &[0..1, 1..3]).unwrap();
    check("split, part 1", &parts[0], &[0]);
    check("split, part 2", &parts[1], &[1, 2]);
}

#[test]
fn a_merge_of_some_pages_keeps_nothing_of_the_others() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    let out =
        ops::merge_selected(std::slice::from_ref(&doc), &[Selection::Pages(vec![1])]).unwrap();
    check("merge of page 2", &out, &[1]);
    // Two files, one page of each: the second brings its page, its field
    // and its bookmark, and nothing of the two pages it leaves.
    let minimal = std::fs::read(tests_dir().join("fixtures").join("minimal.pdf")).unwrap();
    let other = Document::open(&minimal).unwrap();
    let out = ops::merge_selected(
        &[other, doc.clone()],
        &[Selection::All, Selection::Pages(vec![2])],
    )
    .unwrap();
    let merged = Document::open(&out).unwrap();
    assert_eq!(ops::pages(&merged).unwrap().len(), 2);
    assert_eq!(dangling_references(&merged), Vec::<String>::new());
    for (marker, pages) in MARKERS {
        // The catalog is the first file's: the structure and the metadata
        // of the second were never carried (`ops`, known losses).
        if marker.ends_with("STRUCT") || marker.ends_with("XMP") || marker.ends_with("ALT") {
            assert!(!holds(&out, marker), "{marker}");
            continue;
        }
        let expected = pages.is_none_or(|pages| pages.contains(&2));
        assert_eq!(
            holds(&out, marker),
            expected,
            "merge of two files: {marker}"
        );
    }
    for marker in WHOLE_ONLY {
        assert!(!holds(&out, marker), "merge of two files: {marker}");
    }
}

#[test]
fn a_whole_copy_keeps_everything() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    let (out, left) = ops::extract_pages_reporting(&doc, &[0, 1, 2]).unwrap();
    check("every page", &out, &[0, 1, 2]);
    assert!(left.is_empty(), "{left:?}");
    // In another order too: no page is left out.
    let (out, left) = ops::extract_pages_reporting(&doc, &[2, 0, 1]).unwrap();
    check("every page, reordered", &out, &[2, 0, 1]);
    assert!(left.is_empty(), "{left:?}");
    let out = ops::rotate(&doc, &[1], 90).unwrap();
    check("rotation", &out, &[0, 1, 2]);
}

#[test]
fn a_partial_copy_says_what_it_left() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    let (_, left) = ops::extract_pages_reporting(&doc, &[0]).unwrap();
    assert_eq!(
        left,
        Leftovers {
            // « two », « group » and « hidden ».
            fields: 3,
            // The elements of pages 2 and 3.
            structure: 2,
            // The bookmark of page 2, the heading of page 3 and its item.
            bookmarks: 3,
            attachments: true,
            scripts: true,
            entries: vec![
                "/Names/Pages".to_string(),
                "/PieceInfo".to_string(),
                "/AcroForm/XFA".to_string(),
            ],
            resources: 0,
            unread: Vec::new(),
        }
    );
    let (_, left) = ops::delete_pages_reporting(&doc, &[0]).unwrap();
    assert_eq!((left.fields, left.structure, left.bookmarks), (2, 1, 1));
}

#[test]
fn the_outline_left_is_linked_and_counted_again() {
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    let out = ops::extract_pages(&doc, &[0]).unwrap();
    let again = Document::open(&out).unwrap();
    let items = fyp_core::navigation::outline(&again).unwrap();
    let titles: Vec<&str> = items.iter().map(|item| item.title.as_str()).collect();
    assert_eq!(titles, ["MARK-P1-BOOKMARK", "MARK-ANY-BOOKMARK"]);
    let catalog = again.catalog().unwrap();
    let root = again
        .resolve(
            catalog
                .get(&fyp_core::object::Name::new("Outlines"))
                .unwrap(),
        )
        .unwrap();
    assert_eq!(
        root.as_dict()
            .unwrap()
            .get(&fyp_core::object::Name::new("Count")),
        Some(&fyp_core::object::Object::Integer(2))
    );
    // Page 3 alone: its heading stays, for the item under it.
    let out = ops::extract_pages(&doc, &[2]).unwrap();
    let again = Document::open(&out).unwrap();
    let items = fyp_core::navigation::outline(&again).unwrap();
    let titles: Vec<(&str, usize)> = items
        .iter()
        .map(|item| (item.title.as_str(), item.level))
        .collect();
    assert_eq!(
        titles,
        [
            ("MARK-P3-HEADING", 0),
            ("MARK-P3-BOOKMARK", 1),
            ("MARK-ANY-BOOKMARK", 0)
        ]
    );
}

#[test]
fn trees_that_loop_are_pruned_without_end_nor_panic() {
    // The form, the structure and the outline each lead back to
    // themselves; every one of them holds to page 2 alone.
    let s = str::to_string;
    let file = build(&[
        s("<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R] >> /StructTreeRoot 7 0 R /Outlines 9 0 R >>"),
        s("<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 10 10] >>"),
        s("<< /Type /Page /Parent 2 0 R >>"),
        s("<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>"),
        s("<< /T (loop) /V (LOOP-FIELD) /Kids [5 0 R 6 0 R 5 0 R] >>"),
        s("<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [0 0 1 1] /Kids [5 0 R] >>"),
        s("<< /Type /StructTreeRoot /K [8 0 R 7 0 R] >>"),
        s("<< /Type /StructElem /S /P /Pg 4 0 R /K [8 0 R 7 0 R 0] /ActualText (LOOP-STRUCT) >>"),
        s("<< /Type /Outlines /First 10 0 R /Last 10 0 R >>"),
        s("<< /Title (LOOP-BOOKMARK) /Parent 9 0 R /Next 10 0 R /First 9 0 R /Dest [4 0 R /Fit] >>"),
    ]);
    let doc = Document::open(&file).unwrap();
    let out = ops::extract_pages(&doc, &[0]).unwrap();
    for marker in ["LOOP-FIELD", "LOOP-STRUCT", "LOOP-BOOKMARK"] {
        assert!(!holds(&out, marker), "{marker} was left in");
    }
    assert_eq!(
        dangling_references(&Document::open(&out).unwrap()),
        Vec::<String>::new()
    );
    let out = ops::extract_pages(&doc, &[1]).unwrap();
    for marker in ["LOOP-FIELD", "LOOP-STRUCT", "LOOP-BOOKMARK"] {
        assert!(holds(&out, marker), "{marker} was lost");
    }
}

#[test]
fn a_chain_as_long_as_the_file_is_pruned_without_recursion() {
    // 50 000 fields, each the only kid of the one before, none on a page;
    // the same for structure elements.
    let depth = 50_000;
    let mut objects = vec![
        format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R] >> /StructTreeRoot << /K {} 0 R >> >>",
            5 + depth
        ),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 10 10] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R >>".to_string(),
        "<< /Type /Page /Parent 2 0 R >>".to_string(),
    ];
    for i in 0..depth {
        let next = if i + 1 < depth {
            format!("/Kids [{} 0 R]", 6 + i)
        } else {
            String::new()
        };
        objects.push(format!("<< /T (f) {next} >>"));
    }
    for i in 0..depth {
        let next = if i + 1 < depth {
            format!("/K {} 0 R", 6 + depth + i)
        } else {
            String::new()
        };
        objects.push(format!("<< /S /P {next} >>"));
    }
    let file = build(&objects);
    let doc = Document::open(&file).unwrap();
    let (out, left) = ops::extract_pages_reporting(&doc, &[0]).unwrap();
    assert_eq!((left.fields, left.structure), (depth, depth));
    assert!(out.len() < 2_000, "{} bytes", out.len());
}

// ---------------------------------------------------------------------------
// Files that do not write their trees as the standard says
// ---------------------------------------------------------------------------

/// A file of two pages: `catalog`, `first` and `second` are added to the
/// catalog and to each page, `extra` are objects 7 and up. What must stay
/// in a copy of page 1 is marked `KEEP-…`, what must go `LEAK-…`.
fn two_pages(catalog: &str, first: &str, second: &str, extra: &[&str]) -> Vec<u8> {
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 200] >>".to_string(),
        format!("<< /Type /Page /Parent 2 0 R /Contents 5 0 R {first} >>"),
        format!("<< /Type /Page /Parent 2 0 R /Contents 6 0 R {second} >>"),
        stream("", "BT (KEEP-CONTENT) Tj ET"),
        stream("", "BT (LEAK-CONTENT) Tj ET"),
    ];
    objects.extend(extra.iter().map(|body| (*body).to_string()));
    build(&objects)
}

/// The markers `KEEP-…` and `LEAK-…` written in `bytes`.
fn marks(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut found: Vec<String> = text
        .split(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'))
        .filter(|word| word.starts_with("KEEP-") || word.starts_with("LEAK-"))
        .map(str::to_string)
        .collect();
    found.sort();
    found.dedup();
    found
}

/// Page 1 of `file` alone: opens, has one page with its content, points
/// at nothing missing, keeps every `KEEP-…` of the file and no `LEAK-…`.
fn first_page_alone(what: &str, file: &[u8]) -> (Vec<u8>, Leftovers) {
    let doc = Document::open(file).unwrap_or_else(|e| panic!("{what}: {e}"));
    let (out, left) = ops::extract_pages_reporting(&doc, &[0]).unwrap();
    let again = Document::open(&out).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert!(again.reconstructed().is_none(), "{what}: reconstructed");
    assert_eq!(ops::pages(&again).unwrap().len(), 1, "{what}");
    assert_eq!(dangling_references(&again), Vec::<String>::new(), "{what}");
    let kept = marks(&out);
    for mark in marks(file) {
        assert_eq!(
            kept.contains(&mark),
            mark.starts_with("KEEP-"),
            "{what}: {mark} {}",
            if mark.starts_with("KEEP-") {
                "was lost"
            } else {
                "was left in"
            }
        );
    }
    (out, left)
}

const WIDGET: &str = "/Type /Annot /Subtype /Widget /Rect [0 0 9 9]";
const ELEMENT: &str = "/Type /StructElem /S /P";

#[test]
fn a_signature_that_names_the_catalog_does_not_bring_it_back() {
    // ISO 32000-2, 12.8.2.2: the `/Data` of a signature reference may be
    // the catalog.
    let file = two_pages(
        "/AcroForm << /Fields [7 0 R] /SigFlags 3 >> /PieceInfo << /X (LEAK-PIECE) >> \
         /Names << /EmbeddedFiles << /Names [(a) 9 0 R] >> /JavaScript << /Names [(j) 11 0 R] >> >> \
         /AA << /WC 11 0 R >>",
        "/Annots [7 0 R]",
        "",
        &[
            &format!("<< {WIDGET} /FT /Sig /T (KEEP-SIG) /V 8 0 R /P 3 0 R >>"),
            "<< /Type /Sig /Contents <00> /Reference [<< /Type /SigRef /TransformMethod /FieldMDP /Data 1 0 R >>] >>",
            "<< /Type /Filespec /F (a) /EF << /F 10 0 R >> >>",
            &stream("", "LEAK-ATTACHMENT"),
            "<< /S /JavaScript /JS (LEAK-SCRIPT) >>",
        ],
    );
    let (_, left) = first_page_alone("signature", &file);
    assert!(left.attachments && left.scripts);
    // The same page as the second file of a merge.
    let minimal = std::fs::read(tests_dir().join("fixtures").join("minimal.pdf")).unwrap();
    let docs = [
        Document::open(&minimal).unwrap(),
        Document::open(&file).unwrap(),
    ];
    let out = ops::merge_selected(&docs, &[Selection::All, Selection::Pages(vec![0])]).unwrap();
    let kept = marks(&out);
    assert!(kept.contains(&"KEEP-SIG".to_string()), "{kept:?}");
    assert!(
        !kept.iter().any(|mark| mark.starts_with("LEAK-")),
        "{kept:?}"
    );
}

#[test]
fn a_tree_that_names_a_kept_page_does_not_erase_it() {
    let note = "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-NOTE) >>";
    let cases = [
        (
            "a page among the fields",
            "/AcroForm << /Fields [3 0 R 7 0 R] >>",
            "<< /T (x) /V (LEAK-V) >>",
        ),
        (
            "a content among the fields",
            "/AcroForm << /Fields [5 0 R 7 0 R] >>",
            "<< /T (x) /V (LEAK-V) >>",
        ),
        (
            "a page among the elements",
            "/StructTreeRoot << /K 7 0 R >>",
            "<< /S /P /Pg 3 0 R /K [0 3 0 R] /ActualText (KEEP-T) >>",
        ),
        (
            "a note among the elements",
            "/StructTreeRoot << /K 7 0 R >>",
            "<< /S /P /Pg 3 0 R /K [0 8 0 R] /ActualText (KEEP-T) >>",
        ),
        (
            "a page under a bookmark",
            "/Outlines << /First 7 0 R /Last 7 0 R >>",
            "<< /Title (LEAK-BM) /First 3 0 R /Dest [4 0 R /Fit] >>",
        ),
        ("a page for a form", "/AcroForm 3 0 R", "null"),
        (
            "a note under an element of the other page",
            "/StructTreeRoot << /K 7 0 R >>",
            "<< /S /P /Pg 4 0 R /K [0 8 0 R] /ActualText (LEAK-T) >>",
        ),
    ];
    for (what, catalog, seventh) in cases {
        let file = two_pages(catalog, "/Annots [8 0 R]", "", &[seventh, note]);
        let (out, _) = first_page_alone(what, &file);
        let again = Document::open(&out).unwrap();
        let page = &ops::pages(&again).unwrap()[0];
        assert!(
            matches!(page.dict.get(&fyp_core::object::Name::new("Annots")), Some(fyp_core::object::Object::Array(a)) if a.len() == 1),
            "{what}: the note went"
        );
    }
}

#[test]
fn an_opening_jump_carries_no_action_after_it() {
    for (what, page, stays) in [
        ("to a kept page", 3, true),
        ("to a page left out", 4, false),
    ] {
        let file = two_pages(
            &format!("/OpenAction << /S /GoTo /D [{page} 0 R /Fit] /Next << /S /JavaScript /JS (LEAK-SCRIPT) >> >>"),
            "",
            "",
            &[],
        );
        let (out, left) = first_page_alone(what, &file);
        assert!(left.scripts, "{what}");
        assert_eq!(holds(&out, "/OpenAction"), stays, "{what}");
    }
    // A plain destination stays when its page does.
    let file = two_pages("/OpenAction [3 0 R /Fit]", "", "", &[]);
    assert!(holds(
        &first_page_alone("destination", &file).0,
        "/OpenAction"
    ));
    // What cannot be read is no action: nothing is said left.
    let file = two_pages("/OpenAction 99 0 R", "", "", &[]);
    let (out, left) = first_page_alone("an action that is not there", &file);
    assert!(!left.scripts && !holds(&out, "/OpenAction"));
    let file = two_pages("/OpenAction [4 0 R /Fit]", "", "", &[]);
    assert!(!holds(
        &first_page_alone("dead destination", &file).0,
        "/OpenAction"
    ));
}

#[test]
fn a_field_group_out_of_fields_gives_no_value_of_a_page_left_out() {
    let extra = [
        "<< /T (group) /FT /Tx /Kids [8 0 R 9 0 R 10 0 R] >>".to_string(),
        format!("<< {WIDGET} /Parent 7 0 R /T (a) /V (KEEP-A) >>"),
        format!("<< {WIDGET} /Parent 7 0 R /T (b) /V (LEAK-B) >>"),
        "<< /Parent 7 0 R /T (c) /V (LEAK-C) /Kids [11 0 R] >>".to_string(),
        format!("<< {WIDGET} /Parent 10 0 R >>"),
    ];
    let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
    for catalog in [
        "/AcroForm << /Fields [8 0 R] >>",
        "/AcroForm << /Fields [] >>",
        "",
    ] {
        let file = two_pages(catalog, "/Annots [8 0 R]", "/Annots [9 0 R 11 0 R]", &extra);
        let (out, left) = first_page_alone(catalog, &file);
        assert!(holds(&out, "(group)"), "{catalog}: the group went");
        assert_eq!(left.fields, 1, "{catalog}");
    }
}

#[test]
fn a_field_of_a_kept_page_survives_a_loose_form_tree() {
    // A field that does not list its widget.
    let file = two_pages(
        "/AcroForm << /Fields [7 0 R 9 0 R] >>",
        "/Annots [8 0 R]",
        "/Annots [10 0 R]",
        &[
            "<< /T (KEEP-T) /FT /Tx /V (KEEP-V) >>",
            &format!("<< {WIDGET} /Parent 7 0 R >>"),
            "<< /T (LEAK-T) /FT /Tx /V (LEAK-V) >>",
            &format!("<< {WIDGET} /Parent 9 0 R >>"),
        ],
    );
    first_page_alone("a field without /Kids", &file);
    // A widget written in the page.
    let file = two_pages(
        "/AcroForm << /Fields [7 0 R] >>",
        &format!("/Annots [<< {WIDGET} /Parent 7 0 R >>]"),
        "",
        &["<< /T (KEEP-T) /FT /Tx /V (KEEP-V) >>"],
    );
    first_page_alone("a widget written in /Annots", &file);
    // Fields written in the form.
    let file = two_pages(
        "/AcroForm << /Fields [<< /T (KEEP-T) /V (KEEP-V) /Kids [7 0 R] >> << /T (LEAK-T) /V (LEAK-V) /Kids [<< /T (LEAK-U) /Kids [8 0 R] >>] >>] >>",
        "/Annots [7 0 R]",
        "/Annots [8 0 R]",
        &[&format!("<< {WIDGET} >>"), &format!("<< {WIDGET} >>")],
    );
    let (_, left) = first_page_alone("fields written in /Fields", &file);
    assert_eq!(left.fields, 2);
}

#[test]
fn an_annotation_of_a_page_left_out_is_not_reached_from_a_kept_one() {
    let file = two_pages(
        "",
        "/Annots [7 0 R 8 0 R]",
        "/Annots [9 0 R]",
        &[
            "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-REPLY) /IRT 9 0 R >>",
            "<< /Type /Annot /Subtype /Link /Rect [0 0 9 9] /Contents (KEEP-LINK) /A << /S /Hide /T [9 0 R] >> >>",
            "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (LEAK-NOTE) /Popup 10 0 R >>",
            "<< /Type /Annot /Subtype /Popup /Rect [0 0 9 9] /Contents (LEAK-POPUP) /Parent 9 0 R >>",
        ],
    );
    first_page_alone("a reply to a note of the other page", &file);
    // An annotation both pages list is on the kept one.
    let file = two_pages(
        "",
        "/Annots [7 0 R]",
        "/Annots [7 0 R]",
        &["<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-SHARED) >>"],
    );
    first_page_alone("a shared annotation", &file);
}

#[test]
fn an_article_does_not_chain_a_kept_page_to_the_others() {
    let file = two_pages(
        "/Threads [7 0 R]",
        "/B [8 0 R]",
        "/B [9 0 R]",
        &[
            "<< /F 8 0 R /I << /Title (LEAK-THREAD) >> >>",
            "<< /T 7 0 R /N 9 0 R /V 9 0 R /P 3 0 R /R [0 0 1 1] >>",
            "<< /T 7 0 R /N 8 0 R /V 8 0 R /P 4 0 R /R [0 0 1 1] /X (LEAK-BEAD) >>",
        ],
    );
    let (_, left) = first_page_alone("article", &file);
    assert_eq!(left.entries, ["/Threads"]);
}

#[test]
fn the_structure_trees_name_only_the_elements_that_stay() {
    let file = two_pages(
        "/StructTreeRoot 7 0 R /MarkInfo << /Marked true >>",
        "/StructParents 0",
        "/StructParents 1",
        &[
            "<< /Type /StructTreeRoot /K [8 0 R 9 0 R] /ParentTree << /Kids [11 0 R] >> /IDTree << /Kids [12 0 R 13 0 R] >> /AF [14 0 R] /Private (LEAK-PRIVATE) >>",
            &format!("<< {ELEMENT} /P 7 0 R /Pg 3 0 R /K 0 /ID (KEEP-ID) /ActualText (KEEP-T) >>"),
            &format!("<< {ELEMENT} /P 7 0 R /Pg 4 0 R /K 0 /ID (LEAK-ID) /ActualText (LEAK-T) >>"),
            // An element only the parent tree names.
            &format!("<< {ELEMENT} /P 7 0 R /Pg 4 0 R /K 1 /ActualText (LEAK-ORPHAN) >>"),
            "<< /Limits [0 1] /Nums [0 [8 0 R] 1 [9 0 R 10 0 R]] >>",
            "<< /Limits [(KEEP-ID) (KEEP-ID)] /Names [(KEEP-ID) 8 0 R] >>",
            "<< /Limits [(LEAK-ID) (LEAK-ID)] /Names [(LEAK-ID) 9 0 R] >>",
            "<< /Type /Filespec /F (a) /EF << /F 15 0 R >> >>",
            &stream("", "LEAK-FILE"),
        ],
    );
    let (out, left) = first_page_alone("structure trees", &file);
    assert_eq!(left.structure, 1);
    assert!(left.attachments);
    assert_eq!(left.entries, ["/StructTreeRoot/Private"]);
    let text = String::from_utf8_lossy(&out).into_owned();
    assert!(text.contains("/ParentTree << /Nums [0 ["), "{text}");
    assert!(!text.contains("] 1 ["), "{text}");
    assert!(text.contains("/IDTree << /Names [(KEEP-ID) "), "{text}");
    assert!(text.contains("/MarkInfo"), "{text}");
    // Page 2 alone: the element the root does not list is in no tree.
    let doc = Document::open(&file).unwrap();
    let out = ops::extract_pages(&doc, &[1]).unwrap();
    assert!(holds(&out, "LEAK-T") && !holds(&out, "KEEP-T") && !holds(&out, "LEAK-ORPHAN"));
    assert!(holds(&out, "/ParentTree << /Nums [1 ["));
    // No element left: no tree, and nothing says the file is tagged.
    let file = two_pages(
        "/StructTreeRoot << /K 7 0 R >> /MarkInfo << /Marked true >>",
        "",
        "",
        &[&format!(
            "<< {ELEMENT} /Pg 4 0 R /K 0 /ActualText (LEAK-T) >>"
        )],
    );
    let (out, _) = first_page_alone("no element left", &file);
    assert!(!holds(&out, "/StructTreeRoot") && !holds(&out, "/MarkInfo"));
}

#[test]
fn an_empty_cell_of_a_kept_page_stays() {
    let file = two_pages(
        "/StructTreeRoot << /K 7 0 R >>",
        "",
        "",
        &[
            "<< /S /TR /Pg 3 0 R /K [8 0 R 9 0 R 10 0 R] >>",
            "<< /S /TD /P 7 0 R /Pg 3 0 R /K 0 /ActualText (KEEP-A) >>",
            "<< /S /TD /P 7 0 R /Pg 3 0 R /T (KEEP-EMPTY) >>",
            // No page of its own: on the page of its row.
            "<< /S /TD /P 7 0 R /T (KEEP-BARE) >>",
            "<< /S /TD /P 7 0 R /Pg 4 0 R /T (LEAK-EMPTY) >>",
        ],
    );
    let file = {
        // The last cell is under the root, beside the row.
        let text = String::from_utf8(file).unwrap();
        text.replace(
            "/StructTreeRoot << /K 7 0 R >>",
            "/StructTreeRoot << /K [7 0 R 11 0 R] >>",
        )
    };
    // The cross-reference table is off by the edit: rebuilt on opening.
    let doc = Document::open(file.as_bytes()).unwrap();
    let (out, left) = ops::extract_pages_reporting(&doc, &[0]).unwrap();
    for mark in ["KEEP-A", "KEEP-EMPTY", "KEEP-BARE"] {
        assert!(holds(&out, mark), "{mark} was lost");
    }
    assert!(!holds(&out, "LEAK-EMPTY"));
    assert_eq!(left.structure, 1);
}

#[test]
fn loose_structure_of_a_kept_page_stays() {
    let cases = [
        ("an indirect number", "/StructTreeRoot << /K 7 0 R >>", format!("<< {ELEMENT} /Pg 3 0 R /K 8 0 R /ActualText (KEEP-T) >>"), "0".to_string()),
        ("a reference without its type", "/StructTreeRoot << /K 7 0 R >>", format!("<< {ELEMENT} /K [<< /MCID 0 /Pg 3 0 R >> << /MCID 0 /Pg 4 0 R >>] /ActualText (KEEP-T) >>"), "null".to_string()),
        ("an object reference", "/StructTreeRoot << /K 7 0 R >>", format!("<< {ELEMENT} /K << /Type /OBJR /Obj 8 0 R >> /ActualText (KEEP-T) >>"), "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-NOTE) >>".to_string()),
        ("an element written in place", "/StructTreeRoot << /K << /S /Document /K [<< /S /P /Pg 3 0 R /K 0 /ActualText (KEEP-T) >> << /S /P /Pg 4 0 R /K 0 /ActualText (LEAK-T) >>] >> >>", "null".to_string(), "null".to_string()),
        ("the page of the element above", "/StructTreeRoot << /K 7 0 R >>", "<< /S /Sect /Pg 3 0 R /K [8 0 R] >>".to_string(), format!("<< {ELEMENT} /K 0 /ActualText (KEEP-T) >>")),
    ];
    for (what, catalog, seventh, eighth) in cases {
        let first = if what == "an object reference" {
            "/Annots [8 0 R]"
        } else {
            ""
        };
        let file = two_pages(catalog, first, "", &[&seventh, &eighth]);
        first_page_alone(what, &file);
    }
    // The page of a reference wins over the page of its element.
    let file = two_pages(
        "/StructTreeRoot << /K [7 0 R 8 0 R] >>",
        "",
        "",
        &[
            &format!("<< {ELEMENT} /Pg 4 0 R /K << /Type /MCR /Pg 3 0 R /MCID 0 >> /ActualText (KEEP-T) >>"),
            &format!("<< {ELEMENT} /Pg 3 0 R /K << /Type /MCR /Pg 4 0 R /MCID 0 >> /ActualText (LEAK-T) >>"),
        ],
    );
    first_page_alone("the page of a reference", &file);
}

#[test]
fn the_form_carries_only_known_entries() {
    let file = two_pages(
        "/AcroForm << /Fields [7 0 R 8 0 R] /DA (KEEP-DA) /CO [8 0 R 7 0 R] /XFA (LEAK-XFA) /Private (LEAK-PRIVATE) >>",
        "/Annots [7 0 R]",
        "/Annots [8 0 R]",
        &[
            &format!("<< {WIDGET} /T (a) /V (KEEP-A) >>"),
            &format!("<< {WIDGET} /T (b) /V (LEAK-B) >>"),
        ],
    );
    let (out, left) = first_page_alone("form", &file);
    assert_eq!(left.entries, ["/AcroForm/Private", "/AcroForm/XFA"]);
    assert_eq!(left.fields, 1);
    assert!(holds(&out, "/CO ["), "the calculation order went");
}

#[test]
fn name_trees_keep_no_name_of_a_page_left_out() {
    for (what, catalog) in [
        (
            "nodes with limits",
            "/Names << /Dests << /Kids [7 0 R 8 0 R] >> >>",
        ),
        (
            "a leaf of its own",
            "/Names << /Dests << /Names 9 0 R >> >>",
        ),
        ("the old dictionary", "/Dests 10 0 R"),
        (
            "the old dictionary in place",
            "/Dests << /KEEP-DEST [3 0 R /Fit] /LEAK-DEST [4 0 R /Fit] >>",
        ),
    ] {
        let file = two_pages(
            catalog,
            "",
            "",
            &[
                "<< /Limits [(KEEP-DEST) (KEEP-DEST)] /Names [(KEEP-DEST) [3 0 R /Fit]] >>",
                "<< /Limits [(LEAK-DEST) (LEAK-DESTB)] /Names [(LEAK-DEST) [4 0 R /Fit] (LEAK-DESTB) << /D [4 0 R /Fit] >>] >>",
                "[(KEEP-DEST) [3 0 R /Fit] (LEAK-DEST) [4 0 R /Fit]]",
                "<< /KEEP-DEST [3 0 R /Fit] /LEAK-DEST [4 0 R /Fit] >>",
            ],
        );
        first_page_alone(what, &file);
    }
}

#[test]
fn an_outline_item_out_of_the_chain_goes() {
    // Item 9 is named by `/Last` and `/Prev` only; item 10 led to a
    // structure element of page 2; item 11 goes to page 2 by name.
    let file = two_pages(
        "/Outlines 7 0 R /StructTreeRoot << /K [13 0 R 14 0 R] >> /Names << /Dests << /Names [(two) [4 0 R /Fit]] >> >>",
        "",
        "",
        &[
            "<< /Type /Outlines /First 8 0 R /Last 9 0 R /Count 4 >>",
            "<< /Title (KEEP-FIRST) /Parent 7 0 R /Next 10 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title (LEAK-LAST) /Parent 7 0 R /Prev 8 0 R /Dest [4 0 R /Fit] >>",
            "<< /Title (LEAK-ELEMENT) /Parent 7 0 R /Prev 8 0 R /Next 11 0 R /SE 14 0 R >>",
            "<< /Title (LEAK-NAMED) /Parent 7 0 R /Prev 10 0 R /Next 12 0 R /Dest (two) >>",
            "<< /Title (KEEP-ELEMENT) /Parent 7 0 R /Prev 11 0 R /SE 13 0 R >>",
            &format!("<< {ELEMENT} /Pg 3 0 R /K 0 >>"),
            &format!("<< {ELEMENT} /Pg 4 0 R /K 0 >>"),
        ],
    );
    let (out, left) = first_page_alone("outline", &file);
    assert_eq!(left.bookmarks, 2);
    let again = Document::open(&out).unwrap();
    let titles: Vec<String> = fyp_core::navigation::outline(&again)
        .unwrap()
        .into_iter()
        .map(|item| item.title)
        .collect();
    assert_eq!(titles, ["KEEP-FIRST", "KEEP-ELEMENT"]);
    let text = String::from_utf8_lossy(&out).into_owned();
    // Linked again from both ends, and counted again.
    let first = text.find("/Title (KEEP-FIRST)").unwrap();
    let last = text.find("/Title (KEEP-ELEMENT)").unwrap();
    assert!(text.contains("/Count 2"), "{text}");
    let number = |at: usize| {
        let head = &text[..text[..at].rfind(" 0 obj").unwrap()];
        head[head.rfind('\n').unwrap() + 1..].to_string()
    };
    for (at, has, other, lacks) in [
        (first, "/Next", last, "/Prev "),
        (last, "/Prev", first, "/Next "),
    ] {
        let object = &text[text[..at].rfind("<<").unwrap()..at + text[at..].find(">>").unwrap()];
        let link = format!("{has} {} 0 R", number(other));
        assert!(
            object.contains(&link) && !object.contains(lacks),
            "{object}"
        );
    }
}

#[test]
fn a_closed_bookmark_counts_what_stays_under_it() {
    let file = two_pages(
        "/Outlines 7 0 R",
        "",
        "",
        &[
            "<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 >>",
            "<< /Title (KEEP-CHAPTER) /Parent 7 0 R /First 9 0 R /Last 11 0 R /Count -3 >>",
            "<< /Title (KEEP-A) /Parent 8 0 R /Next 10 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title (LEAK-B) /Parent 8 0 R /Prev 9 0 R /Next 11 0 R /Dest [4 0 R /Fit] >>",
            "<< /Title (KEEP-C) /Parent 8 0 R /Prev 10 0 R /A << /S /URI /URI (https://example.org/KEEP-URI) >> >>",
        ],
    );
    let (out, _) = first_page_alone("closed bookmark", &file);
    assert!(
        holds(&out, "/Count -2"),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

/// Trees whose nodes all name the same list of children: read once.
#[test]
fn trees_that_share_their_children_are_pruned_in_bounded_time() {
    let n = 40_000;
    let list: String = (0..n).map(|i| format!("{} 0 R ", 9 + i)).collect();
    let numbers: String = (0..n).map(|i| format!("{i} 8 0 R ")).collect();
    let shapes: [(&str, String, String, &str); 5] = [
        (
            "fields",
            "/AcroForm << /Fields 7 0 R >>".into(),
            format!("[{list}]"),
            "<< /T (x) /Kids 7 0 R >>",
        ),
        (
            "fields on the kept page",
            "/AcroForm << /Fields 7 0 R >>".into(),
            format!("[{list}]"),
            "<< /T (x) /Kids 7 0 R >>",
        ),
        (
            "elements",
            "/StructTreeRoot << /K 7 0 R >>".into(),
            format!("[0 {list}]"),
            "<< /Pg 3 0 R /K 7 0 R >>",
        ),
        (
            "a parent tree",
            "/StructTreeRoot << /K [5 0 R] /ParentTree << /Kids 7 0 R >> >>".into(),
            format!("[{list}]"),
            "<< /Nums 8 0 R >>",
        ),
        (
            "bookmarks",
            "/Outlines << /First 9 0 R /Last 9 0 R >>".into(),
            "null".into(),
            "",
        ),
    ];
    for (what, catalog, seventh, node) in shapes {
        let eighth = match what {
            // Every number of every node names the one element there is.
            "a parent tree" => format!("[{numbers}]").replace(" 8 0 R", " 5 0 R"),
            _ => "null".to_string(),
        };
        let mut objects = vec![
            format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 9 9] >>".to_string(),
            format!(
                "<< /Type /Page /Parent 2 0 R {} >>",
                if what == "fields on the kept page" {
                    "/Annots 7 0 R"
                } else {
                    ""
                }
            ),
            "<< /Type /Page /Parent 2 0 R >>".to_string(),
            if what == "a parent tree" {
                "<< /S /P /Pg 3 0 R /K 0 >>".to_string()
            } else {
                "null".to_string()
            },
            "null".to_string(),
            seventh,
            eighth,
        ];
        for i in 0..n {
            objects.push(if what == "bookmarks" {
                let next = if i + 1 < n {
                    format!("/Next {} 0 R", 10 + i)
                } else {
                    String::new()
                };
                format!("<< /Title (x) /First 9 0 R {next} /Dest [4 0 R /Fit] >>")
            } else {
                node.to_string()
            });
        }
        let file = build(&objects);
        let doc = Document::open(&file).unwrap();
        let started = std::time::Instant::now();
        let out = ops::extract_pages(&doc, &[0]).unwrap_or_else(|e| panic!("{what}: {e}"));
        // Quadratic, this takes minutes and gigabytes; linear, a moment.
        assert!(
            started.elapsed().as_secs() < 60,
            "{what}: {:?}",
            started.elapsed()
        );
        assert!(out.len() < 4 * file.len(), "{what}: {} bytes", out.len());
        let again = Document::open(&out).unwrap();
        assert_eq!(dangling_references(&again), Vec::<String>::new(), "{what}");
    }
}

/// What a kept page is drawn with is no node of a tree, whatever names it.
#[test]
fn a_tree_that_names_what_a_kept_page_draws_with_does_not_erase_it() {
    let resources = "<< /Font << /F1 8 0 R >> /ProcSet [(KEEP-RESOURCES)] >>";
    let font = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /X (KEEP-FONT) >>";
    let content = stream("", "BT /F1 9 Tf (KEEP-CONTENT) Tj ET");
    for catalog in [
        "/AcroForm << /Fields [7 0 R] >>",
        "/AcroForm << /Fields [8 0 R 9 0 R] >>",
        "/StructTreeRoot << /K [8 0 R] >>",
        "/StructTreeRoot << /K [7 0 R] >>",
        "/Outlines << /First 7 0 R /Last 8 0 R >>",
    ] {
        let file = two_pages(
            catalog,
            "/Resources 7 0 R /Contents 9 0 R",
            "",
            &[resources, font, &content],
        );
        first_page_alone(catalog, &file);
    }
}

/// The `/Annots` of a page left out may name what is no annotation: an
/// object number used again.
#[test]
fn an_annotation_list_of_a_page_left_out_does_not_erase_what_a_kept_page_uses() {
    let file = two_pages(
        "",
        "/Resources 7 0 R /Contents 9 0 R",
        "/Annots [5 0 R 7 0 R 8 0 R]",
        &[
            "<< /Font << /F1 8 0 R >> /ProcSet [(KEEP-RESOURCES)] >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /X (KEEP-FONT) >>",
            &stream("", "BT /F1 9 Tf (KEEP-CONTENT) Tj ET"),
        ],
    );
    first_page_alone("a stale list of annotations", &file);
}

#[test]
fn a_bookmark_carries_no_script() {
    let file = two_pages(
        "/Outlines 7 0 R",
        "",
        "",
        &[
            "<< /Type /Outlines /First 8 0 R /Last 10 0 R /Count 3 >>",
            "<< /Title (LEAK-SCRIPTED) /Parent 7 0 R /Next 9 0 R /A << /S /JavaScript /JS (LEAK-SCRIPT) >> >>",
            "<< /Title (KEEP-JUMP) /Parent 7 0 R /Prev 8 0 R /Next 10 0 R /A << /S /GoTo /D [3 0 R /Fit] /Next << /S /JavaScript /JS (LEAK-NEXT) >> >> >>",
            "<< /Title (KEEP-CHAPTER) /Parent 7 0 R /Prev 9 0 R /First 11 0 R /Last 11 0 R /Count 1 /A 12 0 R >>",
            "<< /Title (KEEP-UNDER) /Parent 10 0 R /Dest [3 0 R /Fit] >>",
            "<< /S /JavaScript /JS (LEAK-CHAPTER-SCRIPT) >>",
        ],
    );
    let (out, left) = first_page_alone("scripted bookmarks", &file);
    assert!(left.scripts);
    assert_eq!(left.bookmarks, 1);
    // The bookmark after the one that went is the first of its level.
    let text = String::from_utf8_lossy(&out).into_owned();
    let at = text.find("/Title (KEEP-JUMP)").unwrap();
    let object = &text[text[..at].rfind("obj").unwrap()..at];
    assert!(!object.contains("/Prev"), "{object}");
}

#[test]
fn a_link_keeps_no_name_of_a_destination_left_out() {
    let link = "/Type /Annot /Subtype /Link /Rect [0 0 9 9]";
    for catalog in [
        "/Names << /Dests << /Names [(KEEP-NAME) [3 0 R /Fit] (LEAK-NAME) [4 0 R /Fit]] >> >> /Outlines << /First 11 0 R /Last 11 0 R >>",
        "/Dests << /KEEP-NAME [3 0 R /Fit] /LEAK-NAME [4 0 R /Fit] >> /Outlines << /First 12 0 R /Last 12 0 R >>",
    ] {
        let file = two_pages(
            catalog,
            "/Annots [7 0 R 8 0 R 9 0 R 10 0 R]",
            "",
            &[
                &format!("<< {link} /Dest (LEAK-NAME) >>"),
                &format!("<< {link} /A << /S /GoTo /D (LEAK-NAME) >> >>"),
                &format!("<< {link} /Dest (KEEP-NAME) /Contents (KEEP-LINK) >>"),
                // Another file: its names are not this one's.
                &format!("<< {link} /A << /S /GoToR /F (other.pdf) /D (KEEP-REMOTE) >> >>"),
                "<< /Title (LEAK-BOOKMARK) /Dest (LEAK-NAME) >>",
                "<< /Title (LEAK-BOOKMARK) /Dest /LEAK-NAME >>",
            ],
        );
        let (out, left) = first_page_alone(catalog, &file);
        assert_eq!(left.bookmarks, 1, "{catalog}");
        let again = Document::open(&out).unwrap();
        let page = &ops::pages(&again).unwrap()[0];
        assert!(
            matches!(page.dict.get(&fyp_core::object::Name::new("Annots")), Some(fyp_core::object::Object::Array(a)) if a.len() == 2),
            "{catalog}: the dead links stay"
        );
    }
    // The opening jump by name.
    for (name, stays) in [("KEEP-NAME", true), ("LEAK-NAME", false)] {
        let file = two_pages(
            &format!("/Names << /Dests << /Names [(KEEP-NAME) [3 0 R /Fit] (LEAK-NAME) [4 0 R /Fit]] >> >> /OpenAction << /S /GoTo /D ({name}) >>"),
            "",
            "",
            &[],
        );
        assert_eq!(
            holds(&first_page_alone(name, &file).0, "/OpenAction"),
            stays
        );
    }
}

#[test]
fn a_field_stays_under_the_fields_above_it() {
    // The field in the middle does not name the one above it.
    let file = two_pages(
        "/AcroForm << /Fields [7 0 R] >>",
        "/Annots [9 0 R]",
        "",
        &[
            "<< /T (KEEP-TOP) /Kids [8 0 R] >>",
            "<< /T (KEEP-MIDDLE) /FT /Tx /V (KEEP-V) /Kids [9 0 R] >>",
            &format!("<< {WIDGET} /Parent 8 0 R >>"),
        ],
    );
    let (out, left) = first_page_alone("a field without /Parent", &file);
    assert_eq!(left.fields, 0);
    assert!(holds(&out, "/Fields ["), "the form went");
    assert!(!holds(&out, "/Fields []"), "the form lists nothing");
}

/// What names a field or an element that went names nothing: an action,
/// a reference from another element.
#[test]
fn what_went_is_named_by_nothing_that_stays() {
    let file = two_pages(
        "/AcroForm << /Fields [7 0 R 8 0 R] >> /StructTreeRoot << /K [10 0 R 11 0 R] >>",
        "/Annots [7 0 R]",
        "/Annots [9 0 R]",
        &[
            &format!(
                "<< {WIDGET} /T (KEEP-BUTTON) /FT /Btn /A << /S /ResetForm /Fields [8 0 R] >> >>"
            ),
            "<< /T (LEAK-FIELD) /FT /Tx /V (LEAK-V) /Kids [9 0 R] >>",
            &format!("<< {WIDGET} /Parent 8 0 R >>"),
            &format!("<< {ELEMENT} /Pg 3 0 R /K 0 /ActualText (KEEP-T) /Ref [11 0 R] >>"),
            &format!("<< {ELEMENT} /Pg 4 0 R /K 0 /ActualText (LEAK-T) >>"),
        ],
    );
    first_page_alone("an action and a reference", &file);
}

#[test]
fn an_action_to_an_article_does_not_bring_the_article() {
    let file = two_pages(
        "/Threads [8 0 R]",
        "/Annots [7 0 R] /B [9 0 R]",
        "/B [10 0 R]",
        &[
            "<< /Type /Annot /Subtype /Link /Rect [0 0 9 9] /Contents (KEEP-LINK) /A << /S /Thread /D 8 0 R >> >>",
            "<< /F 9 0 R /I << /Title (LEAK-THREAD) >> >>",
            "<< /T 8 0 R /N 10 0 R /V 10 0 R /P 3 0 R /R [0 0 1 1] >>",
            "<< /T 8 0 R /N 9 0 R /V 9 0 R /P 4 0 R /R [0 0 1 1] /X (LEAK-BEAD) >>",
        ],
    );
    first_page_alone("an action to an article", &file);
}

#[test]
fn an_empty_cell_that_says_no_page_stays_in_its_row() {
    let file = two_pages(
        "/StructTreeRoot << /K [7 0 R 12 0 R] >>",
        "",
        "",
        &[
            "<< /S /TR /K [8 0 R 9 0 R 10 0 R 11 0 R 8 0 R] >>",
            "<< /S /TD /Pg 3 0 R /K 0 /ActualText (KEEP-A) >>",
            "<< /S /TD /ID (KEEP-BARE) /Lang (KEEP-LANG) /ActualText (LEAK-TEXT) /Alt (LEAK-ALT) /E (LEAK-E) /T (LEAK-T) /A << /O /Table /Summary (LEAK-SUMMARY) >> /Phoneme (LEAK-PHONEME) /Private (LEAK-PRIVATE) >>",
            "<< /S /TD /ID (KEEP-EMPTY-LIST) /K [] >>",
            "<< /S /TD /ID (KEEP-NESTED) /K [<< /S /P /ID (KEEP-INSIDE) >>] >>",
            // A row of the other page: its empty cell goes with it.
            "<< /S /TR /K [13 0 R 14 0 R] >>",
            "<< /S /TD /Pg 4 0 R /K 0 /ActualText (LEAK-B) >>",
            "<< /S /TD /ID (LEAK-BARE) >>",
        ],
    );
    let (out, left) = first_page_alone("empty cells", &file);
    assert_eq!(left.structure, 3);
    let text = String::from_utf8_lossy(&out).into_owned();
    let row = text.find("/S /TR").unwrap();
    let object =
        &text[text[..row].rfind("obj").unwrap()..row + text[row..].find("endobj").unwrap()];
    assert_eq!(object.matches(" 0 R").count(), 5, "{object}");
}

/// Lists of annotations that pages share are read once.
#[test]
fn pages_that_share_their_annotations_are_copied_in_bounded_time() {
    let n = 6_000;
    let list: String = (0..n).map(|i| format!("{} 0 R ", 4 + n + i)).collect();
    let kids: String = (0..n).map(|i| format!("{} 0 R ", 4 + i)).collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {n} /MediaBox [0 0 9 9] >>"),
        format!("[{list}]"),
    ];
    for _ in 0..n {
        objects.push("<< /Type /Page /Parent 2 0 R /Annots 3 0 R >>".to_string());
    }
    for _ in 0..n {
        objects.push(
            "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-NOTE) >>".to_string(),
        );
    }
    let file = build(&objects);
    let doc = Document::open(&file).unwrap();
    let started = std::time::Instant::now();
    let out = ops::extract_pages(&doc, &[0]).unwrap();
    assert!(started.elapsed().as_secs() < 60, "{:?}", started.elapsed());
    // The list is the kept page's too: its notes stay.
    assert!(holds(&out, "KEEP-NOTE"));
}

/// The fixture written again with a cross-reference stream: what is read
/// from a compressed section is pruned the same.
#[test]
fn a_source_with_a_cross_reference_stream_is_pruned_the_same() {
    use fyp_core::writer::{Writer, XrefStyle};
    let bytes = fixture();
    let doc = Document::open(&bytes).unwrap();
    let again = Writer::new(doc.version())
        .xref_style(XrefStyle::Stream)
        .write(&doc)
        .unwrap();
    let doc = Document::open(&again).unwrap();
    for kept in PARTS {
        let out = ops::extract_pages(&doc, kept).unwrap();
        check(&format!("extract {kept:?}"), &out, kept);
    }
}

// ---------------------------------------------------------------------------
// tests/fixtures/leftovers-loose.pdf
// ---------------------------------------------------------------------------

/// A kept page is spared with what draws it, not with what its actions or
/// its private data name: a field or an element of another page goes.
#[test]
fn an_action_of_a_kept_page_brings_no_field_of_another() {
    // The field of page 2 is not its own widget: nothing but the form
    // tells that it goes.
    let form = "/AcroForm << /Fields [7 0 R 8 0 R] >>";
    let fields = [
        "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /T (a) /V (KEEP-A) >>",
        "<< /T (b) /V (LEAK-B) /Kids [9 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /Parent 8 0 R >>",
    ];
    for action in [
        "/AA << /O << /S /ResetForm /Fields [8 0 R] >> >>",
        "/AA << /O << /S /Hide /T 8 0 R >> >>",
        "/PieceInfo << /App << /Private 8 0 R >> >>",
        "/X 8 0 R",
    ] {
        let file = two_pages(
            form,
            &format!("/Annots [7 0 R] {action}"),
            "/Annots [9 0 R]",
            &fields,
        );
        let (_, left) = first_page_alone(action, &file);
        assert_eq!(left.fields, 1, "{action}");
    }
    // A group that holds a field of each page gives the kept one alone.
    let file = two_pages(
        "/AcroForm << /Fields [9 0 R] >>",
        "/Annots [7 0 R] /AA << /O << /S /ResetForm /Fields [7 0 R] >> >>",
        "/Annots [10 0 R]",
        &[
            "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /Parent 9 0 R /T (a) /V (KEEP-A) >>",
            "<< /Parent 9 0 R /T (b) /V (LEAK-B) /Kids [10 0 R] >>",
            "<< /T (group) /Kids [7 0 R 8 0 R] >>",
            "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /Parent 8 0 R >>",
        ],
    );
    let (_, left) = first_page_alone("a group", &file);
    assert_eq!(left.fields, 1);
    // An element of the other page that the private data of the kept
    // page names.
    let file = two_pages(
        "/StructTreeRoot << /K [7 0 R 8 0 R] >>",
        "/PieceInfo << /App << /Private 8 0 R >> >>",
        "",
        &[
            "<< /S /P /Pg 3 0 R /K 0 /ActualText (KEEP-T) >>",
            "<< /S /P /Pg 4 0 R /K 0 /ActualText (LEAK-T) >>",
        ],
    );
    first_page_alone("an element", &file);
}

/// A kept page that the catalog gives for its form, and that lists a live
/// field as a form would, stays a page.
#[test]
fn a_kept_page_given_for_the_form_stays_a_page() {
    let file = two_pages(
        "/AcroForm 3 0 R",
        "/Annots [7 0 R] /Fields [7 0 R]",
        "",
        &["<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /T (a) /V (KEEP-V) >>"],
    );
    let (out, _) = first_page_alone("a page for a form", &file);
    assert!(holds(&out, "/Contents"));
}

/// A tree whose root a kept page names is pruned like any other.
#[test]
fn a_tree_whose_root_a_kept_page_names_is_pruned_all_the_same() {
    let file = two_pages(
        "/AcroForm 7 0 R",
        "/X 7 0 R /Annots [8 0 R]",
        "",
        &[
            "<< /Fields [8 0 R 9 0 R] /XFA (LEAK-XFA) /Private (LEAK-PRIVATE) >>",
            "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /T (b) /V (KEEP-B) >>",
            "<< /T (h) /V (LEAK-HIDDEN) >>",
        ],
    );
    let (_, left) = first_page_alone("a form", &file);
    assert_eq!(left.fields, 1);
    let file = two_pages(
        "/StructTreeRoot 7 0 R",
        "/X 7 0 R",
        "",
        &[
            "<< /Type /StructTreeRoot /K [8 0 R 9 0 R] >>",
            "<< /S /P /Pg 3 0 R /K 0 /ActualText (KEEP-T) >>",
            "<< /S /P /Pg 4 0 R /K 0 /ActualText (LEAK-T) >>",
        ],
    );
    first_page_alone("a structure", &file);
    let file = two_pages(
        "/Outlines 7 0 R",
        "/X 7 0 R",
        "",
        &[
            "<< /Type /Outlines /First 8 0 R /Last 9 0 R /Count 2 >>",
            "<< /Title (KEEP-BM) /Parent 7 0 R /Next 9 0 R /Dest [3 0 R /Fit] >>",
            "<< /Title (LEAK-BM) /Parent 7 0 R /Prev 8 0 R /Dest [4 0 R /Fit] >>",
        ],
    );
    first_page_alone("an outline", &file);
}

/// The document parts (ISO 32000-2, 14.12) chain every page to the
/// others, as the beads of an article do.
#[test]
fn the_document_parts_do_not_chain_a_kept_page_to_the_others() {
    let file = two_pages(
        "/DPartRoot 7 0 R",
        "/DPart 9 0 R",
        "/DPart 10 0 R",
        &[
            "<< /Type /DPartRoot /DPartRootNode 8 0 R >>",
            "<< /Type /DPart /Parent 7 0 R /DParts [[9 0 R 10 0 R]] >>",
            "<< /Type /DPart /Parent 8 0 R /Start 3 0 R /DPM << /Name (LEAK-FIRST-DPM) >> >>",
            "<< /Type /DPart /Parent 8 0 R /Start 4 0 R /DPM << /Name (LEAK-DPM) >> >>",
        ],
    );
    let (out, left) = first_page_alone("document parts", &file);
    assert!(!holds(&out, "/DPart"));
    assert_eq!(left.entries, ["/DPartRoot"]);
}

/// An entry of the catalog that cannot be read is read as absent, as the
/// copy reads every object: the pages are extracted all the same.
#[test]
fn a_partial_copy_reads_an_unreadable_catalog_entry_as_absent() {
    for catalog in [
        "/OpenAction 7 0 R",
        "/Names 7 0 R",
        "/Names << /EmbeddedFiles 7 0 R >>",
        "/Names << /JavaScript << /Kids 7 0 R >> >>",
    ] {
        let file = two_pages(catalog, "", "", &["<< /Dests ((( "]);
        first_page_alone(catalog, &file);
    }
}

/// A bookmark keeps no script, whatever kind of action carries it.
#[test]
fn a_bookmark_keeps_no_script_of_another_action() {
    let file = two_pages(
        "/Outlines 7 0 R",
        "",
        "",
        &[
            "<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 >>",
            "<< /Title (KEEP-BM) /Parent 7 0 R /A << /S /Rendition /OP 4 /JS (LEAK-JS) >> >>",
        ],
    );
    let (_, left) = first_page_alone("a rendition", &file);
    assert_eq!(left.bookmarks, 0);
    assert!(left.scripts);
}

/// The action of a bookmark may be the action of a link of a kept page:
/// the bookmark loses its script, the link keeps its own.
#[test]
fn a_bookmark_that_shares_its_action_with_a_kept_link_leaves_it_whole() {
    for (action, title) in [
        ("<< /S /JavaScript /JS (KEEP-LINK-SCRIPT) >>", "LEAK-BM"),
        (
            "<< /S /Rendition /OP 4 /JS (KEEP-LINK-SCRIPT) >>",
            "KEEP-BM",
        ),
        (
            "<< /S /GoTo /D [3 0 R /Fit] /Next << /S /URI /URI (KEEP-NEXT) >> >>",
            "KEEP-BM",
        ),
    ] {
        let file = two_pages(
            "/Outlines 7 0 R",
            "/Annots [9 0 R]",
            "",
            &[
                "<< /Type /Outlines /First 8 0 R /Last 8 0 R /Count 1 >>",
                &format!("<< /Title ({title}) /Parent 7 0 R /A 10 0 R >>"),
                "<< /Type /Annot /Subtype /Link /Rect [0 0 9 9] /A 10 0 R >>",
                action,
            ],
        );
        let (out, left) = first_page_alone(action, &file);
        assert!(left.scripts, "{action}");
        // Once in the link, never in the bookmark.
        let text = String::from_utf8_lossy(&out).into_owned();
        assert_eq!(
            text.matches("/JS").count() + text.matches("/Next").count(),
            1,
            "{text}"
        );
    }
}

/// The action of a bookmark may be no action at all: nothing of another
/// bookmark is copied into it.
#[test]
fn a_bookmark_whose_action_is_another_bookmark_takes_nothing_of_it() {
    for (second, script) in [
        ("/Dest [4 0 R /Fit]", "null"),
        ("/A 11 0 R", "<< /S /JavaScript /JS (LEAK-JS) >>"),
    ] {
        let file = two_pages(
            "/Outlines 7 0 R",
            "",
            "",
            &[
                "<< /Type /Outlines /First 8 0 R /Last 10 0 R /Count 3 >>",
                "<< /Title (KEEP-FIRST) /Parent 7 0 R /Next 9 0 R /A 9 0 R >>",
                &format!("<< /Title (LEAK-BM) /Parent 7 0 R /Prev 8 0 R /Next 10 0 R {second} >>"),
                "<< /Title (KEEP-LAST) /Parent 7 0 R /Prev 9 0 R /Dest [3 0 R /Fit] >>",
                script,
            ],
        );
        first_page_alone(second, &file);
    }
}

/// A note of a page left out goes whatever type it says: the reply of a
/// kept page does not bring it back.
#[test]
fn an_annotation_of_a_page_left_out_goes_whatever_type_it_says() {
    for kind in ["/Type /Annotation", "/Type /Widget", "/Type 9 0 R", ""] {
        let file = two_pages(
            "",
            "/Annots [7 0 R]",
            "/Annots [8 0 R]",
            &[
                "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-REPLY) /IRT 8 0 R >>",
                &format!("<< {kind} /Subtype /Text /Rect [0 0 9 9] /Contents (LEAK-NOTE) >>"),
                "/Annot",
            ],
        );
        first_page_alone(kind, &file);
    }
}

/// Two pages, and the trees of a document written as files in the wild
/// write them, or as a hostile file would: the shapes above in one file,
/// for the fuzzer to start from. `KEEP-…` holds to page 1, `LEAK-…` to
/// page 2 or to the document.
fn loose() -> Vec<u8> {
    let link = "/Type /Annot /Subtype /Link /Rect [0 0 9 9]";
    let extra = [
        // 7 to 13: a form that lists a part of its fields, one of them in
        // place; a signature that names the catalog.
        "<< /T (KEEP-GROUP) /FT /Tx /Kids [8 0 R 9 0 R] >>".to_string(),
        format!("<< {WIDGET} /Parent 7 0 R /T (a) /V (KEEP-A) >>"),
        format!("<< {WIDGET} /Parent 7 0 R /T (b) /V (LEAK-B) >>"),
        format!("<< {WIDGET} /FT /Sig /T (KEEP-SIG) /V 11 0 R >>"),
        "<< /Type /Sig /Contents <00> /Reference [<< /Type /SigRef /Data 1 0 R >>] >>".to_string(),
        format!("<< {WIDGET} >>"),
        "<< /S /JavaScript /JS (LEAK-SCRIPT) >>".to_string(),
        // 14 to 20: notes and links across the pages, named destinations.
        "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (KEEP-REPLY) /IRT 15 0 R >>".to_string(),
        "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /Contents (LEAK-NOTE) >>".to_string(),
        format!("<< {link} /Dest (LEAK-DEST) >>"),
        format!("<< {link} /Dest (KEEP-DEST) /Contents (KEEP-LINK) >>"),
        "<< /Limits [(KEEP-DEST) (KEEP-DEST)] /Names [(KEEP-DEST) [3 0 R /Fit]] >>".to_string(),
        "<< /Limits [(LEAK-DEST) (LEAK-DEST)] /Names 20 0 R >>".to_string(),
        "[(LEAK-DEST) [4 0 R /Fit]]".to_string(),
        // 21 to 28: a structure with references without type, an element
        // in place, an empty cell, an element only the parent tree names.
        "<< /Type /StructTreeRoot /K << /S /Document /K [22 0 R 23 0 R 24 0 R] >> /ParentTree << /Kids [26 0 R] >> /IDTree << /Names [(KEEP-ID) 22 0 R (LEAK-ID) 23 0 R] >> /AF [27 0 R] >>".to_string(),
        "<< /S /P /ID (KEEP-ID) /K [<< /MCID 0 /Pg 3 0 R >>] /ActualText (KEEP-T) >>".to_string(),
        "<< /S /P /ID (LEAK-ID) /Pg 4 0 R /K 0 /ActualText (LEAK-T) >>".to_string(),
        "<< /S /TR /K [<< /S /TD /Pg 3 0 R /K 1 /T (KEEP-CELL) >> << /S /TD /ID (KEEP-EMPTY) >>] >>".to_string(),
        "<< /S /P /Pg 4 0 R /K 1 /ActualText (LEAK-ORPHAN) >>".to_string(),
        "<< /Limits [0 1] /Nums [0 [22 0 R] 1 [23 0 R 25 0 R]] >>".to_string(),
        "<< /Type /Filespec /F (a) /EF << /F 28 0 R >> >>".to_string(),
        stream("", "LEAK-FILE"),
        // 29 to 33: an outline with a scripted item, an item that leads
        // to an element, an item out of the chain.
        "<< /Type /Outlines /First 30 0 R /Last 33 0 R >>".to_string(),
        "<< /Title (KEEP-JUMP) /Next 31 0 R /A << /S /GoTo /D [3 0 R /Fit] /Next 13 0 R >> >>".to_string(),
        "<< /Title (LEAK-SCRIPTED) /Prev 30 0 R /Next 32 0 R /A 13 0 R >>".to_string(),
        "<< /Title (LEAK-ELEMENT) /Prev 31 0 R /SE 23 0 R >>".to_string(),
        "<< /Title (LEAK-LAST) /Prev 32 0 R /Dest [4 0 R /Fit] >>".to_string(),
    ];
    let extra: Vec<&str> = extra.iter().map(String::as_str).collect();
    two_pages(
        "/AcroForm << /Fields [8 0 R 10 0 R << /T (LEAK-DIRECT) /V (LEAK-V) /Kids [12 0 R] >>] /Private (LEAK-PRIVATE) >> \
         /Names << /Dests << /Kids [18 0 R 19 0 R] >> /JavaScript << /Names [(j) 13 0 R] >> >> \
         /OpenAction << /S /GoTo /D [3 0 R /Fit] /Next 13 0 R >> \
         /StructTreeRoot 21 0 R /MarkInfo << /Marked true >> /Outlines 29 0 R",
        "/Annots [8 0 R 10 0 R 14 0 R 16 0 R 17 0 R] /StructParents 0",
        "/Annots [9 0 R 12 0 R 15 0 R] /StructParents 1",
        &extra,
    )
}

fn loose_path() -> std::path::PathBuf {
    tests_dir().join("fixtures").join("leftovers-loose.pdf")
}

/// Writes `tests/fixtures/leftovers-loose.pdf`.
#[test]
#[ignore = "rewrites tests/fixtures/leftovers-loose.pdf"]
fn generate_leftovers_loose() {
    std::fs::write(loose_path(), loose()).unwrap();
}

#[test]
fn the_loose_fixture_keeps_its_first_page_and_nothing_of_the_other() {
    let bytes = std::fs::read(loose_path()).unwrap();
    assert_eq!(
        bytes,
        loose(),
        "leftovers-loose.pdf is not what generates it"
    );
    let (out, left) = first_page_alone("leftovers-loose.pdf", &bytes);
    assert!(left.scripts && left.attachments);
    assert!(holds(&out, "/OpenAction"));
    // Page 2 alone keeps what is its own.
    let doc = Document::open(&bytes).unwrap();
    let out = ops::extract_pages(&doc, &[1]).unwrap();
    for mark in ["LEAK-B", "LEAK-NOTE", "LEAK-T", "LEAK-CONTENT"] {
        assert!(holds(&out, mark), "page 2 lost {mark}");
    }
    for mark in [
        "KEEP-A",
        "KEEP-REPLY",
        "KEEP-T",
        "KEEP-CONTENT",
        "LEAK-SCRIPT",
        "LEAK-FILE",
    ] {
        assert!(!holds(&out, mark), "page 2 took {mark}");
    }
}

/// The objects of `shared-resources.pdf`: three pages under one list of
/// resources, inherited from the page tree. Page n draws its image, writes
/// with its font and draws its form, which carries a text; the form of page
/// 3 names the common list as its own.
fn shared_resources() -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 200 200] /Resources 6 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 8 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 9 0 R >>".into(),
        "<< /ProcSet [/PDF /Text /ImageB] /XObject << /Im1 10 0 R /Im2 11 0 R /Im3 12 0 R /Fm1 13 0 R /Fm2 14 0 R /Fm3 15 0 R >> /Font << /F1 16 0 R /F2 17 0 R /F3 18 0 R >> >>".into(),
    ];
    for n in 1..=3 {
        objects.push(stream(
            "",
            &format!("q 60 0 0 60 10 130 cm /Im{n} Do Q\nBT /F{n} 14 Tf 10 100 Td (Page {n}) Tj ET\n/Fm{n} Do"),
        ));
    }
    for n in 1..=3 {
        // 16 x 1 grey samples.
        objects.push(stream(
            "/Type /XObject /Subtype /Image /Width 16 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8",
            &format!("MARK-P{n}-IMAGE..."),
        ));
    }
    for (n, own) in [
        (1, "<< /Font << /F 16 0 R >> >>"),
        (2, "<< /Font << /F 17 0 R >> >>"),
        (3, "6 0 R"),
    ] {
        let font = if n == 3 { "F3" } else { "F" };
        objects.push(stream(
            &format!("/Type /XObject /Subtype /Form /BBox [0 0 200 200] /Resources {own}"),
            &format!("BT /{font} 10 Tf 10 50 Td (MARK-P{n}-FORM) Tj ET"),
        ));
    }
    for (n, base) in [(1, "Helvetica"), (2, "Times-Roman"), (3, "Courier")] {
        objects.push(format!(
            "<< /Type /Font /Subtype /Type1 /BaseFont /{base} /Mark (MARK-P{n}-FONT) >>"
        ));
    }
    build(&objects)
}

fn shared_resources_path() -> std::path::PathBuf {
    tests_dir().join("fixtures").join("shared-resources.pdf")
}

/// Writes `tests/fixtures/shared-resources.pdf`.
#[test]
#[ignore = "rewrites tests/fixtures/shared-resources.pdf"]
fn generate_shared_resources() {
    std::fs::write(shared_resources_path(), shared_resources()).unwrap();
}

/// Each selection of pages has the image, the font and the form, with its
/// text, of its pages, and of no other.
#[test]
fn a_form_xobject_only_another_page_draws_does_not_stay() {
    let bytes = std::fs::read(shared_resources_path()).unwrap();
    assert_eq!(bytes, shared_resources(), "not what generates the fixture");
    let doc = Document::open(&bytes).unwrap();
    for selection in 1..8usize {
        let kept: Vec<usize> = (0..3).filter(|p| selection & (1 << p) != 0).collect();
        let (out, left) = ops::extract_pages_reporting(&doc, &kept).unwrap();
        for page in 0..3 {
            for part in ["IMAGE", "FONT", "FORM"] {
                let marker = format!("MARK-P{}-{part}", page + 1);
                let there = out.windows(marker.len()).any(|w| w == marker.as_bytes());
                assert_eq!(there, kept.contains(&page), "{marker} in pages {kept:?}");
            }
        }
        assert_eq!(left.resources, 3 * (3 - kept.len()), "{kept:?}");
        assert!(left.unread.is_empty());
        let again = Document::open(&out).unwrap();
        assert!(again.reconstructed().is_none());
        assert!(dangling_references(&again).is_empty());
        assert_eq!(ops::pages(&again).unwrap().len(), kept.len());
    }
}
