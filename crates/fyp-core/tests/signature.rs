//! `Document::is_signed`: a signature is found wherever a file may put it,
//! an empty signature field is not one, and no tree, looping or huge, makes
//! the search fail or last (ISO 32000-2, 12.7.5.5 and 12.8).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::io::Write as _;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use fyp_core::document::Document;
use fyp_core::filters::DecodeLimits;
use fyp_core::ops;
use fyp_core::writer::{Writer, XrefStyle};

const WIDGET: &str = "/Type /Annot /Subtype /Widget /Rect [50 50 250 100]";
const SIGNATURE: &str =
    "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached /Contents <00> >>";

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

/// A file of these objects, numbered from 1; object 1 is the catalog.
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

/// Two pages (objects 3 and 4); `extra` are the objects from 5 on.
fn two_pages(catalog: &str, first: &str, extra: &[&str]) -> Vec<u8> {
    let page = |more: &str| {
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> {more} >>")
    };
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
        page(first),
        page(""),
    ];
    objects.extend(extra.iter().map(|body| (*body).to_string()));
    build(&objects)
}

fn is_signed(file: &[u8]) -> bool {
    Document::open(file).expect("open").is_signed()
}

/// A document whose signature field, on page 1, has a value. The value is
/// made up, zeros where a real one would be; its `/ByteRange` covers the
/// file but for `/Contents`, as 12.8.1 asks.
fn signed() -> Vec<u8> {
    let hole = "0".repeat(64);
    let blank = "[0 0000000000 0000000000 0000000000]";
    let mut file = two_pages(
        "/AcroForm << /Fields [5 0 R] /SigFlags 3 >>",
        "/Annots [5 0 R]",
        &[
            &format!("<< {WIDGET} /FT /Sig /T (Signature) /V 6 0 R /P 3 0 R >>"),
            &format!(
                "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /adbe.pkcs7.detached \
                 /Name (Personne fictive) /ByteRange {blank} /Contents <{hole}> >>"
            ),
        ],
    );
    let find = |needle: &str| {
        file.windows(needle.len())
            .position(|w| w == needle.as_bytes())
            .expect("placeholder")
    };
    let before = find(&format!("<{hole}>"));
    let after = before + hole.len() + 2;
    let range = format!("[0 {before:010} {after:010} {:010}]", file.len() - after);
    let at = find(blank);
    file[at..at + blank.len()].copy_from_slice(range.as_bytes());
    file
}

/// The same document, its signature field waiting to be signed.
fn unsigned() -> Vec<u8> {
    two_pages(
        "/AcroForm << /Fields [5 0 R] /SigFlags 1 >>",
        "/Annots [5 0 R]",
        &[&format!("<< {WIDGET} /FT /Sig /T (Signature) /P 3 0 R >>")],
    )
}

/// Fields that lead to each other through `/Kids` and `/Parent`.
fn looping() -> Vec<u8> {
    two_pages(
        "/AcroForm << /Fields [5 0 R] /SigFlags 1 >>",
        "/Annots [6 0 R]",
        &[
            "<< /FT /Sig /T (a) /Parent 6 0 R /Kids [6 0 R 5 0 R] >>",
            &format!("<< {WIDGET} /T (b) /Parent 5 0 R /Kids [5 0 R] >>"),
        ],
    )
}

/// Rewrites the fixtures: `cargo test -p fyp-core --test signature -- --ignored`.
#[test]
#[ignore = "rewrites tests/fixtures/signed.pdf, signature-empty.pdf and fields-loop.pdf"]
fn generate_signature_fixtures() {
    for (name, file) in [
        ("signed.pdf", signed()),
        ("signature-empty.pdf", unsigned()),
        ("fields-loop.pdf", looping()),
    ] {
        std::fs::write(fixture_path(name), file).expect("write");
    }
}

#[test]
fn only_the_signed_fixture_is_signed() {
    for (name, made, expected) in [
        ("signed.pdf", signed(), true),
        ("signature-empty.pdf", unsigned(), false),
        ("fields-loop.pdf", looping(), false),
    ] {
        let file = std::fs::read(fixture_path(name)).expect("fixture");
        assert_eq!(file, made, "{name}: run the generator again");
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.reconstructed(), None, "{name}");
        assert_eq!(doc.is_signed(), expected, "{name}");
    }
}

#[test]
fn a_signature_is_found_wherever_a_file_puts_it() {
    let widget_v = format!("<< {WIDGET} /FT /Sig /T (s) /V 6 0 R >>");
    for (what, catalog, page, extra) in [
        (
            "/FT handed down",
            "/AcroForm << /Fields [5 0 R] >>",
            "",
            vec![
                "<< /FT /Sig /T (a) /Kids [7 0 R] >>",
                SIGNATURE,
                "<< /T (b) /V 6 0 R >>",
            ],
        ),
        (
            "/V handed down",
            "/AcroForm << /Fields [5 0 R] >>",
            "",
            vec![
                "<< /V 6 0 R /T (a) /Kids [7 0 R] >>",
                SIGNATURE,
                "<< /T (b) /FT /Sig >>",
            ],
        ),
        (
            "everything indirect",
            "/AcroForm 7 0 R",
            "",
            vec![
                "<< /FT 9 0 R /V 6 0 R >>",
                SIGNATURE,
                "<< /Fields 8 0 R >>",
                "[5 0 R]",
                "/Sig",
            ],
        ),
        (
            "everything in place",
            "/AcroForm << /Fields [<< /FT /Sig /V << /Type /Sig >> >>] >>",
            "",
            vec![],
        ),
        (
            "/Perms alone",
            "/Perms << /DocMDP 5 0 R >>",
            "",
            vec![SIGNATURE],
        ),
        (
            "usage rights in /Perms",
            "/Perms << /UR3 5 0 R >>",
            "",
            vec![SIGNATURE],
        ),
        (
            "usage rights in /Perms, as they were first written",
            "/Perms << /UR 5 0 R >>",
            "",
            vec![SIGNATURE],
        ),
        (
            "a field listed alone, then under the parent that holds its value",
            "/AcroForm << /Fields [5 0 R 7 0 R] >>",
            "",
            vec!["<< /FT /Sig >>", SIGNATURE, "<< /V 6 0 R /Kids [5 0 R] >>"],
        ),
        (
            "a widget beside a page that cannot be read",
            "/Pages 7 0 R",
            "/Annots [5 0 R]",
            vec![
                &widget_v,
                SIGNATURE,
                "<< /Type /Pages /Kids [8 0 R 3 0 R] /Count 2 >>",
                "<< /Type",
            ],
        ),
        (
            "a widget no form lists",
            "",
            "/Annots [5 0 R]",
            vec![&widget_v, SIGNATURE],
        ),
        (
            "a widget whose parent no form lists",
            "/AcroForm << /Fields [] >>",
            "/Annots [5 0 R]",
            vec![
                "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /Parent 7 0 R >>",
                SIGNATURE,
                "<< /FT /Sig /T (s) /V 6 0 R /Kids [5 0 R] >>",
            ],
        ),
        (
            "a form that lists the widget and not its parent",
            "/AcroForm << /Fields [5 0 R] >>",
            "/Annots [5 0 R]",
            vec![
                "<< /Type /Annot /Subtype /Widget /Rect [0 0 9 9] /Parent 7 0 R >>",
                SIGNATURE,
                "<< /FT /Sig /T (s) /V 6 0 R /Kids [5 0 R] >>",
            ],
        ),
        (
            "a child listed before its parent",
            "/AcroForm << /Fields [5 0 R 7 0 R] >>",
            "",
            vec!["<< /V 6 0 R >>", SIGNATURE, "<< /FT /Sig /Kids [5 0 R] >>"],
        ),
        (
            "a null /FT, the same as none",
            "/AcroForm << /Fields [5 0 R] >>",
            "",
            vec![
                "<< /FT /Sig /Kids [7 0 R] >>",
                SIGNATURE,
                "<< /FT null /V 6 0 R >>",
            ],
        ),
        (
            "a null /V, the same as none",
            "/AcroForm << /Fields [5 0 R] >>",
            "",
            vec![
                "<< /FT /Sig /V 6 0 R /Kids [7 0 R] >>",
                SIGNATURE,
                "<< /V null >>",
            ],
        ),
        (
            "a /V that is missing, the same as none",
            "/AcroForm << /Fields [5 0 R] >>",
            "",
            vec![
                "<< /V 6 0 R /Kids [7 0 R] >>",
                SIGNATURE,
                "<< /FT /Sig /V 99 0 R >>",
            ],
        ),
        (
            "a widget with null entries",
            "",
            "/Annots [5 0 R]",
            vec![
                "<< /Type /Annot /Subtype /Widget /FT null /V null /Parent 7 0 R >>",
                SIGNATURE,
                "<< /FT /Sig /V 6 0 R >>",
            ],
        ),
        (
            "a value that cannot be read",
            "/AcroForm << /Fields [5 0 R] >>",
            "",
            vec!["<< /FT /Sig /V 6 0 R >>", "<< /Type /Sig /Contents <00"],
        ),
    ] {
        assert!(is_signed(&two_pages(catalog, page, &extra)), "{what}");
    }
}

#[test]
fn what_is_not_a_signature_is_not_one() {
    for (what, catalog, extra) in [
        ("no form", "", vec![]),
        (
            "an ordinary form",
            "/AcroForm << /Fields [5 0 R] >>",
            vec![
                "<< /FT /Tx /T (name) /V (Sig) /Kids [6 0 R] >>",
                "<< /FT /Btn /V /Yes >>",
            ],
        ),
        (
            "a null value",
            "/AcroForm << /Fields [5 0 R] /SigFlags 3 >>",
            vec!["<< /FT /Sig /V null >>"],
        ),
        (
            "a value that is missing",
            "/AcroForm << /Fields [5 0 R] >>",
            vec!["<< /FT /Sig /V 99 0 R >>"],
        ),
        (
            "a child of another type",
            "/AcroForm << /Fields [5 0 R] >>",
            vec![
                "<< /FT /Sig /Kids [6 0 R] >>",
                "<< /FT /Tx /V << /Type /Sig >> >>",
            ],
        ),
        ("empty /Perms", "/Perms << >>", vec![]),
        (
            "another entry of /Perms",
            "/Perms << /Other << /A 1 >> /DocMDP null >>",
            vec![],
        ),
        (
            "an empty field that says it exists, pages that cannot be read",
            "/Pages 99 0 R /AcroForm << /Fields [5 0 R] /SigFlags 1 >>",
            vec!["<< /FT /Sig >>"],
        ),
        (
            "trees of the wrong type",
            "/AcroForm [5 0 R] /Perms (x)",
            vec!["<< /Fields 3 >>"],
        ),
        (
            "fields of the wrong type",
            "/AcroForm << /Fields [1 (a) null 99 0 R [5 0 R]] >>",
            vec!["9"],
        ),
    ] {
        assert!(!is_signed(&two_pages(catalog, "", &extra)), "{what}");
    }
}

/// A rewrite keeps the signature, no longer covering the file: the search
/// says it is there, which is all it says. A copy without its page has none.
#[test]
fn a_rewrite_still_carries_the_signature() {
    let file = signed();
    let doc = Document::open(&file).expect("open");
    for style in [XrefStyle::Table, XrefStyle::Stream] {
        let out = Writer::new(doc.version()).xref_style(style).write(&doc);
        assert!(is_signed(&out.expect("write")));
    }
    assert!(is_signed(&ops::rotate(&doc, &[0], 90).expect("rotate")));
    assert!(is_signed(&ops::extract_pages(&doc, &[0]).expect("extract")));
    assert!(!is_signed(
        &ops::extract_pages(&doc, &[1]).expect("extract")
    ));
}

/// A form that costs more to read than its file allows: the search stops,
/// and what the form says of itself is taken.
#[test]
fn past_the_limit_the_form_is_taken_at_its_word() {
    let refs: String = (0..3_000).map(|i| format!("{} 0 R ", i + 6)).collect();
    let shared = format!("[{refs}]");
    let mut extra = vec![shared.as_str()];
    extra.extend((0..3_000).map(|_| "<< /Kids 5 0 R >>"));
    for (flags, expected) in [("/SigFlags 3", true), ("/SigFlags 0", false), ("", false)] {
        let form = format!("/AcroForm << /Fields 5 0 R {flags} >>");
        let file = two_pages(&form, "", &extra);
        let limits = DecodeLimits {
            max_output: 1 << 20,
            max_retained: 1 << 20,
        };
        let doc = Document::open_with_limits(&file, limits).expect("open");
        let start = Instant::now();
        assert_eq!(doc.is_signed(), expected, "{flags}");
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}

/// A file whose objects from 5 on lie in object streams. `catalog` and
/// `pages` complete those dictionaries, `REFS` standing for them all.
/// Each stream is `(dictionary, data, objects)`.
fn compressed(catalog: &str, pages: &str, streams: &[(String, Vec<u8>, usize)]) -> Vec<u8> {
    let count: usize = streams.iter().map(|(_, _, objects)| objects).sum();
    let refs: String = (0..count).map(|i| format!("{} 0 R ", i + 5)).collect();
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut rows: Vec<(u8, usize)> = vec![(0, 0)];
    for object in [
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        format!("<< /Type /Pages {pages} >>"),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>".into(),
        "null".into(),
    ] {
        let num = rows.len();
        rows.push((1, out.len()));
        let object = object.replace("REFS", &refs);
        out.extend_from_slice(format!("{num} 0 obj\n{object}\nendobj\n").as_bytes());
    }
    for (i, (_, _, objects)) in streams.iter().enumerate() {
        rows.extend((0..*objects).map(|_| (2, 5 + count + i)));
    }
    for (dict, data, _) in streams {
        let (num, length) = (rows.len(), data.len());
        rows.push((1, out.len()));
        out.extend_from_slice(
            format!("{num} 0 obj\n<< /Type /ObjStm {dict} /Length {length} >>\nstream\n")
                .as_bytes(),
        );
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    }
    let (num, start) = (rows.len(), out.len());
    rows.push((1, start));
    let mut table = Vec::new();
    for (kind, value) in &rows {
        table.push(*kind);
        table.extend_from_slice(&u32::try_from(*value).unwrap().to_be_bytes());
    }
    let (size, length) = (rows.len(), table.len());
    out.extend_from_slice(
        format!("{num} 0 obj\n<< /Type /XRef /Size {size} /Root 1 0 R /W [1 4 0] /Length {length} >>\nstream\n")
            .as_bytes(),
    );
    out.extend_from_slice(&table);
    out.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{start}\n%%EOF\n").as_bytes());
    out
}

fn deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// One object stream whose `count` objects are all at the same place,
/// where `body` is.
fn at_one_place(count: usize, body: &[u8]) -> Vec<(String, Vec<u8>, usize)> {
    let head: String = (0..count).map(|i| format!("{} 0 ", i + 5)).collect();
    let dict = format!("/N {count} /First {} /Filter /FlateDecode", head.len());
    vec![(dict, deflate(&[head.as_bytes(), body].concat()), count)]
}

const LISTED: &str = "/AcroForm << /Fields [REFS] /SigFlags 1 >>";
const ONE_PAGE: &str = "/Kids [3 0 R] /Count 1";

/// None of these files is signed, and each says it is: `true` is the answer
/// of a search that stopped, `false` of one that went through everything,
/// however long it took.
#[track_caller]
fn assert_stops(file: &[u8], limits: DecodeLimits) {
    let doc = Document::open_with_limits(file, limits).expect("open");
    assert!(doc.reconstructed().is_none());
    assert!(doc.is_signed(), "the search should have stopped");
}

/// A few kilobytes that make the search go through any number of megabytes:
/// objects long to read, that end in an error or lie after blanks. They
/// weigh nothing once read; the search stops all the same.
#[test]
fn objects_long_to_read_do_not_make_the_search_last() {
    let refused = [b"[".to_vec(), b"1 ".repeat(3_000_000), b">>".to_vec()].concat();
    let blanks = b" ".repeat(6_000_000);
    let field = [&blanks[..], b"<< /FT /Tx >>"].concat();
    let page = [&blanks[..], b"<< /Type /Page >>"].concat();
    // Refused at once: only telling whether the cut at 8 MiB is to blame
    // goes through the rest, to the cut or to a blank just before it.
    let bracket = [&b")"[..], &b"a".repeat(9 << 20)].concat();
    let before = b"a".repeat((8 << 20) - 1_000);
    let bracket_then_blanks = [&b")"[..], &before, &b" ".repeat(1 << 20)].concat();
    let limits = DecodeLimits::default();
    for body in [refused, field, bracket, bracket_then_blanks] {
        assert_stops(
            &compressed(LISTED, ONE_PAGE, &at_one_place(20, &body)),
            limits,
        );
    }
    let pages = compressed(
        "/AcroForm << /Fields [] /SigFlags 1 >>",
        "/Kids [REFS] /Count 20",
        &at_one_place(20, &page),
    );
    assert_stops(&pages, limits);
    // The same field, short: read to the end, and not a signature.
    let short = compressed(LISTED, ONE_PAGE, &at_one_place(20, b"<< /FT /Tx >>"));
    assert!(!is_signed(&short));
}

/// An object stream that could not be read is remembered with its error,
/// which quotes the file: here the megabytes of a filter's name, copied for
/// each field.
#[test]
fn a_long_error_given_again_does_not_make_the_search_last() {
    let name = "x".repeat(1_000_000);
    let streams = vec![(
        format!("/N 1 /First 4 /Filter /{name}"),
        b"5 0 ".to_vec(),
        1,
    )];
    let fields = "<</FT 5 0 R>>".repeat(100);
    let form = format!("/AcroForm << /Fields [{fields}] /SigFlags 1 >>");
    assert_stops(
        &compressed(&form, ONE_PAGE, &streams),
        DecodeLimits::default(),
    );
}

/// One text field with a widget on each of many pages: its `/Kids` is as
/// long as the document, and read once, not once per widget. The document
/// has a signature field besides, empty or not, on its last page.
#[test]
fn a_field_repeated_on_many_pages_is_read_to_the_end() {
    let count = 6_000;
    let (first_page, first_widget) = (8, 8 + count);
    let refs = |first: usize| -> String {
        (first..first + count)
            .map(|num| format!("{num} 0 R "))
            .collect()
    };
    for (form, value, expected) in [
        ("/Fields [5 0 R 6 0 R] /SigFlags 1", "", false),
        ("/Fields [5 0 R]", "/V 7 0 R", true),
    ] {
        let mut objects = vec![
            format!("<< /Type /Catalog /Pages 2 0 R /AcroForm << {form} >> >>"),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {count} >>",
                refs(first_page)
            ),
            "null".into(),
            "null".into(),
            format!("<< /FT /Tx /T (a) /Kids [{}] >>", refs(first_widget)),
            format!("<< {WIDGET} /FT /Sig /T (s) {value} >>"),
            SIGNATURE.into(),
        ];
        objects.extend((0..count).map(|i| {
            let more = if i + 1 == count { " 6 0 R" } else { "" };
            let widget = first_widget + i;
            format!("<< /Type /Page /Parent 2 0 R /Annots [{widget} 0 R{more}] >>")
        }));
        objects.extend((0..count).map(|_| format!("<< {WIDGET} /Parent 5 0 R >>")));
        assert_eq!(is_signed(&build(&objects)), expected, "{form}");
    }
}

/// The limit grows with the file: 40 MB gone through is not too much for
/// one of a megabyte, and the answer is not left to `/SigFlags`.
#[test]
fn a_larger_file_may_be_read_for_longer() {
    let long = format!("({})", "x".repeat(1_000_000));
    let fields = "<</FT 6 0 R>>".repeat(40);
    let form = format!("/AcroForm << /Fields [{fields}] /SigFlags 1 >>");
    assert!(!is_signed(&two_pages(&form, "", &["null", &long])));
}

/// Pages whose `/Kids` leads back to their parent.
#[test]
fn a_loop_of_pages_is_read_once() {
    let form = "/Pages 5 0 R /AcroForm << /Fields [] /SigFlags 1 >>";
    let loops = [
        "<< /Type /Pages /Kids [6 0 R 3 0 R] >>",
        "<< /Type /Pages /Kids [5 0 R] >>",
    ];
    assert!(!is_signed(&two_pages(form, "", &loops)));
}

/// Long objects once more, but of the file itself, one of them read for
/// every field that takes its type from it: an array, or a stream, never
/// closed.
#[test]
fn an_object_never_closed_does_not_make_the_search_last() {
    let filler = "1 ".repeat(500_000);
    for long in [format!("[{filler}"), format!("<< >>\nstream\n{filler}")] {
        let fields = "<</FT 6 0 R>>".repeat(100);
        let form = format!("/AcroForm << /Fields [{fields}] /SigFlags 1 >>");
        let file = two_pages(&form, "", &["null", &long]);
        assert_stops(&file, DecodeLimits::default());
    }
}

/// Each field in an object stream of its own, long to decode and short once
/// decoded: past the limit, or refused by its predictor. One that its last
/// filter would shrink is refused before it costs much (`filters.rs`),
/// and the search goes through them all.
#[test]
fn object_streams_long_to_decode_do_not_make_the_search_last() {
    let limits = DecodeLimits {
        max_output: 4 << 20,
        ..DecodeLimits::default()
    };
    let flate = "/N 1 /First 4 /Filter";
    let long = b" ".repeat(3 << 20);
    let hex = [&long[..], b"30>"].concat();
    for (dict, data) in [
        (
            format!("{flate} /FlateDecode"),
            deflate(&b" ".repeat(5 << 20)),
        ),
        (
            format!("{flate} /FlateDecode /DecodeParms << /Predictor 12 /Columns 9 >>"),
            deflate(&b"x".repeat(3 << 20)),
        ),
    ] {
        let streams = vec![(dict, data, 1); 200];
        assert_stops(&compressed(LISTED, ONE_PAGE, &streams), limits);
    }
    let dict = format!("{flate} [/FlateDecode /ASCIIHexDecode]");
    let streams = vec![(dict, deflate(&hex), 1); 200];
    assert!(!is_signed(&compressed(LISTED, ONE_PAGE, &streams)));
}

/// Fields nested deep, and many: the search ends, quickly, and finds the
/// signature at the bottom.
#[test]
fn a_deep_or_wide_tree_is_read_to_the_end() {
    let depth = 50_000;
    let mut deep: Vec<String> = (0..depth)
        .map(|i| format!("<< /T (a) /Kids [{} 0 R] >>", i + 6))
        .collect();
    deep.push("<< /FT /Sig /V << /Type /Sig >> >>".to_string());
    let kids: String = (0..depth).map(|i| format!("{} 0 R ", i + 6)).collect();
    let mut wide = vec![format!("<< /T (a) /Kids [{kids}] >>")];
    wide.extend((1..depth).map(|_| "<< /FT /Tx >>".to_string()));
    wide.push("<< /FT /Sig /V << /Type /Sig >> >>".to_string());
    for objects in [deep, wide] {
        let extra: Vec<&str> = objects.iter().map(String::as_str).collect();
        let file = two_pages("/AcroForm << /Fields [5 0 R] >>", "", &extra);
        let doc = Document::open(&file).expect("open");
        let start = Instant::now();
        assert!(doc.is_signed());
        assert!(start.elapsed() < Duration::from_secs(20));
    }
}
