//! Files of a few hundred bytes whose filters, chained, kept the reader busy
//! for seconds or minutes (ISO 32000-2, 7.4.1). Their catalog and page tree
//! lie in the object stream that is long to decode, so that opening the
//! document for anything goes through it.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::PathBuf;

use fyp_core::document::Document;
use fyp_core::writer::Writer;
use fyp_core::Error;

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

/// The text of the object stream: catalog, page tree, one page.
fn objects() -> (usize, Vec<u8>) {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >> ",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >> ",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >> ",
    ];
    let (mut head, mut at) = (String::new(), 0);
    for (i, object) in objects.iter().enumerate() {
        head += &format!("{} {at} ", i + 1);
        at += object.len();
    }
    (head.len(), (head + &objects.concat()).into_bytes())
}

fn file(filters: &str, data: &[u8]) -> Vec<u8> {
    let (first, length) = (objects().0, data.len());
    let mut out = b"%PDF-1.7\n".to_vec();
    let stream = out.len();
    out.extend(
        format!("4 0 obj\n<< /Type /ObjStm /N 3 /First {first} /Filter [{filters}] /Length {length} >>\nstream\n")
            .bytes(),
    );
    out.extend(data);
    out.extend(b"\nendstream\nendobj\n");
    let start = out.len();
    let rows = [(0, 0, 0), (2, 4, 0), (2, 4, 1), (2, 4, 2)]
        .into_iter()
        .chain([(1, stream, 0), (1, start, 0)]);
    let table: Vec<u8> = rows
        .flat_map(|(kind, at, index)| {
            let [.., high, low] = at.to_be_bytes();
            [kind, high, low, index]
        })
        .collect();
    out.extend(
        format!(
            "5 0 obj\n<< /Type /XRef /Size 6 /W [1 2 1] /Root 1 0 R /Length {} >>\nstream\n",
            table.len()
        )
        .bytes(),
    );
    out.extend(table);
    out.extend(format!("\nendstream\nendobj\nstartxref\n{start}\n%%EOF\n").bytes());
    out
}

fn crypts(count: usize) -> Vec<u8> {
    file(&"/Crypt ".repeat(count), &objects().1)
}

/// The objects after `blocks` empty deflate blocks with fixed codes (RFC
/// 1951, 3.2.6), ten bits each: some 3 µs of work for a byte that gives
/// nothing. Deflated twice, a megabyte of them takes a kilobyte.
fn empty_blocks(blocks: usize) -> Vec<u8> {
    let mut inner = vec![0x78, 0x9C];
    inner.extend([0x02, 0x08, 0x20, 0x80, 0x00].repeat(blocks / 4));
    inner.extend(&zlib(&objects().1)[2..]);
    file("/FlateDecode /FlateDecode", &zlib(&inner))
}

#[test]
#[ignore = "rewrites tests/fixtures/filters-many.pdf and filters-empty-blocks.pdf"]
fn generate_filter_chain_fixtures() {
    for (name, bytes) in [
        ("filters-many.pdf", crypts(11)),
        ("filters-empty-blocks.pdf", empty_blocks(800_000)),
    ] {
        std::fs::write(fixture(name), bytes).unwrap();
    }
}

/// Refused for a limit, which a rewrite reports instead of writing a file
/// without the objects it could not read.
#[test]
fn a_chain_long_to_decode_is_refused_and_not_passed_over() {
    for (name, why) in [
        ("filters-many.pdf", "more than 10 filters"),
        ("filters-empty-blocks.pdf", "hand to one another"),
    ] {
        let bytes = std::fs::read(fixture(name)).unwrap();
        let doc = Document::open(&bytes).expect("open");
        assert!(doc.reconstructed().is_none(), "{name}");
        let stopped = |error: Option<Error>| matches!(error, Some(Error::LimitExceeded { what, .. }) if what.contains(why));
        assert!(stopped(doc.page_count().err()), "{name}");
        assert!(
            stopped(Writer::new(doc.version()).write(&doc).err()),
            "{name}"
        );
        assert!(!doc.is_signed(), "{name}");
    }
}

/// What the user reads: no limit of « 0 bytes ».
#[test]
fn the_refusal_of_a_long_chain_reads_well() {
    let bytes = crypts(11);
    let doc = Document::open(&bytes).expect("open");
    let error = doc.page_count().unwrap_err().to_string();
    assert!(
        error.ends_with("more than 10 filters is not read"),
        "{error}"
    );
}

/// The same files within the limits are read.
#[test]
fn a_chain_within_the_limits_is_read() {
    for bytes in [crypts(10), empty_blocks(40_000)] {
        let doc = Document::open(&bytes).expect("open");
        assert_eq!(doc.page_count(), Ok(1));
    }
}
