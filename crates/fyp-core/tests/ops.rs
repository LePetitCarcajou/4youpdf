//! Page operations (`fyp_core::ops`) on the fixtures and on a few corpus
//! files: every result opens without repair, holds the expected pages,
//! keeps each page equal to its model in the source, and points at no
//! missing object or dropped page.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::path::{Path, PathBuf};

use common::{compare, dangling_references, dead_destinations, deep_equal, tests_dir};
use fyp_core::document::Document;
use fyp_core::object::{Dict, Name, ObjRef, Object};
use fyp_core::ops::{self, Page, Selection};
use fyp_core::writer::{Writer, XrefStyle};
use fyp_core::Error;

const DEPTH: usize = 64;

/// Fixtures built with destinations to no page (tests/fixtures/README.md).
const SOURCES_WITH_DEAD_DESTINATIONS: [&str; 1] = ["dest-missing-page.pdf"];

/// Fixtures whose pages point at what belongs to several pages (a form
/// field, a structure element, a list of resources): a copy of some pages
/// changes what a kept page reaches, on purpose. `tests/partial.rs` checks
/// them.
const SOURCES_FOR_PARTIAL_COPIES: [&str; 3] = [
    "leftovers.pdf",
    "leftovers-loose.pdf",
    "shared-resources.pdf",
];

fn fixture(name: &str) -> Vec<u8> {
    let path = tests_dir().join("fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Corpus files worth exercising, when the corpus is fetched: many
/// pages, outlines, named destinations, forms, object streams, a deep and
/// a looping page tree.
fn corpus_files() -> Vec<(String, Vec<u8>)> {
    let root = tests_dir().join("corpus");
    [
        "qpdf/outlines-with-actions.pdf",
        "qpdf/outlines-with-old-root-dests.pdf",
        "qpdf/page-labels-and-outlines.pdf",
        "qpdf/form-fields-and-annotations.pdf",
        "qpdf/pages-loop.pdf",
        "qpdf/direct-outlines.pdf",
        "qpdf/duplicate-page-inherited.pdf",
        "pdfjs/issue15367.pdf",
        "pdfjs/tracemonkey.pdf",
        "pdfjs/160F-2019.pdf",
    ]
    .iter()
    .filter_map(|rel| {
        let path: PathBuf = root.join(rel);
        std::fs::read(&path)
            .ok()
            .map(|bytes| (rel.to_string(), bytes))
    })
    .collect()
}

/// Every source worth testing: the fixtures with a page tree, plus the
/// corpus files present.
fn sources() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = common::pdf_files(&tests_dir().join("fixtures"))
        .into_iter()
        .filter_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            let doc = Document::open(&bytes).ok()?;
            ops::pages(&doc).ok()?;
            // A source whose destinations already lead nowhere cannot
            // give an output free of them: the operations only drop
            // destinations to the pages they remove. Named, so that no
            // other fixture leaves this test unnoticed.
            let name = path.file_name()?.to_string_lossy().into_owned();
            if SOURCES_WITH_DEAD_DESTINATIONS.contains(&name.as_str()) {
                assert!(
                    !dead_destinations(&doc).is_empty(),
                    "{name} no longer has dead destinations"
                );
                return None;
            }
            if SOURCES_FOR_PARTIAL_COPIES.contains(&name.as_str()) {
                return None;
            }
            Some((name, bytes))
        })
        .collect();
    out.extend(corpus_files());
    out
}

/// Open a result and check what every operation guarantees.
fn check_output<'o>(name: &str, out: &'o [u8], expected_pages: usize) -> Document<'o> {
    let doc = Document::open(out).unwrap_or_else(|e| panic!("{name}: reopen: {e}"));
    assert_eq!(doc.reconstructed(), None, "{name}: output needed repair");
    // Nor a startxref the reader had to look around for (ISO 32000-2,
    // 7.5.5): it finds a table close by without rebuilding anything.
    assert_eq!(doc.relocated_startxref(), None, "{name}: startxref is off");
    assert_eq!(doc.encryption(), None, "{name}: output is encrypted");
    assert_eq!(doc.page_count(), Ok(expected_pages), "{name}: /Count");
    let pages = ops::pages(&doc).unwrap_or_else(|e| panic!("{name}: pages: {e}"));
    assert_eq!(pages.len(), expected_pages, "{name}: pages in the tree");
    let dangling = dangling_references(&doc);
    assert!(
        dangling.is_empty(),
        "{name}: dangling references {dangling:?}"
    );
    let dead = dead_destinations(&doc);
    assert!(dead.is_empty(), "{name}: destinations to no page {dead:?}");
    doc
}

/// A kept page equals its source model: same dictionary, references
/// followed on both sides, `/Parent` aside.
fn same_page(name: &str, src_doc: &Document<'_>, src: &Page, out_doc: &Document<'_>, out: &Page) {
    let strip = |p: &Page| {
        let mut d = p.dict.clone();
        d.remove(&Name::new("Parent"));
        d.remove(&Name::new("Type"));
        d
    };
    let (a, b) = (strip(src), strip(out));
    for (key, va) in &a {
        let vb = b
            .get(key)
            .unwrap_or_else(|| panic!("{name}: page lost /{}", key.as_str_lossy()));
        assert!(
            deep_equal(src_doc, va, out_doc, vb, DEPTH),
            "{name}: /{} differs: {va:?} vs {vb:?}, resolved {:?} vs {:?}",
            key.as_str_lossy(),
            src_doc.resolve(va),
            out_doc.resolve(vb)
        );
    }
    for key in b.keys() {
        assert!(
            a.contains_key(key),
            "{name}: page gained /{}",
            key.as_str_lossy()
        );
    }
}

/// The width and the height of a page's `/MediaBox` and its `/Rotate`:
/// what tells the twelve pages of `mixed12.pdf` apart at a glance, so
/// that the order of an output can be read from its shapes alone.
fn shape(page: &Page) -> (i64, i64, Option<i64>) {
    let number = |o: Option<&Object>| match o {
        Some(Object::Integer(i)) => *i,
        Some(Object::Real(f)) => *f as i64,
        _ => 0,
    };
    let media: Vec<Object> = match page.dict.get(&Name::new("MediaBox")) {
        Some(Object::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let rotate = match page.dict.get(&Name::new("Rotate")) {
        Some(Object::Integer(i)) => Some(*i),
        _ => None,
    };
    (
        number(media.get(2)) - number(media.first()),
        number(media.get(3)) - number(media.get(1)),
        rotate,
    )
}

#[test]
fn extracting_every_page_in_order_gives_an_equivalent_document() {
    for (name, bytes) in sources() {
        let doc = Document::open(&bytes).expect("open");
        let pages = ops::pages(&doc).expect("pages");
        let all: Vec<usize> = (0..pages.len()).collect();
        let out = ops::extract_pages(&doc, &all).unwrap_or_else(|e| panic!("{name}: {e}"));
        let again = check_output(&name, &out, pages.len());
        let out_pages = ops::pages(&again).unwrap();
        for (src, dst) in pages.iter().zip(&out_pages) {
            same_page(&name, &doc, src, &again, dst);
        }
        // Extracting again from the result gives the same bytes: the
        // operation is a fixed point once the structure is normalised.
        let twice = ops::extract_pages(&again, &all).unwrap();
        assert_eq!(twice, out, "{name}: not stable");
    }
}

#[test]
fn extract_reorders_and_drops_pages() {
    for (name, bytes) in sources() {
        let doc = Document::open(&bytes).expect("open");
        let pages = ops::pages(&doc).expect("pages");
        if pages.len() < 3 {
            continue;
        }
        let pick = [pages.len() - 1, 0, 1];
        let out = ops::extract_pages(&doc, &pick).unwrap_or_else(|e| panic!("{name}: {e}"));
        let again = check_output(&name, &out, 3);
        let out_pages = ops::pages(&again).unwrap();
        for (i, &p) in pick.iter().enumerate() {
            same_page(&name, &doc, &pages[p], &again, &out_pages[i]);
        }
    }
}

#[test]
fn delete_rotate_and_split() {
    for (name, bytes) in sources() {
        let doc = Document::open(&bytes).expect("open");
        let pages = ops::pages(&doc).expect("pages");
        let n = pages.len();
        // Delete the first page (when another remains).
        if n > 1 {
            let out = ops::delete_pages(&doc, &[0]).unwrap_or_else(|e| panic!("{name}: {e}"));
            let again = check_output(&name, &out, n - 1);
            let out_pages = ops::pages(&again).unwrap();
            same_page(&name, &doc, &pages[1], &again, &out_pages[0]);
        }
        // Rotate the last page by 90: relative to its current value.
        let last = n - 1;
        let before = match pages[last].dict.get(&Name::new("Rotate")) {
            Some(Object::Integer(i)) => *i,
            _ => 0,
        };
        let out = ops::rotate(&doc, &[last], 90).unwrap_or_else(|e| panic!("{name}: {e}"));
        let again = check_output(&name, &out, n);
        let out_pages = ops::pages(&again).unwrap();
        let after = match out_pages[last].dict.get(&Name::new("Rotate")) {
            Some(Object::Integer(i)) => *i,
            None => 0,
            other => panic!("{name}: /Rotate became {other:?}"),
        };
        assert_eq!(after, (before + 90).rem_euclid(360), "{name}");
        // Split in parts of 4 pages.
        let ranges = ops::ranges_every(n, 4);
        let parts = ops::split(&doc, &ranges).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(parts.len(), ranges.len(), "{name}");
        for (part, range) in parts.iter().zip(&ranges) {
            let again = check_output(&name, part, range.len());
            let out_pages = ops::pages(&again).unwrap();
            for (i, p) in range.clone().enumerate() {
                same_page(&name, &doc, &pages[p], &again, &out_pages[i]);
            }
        }
    }
}

#[test]
fn merge_three_files_of_different_structure() {
    // Classic table, cross-reference stream, object streams.
    let files = [
        fixture("minimal.pdf"),
        fixture("xrefstream.pdf"),
        fixture("objstm.pdf"),
    ];
    let docs: Vec<Document<'_>> = files
        .iter()
        .map(|b| Document::open(b).expect("open"))
        .collect();
    let out = ops::merge(&docs).expect("merge");
    let again = check_output("merge", &out, 3);
    let out_pages = ops::pages(&again).unwrap();
    for (i, doc) in docs.iter().enumerate() {
        let src = ops::pages(doc).unwrap();
        same_page("merge", doc, &src[0], &again, &out_pages[i]);
    }
    // No object of the sources is shared: the three pages have distinct
    // numbers, and the version is the highest of the inputs (1.7).
    let numbers: std::collections::BTreeSet<u32> = out_pages
        .iter()
        .filter_map(|p| p.reference.map(|r| r.num))
        .collect();
    assert_eq!(numbers.len(), 3);
    assert_eq!(again.version(), docs[0].version().max(docs[1].version()));
}

#[test]
fn merge_corpus_files_chains_outlines_and_keeps_destinations() {
    let files = corpus_files();
    if files.len() < 2 {
        eprintln!("corpus not fetched: skipped");
        return;
    }
    let docs: Vec<Document<'_>> = files
        .iter()
        .map(|(_, b)| Document::open(b).expect("open"))
        .collect();
    let total: usize = docs.iter().map(|d| ops::pages(d).unwrap().len()).sum();
    let out = ops::merge(&docs).expect("merge");
    let again = check_output("merge corpus", &out, total);
    let out_pages = ops::pages(&again).unwrap();
    let mut position = 0;
    for doc in &docs {
        for src in ops::pages(doc).unwrap() {
            same_page("merge corpus", doc, &src, &again, &out_pages[position]);
            position += 1;
        }
    }
    // Outlines: one root whose top-level chain is walkable from /First to
    // /Last, every item pointing back at the root.
    let catalog = again.catalog().unwrap();
    let outlines = match catalog.get(&Name::new("Outlines")) {
        Some(o) => again.resolve(o).unwrap(),
        None => panic!("merged file lost its outlines"),
    };
    let root = outlines.as_dict().unwrap().clone();
    let root_ref = catalog.get(&Name::new("Outlines")).cloned().unwrap();
    let mut item = root.get(&Name::new("First")).cloned().unwrap();
    let mut seen = 0;
    let mut last = None;
    while let Object::Reference(r) = item {
        let dict = again.get(r).unwrap().unwrap().as_dict().unwrap().clone();
        assert_eq!(dict.get(&Name::new("Parent")), Some(&root_ref));
        seen += 1;
        last = Some(item.clone());
        item = dict
            .get(&Name::new("Next"))
            .cloned()
            .unwrap_or(Object::Null);
        assert!(seen < 10_000, "outline chain loops");
    }
    assert!(
        seen > 1,
        "only {seen} top-level outline item(s) after merging"
    );
    assert_eq!(last, root.get(&Name::new("Last")).cloned());
    // Named destinations: one leaf node, sorted names.
    let names = again
        .resolve(catalog.get(&Name::new("Names")).expect("/Names"))
        .unwrap();
    let dests = names
        .as_dict()
        .unwrap()
        .get(&Name::new("Dests"))
        .cloned()
        .unwrap();
    let leaf = again.resolve(&dests).unwrap();
    let Some(Object::Array(pairs)) = leaf.as_dict().unwrap().get(&Name::new("Names")) else {
        panic!("merged destinations are not a leaf node");
    };
    let keys: Vec<&Vec<u8>> = pairs
        .iter()
        .step_by(2)
        .map(|k| match k {
            Object::String(s) => s,
            other => panic!("{other:?}"),
        })
        .collect();
    assert!(keys.len() > 1);
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "names not sorted");
}

#[test]
fn merging_takes_the_pages_each_selection_names() {
    // The twelve pages of `mixed12.pdf` all differ in size or rotation,
    // so the order of the output can be read from its shapes.
    let files = [fixture("mixed12.pdf"), fixture("minimal.pdf")];
    let docs: Vec<Document<'_>> = files
        .iter()
        .map(|b| Document::open(b).expect("open"))
        .collect();
    let source = ops::pages(&docs[0]).expect("pages");
    let other = ops::pages(&docs[1]).expect("pages");

    // A selection of the first document, every page of the second.
    let picked = [3usize, 0, 8];
    let out = ops::merge_selected(&docs, &[Selection::Pages(picked.to_vec()), Selection::All])
        .expect("merge");
    let again = check_output("selected", &out, picked.len() + 1);
    let out_pages = ops::pages(&again).unwrap();
    for (position, &index) in picked.iter().enumerate() {
        same_page(
            "selected",
            &docs[0],
            &source[index],
            &again,
            &out_pages[position],
        );
    }
    same_page("selected", &docs[1], &other[0], &again, &out_pages[3]);

    // Reverse order, and nothing at all from the second document.
    let reversed = [4usize, 3, 2, 1, 0];
    let out = ops::merge_selected(
        &docs,
        &[
            Selection::Pages(reversed.to_vec()),
            Selection::Pages(Vec::new()),
        ],
    )
    .expect("merge");
    let again = check_output("reverse", &out, reversed.len());
    let shapes: Vec<_> = ops::pages(&again).unwrap().iter().map(shape).collect();
    let expected: Vec<_> = reversed.iter().map(|&i| shape(&source[i])).collect();
    assert_eq!(shapes, expected, "pages are not in the order asked for");

    // A page taken twice: two page objects of the same shape, sharing
    // their content.
    let out = ops::merge_selected(
        &docs,
        &[Selection::Pages(vec![8, 8]), Selection::Pages(Vec::new())],
    )
    .expect("merge");
    let again = check_output("twice", &out, 2);
    let pages = ops::pages(&again).unwrap();
    assert_eq!(shape(&pages[0]), shape(&source[8]));
    assert_eq!(shape(&pages[1]), shape(&source[8]));
    assert_ne!(
        pages[0].reference, pages[1].reference,
        "the two copies are one object"
    );
    assert_eq!(
        pages[0].dict.get(&Name::new("Contents")),
        pages[1].dict.get(&Name::new("Contents")),
        "the copies do not share their content stream"
    );
}

#[test]
fn merging_a_selection_of_an_encrypted_document_gives_a_clear_output() {
    let files = [fixture("encrypted-rc4.pdf"), fixture("mixed12.pdf")];
    let docs: Vec<Document<'_>> = files
        .iter()
        .map(|b| Document::open(b).expect("open"))
        .collect();
    assert!(docs[0].encryption().is_some(), "fixture is not encrypted");
    let out =
        ops::merge_selected(&docs, &[Selection::All, Selection::Pages(vec![1, 0])]).expect("merge");
    // `check_output` asserts the result is not encrypted.
    let again = check_output("encrypted merge", &out, 3);
    let pages = ops::pages(&again).unwrap();
    let contents = pages[0]
        .dict
        .get(&Name::new("Contents"))
        .expect("/Contents");
    let stream = again.resolve(contents).unwrap();
    assert_eq!(
        again.decoded(&stream).unwrap(),
        b"BT /F1 24 Tf 72 720 Td (Hello) Tj ET"
    );
    let source = ops::pages(&docs[1]).unwrap();
    assert_eq!(shape(&pages[1]), shape(&source[1]));
    assert_eq!(shape(&pages[2]), shape(&source[0]));
}

#[test]
fn a_merged_selection_round_trips_in_both_xref_styles() {
    let files = [fixture("mixed12.pdf"), fixture("objstm.pdf")];
    let docs: Vec<Document<'_>> = files
        .iter()
        .map(|b| Document::open(b).expect("open"))
        .collect();
    let out = ops::merge_selected(&docs, &[Selection::Pages(vec![11, 0, 11]), Selection::All])
        .expect("merge");
    let doc = check_output("round trip", &out, 4);
    for style in [XrefStyle::Table, XrefStyle::Stream] {
        let writer = Writer::new(doc.version()).xref_style(style);
        let written = writer
            .write(&doc)
            .unwrap_or_else(|e| panic!("write ({style:?}): {e}"));
        let again = Document::open(&written).unwrap_or_else(|e| panic!("reopen ({style:?}): {e}"));
        assert_eq!(again.reconstructed(), None, "{style:?}: needed repair");
        assert_eq!(
            again.relocated_startxref(),
            None,
            "{style:?}: startxref is off"
        );
        assert_eq!(again.page_count(), Ok(4), "{style:?}");
        if let Err(difference) = compare(&doc, &again) {
            panic!("{style:?}: {difference}");
        }
        assert_eq!(
            writer.write(&again).unwrap(),
            written,
            "{style:?}: rewriting is not stable"
        );
    }
}

#[test]
fn encrypted_input_gives_a_clear_output() {
    for name in ["encrypted-rc4.pdf", "encrypted-aes256.pdf"] {
        let bytes = fixture(name);
        let doc = Document::open(&bytes).expect("open");
        assert!(doc.encryption().is_some());
        let out = ops::extract_pages(&doc, &[0]).expect("extract");
        let again = check_output(name, &out, 1);
        let src = ops::pages(&doc).unwrap();
        let dst = ops::pages(&again).unwrap();
        same_page(name, &doc, &src[0], &again, &dst[0]);
        // The content stream is readable in the clear.
        let contents = dst[0].dict.get(&Name::new("Contents")).unwrap();
        let stream = again.resolve(contents).unwrap();
        assert_eq!(
            again.decoded(&stream).unwrap(),
            b"BT /F1 24 Tf 72 720 Td (Hello) Tj ET"
        );
    }
}

/// Every refusal of `ops` that cites a page counts it from 1, as the user
/// does, then gives the 0-based index the caller passed: the text of
/// `fyp pages extract mixed12.pdf 3,3` reaches nobody as « page 2 ».
#[test]
fn refusals_cite_pages_from_one_then_the_index() {
    let bytes = fixture("mixed12.pdf");
    let doc = Document::open(&bytes).expect("open");
    for result in [
        ops::extract_pages(&doc, &[2, 2]),
        ops::delete_pages(&doc, &[0, 2, 2]),
        ops::rotate(&doc, &[2, 5, 2], 90),
    ] {
        let error = result.map(|_| ()).unwrap_err();
        assert_eq!(error, Error::DuplicatePage { index: 2 });
        assert_eq!(
            error.to_string(),
            "page 3 (index 2) selected more than once"
        );
    }
    let error = ops::extract_pages(&doc, &[12]).map(|_| ()).unwrap_err();
    assert_eq!(
        error,
        Error::NoSuchPage {
            index: 12,
            count: 12
        }
    );
    assert_eq!(
        error.to_string(),
        "no page 13 (index 12): the document has 12 page(s)"
    );
    let error = ops::split(&doc, std::slice::from_ref(&(4..4)))
        .map(|_| ())
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "invalid page operation: empty page range at page 5 (indices 4..4, end excluded)"
    );
}

#[test]
fn selection_errors_are_clear() {
    let bytes = fixture("minimal.pdf");
    let doc = Document::open(&bytes).expect("open");
    assert_eq!(
        ops::extract_pages(&doc, &[1]).map(|_| ()),
        Err(Error::NoSuchPage { index: 1, count: 1 })
    );
    assert_eq!(
        ops::extract_pages(&doc, &[0, 0]).map(|_| ()),
        Err(Error::DuplicatePage { index: 0 })
    );
    assert!(matches!(
        ops::extract_pages(&doc, &[]).map(|_| ()),
        Err(Error::BadOperation { .. })
    ));
    assert!(matches!(
        ops::delete_pages(&doc, &[0]).map(|_| ()),
        Err(Error::BadOperation { .. })
    ));
    assert!(matches!(
        ops::rotate(&doc, &[0], 45).map(|_| ()),
        Err(Error::BadOperation { message }) if message.contains("multiple of 90")
    ));
    assert!(matches!(
        ops::split(&doc, std::slice::from_ref(&(0..0))).map(|_| ()),
        Err(Error::BadOperation { .. })
    ));
    assert_eq!(
        ops::split(&doc, std::slice::from_ref(&(0..2))).map(|_| ()),
        Err(Error::NoSuchPage { index: 1, count: 1 })
    );
    assert!(matches!(
        ops::merge(&[]).map(|_| ()),
        Err(Error::BadOperation { .. })
    ));
    // A merge selection: one per document, in bounds, and at least one
    // page in the lot. A repeated page is legal, unlike an extraction.
    assert!(matches!(
        ops::merge_selected(std::slice::from_ref(&doc), &[]).map(|_| ()),
        Err(Error::BadOperation { message }) if message.contains("selection")
    ));
    assert_eq!(
        ops::merge_selected(std::slice::from_ref(&doc), &[Selection::Pages(vec![1])]).map(|_| ()),
        Err(Error::NoSuchPage { index: 1, count: 1 })
    );
    assert!(matches!(
        ops::merge_selected(
            std::slice::from_ref(&doc),
            &[Selection::Pages(Vec::new())]
        )
        .map(|_| ()),
        Err(Error::BadOperation { message }) if message.contains("no page")
    ));
    assert!(
        ops::merge_selected(std::slice::from_ref(&doc), &[Selection::Pages(vec![0, 0])]).is_ok()
    );
    // Rotation wraps: 90 three times more is back to 0, -90 is 270.
    let turned = ops::rotate(&doc, &[0], 90).unwrap();
    let doc2 = Document::open(&turned).unwrap();
    assert_eq!(
        ops::pages(&doc2).unwrap()[0].dict.get(&Name::new("Rotate")),
        Some(&Object::Integer(90))
    );
    let back = ops::rotate(&doc2, &[0], 270).unwrap();
    let doc3 = Document::open(&back).unwrap();
    assert_eq!(
        ops::pages(&doc3).unwrap()[0].dict.get(&Name::new("Rotate")),
        None
    );
    let minus = ops::rotate(&doc3, &[0], -90).unwrap();
    let doc4 = Document::open(&minus).unwrap();
    assert_eq!(
        ops::pages(&doc4).unwrap()[0].dict.get(&Name::new("Rotate")),
        Some(&Object::Integer(270))
    );
}

// ---------------------------------------------------------------------------
// Hand-built documents for the cases that break naive implementations
// ---------------------------------------------------------------------------

/// One-section PDF where `objects[i]` is object `i + 1`.
fn build(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let startxref = out.len();
    let size = offsets.len() + 1;
    out.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{startxref}\n%%EOF\n")
            .as_bytes(),
    );
    out
}

fn s(text: &str) -> String {
    text.to_string()
}

#[test]
fn inherited_attributes_are_resolved_into_each_page() {
    // Root: MediaBox and Rotate; middle node: Resources and its own
    // MediaBox; page 5 overrides Rotate; page 6 inherits everything.
    let file = build(&[
        s("<< /Type /Catalog /Pages 2 0 R >>"),
        s("<< /Type /Pages /Kids [3 0 R] /Count 2 /MediaBox [0 0 100 100] /Rotate 90 >>"),
        s("<< /Type /Pages /Parent 2 0 R /Kids [4 0 R] /Count 2 /Resources << /ProcSet [/PDF] >> /MediaBox [0 0 200 200] >>"),
        s("<< /Type /Pages /Parent 3 0 R /Kids [5 0 R 6 0 R] /Count 2 >>"),
        s("<< /Type /Page /Parent 4 0 R /Rotate 180 >>"),
        s("<< /Type /Page /Parent 4 0 R >>"),
    ]);
    let doc = Document::open(&file).expect("open");
    let pages = ops::pages(&doc).expect("pages");
    assert_eq!(pages.len(), 2);
    let media = Object::Array(vec![
        Object::Integer(0),
        Object::Integer(0),
        Object::Integer(200),
        Object::Integer(200),
    ]);
    assert_eq!(pages[0].dict.get(&Name::new("MediaBox")), Some(&media));
    assert_eq!(
        pages[0].dict.get(&Name::new("Rotate")),
        Some(&Object::Integer(180))
    );
    assert_eq!(
        pages[1].dict.get(&Name::new("Rotate")),
        Some(&Object::Integer(90))
    );
    assert!(pages[1].dict.contains_key(&Name::new("Resources")));
    assert_eq!(pages[1].reference, Some(ObjRef { num: 6, gen: 0 }));
    // Extract page 6 alone: the tree is flat and the page carries it all.
    let out = ops::extract_pages(&doc, &[1]).expect("extract");
    let again = check_output("inherited", &out, 1);
    let page = &ops::pages(&again).unwrap()[0];
    assert_eq!(page.dict.get(&Name::new("MediaBox")), Some(&media));
    assert_eq!(
        page.dict.get(&Name::new("Rotate")),
        Some(&Object::Integer(90))
    );
    let root = again.catalog().unwrap();
    let pages_root = again
        .resolve(root.get(&Name::new("Pages")).unwrap())
        .unwrap();
    let kids = pages_root
        .as_dict()
        .unwrap()
        .get(&Name::new("Kids"))
        .unwrap();
    assert!(matches!(kids, Object::Array(k) if k.len() == 1));
    // Rotating the page that inherits 90 by 270 lands on 0: no /Rotate.
    let out = ops::rotate(&doc, &[1], 270).expect("rotate");
    let again = Document::open(&out).unwrap();
    assert_eq!(
        ops::pages(&again).unwrap()[1]
            .dict
            .get(&Name::new("Rotate")),
        None
    );
}

/// `mixed12.pdf`: the twelve pages the thumbnail alignment of the
/// application is checked on (`tests/fixtures/README.md`). Every one of
/// them comes out of `ops::pages` with the size and the rotation the
/// interface draws it from.
#[test]
fn mixed12_pages_keep_their_sizes_and_rotations() {
    let bytes = fixture("mixed12.pdf");
    let doc = Document::open(&bytes).expect("open");
    assert_eq!(doc.reconstructed(), None, "mixed12.pdf needed repair");
    assert_eq!(doc.page_count(), Ok(12));
    let pages = ops::pages(&doc).expect("pages");
    // Width, height and `/Rotate` of every page in reading order: A4
    // portrait and landscape, one of each turned by 90, Letter, and a
    // 300 x 800 page taller than A4 for its width.
    let expected = [
        (595, 842, None),
        (842, 595, None),
        (595, 842, Some(90)),
        (612, 792, None),
        (842, 595, None),
        (595, 842, None),
        (595, 842, None),
        (842, 595, Some(90)),
        (300, 800, None),
        (595, 842, None),
        (842, 595, None),
        (595, 842, None),
    ];
    assert_eq!(pages.len(), expected.len());
    for (i, (page, &(width, height, rotate))) in pages.iter().zip(expected.iter()).enumerate() {
        let media = Object::Array(vec![
            Object::Integer(0),
            Object::Integer(0),
            Object::Integer(width),
            Object::Integer(height),
        ]);
        assert_eq!(
            page.dict.get(&Name::new("MediaBox")),
            Some(&media),
            "page {}: /MediaBox",
            i + 1
        );
        assert_eq!(
            page.dict.get(&Name::new("Rotate")),
            rotate.map(Object::Integer).as_ref(),
            "page {}: /Rotate",
            i + 1
        );
    }
}

#[test]
fn links_to_dropped_pages_are_cleaned() {
    // Two pages. Page 3 carries a link to page 4 and a text annotation;
    // page 4 carries a link to page 3 and a GoTo action to page 3. The
    // catalog names a destination on each page and an outline item to
    // page 4.
    let file = build(&[
        s("<< /Type /Catalog /Pages 2 0 R /Outlines 9 0 R /Names << /Dests << /Names [(to3) [3 0 R /Fit] (to4) [4 0 R /XYZ 0 0 0]] >> >> /Dests << /old3 [3 0 R /Fit] /old4 [4 0 R /Fit] >> >>"),
        s("<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 10 10] >>"),
        s("<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>"),
        s("<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R] >>"),
        s("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /P 3 0 R /Dest [4 0 R /Fit] >>"),
        s("<< /Type /Annot /Subtype /Text /Rect [0 0 1 1] /P 3 0 R /Contents (note) >>"),
        s("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /P 4 0 R /Dest [3 0 R /Fit] >>"),
        s("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /P 4 0 R /A << /S /GoTo /D [3 0 R /Fit] >> >>"),
        s("<< /Type /Outlines /First 10 0 R /Last 10 0 R /Count 1 >>"),
        s("<< /Title (page four) /Parent 9 0 R /Dest [4 0 R /Fit] >>"),
    ]);
    let doc = Document::open(&file).expect("open");
    assert_eq!(dangling_references(&doc), Vec::<String>::new());

    // Keep page 3 only: its link to page 4 goes, the note stays; the
    // outline item to page 4 goes; named destinations to page 4 are
    // forgotten.
    let out = ops::extract_pages(&doc, &[0]).expect("extract");
    let again = check_output("links", &out, 1);
    let page = &ops::pages(&again).unwrap()[0];
    let annots = match page.dict.get(&Name::new("Annots")) {
        Some(Object::Array(a)) => a.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(annots.len(), 1);
    let note = again.resolve(&annots[0]).unwrap();
    assert_eq!(
        note.as_dict().unwrap().get(&Name::new("Subtype")),
        Some(&Object::Name(Name::new("Text")))
    );
    let catalog = again.catalog().unwrap();
    // The outline item led to page 4 and nowhere else: it goes with it,
    // title included, and an outline left empty goes too.
    assert!(!out.windows(9).any(|w| w == b"page four"));
    assert!(!catalog.contains_key(&Name::new("Outlines")));
    let names = again
        .resolve(catalog.get(&Name::new("Names")).unwrap())
        .unwrap();
    let dests = names.as_dict().unwrap().get(&Name::new("Dests")).unwrap();
    let leaf = dests.as_dict().unwrap().get(&Name::new("Names")).unwrap();
    assert!(
        matches!(leaf, Object::Array(a) if a.len() == 2 && a[0] == Object::String(b"to3".to_vec()))
    );
    let old: Dict = catalog
        .get(&Name::new("Dests"))
        .and_then(Object::as_dict)
        .cloned()
        .unwrap();
    assert_eq!(
        old.keys().map(|k| k.as_str_lossy()).collect::<Vec<_>>(),
        ["old3"]
    );

    // The same one page taken by a merge selection: a page a selection
    // leaves out goes exactly as an extraction drops one, byte for byte.
    let merged = ops::merge_selected(std::slice::from_ref(&doc), &[Selection::Pages(vec![0])])
        .expect("merge_selected");
    assert_eq!(
        merged, out,
        "a selection of one document is not an extraction"
    );

    // Keep page 4 only: both its links pointed at page 3, both go.
    let out = ops::extract_pages(&doc, &[1]).expect("extract");
    let again = check_output("links", &out, 1);
    let page = &ops::pages(&again).unwrap()[0];
    assert!(
        matches!(page.dict.get(&Name::new("Annots")), Some(Object::Array(a)) if a.is_empty()),
        "{:?}",
        page.dict.get(&Name::new("Annots"))
    );

    // Both pages, swapped: everything survives, every link still lands.
    let out = ops::extract_pages(&doc, &[1, 0]).expect("extract");
    let again = check_output("links", &out, 2);
    let pages = ops::pages(&again).unwrap();
    for page in &pages {
        let Some(Object::Array(annots)) = page.dict.get(&Name::new("Annots")) else {
            panic!("annotations lost");
        };
        assert_eq!(annots.len(), 2);
    }
}

#[test]
fn page_tree_loops_and_direct_kids_are_tolerated() {
    // Node 3 lists itself and its parent among its kids; page 4 is a
    // direct dictionary in /Kids.
    let file = build(&[
        s("<< /Type /Catalog /Pages 2 0 R >>"),
        s("<< /Type /Pages /Kids [3 0 R] /Count 1 >>"),
        s("<< /Type /Pages /Parent 2 0 R /Kids [3 0 R 2 0 R << /Type /Page /MediaBox [0 0 5 5] >> 4 0 R 4 0 R] /Count 1 >>"),
        s("<< /Type /Page /Parent 3 0 R /MediaBox [0 0 7 7] >>"),
    ]);
    let doc = Document::open(&file).expect("open");
    let pages = ops::pages(&doc).expect("pages");
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].reference, None);
    assert_eq!(pages[1].reference, Some(ObjRef { num: 4, gen: 0 }));
    let out = ops::extract_pages(&doc, &[0, 1]).expect("extract");
    let again = check_output("loop", &out, 2);
    let out_pages = ops::pages(&again).unwrap();
    same_page("loop", &doc, &pages[0], &again, &out_pages[0]);
    same_page("loop", &doc, &pages[1], &again, &out_pages[1]);
    // No page at all: an error, not a panic.
    let empty = build(&[
        s("<< /Type /Catalog /Pages 2 0 R >>"),
        s("<< /Type /Pages /Kids [] /Count 0 >>"),
    ]);
    let doc = Document::open(&empty).expect("open");
    assert!(matches!(ops::pages(&doc), Err(Error::BadStructure { .. })));
    assert!(matches!(
        ops::extract_pages(&doc, &[0]),
        Err(Error::BadStructure { .. })
    ));
}

/// qpdf's `deep-pages.pdf`: 108 nested `/Pages` nodes, the deepest one
/// listing itself, and no page reachable. An error, never a stack
/// overflow.
#[test]
fn hostile_page_tree_from_the_corpus_is_an_error() {
    let path = tests_dir().join("corpus/qpdf/deep-pages.pdf");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("corpus not fetched: skipped");
        return;
    };
    let doc = Document::open(&bytes).expect("open");
    assert!(matches!(ops::pages(&doc), Err(Error::BadStructure { .. })));
    assert!(matches!(
        ops::extract_pages(&doc, &[0]),
        Err(Error::BadStructure { .. })
    ));
}

#[test]
fn split_files_land_in_order() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/qpdf/outlines-with-actions.pdf");
    let Ok(bytes) = std::fs::read(&path) else {
        eprintln!("corpus not fetched: skipped");
        return;
    };
    let doc = Document::open(&bytes).expect("open");
    let n = ops::pages(&doc).unwrap().len();
    assert_eq!(n, 30);
    let parts = ops::split(&doc, &ops::ranges_every(n, 7)).expect("split");
    assert_eq!(parts.len(), 5);
    let counts: Vec<usize> = parts
        .iter()
        .map(|p| Document::open(p).unwrap().page_count().unwrap())
        .collect();
    assert_eq!(counts, [7, 7, 7, 7, 2]);
}
