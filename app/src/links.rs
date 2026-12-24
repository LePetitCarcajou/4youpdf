//! Bookmarks and links of the open document, as the window shows them
//! (session v0.6.0-B): the outline as a flat list with levels, the links of
//! one page as areas of the page shown, and the one way out of the window
//! to the web, [`open_web_address`].
//!
//! What comes from the file is never trusted: titles lose their control
//! and direction characters, web addresses are checked again here before
//! the system is asked to open them, and only `http`, `https` and `mailto`
//! ever are (ISO 32000-2, 12.6.4.8; ADR 0006).

use fyp_core::document::Document;
use fyp_core::navigation::{self, Link, OutlineItem, Rect, Target};
use fyp_core::object::{Dict, Name, Object};
use fyp_core::ops;
use serde::Serialize;

use crate::AppError;

/// Characters of a title shown at most; a longer one ends with `…`.
pub const MAX_TITLE_CHARS: usize = 300;

/// Longest web address the window opens, in bytes: far beyond any real one
/// (browsers stop near 2 MB, most sites near 8 KB), short enough that what
/// the banner shows can be read.
pub const MAX_ADDRESS_BYTES: usize = 8 * 1024;

/// Where a bookmark or a link leads, for the interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Destination {
    /// A page of the document, 0-based, as the document holds it: the
    /// interface finds its place in the order on screen.
    Page { page: usize },
    /// A web address, `http`, `https` or `mailto`, visible ASCII only.
    Web { address: String },
    /// Not followed, and why, in French.
    Unsupported { reason: String },
}

/// One bookmark.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Bookmark {
    pub title: String,
    /// 0 for a bookmark at the top, 1 for its children...
    pub level: usize,
    pub destination: Destination,
}

/// One link of a page: its area as fractions of the page as shown (its
/// visible box, `/Rotate` applied), from the top left, and where it leads.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageLink {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub destination: Destination,
}

/// The bookmarks of `bytes`, in reading order.
pub fn bookmarks(bytes: &[u8], password: &str) -> Result<Vec<Bookmark>, AppError> {
    let doc = Document::open_with_password(bytes, password.as_bytes())?;
    Ok(navigation::outline(&doc)?
        .into_iter()
        .map(
            |OutlineItem {
                 title,
                 level,
                 target,
             }| Bookmark {
                title: shown_title(&title),
                level,
                destination: destination(target),
            },
        )
        .collect())
}

/// The links of page `page` (0-based, as the document holds it) of
/// `bytes`, the topmost last, as the file lists them (12.5.2: later
/// annotations are drawn over earlier ones). A link whose area falls
/// entirely outside the page is left out: nobody can click it.
pub fn page_links(bytes: &[u8], password: &str, page: usize) -> Result<Vec<PageLink>, AppError> {
    let doc = Document::open_with_password(bytes, password.as_bytes())?;
    let pages = ops::pages(&doc)?;
    let dict = pages
        .get(page)
        .map(|p| &p.dict)
        .ok_or_else(|| AppError::other(format!("la page {} n'existe pas", page + 1)))?;
    let shown = visible_box(&doc, dict);
    let rotate = rotation(&doc, dict);
    Ok(navigation::links(&doc, page)?
        .into_iter()
        .filter_map(|Link { rect, target }| {
            let area = on_page(&rect, &shown, rotate)?;
            Some(PageLink {
                left: area.left,
                top: area.top,
                width: area.right - area.left,
                height: area.bottom - area.top,
                destination: destination(target),
            })
        })
        .collect())
}

/// An area from the top left of a page, as fractions of it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

/// `rect`, in default user space, as fractions of the page shown: its
/// `visible` box turned clockwise by `rotate` (7.7.3.3), clipped to it.
/// `None` when nothing of it is on the page.
fn on_page(rect: &Rect, visible: &Rect, rotate: i32) -> Option<Area> {
    let width = visible.right - visible.left;
    let height = visible.top - visible.bottom;
    if !(width > 0.0 && height > 0.0) {
        return None;
    }
    // Unturned, from the top left: u to the right, v down.
    let u = |x: f64| ((x - visible.left) / width).clamp(0.0, 1.0);
    let v = |y: f64| ((visible.top - y) / height).clamp(0.0, 1.0);
    let (u0, u1) = (u(rect.left), u(rect.right));
    let (v0, v1) = (v(rect.top), v(rect.bottom));
    if !(u1 > u0 && v1 > v0) {
        return None;
    }
    // A point (u, v) of the page turned clockwise by a quarter lands at
    // (1 - v, u): the top left corner goes to the top right.
    let area = match rotate.rem_euclid(360) {
        90 => Area {
            left: 1.0 - v1,
            top: u0,
            right: 1.0 - v0,
            bottom: u1,
        },
        180 => Area {
            left: 1.0 - u1,
            top: 1.0 - v1,
            right: 1.0 - u0,
            bottom: 1.0 - v0,
        },
        270 => Area {
            left: v0,
            top: 1.0 - u1,
            right: v1,
            bottom: 1.0 - u0,
        },
        _ => Area {
            left: u0,
            top: v0,
            right: u1,
            bottom: v1,
        },
    };
    Some(area)
}

/// The box a page is shown with, as PDFium draws it: its `/CropBox` within
/// its `/MediaBox`, or the `/MediaBox` (14.11.2); Letter when neither can
/// be read.
fn visible_box(doc: &Document<'_>, page: &Dict) -> Rect {
    let letter = Rect {
        left: 0.0,
        bottom: 0.0,
        right: 612.0,
        top: 792.0,
    };
    let media = rectangle(doc, page, "MediaBox").unwrap_or(letter);
    match rectangle(doc, page, "CropBox") {
        Some(crop) => {
            let clipped = Rect {
                left: crop.left.max(media.left),
                bottom: crop.bottom.max(media.bottom),
                right: crop.right.min(media.right),
                top: crop.top.min(media.top),
            };
            if clipped.right > clipped.left && clipped.top > clipped.bottom {
                clipped
            } else {
                media
            }
        }
        None => media,
    }
}

/// The rectangle at `key` of `page`, normalised (7.9.5); `None` unless four
/// finite numbers with an area.
fn rectangle(doc: &Document<'_>, page: &Dict, key: &str) -> Option<Rect> {
    let Ok(Object::Array(items)) = doc.resolve(page.get(&Name::new(key))?) else {
        return None;
    };
    let numbers: Vec<f64> = items
        .iter()
        .filter_map(|item| match doc.resolve(item) {
            Ok(Object::Integer(i)) => Some(i as f64),
            Ok(Object::Real(f)) => Some(f),
            _ => None,
        })
        .filter(|n| n.is_finite())
        .collect();
    let [x0, y0, x1, y1] = numbers[..] else {
        return None;
    };
    let rect = Rect {
        left: x0.min(x1),
        bottom: y0.min(y1),
        right: x0.max(x1),
        top: y0.max(y1),
    };
    (rect.right > rect.left && rect.top > rect.bottom).then_some(rect)
}

/// `/Rotate` of `page`, a multiple of 90 in `0..360`, read as PDFium reads
/// it, since the links lie over the image it draws: a real is truncated,
/// then counted in whole quarter turns, so that `-45` is no turn and
/// `-135` three (ISO 32000-2, 7.7.3.3, asks a multiple of 90 and says
/// nothing of the others).
fn rotation(doc: &Document<'_>, page: &Dict) -> i32 {
    match page.get(&Name::new("Rotate")).map(|r| doc.resolve(r)) {
        Some(Ok(Object::Integer(i))) => quarter_turns(i),
        // `as` truncates toward zero and saturates; NaN gives 0.
        #[allow(clippy::cast_possible_truncation)]
        Some(Ok(Object::Real(r))) => quarter_turns(r as i64),
        _ => 0,
    }
}

/// `degrees` as PDFium turns a page: whole quarters, toward zero, modulo
/// four (`CPDF_Page::GetPageRotation`).
fn quarter_turns(degrees: i64) -> i32 {
    let quarters = (degrees / 90).rem_euclid(4);
    i32::try_from(quarters).unwrap_or(0) * 90
}

fn destination(target: Target) -> Destination {
    match target {
        Target::Page { index, .. } => Destination::Page { page: index },
        Target::Uri(address) => match web_address(&address) {
            Ok(()) => Destination::Web { address },
            Err(reason) => Destination::Unsupported { reason },
        },
        Target::Unsupported(reason) => Destination::Unsupported {
            reason: unsupported(&reason),
        },
    }
}

/// Why a target is not followed, in French.
fn unsupported(reason: &str) -> String {
    match reason {
        navigation::NO_TARGET => "ce signet ou ce lien ne mène nulle part".into(),
        navigation::MISSING_PAGE => "la page visée n'existe pas dans le document".into(),
        navigation::UNKNOWN_NAME => "la destination nommée est introuvable dans le document".into(),
        navigation::RELATIVE_URI => "l'adresse est relative, sans site".into(),
        navigation::MALFORMED => "la cible est malformée".into(),
        action if action.starts_with('/') => {
            format!(
                "l'action {} n'est pas suivie par 4YouPDF",
                printable(action)
            )
        }
        scheme if scheme.ends_with(':') => {
            format!(
                "les adresses {} ne sont pas ouvertes par 4YouPDF",
                printable(scheme)
            )
        }
        other => printable(other),
    }
}

/// Whether `address` is one the window may open: `http`, `https` or
/// `mailto`, visible ASCII only, and not longer than
/// [`MAX_ADDRESS_BYTES`]; why not otherwise, in French.
pub fn web_address(address: &str) -> Result<(), String> {
    if address.len() > MAX_ADDRESS_BYTES {
        return Err(format!(
            "l'adresse fait plus de {} Kio",
            MAX_ADDRESS_BYTES / 1024
        ));
    }
    // Load-bearing: `ShellExecuteExW` calls no shell, but builds the command
    // line of the handler of the scheme from the registry, often
    // `"…" "%1"`. A `"` in the address may close that `"%1"`; it is the
    // refusal of spaces and tabs here that keeps the rest of the address in
    // the same argument, so that no option can be slipped in.
    if !address.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("l'adresse contient des caractères invisibles ou non ASCII".into());
    }
    let scheme = address
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .unwrap_or_default();
    let rest = &address[scheme.len().saturating_add(1).min(address.len())..];
    match scheme.as_str() {
        "http" | "https" if rest.starts_with("//") && rest.len() > 2 => Ok(()),
        "mailto" if !rest.is_empty() => Ok(()),
        "http" | "https" | "mailto" => Err("l'adresse est incomplète".into()),
        "" => Err("l'adresse n'a pas de schéma".into()),
        other => Err(format!(
            "les adresses {}: ne sont pas ouvertes par 4YouPDF",
            printable(other)
        )),
    }
}

/// Open `address` in the browser of the system through `open`, after
/// checking it again ([`web_address`]): whatever the page asks, nothing
/// else ever reaches the system. `open` receives the address as it is, in
/// one piece: no command line, no shell, nothing that re-reads it.
pub fn open_web_address(
    address: &str,
    open: impl FnOnce(&str) -> Result<(), String>,
) -> Result<(), AppError> {
    web_address(address).map_err(|why| AppError::other(format!("adresse non ouverte : {why}")))?;
    open(address).map_err(|e| {
        AppError::other(format!(
            "le navigateur du système n'a pas pu ouvrir l'adresse ({e})"
        ))
    })
}

/// `title` as the panel shows it: control and direction characters, which
/// could hide or reorder what is shown, become spaces, and a title longer
/// than [`MAX_TITLE_CHARS`] is cut with `…`.
fn shown_title(title: &str) -> String {
    let mut shown: String = title
        .chars()
        .map(|c| if hidden(c) { ' ' } else { c })
        .take(MAX_TITLE_CHARS + 1)
        .collect();
    if shown.chars().count() > MAX_TITLE_CHARS {
        shown = shown.chars().take(MAX_TITLE_CHARS).collect();
        shown.push('…');
    }
    shown
}

/// Control characters, and the marks and overrides of text direction
/// (Unicode bidirectional algorithm).
fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200E}' | '\u{200F}' | '\u{061C}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if hidden(c) { ' ' } else { c })
        .collect()
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../tests/fixtures")
                .join(name),
        )
        .unwrap()
    }

    fn rect(left: f64, bottom: f64, right: f64, top: f64) -> Rect {
        Rect {
            left,
            bottom,
            right,
            top,
        }
    }

    fn close(a: Area, b: Area) -> bool {
        [
            (a.left, b.left),
            (a.top, b.top),
            (a.right, b.right),
            (a.bottom, b.bottom),
        ]
        .iter()
        .all(|(x, y)| (x - y).abs() < 1e-9)
    }

    /// A link in the top left quarter of a page lands where the page,
    /// turned, puts that quarter.
    #[test]
    fn an_area_follows_the_page_turned() {
        let page = rect(0.0, 0.0, 200.0, 100.0);
        let link = rect(0.0, 50.0, 100.0, 100.0);
        let expect = |left, top, right, bottom| Area {
            left,
            top,
            right,
            bottom,
        };
        let cases = [
            (0, expect(0.0, 0.0, 0.5, 0.5)),
            (90, expect(0.5, 0.0, 1.0, 0.5)),
            (180, expect(0.5, 0.5, 1.0, 1.0)),
            (270, expect(0.0, 0.5, 0.5, 1.0)),
            (-90, expect(0.0, 0.5, 0.5, 1.0)),
        ];
        for (rotate, wanted) in cases {
            let got = on_page(&link, &page, rotate).unwrap();
            assert!(close(got, wanted), "{rotate}: {got:?}");
        }
    }

    /// `/Rotate` as PDFium turns the page it draws.
    #[test]
    fn the_rotation_is_read_as_pdfium_reads_it() {
        for (degrees, turned) in [
            (0, 0),
            (90, 90),
            (450, 90),
            (-90, 270),
            (-45, 0),
            (-135, 270),
            (89, 0),
            (-360, 0),
        ] {
            assert_eq!(quarter_turns(degrees), turned, "{degrees}");
        }
        assert_eq!(quarter_turns(i64::MIN), 0);
    }

    /// `rotate-odd.pdf`: the same link on pages turned `90.0`, `-45` and
    /// `-135`; its area is where PDFium draws that corner.
    #[test]
    fn a_link_lies_where_pdfium_turns_an_odd_rotation() {
        let bytes = fixture("rotate-odd.pdf");
        let corners: Vec<(f64, f64)> = (0..3)
            .map(|page| {
                let links = page_links(&bytes, "", page).unwrap();
                assert_eq!(links.len(), 1, "page {page}");
                (links[0].left, links[0].top)
            })
            .collect();
        // Top left of the box, turned a quarter: top right; not turned: top
        // left; three quarters: bottom left.
        let near =
            |(x, y): (f64, f64), (a, b): (f64, f64)| (x - a).abs() < 1e-9 && (y - b).abs() < 1e-9;
        assert!(near(corners[0], (0.75, 0.0)), "{corners:?}");
        assert!(near(corners[1], (0.0, 0.0)), "{corners:?}");
        assert!(near(corners[2], (0.0, 2.0 / 3.0)), "{corners:?}");
    }

    /// Writes `tests/fixtures/rotate-odd.pdf`: three pages of CropBox
    /// `[100 100 400 500]` turned `90.0`, `-45` and `-135` (ISO 32000-2,
    /// 7.7.3.3, asks a multiple of 90), each with a link on the top left
    /// corner of the box, `[100 400 200 500]`.
    #[test]
    #[ignore = "rewrites tests/fixtures/rotate-odd.pdf"]
    fn generate_rotate_odd() {
        let page = |rotate: &str| {
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 500 600] /CropBox [100 100 400 500] /Rotate {rotate} /Resources << >> /Annots [6 0 R] >>")
        };
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".to_string(),
            page("90.0"),
            page("-45"),
            page("-135"),
            "<< /Type /Annot /Subtype /Link /Rect [100 400 200 500] /Border [0 0 0] /A << /S /URI /URI (https://example.org/) >> >>".to_string(),
        ];
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        std::fs::write(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/rotate-odd.pdf"),
            out,
        )
        .unwrap();
    }

    /// A box that does not start at the origin, and a link partly or wholly
    /// outside it.
    #[test]
    fn an_area_is_clipped_to_the_box_shown() {
        let page = rect(100.0, 100.0, 300.0, 300.0);
        let got = on_page(&rect(50.0, 250.0, 150.0, 400.0), &page, 0).unwrap();
        assert!(close(
            got,
            Area {
                left: 0.0,
                top: 0.0,
                right: 0.25,
                bottom: 0.25
            }
        ));
        assert_eq!(on_page(&rect(0.0, 0.0, 50.0, 50.0), &page, 0), None);
        assert_eq!(on_page(&rect(400.0, 0.0, 500.0, 1e300), &page, 0), None);
        assert_eq!(on_page(&rect(150.0, 150.0, 150.0, 200.0), &page, 0), None);
        assert_eq!(
            on_page(&rect(0.0, 0.0, 1.0, 1.0), &rect(0.0, 0.0, 0.0, 10.0), 0),
            None
        );
    }

    #[test]
    fn the_bookmarks_of_the_fixture_are_listed_with_their_level() {
        let marks = bookmarks(&fixture("outline.pdf"), "").unwrap();
        assert!(!marks.is_empty());
        assert_eq!(marks[0].level, 0);
        assert!(marks.iter().any(|m| m.level > 0), "{marks:?}");
        assert!(marks
            .iter()
            .any(|m| matches!(m.destination, Destination::Page { .. })));
        assert!(bookmarks(&fixture("minimal.pdf"), "").unwrap().is_empty());
    }

    #[test]
    fn the_links_of_the_fixture_are_areas_of_its_page() {
        let links = page_links(&fixture("links.pdf"), "", 0).unwrap();
        assert!(!links.is_empty());
        for link in &links {
            assert!(link.left >= 0.0 && link.top >= 0.0, "{link:?}");
            assert!(link.width > 0.0 && link.height > 0.0, "{link:?}");
            assert!(link.left + link.width <= 1.0 + 1e-9, "{link:?}");
            assert!(link.top + link.height <= 1.0 + 1e-9, "{link:?}");
        }
        let Err(AppError::Other { message }) = page_links(&fixture("links.pdf"), "", 99) else {
            panic!("a page that does not exist has links");
        };
        assert!(message.contains("100"), "{message}");
    }

    /// Only `http`, `https` and `mailto`, whole, in visible ASCII.
    #[test]
    fn only_web_and_mail_addresses_are_opened() {
        for good in [
            "https://exemple.fr/",
            "HTTP://exemple.fr",
            "mailto:a@exemple.fr",
            "https://exemple.fr/%PATH%&a=1|b^\"<>",
        ] {
            assert_eq!(web_address(good), Ok(()), "{good}");
        }
        for bad in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            "file:///C:/Windows/System32/calc.exe",
            "file://serveur/partage",
            "ms-settings:",
            "data:text/html,x",
            "vbscript:x",
            "https:",
            "https:/x",
            "http://",
            "mailto:",
            "exemple.fr",
            "",
            "https://exemple.fr/a b",
            "https://exemple.fr/\u{e9}",
            "https://exemple.fr/\n",
        ] {
            assert!(web_address(bad).is_err(), "{bad:?}");
        }
        let long = format!("https://exemple.fr/{}", "a".repeat(MAX_ADDRESS_BYTES));
        assert!(web_address(&long).is_err());
    }

    /// The address reaches the system as it is, in one piece, whatever it
    /// holds that a command line would read; nothing else ever does.
    #[test]
    fn a_trapped_address_arrives_whole_and_a_refused_one_never() {
        let trapped = "https://exemple.fr/?a=%PATH%&b=\"x\"|calc^&c=<y>";
        let mut received = Vec::new();
        open_web_address(trapped, |address| {
            received.push(address.to_string());
            Ok(())
        })
        .unwrap();
        assert_eq!(received, [trapped]);

        // A quote that would close the `"%1"` of a handler, then an option:
        // refused for its space.
        for refused in [
            "javascript:alert(1)",
            "file:///C:/x",
            "https://a b",
            "https://x/\" --new-window file:///C:/x",
            "mailto:a@b.fr\"\t/m",
        ] {
            let Err(AppError::Other { message }) =
                open_web_address(refused, |_| panic!("{refused} reached the system"))
            else {
                panic!("{refused} was opened");
            };
            assert!(message.starts_with("adresse non ouverte"), "{message}");
        }
        let Err(AppError::Other { message }) =
            open_web_address("https://exemple.fr", |_| Err("refusé".into()))
        else {
            panic!("a failure of the system was not said");
        };
        assert!(message.contains("refusé"), "{message}");
    }

    #[test]
    fn a_title_loses_what_could_hide_or_reorder_it() {
        assert_eq!(shown_title("a\u{0}b\nc\u{202E}d\u{2066}e"), "a b c d e");
        let long = "é".repeat(MAX_TITLE_CHARS + 50);
        let shown = shown_title(&long);
        assert_eq!(shown.chars().count(), MAX_TITLE_CHARS + 1);
        assert!(shown.ends_with('…'));
        assert_eq!(
            shown_title(&"x".repeat(MAX_TITLE_CHARS)).chars().count(),
            MAX_TITLE_CHARS
        );
    }

    #[test]
    fn a_reason_is_said_in_french() {
        assert_eq!(
            destination(Target::Unsupported("/Launch".into())),
            Destination::Unsupported {
                reason: "l'action /Launch n'est pas suivie par 4YouPDF".into()
            }
        );
        assert!(matches!(
            destination(Target::Uri("javascript:x".into())),
            Destination::Unsupported { .. }
        ));
    }
}
