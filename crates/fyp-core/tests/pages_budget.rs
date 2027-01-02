//! Small files whose objects are short once read but take megabytes to go
//! through: each is stored after blanks in one object stream (ISO 32000-2,
//! 7.5.7), decoded once but gone through again for every object asked for.
//! Reading the pages took seconds, and the links of every page minutes. One
//! operation reads a bounded amount of text, whatever it reads.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use fyp_core::document::Document;
use fyp_core::navigation::{self, LinkReader, Target, View};
use fyp_core::object::ObjRef;
use fyp_core::writer::Writer;
use fyp_core::{ops, Error};

const LONG_PAGES: &str = "pages-long-to-read.pdf";
const PAGES: usize = 200;
/// Blanks before each long object: under the 8 MiB one may take.
const BLANKS: usize = 7 << 20;
const PAGE: &str = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// `first..first + count`, as references.
fn refs(first: usize, count: usize) -> String {
    (first..first + count)
        .map(|n| format!("{n} 0 R "))
        .collect()
}

/// A file of objects 1 and 2 given by `top`, an object stream 3, `count`
/// objects from 4 on that are all the same `long` one of that stream, after
/// `blanks` bytes of white space, then `after` at top level.
fn file(top: [&str; 2], long: &str, count: usize, blanks: usize, after: &[String]) -> Vec<u8> {
    let header: String = (4..4 + count).map(|n| format!("{n} 0 ")).collect();
    let mut data = header.clone().into_bytes();
    data.resize(data.len() + blanks, b' ');
    data.extend(long.as_bytes());
    let data = zlib(&zlib(&data));

    let mut out = b"%PDF-1.7\n".to_vec();
    // Type 1 and 2 rows of the cross-reference stream (7.5.8.3).
    let mut rows = vec![(0u8, 0usize, 0usize)];
    let object = |out: &mut Vec<u8>, num: usize, body: &[u8]| {
        let at = out.len();
        out.extend(format!("{num} 0 obj\n").as_bytes());
        out.extend(body);
        out.extend(b"\nendobj\n");
        (1, at, 0)
    };
    rows.push(object(&mut out, 1, top[0].as_bytes()));
    rows.push(object(&mut out, 2, top[1].as_bytes()));
    let mut stream = format!(
        "<< /Type /ObjStm /N {count} /First {} /Filter [/FlateDecode /FlateDecode] /Length {} >>\nstream\n",
        header.len(),
        data.len()
    )
    .into_bytes();
    stream.extend(&data);
    stream.extend(b"\nendstream");
    rows.push(object(&mut out, 3, &stream));
    rows.extend((0..count).map(|index| (2, 3, index)));
    for (i, body) in after.iter().enumerate() {
        rows.push(object(&mut out, 4 + count + i, body.as_bytes()));
    }
    let (num, at) = (rows.len(), out.len());
    rows.push((1, at, 0));
    let mut table = Vec::new();
    for (kind, offset, index) in &rows {
        table.push(*kind);
        table.extend(u32::try_from(*offset).unwrap().to_be_bytes());
        table.extend(u16::try_from(*index).unwrap().to_be_bytes());
    }
    let table = zlib(&table);
    out.extend(
        format!(
            "{num} 0 obj\n<< /Type /XRef /Size {} /W [1 4 2] /Root 1 0 R /Filter /FlateDecode /Length {} >>\nstream\n",
            num + 1,
            table.len()
        )
        .as_bytes(),
    );
    out.extend(&table);
    out.extend(format!("\nendstream\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
    out
}

/// `count` pages, each long to read by `blanks`.
fn long_pages(count: usize, blanks: usize) -> Vec<u8> {
    let root = format!(
        "<< /Type /Pages /Kids [{}] /Count {count} >>",
        refs(4, count)
    );
    let catalog = "<< /Type /Catalog /Pages 2 0 R >>";
    file([catalog, &root], PAGE, count, blanks, &[])
}

/// `count` short pages that all have `entry`, where object 4 is `long`. They
/// inherit a box (7.7.3.4).
fn pages_naming(entry: &str, long: &str, count: usize, blanks: usize) -> Vec<u8> {
    let root = format!(
        "<< /Type /Pages /MediaBox [0 0 9 9] /Kids [{}] /Count {count} >>",
        refs(5, count)
    );
    let page = format!("<< /Type /Page /Parent 2 0 R {entry} >>");
    let catalog = "<< /Type /Catalog /Pages 2 0 R >>";
    file([catalog, &root], long, 1, blanks, &vec![page; count])
}

#[derive(Clone, Copy)]
enum Names {
    /// `/Dests` of the catalog (PDF 1.1, 12.3.2.3).
    Old,
    /// The name tree (7.9.6).
    Tree,
}

/// One destination of a million and a half numbers, which `links` links of
/// one page and `bookmarks` bookmarks name.
fn names_shared(names: Names, links: usize, bookmarks: usize) -> Vec<u8> {
    let dest = format!("[5 0 R /Fit {}]", "1 ".repeat(3 << 19));
    let (entry, long) = match names {
        Names::Old => ("/Dests 4 0 R", format!("<< /a {dest} >>")),
        Names::Tree => (
            "/Names << /Dests 4 0 R >>",
            format!("<< /Names [(a) {dest}] >>"),
        ),
    };
    let outlines = if bookmarks > 0 {
        "/Outlines << /First 6 0 R >>"
    } else {
        ""
    };
    let catalog = format!("<< /Type /Catalog /Pages 2 0 R {entry} {outlines} >>");
    let link = "<< /Subtype /Link /Rect [0 0 1 1] /Dest (a) >>";
    let mut after = vec![format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Annots [{}] >>",
        link.repeat(links)
    )];
    after.extend((0..bookmarks).map(|i| {
        let next = if i + 1 < bookmarks {
            format!("/Next {} 0 R", 7 + i)
        } else {
            String::new()
        };
        format!("<< /Title (t) /Dest (a) {next} >>")
    }));
    let root = "<< /Type /Pages /Kids [5 0 R] /Count 1 >>";
    file([&catalog, root], &long, 1, 0, &after)
}

/// The bound of an operation, which grows with the file.
fn limit_of(bytes: &[u8]) -> usize {
    (32 << 20) + 16 * bytes.len()
}

fn assert_over<T: std::fmt::Debug>(bytes: &[u8], result: Result<T, Error>) {
    match result {
        Err(Error::LimitExceeded { limit, what }) => {
            assert_eq!(
                (limit, what),
                (limit_of(bytes), "the text this operation reads")
            );
        }
        other => panic!("not refused: {other:?}"),
    }
}

#[test]
#[ignore = "rewrites tests/fixtures/pages-long-to-read.pdf, boxes-long-to-read.pdf and dests-long-to-copy.pdf"]
fn generate_pages_budget_fixtures() {
    std::fs::write(fixture(LONG_PAGES), long_pages(PAGES, BLANKS)).unwrap();
    let boxes = pages_naming("/MediaBox 4 0 R", "[0 0 9 9]", 20, BLANKS);
    std::fs::write(fixture("boxes-long-to-read.pdf"), boxes).unwrap();
    let copied = names_shared(Names::Old, 200, 0);
    std::fs::write(fixture("dests-long-to-copy.pdf"), copied).unwrap();
}

#[test]
fn a_page_tree_long_to_read_is_bounded() {
    let bytes = std::fs::read(fixture(LONG_PAGES)).unwrap();
    assert!(bytes.len() < 4_000, "{}", bytes.len());
    let doc = Document::open(&bytes).expect("open");
    assert!(doc.reconstructed().is_none());
    assert_over(&bytes, ops::pages(&doc));
    assert_over(&bytes, navigation::links(&doc, 0));
    assert_over(&bytes, ops::extract_pages(&doc, &[0]));
    assert_over(&bytes, ops::rotate(&doc, &[0], 90));
    assert_over(&bytes, ops::merge(&[doc.clone(), doc.clone()]));
    // No copy is written without the pages that were not read.
    assert_over(&bytes, Writer::new(doc.version()).write(&doc));
    // One page is not long to read.
    assert!(doc.get(ObjRef { num: 203, gen: 0 }).unwrap().is_some());
}

#[test]
fn the_bound_is_for_one_operation() {
    // Three long pages are under it, each time they are read.
    let bytes = long_pages(3, BLANKS);
    let doc = Document::open(&bytes).expect("open");
    for _ in 0..4 {
        assert_eq!(ops::pages(&doc).expect("pages").len(), 3);
        assert!(navigation::links(&doc, 2).expect("links").is_empty());
        assert!(ops::extract_pages(&doc, &[1]).is_ok());
        assert!(Writer::new(doc.version()).write(&doc).is_ok());
    }
    // As many short ones are read as the file holds.
    let bytes = long_pages(2_000, 100);
    let doc = Document::open(&bytes).expect("open");
    assert_eq!(ops::pages(&doc).expect("pages").len(), 2_000);
}

#[test]
fn a_reading_stays_over_its_bound() {
    let bytes = long_pages(PAGES, BLANKS);
    let doc = Document::open(&bytes).expect("open");
    let reading = doc.reading();
    assert_over(&bytes, ops::pages_within(&reading));
    // Nothing more is read, so that passing over the error costs nothing.
    let long = ObjRef { num: 4, gen: 0 };
    assert_over(&bytes, reading.get(long));
    assert_over(&bytes, reading.catalog());
    assert!(doc.reading().get(long).is_ok());

    // Reading the pages is a part of it: what it costs is not given back.
    let bytes = long_pages(3, BLANKS);
    let doc = Document::open(&bytes).expect("open");
    let reading = doc.reading();
    assert!(ops::pages_within(&reading).is_ok());
    assert_over(&bytes, ops::pages_within(&reading));
}

#[test]
fn broken_objects_long_to_read_count_too() {
    let root = format!(
        "<< /Type /Pages /Kids [{}] /Count {PAGES} >>",
        refs(4, PAGES)
    );
    let catalog = "<< /Type /Catalog /Pages 2 0 R >>";
    let bytes = file([catalog, &root], ")", PAGES, BLANKS, &[]);
    let doc = Document::open(&bytes).expect("open");
    // The writer leaves broken objects out, which is no reason to read them
    // all.
    assert_over(&bytes, Writer::new(doc.version()).write(&doc));
}

#[test]
fn links_of_every_page_share_one_bound() {
    let over = pages_naming("/Annots 4 0 R", "[]", 20, BLANKS);
    let link = "/Annots [<< /Subtype /Link /Rect [0 0 1 1] /Dest 4 0 R >>]";
    let dests = pages_naming(link, "[5 0 R /Fit]", 20, BLANKS);
    for bytes in [over, dests] {
        let doc = Document::open(&bytes).expect("open");
        let mut reader = LinkReader::new(&doc).expect("short pages");
        assert_eq!(reader.pages().len(), 20);
        let read: Vec<_> = (0..20).map(|page| reader.links(page)).collect();
        // Four of 7 MiB, and not the fifth.
        assert_eq!(read.iter().filter(|links| links.is_ok()).count(), 4);
        assert!(read[..4].iter().all(Result::is_ok));
        assert_over(&bytes, read[19].clone());
        // Alone, each page is read.
        for page in [0, 19] {
            assert_eq!(navigation::links(&doc, page), read[0]);
        }
    }
}

#[test]
fn a_link_reader_gives_the_links_of_each_page() {
    for name in ["links.pdf", "rotate-odd.pdf", "names-cycle.pdf"] {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let doc = Document::open(&bytes).expect("open");
        let mut reader = LinkReader::new(&doc).expect("pages");
        let count = reader.pages().len();
        for page in (0..count).rev().chain(0..count) {
            assert_eq!(reader.links(page), navigation::links(&doc, page), "{name}");
        }
        assert!(matches!(
            reader.links(count),
            Err(Error::NoSuchPage { index, count: c }) if index == count && c == count
        ));
    }
}

/// Copied for every link, the destination cost some 45 ms a link in release,
/// several times that in debug: minutes here. Copied once, a second at most.
const COPIED_ONCE: Duration = Duration::from_secs(30);

#[test]
fn a_named_destination_is_not_copied_for_every_link() {
    let fixture = std::fs::read(fixture("dests-long-to-copy.pdf")).unwrap();
    for (bytes, count) in [
        (fixture, 200),
        (names_shared(Names::Old, 2_000, 0), 2_000),
        (names_shared(Names::Tree, 2_000, 0), 2_000),
    ] {
        let start = Instant::now();
        let doc = Document::open(&bytes).expect("open");
        let links = navigation::links(&doc, 0).expect("links");
        assert_eq!(links.len(), count);
        assert!(links.iter().all(|link| link.target == FIRST_PAGE));
        assert!(start.elapsed() < COPIED_ONCE, "{:?}", start.elapsed());
    }
}

#[test]
fn a_named_destination_is_not_copied_for_every_bookmark() {
    for names in [Names::Old, Names::Tree] {
        let bytes = names_shared(names, 0, 2_000);
        let start = Instant::now();
        let doc = Document::open(&bytes).expect("open");
        let items = navigation::outline(&doc).expect("outline");
        assert_eq!(items.len(), 2_000);
        assert!(items.iter().all(|item| item.target == FIRST_PAGE));
        assert!(start.elapsed() < COPIED_ONCE, "{:?}", start.elapsed());
    }
}

const FIRST_PAGE: Target = Target::Page {
    index: 0,
    view: View::Fit,
};

#[test]
fn a_name_tree_over_the_bound_is_not_taken_for_an_empty_one() {
    let nodes = 20;
    let catalog = format!(
        "<< /Type /Catalog /Pages 2 0 R /Names << /Dests << /Kids [{}] >> >> >>",
        refs(4, nodes)
    );
    let page = 4 + nodes;
    let root = format!("<< /Type /Pages /Kids [{page} 0 R] /Count 1 >>");
    let link = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] \
                /Annots [<< /Subtype /Link /Rect [0 0 1 1] /Dest (b) >>] >>";
    let node = "<< /Names [(a) [1 /Fit]] >>";
    let bytes = file([&catalog, &root], node, nodes, BLANKS, &[link.to_string()]);
    let doc = Document::open(&bytes).expect("open");
    let mut reader = LinkReader::new(&doc).expect("pages");
    for _ in 0..3 {
        assert_over(&bytes, reader.links(0));
    }
}
