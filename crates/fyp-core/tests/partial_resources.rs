//! Partial copies: a kept page keeps the resources its content uses, and no
//! other of the list it shared (ISO 32000-2, 7.8.3). One test for each way a
//! content names a resource, each content that draws inside another, and
//! each case where, in doubt, everything stays. What page 1 uses carries
//! `KEEP`, what it does not `LEAK`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::{build, dangling_references, stream};
use fyp_core::document::Document;
use fyp_core::filters::DecodeLimits;
use fyp_core::ops::{self, Leftovers, Selection};

/// Two pages that share the resource dictionary `pool`: page 1 draws
/// `first`, page 2 `second`. `extra` are the objects from number 10 on.
fn two_pages(pool: &str, first: &str, second: &str, extra: &[String]) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 200 200] /Resources 5 0 R >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>".into(),
        pool.into(),
        stream("", first),
        stream("", second),
        "null".into(),
        "null".into(),
    ];
    objects.extend_from_slice(extra);
    build(&objects)
}

fn has(bytes: &[u8], what: &str) -> bool {
    bytes.windows(what.len()).any(|w| w == what.as_bytes())
}

/// Every marker `KEEP-…` or `LEAK-…` of `bytes`, up to the next character
/// that is neither a letter nor a digit.
fn markers(bytes: &[u8], start: &str) -> Vec<String> {
    let mut found: Vec<String> = bytes
        .windows(start.len())
        .enumerate()
        .filter(|(_, w)| *w == start.as_bytes())
        .map(|(at, _)| {
            bytes[at..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'-')
                .map(|b| char::from(*b))
                .collect()
        })
        .collect();
    found.sort();
    found.dedup();
    found
}

fn first_page(bytes: &[u8]) -> (Vec<u8>, Leftovers) {
    let doc = Document::open(bytes).unwrap();
    assert!(doc.reconstructed().is_none(), "the test file is unsound");
    let (out, left) = ops::extract_pages_reporting(&doc, &[0]).unwrap();
    let again = Document::open(&out).unwrap();
    assert!(again.reconstructed().is_none());
    assert_eq!(dangling_references(&again), Vec::<String>::new());
    (out, left)
}

/// Page 1 alone has every `KEEP` of the file, no `LEAK`, and no doubt.
fn assert_reduced(bytes: &[u8]) -> Leftovers {
    let (out, left) = first_page(bytes);
    assert_eq!(markers(&out, "KEEP"), markers(bytes, "KEEP"));
    assert_eq!(markers(&out, "LEAK"), Vec::<String>::new());
    assert!(!markers(bytes, "LEAK").is_empty(), "nothing to find");
    assert_eq!(left.unread, []);
    left
}

/// Page 1 alone keeps everything, and the copy says so.
fn assert_all_kept(bytes: &[u8]) {
    let (out, left) = first_page(bytes);
    assert_eq!(markers(&out, "KEEP"), markers(bytes, "KEEP"));
    assert_eq!(markers(&out, "LEAK"), markers(bytes, "LEAK"));
    assert!(!markers(bytes, "LEAK").is_empty(), "nothing to find");
    assert_eq!(left.unread, [(0, 0)]);
}

fn form(resources: &str, content: &str) -> String {
    stream(
        &format!("/Type /XObject /Subtype /Form /BBox [0 0 9 9] {resources}"),
        content,
    )
}

/// A test file changed by hand, with its offsets made right again.
fn sound(text: String) -> Vec<u8> {
    let doc = Document::open(text.as_bytes()).unwrap();
    ops::rotate(&doc, &[], 0).unwrap()
}

/// The table of the operators that name a resource, one line each: the key
/// of the dictionary and a content that uses `/K`.
#[test]
fn every_operator_that_names_a_resource_keeps_it() {
    for (key, content) in [
        ("XObject", "/K Do"),
        ("Font", "BT /K 12 Tf ET"),
        ("Font", "BT /K 12Tf ET"),
        ("ExtGState", "/K gs"),
        ("ColorSpace", "/K cs"),
        ("ColorSpace", "/K CS"),
        ("Pattern", "/Pattern cs /K scn"),
        ("Pattern", "/Pattern CS 1 0 .5 /K SCN"),
        ("Shading", "/K sh"),
        ("Properties", "/OC /K BDC EMC"),
        ("Properties", "/Tag /K DP"),
        ("ColorSpace", "BI /W 1 /H 1 /BPC 8 /CS /K ID x EI"),
        (
            "ColorSpace",
            "BI /W 1 /H 1 /BPC 8 /ColorSpace [/I /K 1 <0011>] ID x EI Q",
        ),
        // `/#4B` is `/K` (ISO 32000-2, 7.3.5).
        ("XObject", "/#4B Do"),
        ("XObject", "BX /K Do EX"),
    ] {
        let bytes = two_pages(
            &format!(
                "<< /{key} << /K << /M (KEEP-1) >> /L << /M (LEAK-1) >> >> /Other (LEAK-2) >>"
            ),
            content,
            "",
            &[],
        );
        let left = assert_reduced(&bytes);
        assert_eq!(left.resources, 1, "{key}: {content}");
    }
}

#[test]
fn what_is_no_operator_keeps_nothing() {
    for content in [
        "(/L Do) Tj",
        "% /L Do\n",
        "<2F4C20446F> Tj",
        "[(/L Do) 3] TJ",
        "/L BMC EMC",
        "/L << /X /L >> BDC EMC",
        "/L gs",
        "BI /W 6 /H 1 /BPC 8 /CS /G ID /L Do  EI Q",
    ] {
        let bytes = two_pages(
            "<< /XObject << /L << /M (LEAK-1) >> >> /Properties << /L << /M (LEAK-2) >> >> >>",
            content,
            "/L Do",
            &[],
        );
        let (out, left) = first_page(&bytes);
        assert!(!has(&out, "LEAK"), "{content}");
        assert_eq!((left.resources, left.unread.len()), (2, 0), "{content}");
    }
}

/// Two dictionaries deep, each an object of its own that both pages share.
#[test]
fn shared_lists_that_are_objects_are_not_changed_but_replaced() {
    let bytes = two_pages(
        "<< /XObject 10 0 R /Font 11 0 R >>",
        "/A Do BT /F 9 Tf ET",
        "/B Do BT /F 9 Tf ET",
        &[
            "<< /A 12 0 R /B 13 0 R >>".into(),
            "<< /F 14 0 R >>".into(),
            form("", "(KEEP-1) Tj"),
            form("", "(LEAK-1) Tj"),
            "<< /Type /Font /M (KEEP-2) >>".into(),
        ],
    );
    assert_reduced(&bytes);
    // Both pages, one after the other: each has its own.
    let doc = Document::open(&bytes).unwrap();
    let doc = [doc.clone(), doc];
    let selections = [Selection::Pages(vec![0]), Selection::Pages(vec![1])];
    let (out, left) = ops::merge_selected_reporting(&doc, &selections).unwrap();
    assert_eq!((left.resources, left.unread.len()), (2, 0));
    let out = Document::open(&out).unwrap();
    let pages = ops::pages(&out).unwrap();
    for (page, name) in pages.iter().zip(["A", "B"]) {
        let pool = out.resolve(&page.dict[&fyp_core::object::Name::new("Resources")]);
        let pool = pool.unwrap().as_dict().unwrap().clone();
        let entries = out.resolve(&pool[&fyp_core::object::Name::new("XObject")]);
        let entries = entries.unwrap().as_dict().unwrap().clone();
        let names: Vec<String> = entries.keys().map(|k| k.as_str_lossy()).collect();
        assert_eq!(names, [name]);
    }
}

#[test]
fn a_page_taken_twice_keeps_its_resources_twice() {
    let bytes = two_pages(
        "<< /XObject << /A 10 0 R /B 11 0 R >> >>",
        "/A Do",
        "/B Do",
        &[form("", "(KEEP-1) Tj"), form("", "(LEAK-1) Tj")],
    );
    let doc = Document::open(&bytes).unwrap();
    let twice = [Selection::Pages(vec![0, 0])];
    let out = ops::merge_selected(std::slice::from_ref(&doc), &twice).unwrap();
    assert!(has(&out, "KEEP-1") && !has(&out, "LEAK"));
}

/// A form names the shared list as its own: it does not bring it whole.
#[test]
fn a_form_keeps_what_it_draws_of_its_own_list() {
    assert_reduced(&two_pages(
        "<< /XObject << /A 10 0 R /B 11 0 R /C 12 0 R >> >>",
        "/A Do",
        "/C Do",
        &[
            form("/Resources 5 0 R", "/B Do (KEEP-1) Tj"),
            form("", "(KEEP-2) Tj"),
            form("", "(LEAK-1) Tj"),
        ],
    ));
}

/// Without `/Resources`, a form draws with those of what draws it, however
/// far above.
#[test]
fn a_form_without_a_list_draws_with_the_one_above() {
    assert_reduced(&two_pages(
        "<< /XObject << /A 10 0 R /B 11 0 R /C 12 0 R /D 13 0 R >> >>",
        "/A Do",
        "/D Do",
        &[
            form("", "/B Do (KEEP-1) Tj"),
            form(
                "/Resources << /XObject << /Z 13 0 R >> >>",
                "/C Do (KEEP-2) Tj",
            ),
            form("", "(KEEP-3) Tj"),
            form("", "(LEAK-1) Tj"),
        ],
    ));
}

/// The same names in the list of a form and in that of the page are not
/// the same resources.
#[test]
fn a_name_is_looked_for_in_the_list_of_the_content_that_writes_it() {
    assert_reduced(&two_pages(
        "<< /XObject << /A 10 0 R /X 11 0 R >> >>",
        "/A Do",
        "/X Do",
        &[
            form(
                "/Resources << /XObject << /X 12 0 R >> >>",
                "/X Do (KEEP-1) Tj",
            ),
            form("", "(LEAK-1) Tj"),
            form("", "(KEEP-2) Tj"),
        ],
    ));
}

#[test]
fn patterns_glyphs_and_masks_keep_what_they_draw_with() {
    let pool = "<< /Pattern << /P 10 0 R /S 11 0 R >> /Font << /T 12 0 R >> /ExtGState << /G 13 0 R /H 14 0 R >> /XObject << /A 15 0 R /B 16 0 R /C 17 0 R /D 18 0 R /L 19 0 R >> >>";
    let extra = [
        stream("/PatternType 1 /Resources 5 0 R", "/A Do"),
        "<< /PatternType 2 /Shading << /ShadingType 2 >> /ExtGState 14 0 R >>".into(),
        "<< /Type /Font /Subtype /Type3 /CharProcs << /a 20 0 R >> /Resources 5 0 R >>".into(),
        "<< /SMask << /S /Luminosity /G 17 0 R >> >>".into(),
        "<< /SMask << /S /Alpha /G 18 0 R >> /M (KEEP-5) >>".into(),
        form("", "(KEEP-1) Tj"),
        form("", "(KEEP-2) Tj"),
        form("", "(KEEP-3) Tj"),
        form("", "(KEEP-4) Tj"),
        form("", "(LEAK-1) Tj"),
        stream("", "9 0 d0 /B Do"),
    ];
    assert_reduced(&two_pages(
        pool,
        "/P scn /S SCN BT /T 9 Tf ET /G gs",
        "/L Do",
        &extra,
    ));
}

/// Forms, glyphs and masks without `/Resources` draw with the names of the
/// page, through whatever names them.
#[test]
fn what_a_state_a_pattern_or_a_glyph_in_place_draws_with_stays() {
    let pool = "<< /Pattern << /P << /PatternType 2 /Shading << /ShadingType 2 >> /ExtGState << /SMask << /G 10 0 R >> >> >> >> /Font << /T << /Type /Font /Subtype /Type3 /CharProcs << /a 11 0 R >> >> /U << /Type /Font /Subtype /Type3 /CharProcs << /a 12 0 R >> /Resources << /XObject << /V 16 0 R /L 18 0 R >> >> >> >> /ExtGState << /G << /Font [13 0 R 9] >> >> /XObject << /A 14 0 R /B 15 0 R /C 17 0 R /L 18 0 R >> >>";
    let extra = [
        form("", "/A Do"),
        stream("", "9 0 d0 /B Do"),
        stream("", "9 0 d0 /V Do"),
        "<< /Type /Font /Subtype /Type3 /CharProcs << /a 19 0 R >> >>".into(),
        form("", "(KEEP-1) Tj"),
        form("", "(KEEP-2) Tj"),
        form("", "(KEEP-3) Tj"),
        form("", "(KEEP-4) Tj"),
        form("", "(LEAK-1) Tj"),
        stream("", "9 0 d0 /C Do"),
    ];
    assert_reduced(&two_pages(
        pool,
        "/P scn BT /T 9 Tf /U 9 Tf ET /G gs",
        "/L Do",
        &extra,
    ));
}

/// The standard gives a glyph no resources of its own; some files do.
#[test]
fn a_glyph_keeps_what_it_draws_of_its_own_list() {
    // A list that is not that of the page.
    assert_reduced(&two_pages(
        "<< /Font << /T 10 0 R >> /XObject << /L 13 0 R >> >>",
        "BT /T 9 Tf ET",
        "/L Do",
        &[
            "<< /Type /Font /Subtype /Type3 /CharProcs << /a 11 0 R >> >>".into(),
            stream(
                "/Resources << /XObject << /A 12 0 R /N 14 0 R >> >>",
                "9 0 d0 /A Do",
            ),
            form("", "(KEEP-1) Tj"),
            form("", "(LEAK-1) Tj"),
            form("/Resources 5 0 R", "(LEAK-2) Tj /L Do"),
        ],
    ));
    assert_reduced(&two_pages(
        "<< /Font << /T 10 0 R >> /XObject << /A 12 0 R /L 13 0 R >> >>",
        "BT /T 9 Tf ET",
        "/L Do",
        &[
            "<< /Type /Font /Subtype /Type3 /CharProcs << /a 11 0 R >> >>".into(),
            stream("/Resources 5 0 R", "9 0 d0 /A Do"),
            form("", "(KEEP-1) Tj"),
            form("", "(LEAK-1) Tj"),
        ],
    ));
}

/// A form that cannot be read and whose own list may lack what it draws:
/// that of the page stays too, and it is said.
#[test]
fn an_unreadable_form_with_an_incomplete_list_keeps_the_one_above() {
    let contents = [
        ("/Filter /LZWDecode", "/K Do"),
        ("", "BI /W 9 /H 1 ID ab EI \u{1}\u{2}x EI /K Do"),
    ];
    let own = [
        "",
        "/Resources << >>",
        "/Resources << /ProcSet [/PDF] >>",
        "/Resources 13 0 R",
        "/Resources << /XObject << /O 11 0 R >> >>",
    ];
    let pool = "<< /XObject << /K 10 0 R /L 11 0 R /F 12 0 R >> /ExtGState << /G << /SMask << /G 12 0 R >> >> >> >>";
    for (filter, content) in contents {
        for own in own {
            let extra = [
                form("", "(KEEP-1) Tj"),
                form("", "(LEAK-1) Tj"),
                form(&format!("{own} {filter}"), content),
                "<< >>".into(),
            ];
            assert_all_kept(&two_pages(pool, "/F Do", "/L Do", &extra));
            assert_all_kept(&two_pages(pool, "/G gs", "/L Do", &extra));
            let stamp = "<< /Type /Annot /Subtype /Stamp /Rect [0 0 9 9] /AP << /N 12 0 R >> >>";
            assert_all_kept(&with_annotation("", stamp, pool, &extra));
        }
    }
}

/// Readers do not agree on where a form inside a form finds what its own
/// list lacks: in that of the first form, or in that of the page. Both stay.
#[test]
fn a_name_missing_from_a_nested_form_stays_in_every_list_above() {
    let pool = "<< /XObject << /F 10 0 R /K 12 0 R /L 13 0 R >> /ColorSpace << /S [/CalGray << /M (KEEP-3) >>] /T [/CalGray << /M (LEAK-3) >>] >> >>";
    let image = stream("/Subtype /Image /Width 1 /Height 1 /ColorSpace /S", "x");
    for own in [
        "",
        "/Resources << >>",
        "/Resources << /XObject << /L 13 0 R >> >>",
    ] {
        for draws in ["/G Do", "/M gs"] {
            let extra = [
                form(
                    "/Resources << /XObject << /G 11 0 R /K 14 0 R /I 15 0 R /L 13 0 R >> /ColorSpace << /S [/CalGray << /M (KEEP-4) >>] >> /ExtGState << /M << /SMask << /G 11 0 R >> >> >> >>",
                    &format!("{draws} /I Do"),
                ),
                form(own, "/K Do"),
                form("", "(KEEP-1) Tj"),
                form("", "(LEAK-1) Tj"),
                form("", "(KEEP-2) Tj"),
                image.clone(),
            ];
            assert_reduced(&two_pages(pool, "/F Do", "/L Do", &extra));
        }
    }
}

/// A form without `/Resources` drawn by two kept pages, each with its own
/// list, met before or after what it draws was looked for.
#[test]
fn a_form_two_pages_draw_finds_its_names_in_the_list_of_each() {
    let page = |n: usize| {
        format!(
            "<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Resources << /XObject << /F 7 0 R /K {} 0 R /L 10 0 R >> >> >>",
            7 + n
        )
    };
    let bytes = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 9 9] >>".into(),
        page(1),
        page(2),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        stream("", "/F Do"),
        form("", "/K Do"),
        form("", "(KEEP-1) Tj"),
        form("", "(KEEP-2) Tj"),
        form("", "(LEAK-1) Tj"),
    ]);
    let doc = Document::open(&bytes).unwrap();
    let (out, left) = ops::delete_pages_reporting(&doc, &[2]).unwrap();
    assert_eq!(markers(&out, "KEEP"), ["KEEP-1", "KEEP-2"]);
    assert_eq!((left.resources, left.unread.len()), (1, 0));
    assert!(!has(&out, "LEAK"));
}

/// Readers look above for a category a list does not have, and not for a
/// name: taking the category away would make a drawing appear.
#[test]
fn a_category_that_loses_all_its_entries_stays_empty() {
    let bytes = two_pages(
        "<< /XObject << /F 10 0 R /K 11 0 R >> >>",
        "/F Do",
        "",
        &[
            form("/Resources << /XObject << /Z 12 0 R >> >>", "/K Do"),
            form("", "(KEEP-1) Tj"),
            form("", "(LEAK-1) Tj"),
        ],
    );
    assert_reduced(&bytes);
    let (out, _) = first_page(&bytes);
    assert!(
        has(&out, "/Resources << /XObject << >> >>") || has(&out, "/Resources <</XObject <<>>>>"),
        "{}",
        String::from_utf8_lossy(&out)
    );
}

/// Nothing forbids to call a resource `/Resources` or `/DR`: it is not the
/// list of what draws, although it has a `/ColorSpace`, a `/Font` or a
/// `/Shading`.
#[test]
fn a_resource_named_like_a_list_stays() {
    for (kind, resource, draws) in [
        (
            "Shading",
            "<< /ShadingType 2 /ColorSpace /DeviceRGB /M (KEEP-1) >>",
            "sh",
        ),
        (
            "Pattern",
            "<< /PatternType 2 /Shading << /ShadingType 2 /ColorSpace /DeviceRGB >> /ExtGState << /CA 1 >> /M (KEEP-1) >>",
            "scn",
        ),
        ("ExtGState", "<< /Font [11 0 R 9] /M (KEEP-1) >>", "gs"),
    ] {
        for name in ["DR", "Resources"] {
            for (written, own) in [("10 0 R", true), (resource, false)] {
                for in_place in [true, false] {
                    let entries = format!("<< /{name} {written} /L << /M (LEAK-1) >> >>");
                    let (entries, listed) = if in_place {
                        ("null".to_string(), entries)
                    } else {
                        (entries, "12 0 R".into())
                    };
                    let extra = [
                        if own { resource } else { "null" }.to_string(),
                        "<< /Type /Font /Subtype /Type1 >>".into(),
                        entries,
                    ];
                    let pool = format!("<< /{kind} {listed} >>");
                    let content = format!("/{name} {draws}");
                    assert_reduced(&two_pages(&pool, &content, "", &extra));
                }
            }
        }
    }
}

/// Colour spaces a content does not write: those that replace the device
/// ones (ISO 32000-2, 8.6.5.6), the base of another, the one an image names.
#[test]
fn colour_spaces_used_without_being_written_stay() {
    let pool = "<< /ColorSpace << /DefaultRGB [/CalRGB << /M (KEEP-1) >>] /Ix [/Indexed /Base 1 <00>] /Base [/CalGray << /M (KEEP-2) >>] /OfImage [/CalGray << /M (KEEP-3) >>] /OfShading [/CalGray << /M (KEEP-4) >>] /OfPage [/CalGray << /M (KEEP-5) >>] /OfForm [/CalGray << /M (KEEP-6) >>] /OfOther [/CalGray << /M (KEEP-7) >>] /No [/CalGray << /M (LEAK-1) >>] >> /XObject << /I 10 0 R /J 11 0 R /F 12 0 R >> /Shading << /S << /ShadingType 2 /ColorSpace /OfShading >> >> >>";
    let extra = [
        stream(
            "/Subtype /Image /Width 1 /Height 1 /ColorSpace /OfImage",
            "x",
        ),
        // Any value may be a reference (ISO 32000-2, 7.3.10).
        stream(
            "/Subtype 13 0 R /Width 1 /Height 1 /ColorSpace /OfOther",
            "x",
        ),
        form("/Group << /S /Transparency /CS /OfForm >>", ""),
        "/Image".into(),
    ];
    let bytes = two_pages(pool, "/Ix cs /I Do /J Do /F Do /S sh", "/No cs", &extra);
    let text = String::from_utf8(bytes).unwrap();
    let grouped = text.replacen(
        "/Contents 6 0 R >>",
        "/Contents 6 0 R /Group << /S /Transparency /CS /OfPage >> >>",
        1,
    );
    assert_reduced(&sound(grouped));
}

/// A file of one page whose annotation is `annotation`, and another page.
fn with_annotation(form: &str, annotation: &str, pool: &str, extra: &[String]) -> Vec<u8> {
    let mut objects = vec![
        format!("<< /Type /Catalog /Pages 2 0 R {form} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 9 9] /Resources 5 0 R >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        pool.into(),
        annotation.into(),
        "null".into(),
        "null".into(),
        "null".into(),
    ];
    objects.extend_from_slice(extra);
    build(&objects)
}

#[test]
fn the_look_of_an_annotation_keeps_what_it_draws_with() {
    let pool = "<< /XObject << /A 10 0 R /B 11 0 R /C 12 0 R /D 13 0 R >> >>";
    let extra = [
        form("", "(KEEP-1) Tj"),
        form("", "(KEEP-2) Tj"),
        form("", "(KEEP-3) Tj"),
        form("", "(LEAK-1) Tj"),
        form("/Resources 5 0 R", "/A Do"),
        form("", "/B Do"),
        form("/Resources 5 0 R", "/C Do"),
    ];
    let annotation = "<< /Type /Annot /Subtype /Stamp /Rect [0 0 9 9] /AP << /N 14 0 R /D << /On 15 0 R /Off null >> >> /MK << /I 16 0 R >> >>";
    assert_reduced(&with_annotation("", annotation, pool, &extra));
    let redact = "<< /Type /Annot /Subtype /Redact /Rect [0 0 9 9] /RO 14 0 R /AP << /N 15 0 R >> /MK << /RI 16 0 R >> >>";
    assert_reduced(&with_annotation("", redact, pool, &extra));
}

/// Drawings that no kept page shows: a note that only a reply names, the
/// data of a program, the resources an image should not have. They do not
/// bring the shared list back; what else has an entry of the same name is
/// left alone.
#[test]
fn what_no_page_draws_does_not_bring_the_shared_list_back() {
    let pool = "<< /XObject << /A 10 0 R /L 11 0 R /I 12 0 R >> >>";
    let extra = [
        form("", "(KEEP-1) Tj"),
        form("", "(LEAK-1) Tj"),
        stream("/Subtype /Image /Width 1 /Height 1 /Resources 5 0 R", "x"),
        "<< /Type /Annot /Subtype /Text /Rect [0 0 9 9] /AP << /N 14 0 R >> >>".into(),
        form("/Resources 5 0 R", "/L Do"),
        // The name tree of a 3D stream (ISO 32000-2, 13.6.3).
        stream("/Type /3D /Resources << /Names [(KEEP-2) 10 0 R] >>", ""),
    ];
    for reached in [
        "/IRT 13 0 R",
        "/Popup 13 0 R",
        "/PieceInfo << /App << /Private 14 0 R >> >>",
        "/PieceInfo << /App << /Private [<< /Resources 5 0 R >>] >> >>",
    ] {
        let note = format!(
            "<< /Type /Annot /Subtype /Stamp /Rect [0 0 9 9] /AP << /N 16 0 R >> /3DD 15 0 R {reached} >>"
        );
        let mut extra = extra.to_vec();
        extra.push(form("/Resources 5 0 R", "/A Do /I Do"));
        assert_reduced(&with_annotation("", &note, pool, &extra));
    }
}

/// `/DR` may be the very list the pages share. It keeps what `/DA` and the
/// looks of the fields name.
#[test]
fn the_resources_of_the_form_do_not_bring_the_shared_list_back() {
    let pool = "<< /Font << /Helv 10 0 R /Old 11 0 R /Up 12 0 R >> /XObject << /X 13 0 R >> /Encoding << /E (KEEP-4) >> >>";
    let extra = [
        "<< /Type /Font /M (KEEP-1) >>".to_string(),
        "<< /Type /Font /M (LEAK-1) >>".into(),
        "<< /Type /Font /M (KEEP-2) >>".into(),
        form("", "(LEAK-2) Tj"),
        "<< /T (parent) /FT /Tx /DA (/Up 9 Tf) /Kids [6 0 R] >>".into(),
    ];
    let widget = "<< /Type /Annot /Subtype /Widget /T (KEEP-3) /Parent 14 0 R /Rect [0 0 9 9] >>";
    let form = "/AcroForm << /Fields [14 0 R] /DA (/Helv 0 Tf 0 g) /DR 5 0 R >>";
    assert_reduced(&with_annotation(form, widget, pool, &extra));
}

/// Old programs write a `/DR` in the widgets and the fields too. Each keeps
/// what its `/DA` and its looks name.
#[test]
fn the_resources_of_a_field_or_a_widget_do_not_bring_the_shared_list_back() {
    let pool = "<< /Font << /Helv 10 0 R /Old 11 0 R >> /XObject << /X 12 0 R /Y 13 0 R >> >>";
    let extra = |parent: &str| {
        [
            "<< /Type /Font /M (KEEP-1) >>".to_string(),
            "<< /Type /Font /M (LEAK-1) >>".into(),
            form("", "(KEEP-2) Tj"),
            form("", "(LEAK-2) Tj"),
            form("", "/X Do"),
            format!("<< /T (parent) /FT /Tx {parent} /Kids [6 0 R] >>"),
        ]
    };
    let da = "/DA (/Helv 9 Tf)";
    let look = "/AP << /N 14 0 R >>";
    let acro = "/AcroForm << /Fields [15 0 R] >>";
    for (form, widget, parent) in [
        (acro, format!("/DR 5 0 R {da} {look}"), String::new()),
        ("", format!("/DR 5 0 R {da} {look}"), String::new()),
        (acro, format!("{da} {look}"), "/DR 5 0 R".into()),
        (acro, String::new(), format!("/DR 5 0 R {da} {look}")),
        // Written in place in `/Annots`.
        (
            "",
            format!("/DR 5 0 R {da} {look} /InPlace true"),
            String::new(),
        ),
        // The list of the form alone has what the look draws.
        (
            "/AcroForm << /Fields [15 0 R] /DR 5 0 R >>",
            format!("{da} {look}"),
            String::new(),
        ),
        // Nonsense: the form as a field.
        (
            "/AcroForm 15 0 R",
            format!("{da} {look}"),
            "/DR 5 0 R /Parent 15 0 R".into(),
        ),
    ] {
        let widget = format!(
            "<< /Type /Annot /Subtype /Widget /T (w) /Parent 15 0 R /Rect [0 0 9 9] {widget} >>"
        );
        let bytes = with_annotation(form, &widget, pool, &extra(&parent));
        // The pages list nothing: what stays, a `/DR` keeps.
        let mut text = String::from_utf8(bytes).unwrap();
        text = text.replacen(
            "/MediaBox [0 0 9 9] /Resources 5 0 R",
            "/MediaBox [0 0 9 9]",
            1,
        );
        if widget.contains("/InPlace") {
            text = text.replacen("/Annots [6 0 R]", &format!("/Annots [{widget}]"), 1);
        }
        assert_reduced(&sound(text));
    }
}

/// The `/DR` of a field that stays whole brings what the other pages draw:
/// it is said, although the page itself was read; for that of the form,
/// which belongs to no page, every page is named.
#[test]
fn the_list_of_a_field_that_stays_whole_is_said() {
    let pool = "<< /Font << /Helv 10 0 R >> /XObject << /X 11 0 R >> >>";
    let extra = |parent: &str| {
        [
            "<< /Type /Font /M (KEEP-1) >>".to_string(),
            form("", "(LEAK-1) Tj"),
            form("", "BI /W 9 /H 1 ID ab EI \u{1}\u{2}x EI /Helv 9 Tf"),
            form(
                "/Resources << /Font << /Helv 10 0 R >> /XObject << /X 11 0 R >> >>",
                "/Helv 9 Tf (never closed",
            ),
            format!("<< /T (parent) /FT /Tx {parent} /Kids [6 0 R] >>"),
        ]
    };
    let broken = "/DA (/Helv 9 Tf \\()";
    for (form, widget, parent) in [
        ("", format!("/DR 5 0 R {broken}"), ""),
        ("", "/DR 5 0 R /AP << /N 12 0 R >>".into(), ""),
        ("", "/AP << /N 12 0 R >>".into(), "/DR 5 0 R"),
        // The look alone stays whole.
        ("", "/AP << /N 13 0 R >>".into(), ""),
        (
            "/AcroForm << /Fields [14 0 R] /DR 5 0 R /DA (/Helv 9 Tf \\() >>",
            String::new(),
            "",
        ),
    ] {
        let widget = format!(
            "<< /Type /Annot /Subtype /Widget /T (w) /Parent 14 0 R /Rect [0 0 9 9] {widget} >>"
        );
        let bytes = with_annotation(form, &widget, pool, &extra(parent));
        let text = String::from_utf8(bytes).unwrap().replacen(
            "/MediaBox [0 0 9 9] /Resources 5 0 R",
            "/MediaBox [0 0 9 9] /Resources << >>",
            1,
        );
        assert_all_kept(&sound(text));
    }
}

/// In doubt, everything stays, and it is said.
#[test]
fn a_content_that_cannot_be_read_to_its_end_keeps_everything() {
    for content in [
        "/K Do (never closed",
        "/K Do <41",
        "/K Do [ 1 2",
        "/K Do [ 1 2 cm",
        "/K Do )",
        "/K Do BI /W 9 /H 9 ID never ended",
        "/K Do BI /W 9 /H 9",
        // Which `EI` ends the image is not clear.
        "/K Do BI /W 9 /H 1 ID ab EI \u{1}\u{2} EI Q",
        "/K Do BI /W 9 /H 1 ID ab EI \u{1}\u{2} Q",
        // The second end is hidden from who stops at the first.
        "/K Do BI /W 9 /H 1 ID ab EI %cc EI /L Do",
        "/K Do BI /W 9 /H 1 ID ab EI (cc EI /L Do) Tj",
        "/K Do EI",
        "/K Do BI /W 9 /F /A85 ID abc EI",
    ] {
        assert_all_kept(&two_pages(
            "<< /XObject << /K 10 0 R /L 11 0 R >> >>",
            content,
            "/L Do",
            &[form("", "(KEEP-1) Tj"), form("", "(LEAK-1) Tj")],
        ));
    }
}

#[test]
fn a_stream_that_cannot_be_decoded_keeps_everything() {
    let whole = two_pages(
        "<< /XObject << /K 10 0 R /L 11 0 R >> >>",
        "",
        "",
        &[form("", "(KEEP-1) Tj"), form("", "(LEAK-1) Tj")],
    );
    let text = String::from_utf8(whole).unwrap();
    // The content of page 1 becomes the array 8 0 R, with a part that is
    // not there; or a stream no filter of the kernel reads.
    let objects = |contents: &str, eight: &str| {
        let body = |n: usize| {
            let start = text.find(&format!("\n{n} 0 obj\n")).unwrap();
            let start = start + format!("\n{n} 0 obj\n").len();
            let end = start + text[start..].find("\nendobj").unwrap();
            text[start..end].to_string()
        };
        let mut all: Vec<String> = (1..=11).map(body).collect();
        all[2] = format!("<< /Type /Page /Parent 2 0 R /Contents {contents} >>");
        all[5] = stream("", "/K Do ");
        all[7] = eight.into();
        build(&all)
    };
    assert_all_kept(&objects("[6 0 R 99 0 R]", "null"));
    assert_all_kept(&objects("[6 0 R null]", "null"));
    assert_all_kept(&objects("8 0 R", "null"));
    assert_all_kept(&objects("8 0 R", &stream("/Filter /LZWDecode", "/K Do")));
    assert_all_kept(&objects("8 0 R", &stream("/Filter /AHx", "2F4B20446F")));
    let sound = objects("8 0 R", &stream("/Filter /AHx", "2F4B20446F>"));
    assert_reduced(&sound);
}

/// Compressed, whole or cut: a part is never taken for the whole.
#[test]
fn a_compressed_content_is_read_and_a_cut_one_keeps_everything() {
    use std::io::Write as _;
    let filler = (0..4000).map(|i| format!("{i} {} m\n", i * 7919 % 10007));
    let content = format!("/K Do\n{}/M Do\n", filler.collect::<String>());
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(content.as_bytes()).unwrap();
    let packed = encoder.finish().unwrap();
    let hex = |data: &[u8]| data.iter().map(|b| format!("{b:02x}")).collect::<String>() + ">";
    let file = |data: &[u8]| {
        let mut extra = vec![
            form("", "(KEEP-1) Tj"),
            form("", "(KEEP-2) Tj"),
            form("", "(LEAK-1) Tj"),
        ];
        extra.push(stream("/Filter [/AHx /Fl]", &hex(data)));
        let pool = "<< /XObject << /K 10 0 R /M 11 0 R /L 12 0 R >> >>";
        // The content of page 1 is a form that is a compressed stream.
        let bytes = two_pages(pool, "", "/L Do", &extra);
        let text = String::from_utf8(bytes).unwrap();
        text.replacen("/Contents 6 0 R", "/Contents 13 0 R", 1)
            .into_bytes()
    };
    // One digit more: the offsets after object 3 move.
    let rebuilt = |data: &[u8]| {
        let bytes = file(data);
        let doc = Document::open(&bytes).unwrap();
        ops::rotate(&doc, &[], 0).unwrap()
    };
    assert_reduced(&rebuilt(&packed));
    // The checksum alone is missing: nothing is lost.
    assert_reduced(&rebuilt(&packed[..packed.len() - 4]));
    assert_all_kept(&rebuilt(&packed[..packed.len() / 2]));
}

/// A name cut between two streams of a page: some readers join it, some do
/// not. What either would draw stays.
#[test]
fn a_token_cut_between_two_streams_is_read_both_ways() {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 9 9] /Resources 5 0 R >>"
            .into(),
        "<< /Type /Page /Parent 2 0 R /Contents [6 0 R 7 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /XObject << /Im << /M (KEEP-1) >> /Im1 << /M (KEEP-2) >> /Im2 << /M (LEAK-1) >> >> >>"
            .into(),
        stream("", "q /Im"),
        stream("", "1 Do Q"),
    ];
    assert_reduced(&build(&objects));
    // A string cut in two is one string.
    objects[5] = stream("", "/Im Do /Im1 Do (cut ");
    objects[6] = stream("", "/Im2 Do) Tj");
    assert_reduced(&build(&objects));
}

#[test]
fn forms_that_draw_one_another_are_read_once() {
    assert_reduced(&two_pages(
        "<< /XObject << /A 10 0 R /B 11 0 R /C 12 0 R >> >>",
        "/A Do",
        "/C Do",
        &[
            form("/Resources 5 0 R", "/A Do /B Do (KEEP-1) Tj"),
            form("", "/A Do /B Do (KEEP-2) Tj"),
            form("", "(LEAK-1) Tj"),
        ],
    ));
}

/// Fifty thousand forms, each drawn by the one before.
#[test]
fn a_chain_of_forms_as_long_as_the_file_is_read_without_recursion() {
    const LONG: usize = 50_000;
    let mut extra: Vec<String> = (0..LONG)
        .map(|i| {
            let next = 12 + i;
            form(
                &format!("/Resources << /XObject << /N {next} 0 R /L 10 0 R >> >>"),
                "/N Do",
            )
        })
        .collect();
    extra.insert(0, form("", "(LEAK-1) Tj"));
    extra.push(form("", "(KEEP-1) Tj"));
    let left = assert_reduced(&two_pages(
        "<< /XObject << /N 11 0 R /L 10 0 R >> >>",
        "/N Do",
        "/L Do",
        &extra,
    ));
    assert_eq!(left.resources, 1);
}

/// Past a limit of the document, nothing is reduced and nothing fails: for
/// the page whose content is too long, or for all when the names kept in
/// memory pass what the operation may take.
#[test]
fn a_content_past_the_limits_keeps_everything() {
    use std::io::Write as _;
    let limits = DecodeLimits {
        max_output: 32 << 20,
        max_retained: 1 << 20,
    };
    let forms = [form("", "(KEEP-1) Tj"), form("", "(LEAK-1) Tj")];
    let file = |content: &str| {
        let mut packed =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        packed.write_all(content.as_bytes()).unwrap();
        let packed = packed.finish().unwrap();
        let hex: String = packed.iter().map(|b| format!("{b:02x}")).collect();
        // Page 1 draws a form that cannot be read; so does page 2.
        let mut extra = forms.to_vec();
        extra.push(stream(
            "/Subtype /Form /Filter [/AHx /Fl]",
            &format!("{hex}>"),
        ));
        two_pages(
            "<< /XObject << /K 10 0 R /L 11 0 R /Z 12 0 R >> >>",
            "/K Do /Z Do",
            "/L Do",
            &extra,
        )
    };
    let extract = |content: &str| {
        let bytes = file(content);
        let doc = Document::open_with_limits(&bytes, limits).unwrap();
        ops::extract_pages_reporting(&doc, &[0]).unwrap()
    };
    let (out, left) = extract("0 0 m ");
    assert!(has(&out, "KEEP-1") && !has(&out, "LEAK-1"));
    assert_eq!(left.unread, []);
    let too_long = "0 0 m ".repeat(6 << 20);
    let long_names: String = (0..60_000)
        .map(|i| format!("/{}{i} gs ", "x".repeat(400)))
        .collect();
    assert!(long_names.len() < limits.max_output);
    for content in [too_long, long_names] {
        let (out, left) = extract(&content);
        assert!(has(&out, "KEEP-1") && has(&out, "LEAK-1"));
        assert_eq!((left.resources, left.unread), (0, vec![(0, 0)]));
    }
}

/// The same when the page itself lists nothing: the list of a field stays
/// whole, and it is said.
#[test]
fn a_limit_met_on_a_page_without_a_list_is_said() {
    let limits = DecodeLimits {
        max_output: 32 << 20,
        max_retained: 1 << 20,
    };
    let names: String = (0..30_000).map(|i| format!("/{i} gs ")).collect();
    let widget = "<< /Type /Annot /Subtype /Widget /FT /Tx /T (w) /Rect [0 0 9 9] /DR 5 0 R /AP << /N 11 0 R >> >>";
    let pool = "<< /XObject << /L 10 0 R >> >>";
    let extra = [form("", "(LEAK-1) Tj"), form("", &names)];
    let text = String::from_utf8(with_annotation("", widget, pool, &extra)).unwrap();
    let bytes = sound(text.replacen(
        "/MediaBox [0 0 9 9] /Resources 5 0 R",
        "/MediaBox [0 0 9 9] /Resources << >>",
        1,
    ));
    let doc = Document::open_with_limits(&bytes, limits).unwrap();
    let (out, left) = ops::extract_pages_reporting(&doc, &[0]).unwrap();
    assert!(has(&out, "LEAK-1"));
    assert_eq!(left.unread, [(0, 0)]);
}

/// Every page of a long document names its own image in one list common to
/// all, as a scanner writes it: the cost follows the pages, not the pages
/// times the images.
#[test]
fn a_long_scan_is_cut_in_the_time_its_size_calls_for() {
    const PAGES: usize = 4000;
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {PAGES} /MediaBox [0 0 9 9] /Resources 3 0 R >>",
            (0..PAGES)
                .map(|i| format!("{} 0 R ", 4 + i))
                .collect::<String>()
        ),
        format!(
            "<< /XObject << {} >> >>",
            (0..PAGES)
                .map(|i| format!("/I{i} {} 0 R ", 4 + 2 * PAGES + i))
                .collect::<String>()
        ),
    ];
    objects.extend((0..PAGES).map(|i| {
        format!(
            "<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>",
            4 + PAGES + i
        )
    }));
    objects.extend((0..PAGES).map(|i| stream("", &format!("/I{i} Do"))));
    objects.extend(
        (0..PAGES).map(|i| stream("/Subtype /Image /Width 1 /Height 1", &format!("SCAN-{i}-"))),
    );
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let (out, left) = ops::delete_pages_reporting(&doc, &[0]).unwrap();
    assert_eq!((left.resources, left.unread.len()), (1, 0));
    assert!(!has(&out, "SCAN-0-") && has(&out, "SCAN-1-") && has(&out, "SCAN-3999-"));
}

/// A form that uses many names, drawn by every page: what it found in its
/// own list is not gone through again for each page.
#[test]
fn a_form_drawn_by_many_pages_costs_its_size() {
    const PAGES: usize = 20_000;
    const NAMES: usize = 50_000;
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {PAGES} /MediaBox [0 0 9 9] /Resources << /XObject << /F 5 0 R /L 6 0 R >> >> >>",
            (0..PAGES)
                .map(|i| format!("{} 0 R ", 7 + i))
                .collect::<String>()
        ),
        format!(
            "<< /ExtGState << {} >> >>",
            (0..NAMES).map(|i| format!("/{i} 1 ")).collect::<String>()
        ),
        stream("", "/F Do"),
        form(
            "/Resources 3 0 R",
            &(0..NAMES).map(|i| format!("/{i} gs ")).collect::<String>(),
        ),
        form("", "(LEAK-1) Tj"),
    ];
    objects
        .extend((0..PAGES).map(|_| "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_string()));
    let bytes = build(&objects);
    let doc = Document::open(&bytes).unwrap();
    let started = std::time::Instant::now();
    let (out, left) = ops::delete_pages_reporting(&doc, &[0]).unwrap();
    // A thousand million steps otherwise: minutes in a debug build.
    assert!(started.elapsed().as_secs() < 60);
    assert_eq!((left.resources, left.unread.len()), (1, 0));
    assert!(!has(&out, "LEAK-1"));
}

/// A copy that keeps every page carries every resource, used or not.
#[test]
fn a_whole_copy_keeps_the_shared_list() {
    let bytes = two_pages(
        "<< /XObject << /K 10 0 R /L 11 0 R >> >>",
        "/K Do",
        "",
        &[form("", "(KEEP-1) Tj"), form("", "(LEAK-1) Tj")],
    );
    let doc = Document::open(&bytes).unwrap();
    let (out, left) = ops::extract_pages_reporting(&doc, &[1, 0]).unwrap();
    assert!(has(&out, "KEEP-1") && has(&out, "LEAK-1"));
    assert!(left.is_empty());
}
