//! Small files made of dozens of streams that are each within the limits and
//! long to decode: together they kept the reader busy for some fifteen
//! seconds. The streams that hold the structure of a file (ISO 32000-2, 7.5.7
//! and 7.5.8) share one budget, of which the number of streams read tells.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::Write;
use std::path::PathBuf;

use fyp_core::document::Document;
use fyp_core::filters::DecodeLimits;
use fyp_core::object::ObjRef;
use fyp_core::writer::Writer;
use fyp_core::Error;

const STREAMS: u32 = 40;

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/streams-long-to-decode.pdf")
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// `data` after 60 kB of empty deflate blocks with fixed codes (RFC 1951,
/// 3.2.6), deflated once more: a fifth of a second for 200 bytes of file.
fn trapped(data: &[u8]) -> Vec<u8> {
    let mut inner = vec![0x78, 0x9C];
    inner.extend([0x02, 0x08, 0x20, 0x80, 0x00].repeat(12_000));
    inner.extend(&zlib(data)[2..]);
    zlib(&inner)
}

const TWICE: &str = "[/FlateDecode /FlateDecode]";

#[derive(Clone, Copy, PartialEq)]
enum Streams {
    Sound,
    Trapped,
    /// Each one runs to the end of the last.
    Overlapping,
    /// The same, refused before anything is decoded: no `/N`.
    OverlappingWithoutCount,
    /// What inflates to much, for [`small`] limits: blanks, a header of
    /// pairs, and data with a predictor.
    Padded,
    LongHeader,
    /// The same, refused at its last pair.
    BrokenHeader,
    Predicted,
}

impl Streams {
    fn overlap(self) -> bool {
        matches!(
            self,
            Streams::Overlapping | Streams::OverlappingWithoutCount
        )
    }
}

/// So that the tests need not inflate hundreds of megabytes.
fn small() -> DecodeLimits {
    DecodeLimits {
        max_output: 1 << 20,
        ..DecodeLimits::default()
    }
}

/// [`STREAMS`] pages, each alone in its object stream: page `3 + i` in
/// stream `3 + STREAMS + i`.
fn file(kind: Streams, startxref: Option<usize>) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut rows = vec![(0u8, 0usize)];
    let kids: String = (0..STREAMS).map(|i| format!("{} 0 R ", 3 + i)).collect();
    for object in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {STREAMS} >>"),
    ] {
        rows.push((1, out.len()));
        out.extend(format!("{} 0 obj\n{object}\nendobj\n", rows.len() - 1).bytes());
    }
    rows.extend((0..STREAMS).map(|i| (2, (3 + STREAMS + i) as usize)));
    let mut lengths = Vec::new();
    for i in 0..STREAMS {
        rows.push((1, out.len()));
        let head = format!("{} 0 ", 3 + i);
        let body = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>";
        let text = format!("{head}{body}");
        let flate = |text: String| ("/FlateDecode", zlib(text.as_bytes()));
        let (filters, data) = match kind {
            Streams::Sound => flate(text),
            Streams::Padded => flate(text + &" ".repeat(900_000)),
            Streams::LongHeader => flate(format!("{head}{}{body}", "9 0 ".repeat(50_000))),
            Streams::BrokenHeader => flate(format!("{head}{}9 x {body}", "9 0 ".repeat(50_000))),
            Streams::Predicted => (
                "/FlateDecode /DecodeParms << /Predictor 2 /BitsPerComponent 8 /Columns 1 >>",
                zlib((text + &" ".repeat(300_000)).as_bytes()),
            ),
            _ => (TWICE, trapped(text.as_bytes())),
        };
        let (num, first) = (3 + STREAMS + i, head.len());
        let counts = match kind {
            Streams::OverlappingWithoutCount => format!("/First {first}"),
            Streams::LongHeader => format!("/N 50001 /First {}", first + 200_000),
            Streams::BrokenHeader => format!("/N 50002 /First {}", first + 200_004),
            _ => format!("/N 1 /First {first}"),
        };
        out.extend(
            format!("{num} 0 obj\n<< /Type /ObjStm {counts} /Filter {filters} /Length ").bytes(),
        );
        let length_at = out.len();
        out.extend(format!("{:08} >>\nstream\n", data.len()).bytes());
        lengths.push((length_at, out.len()));
        out.extend(data);
        if !kind.overlap() {
            out.extend(b"\nendstream\nendobj\n");
        }
    }
    if kind.overlap() {
        let end = out.len();
        out.extend(b"\nendstream\nendobj\n");
        for (at, start) in lengths {
            out[at..at + 8].copy_from_slice(format!("{:08}", end - start).as_bytes());
        }
    }
    let start = out.len();
    let size = rows.len();
    let table: Vec<u8> = rows
        .iter()
        .flat_map(|&(kind, field)| {
            let [.., a, b, c] = field.to_be_bytes();
            [kind, a, b, c, 0]
        })
        .collect();
    out.extend(
        format!(
            "{size} 0 obj\n<< /Type /XRef /Size {size} /W [1 3 1] /Root 1 0 R /Length {} >>\nstream\n",
            table.len()
        )
        .bytes(),
    );
    out.extend(table);
    let declared = startxref.unwrap_or(start);
    out.extend(format!("\nendstream\nendobj\nstartxref\n{declared}\n%%EOF\n").bytes());
    out
}

/// What asking for each page gives.
fn pages(doc: &Document<'_>) -> Vec<Result<(), Error>> {
    (0..STREAMS)
        .map(|i| doc.get(ObjRef { num: 3 + i, gen: 0 }).map(|_| ()))
        .collect()
}

fn read(pages: &[Result<(), Error>]) -> usize {
    pages.iter().filter(|page| page.is_ok()).count()
}

fn is_over_budget(error: &Error) -> bool {
    matches!(error, Error::LimitExceeded { what, .. } if what.ends_with("for this document"))
}

#[test]
#[ignore = "rewrites tests/fixtures/streams-long-to-decode.pdf"]
fn generate_decode_budget_fixture() {
    std::fs::write(fixture(), file(Streams::Trapped, None)).unwrap();
}

#[test]
fn object_streams_share_one_budget() {
    let trapped = std::fs::read(fixture()).unwrap();
    assert!(trapped.len() < 20_000, "{}", trapped.len());
    for bytes in [trapped, file(Streams::Overlapping, None)] {
        let doc = Document::open(&bytes).expect("open");
        assert!(doc.reconstructed().is_none());
        let first = pages(&doc);
        // 64 KiB and four times the file, for 60 kB and more a stream.
        assert!((1..=4).contains(&read(&first)), "{}", read(&first));
        assert!(first
            .iter()
            .flat_map(|p| p.as_ref().err())
            .all(is_over_budget));
        // What was read stays readable, let go of or not; nothing else is.
        assert_eq!(pages(&doc), first);
        doc.release_decoded();
        assert_eq!(pages(&doc), first);
        assert_eq!(pages(&doc.clone()), first);
        // Refused for a limit: no copy is written without the other pages.
        let written = Writer::new(doc.version()).write(&doc);
        assert!(written.is_err_and(|error| is_over_budget(&error)));
        assert!(!doc.is_signed());
    }
}

/// How many pages the document lists and how many it reads.
fn listed_and_read(bytes: &[u8], limits: DecodeLimits) -> (usize, usize) {
    let doc = Document::open_with_limits(bytes, limits).expect("open");
    let listed = (0..STREAMS)
        .filter(|i| doc.xref().get(3 + i).is_some())
        .count();
    (listed, read(&pages(&doc)))
}

/// What the filters give counts as well, and what takes longer than
/// inflating more than its size, for the document and for the scan.
#[test]
fn what_object_streams_inflate_to_is_bounded_too() {
    for (kind, most) in [
        // 1 MiB and 128 times the file, for 900 kB a stream.
        (Streams::Padded, 10),
        // For 200 kB, twelve times.
        (Streams::LongHeader, 3),
        // For 300 kB, sixteen times.
        (Streams::Predicted, 3),
    ] {
        let (listed, read) = listed_and_read(&file(kind, None), small());
        assert_eq!(listed, 40);
        assert!((1..=most).contains(&read), "{read} of {most}");
        let (listed, _) = listed_and_read(&file(kind, Some(99_999_999)), small());
        assert!((1..=most).contains(&listed), "{listed} of {most}");
    }
}

/// What is done for nothing counts all the same: copying a stream to read
/// it, going through its header.
#[test]
fn broken_object_streams_count() {
    for (kind, limits, most) in [
        (
            Streams::OverlappingWithoutCount,
            DecodeLimits::default(),
            39,
        ),
        (Streams::BrokenHeader, small(), 3),
    ] {
        let bytes = file(kind, None);
        let doc = Document::open_with_limits(&bytes, limits).expect("open");
        let pages = pages(&doc);
        let errors: Vec<&Error> = pages.iter().filter_map(|p| p.as_ref().err()).collect();
        assert_eq!(errors.len(), 40);
        let looked_at = errors.iter().filter(|e| !is_over_budget(e)).count();
        assert!((1..=most).contains(&looked_at), "{looked_at} of {most}");
    }
}

/// Read by the scan, then by the document: each has its budget.
#[test]
fn the_object_streams_of_a_rebuilt_table_share_one_budget() {
    let listed = |kind| {
        let bytes = file(kind, Some(99_999_999));
        assert!(Document::open(&bytes)
            .expect("open")
            .reconstructed()
            .is_some());
        listed_and_read(&bytes, DecodeLimits::default())
    };
    assert_eq!(listed(Streams::Sound), (40, 40));
    // The pages of the streams left out are unlisted objects, hence `null`
    // (7.3.10): asking for them is no error.
    let (found, readable) = listed(Streams::Trapped);
    assert!((1..=4).contains(&found), "{found}");
    assert_eq!(readable, 40);
}

#[test]
fn sound_object_streams_are_all_read() {
    let bytes = file(Streams::Sound, None);
    let doc = Document::open(&bytes).expect("open");
    assert_eq!(read(&pages(&doc)), 40);
    assert_eq!(doc.page_count(), Ok(40));
}

/// `sections` cross-reference streams, one `/Prev` after another. `hybrid`:
/// each behind the `/XRefStm` of a table (7.5.8.4).
fn chain(sections: usize, encode: fn(&[u8]) -> (&'static str, Vec<u8>), hybrid: bool) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_vec();
    let pages = out.len();
    out.extend(b"2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n");
    let row = |at: usize| [1, (at >> 8) as u8, at as u8, 0];
    let (filters, data) = encode(&[[0; 4], row(9), row(pages)].concat());
    let mut prev = String::new();
    let mut start = 0;
    for i in 0..sections {
        start = out.len();
        out.extend(
            format!(
                "{} 0 obj\n<< /Type /XRef /Size 3 /W [1 2 1] /Root 1 0 R {prev} /Filter {filters} /Length {} >>\nstream\n",
                3 + i,
                data.len()
            )
            .bytes(),
        );
        out.extend(&data);
        out.extend(b"\nendstream\nendobj\n");
        if hybrid {
            let stream = start;
            start = out.len();
            out.extend(
                format!("xref\n0 0\ntrailer\n<< /Size 3 /Root 1 0 R /XRefStm {stream} {prev} >>\n")
                    .bytes(),
            );
        }
        prev = format!("/Prev {start}");
    }
    out.extend(format!("startxref\n{start}\n%%EOF\n").bytes());
    out
}

#[test]
fn the_sections_of_a_prev_chain_share_one_budget() {
    let long = |rows: &[u8]| (TWICE, trapped(rows));
    let padded = |rows: &[u8]| {
        let rows = [rows, &[0; 900_000]].concat();
        ("/FlateDecode", zlib(&rows))
    };
    for hybrid in [false, true] {
        for (bytes, one) in [
            (chain(30, long, hybrid), chain(1, long, hybrid)),
            (chain(30, padded, hybrid), chain(1, padded, hybrid)),
        ] {
            let doc = Document::open_with_limits(&one, small()).expect("open");
            assert_eq!(doc.reconstructed(), None);
            let doc = Document::open_with_limits(&bytes, small()).expect("open");
            let why = doc.reconstructed();
            assert!(why.is_some_and(is_over_budget), "{why:?}");
        }
    }
}
