//! Bookmarks and links of the open document, as the window shows them
//! (session v0.6.0-B): the outline as a flat list with levels, the links of
//! one page as areas of the page shown, and the one way out of the window
//! to the web, [`open_web_address`].
//!
//! What comes from the file is never trusted: titles lose their control
//! and direction characters, web addresses are checked again here before
//! the system is asked to open them, and only `http`, `https` and `mailto`
//! ever are (ISO 32000-2, 12.6.4.8; ADR 0006).

use fyp_core::document::{Document, Reading};
use fyp_core::navigation::{self, Link, LinkReader, OutlineItem, Rect, Target};
use fyp_core::object::{Dict, Name, Object};
use fyp_core::Error;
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
    let mut reader = LinkReader::new(&doc)?;
    let dict = reader
        .pages()
        .get(page)
        .map(|p| &p.dict)
        .ok_or_else(|| AppError::other(format!("la page {} n'existe pas", page + 1)))?;
    let shown = visible_box(&reader.reading(), dict)?;
    let rotate = rotation(&reader.reading(), dict)?;
    Ok(reader
        .links(page)?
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
/// be read. Past the bound of `doc`, an error, like everything below.
fn visible_box(doc: &Reading<'_, '_>, page: &Dict) -> Result<Rect, Error> {
    let letter = Rect {
        left: 0.0,
        bottom: 0.0,
        right: 612.0,
        top: 792.0,
    };
    let media = rectangle(doc, page, "MediaBox")?.unwrap_or(letter);
    Ok(match rectangle(doc, page, "CropBox")? {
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
    })
}

/// The rectangle at `key` of `page`, normalised (7.9.5); `None` unless four
/// finite numbers with an area.
fn rectangle(doc: &Reading<'_, '_>, page: &Dict, key: &str) -> Result<Option<Rect>, Error> {
    let Some(Object::Array(items)) = entry(doc, page, key)? else {
        return Ok(None);
    };
    let mut numbers = Vec::new();
    for item in &items {
        let number = match readable(doc, item)? {
            Some(Object::Integer(i)) => i as f64,
            Some(Object::Real(f)) => f,
            _ => continue,
        };
        if number.is_finite() {
            numbers.push(number);
        }
    }
    let [x0, y0, x1, y1] = numbers[..] else {
        return Ok(None);
    };
    let rect = Rect {
        left: x0.min(x1),
        bottom: y0.min(y1),
        right: x0.max(x1),
        top: y0.max(y1),
    };
    Ok((rect.right > rect.left && rect.top > rect.bottom).then_some(rect))
}

/// `obj`, references followed; `None` when it is broken, an error when a
/// limit keeps it from being read.
pub(crate) fn readable(doc: &Reading<'_, '_>, obj: &Object) -> Result<Option<Object>, Error> {
    match doc.resolve(obj) {
        Err(e @ Error::LimitExceeded { .. }) => Err(e),
        found => Ok(found.ok()),
    }
}

/// [`readable`], for the value of `key` in `page`.
pub(crate) fn entry(
    doc: &Reading<'_, '_>,
    page: &Dict,
    key: &str,
) -> Result<Option<Object>, Error> {
    page.get(&Name::new(key))
        .map_or(Ok(None), |value| readable(doc, value))
}

/// `/Rotate` of `page`, a multiple of 90 in `0..360`, read as PDFium reads
/// it, since the links lie over the image it draws: a real is truncated,
/// then counted in whole quarter turns, so that `-45` is no turn and
/// `-135` three (ISO 32000-2, 7.7.3.3, asks a multiple of 90 and says
/// nothing of the others).
fn rotation(doc: &Reading<'_, '_>, page: &Dict) -> Result<i32, Error> {
    Ok(match entry(doc, page, "Rotate")? {
        Some(Object::Integer(i)) => quarter_turns(i),
        // `as` truncates toward zero and saturates; NaN gives 0.
        #[allow(clippy::cast_possible_truncation)]
        Some(Object::Real(r)) => quarter_turns(r as i64),
        _ => 0,
    })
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

/// Whether `address` is one the window may open: `http` or `https` with a
/// host, or `mailto` with none but [`MAIL_PARAMETERS`]; visible ASCII only,
/// and not longer than [`MAX_ADDRESS_BYTES`]; why not otherwise, in French.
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
        "http" | "https" => match rest.strip_prefix("//") {
            Some(rest) if has_host(rest) => Ok(()),
            Some(_) => Err("l'adresse ne nomme aucun site".into()),
            None => Err("l'adresse est incomplète".into()),
        },
        "mailto" if rest.is_empty() => Err("l'adresse est incomplète".into()),
        "mailto" => mail_parameters(rest),
        "" => Err("l'adresse n'a pas de schéma".into()),
        other => Err(format!(
            "les adresses {}: ne sont pas ouvertes par 4YouPDF",
            printable(other)
        )),
    }
}

/// Whether the authority at the start of `rest` (what follows `//`) names a
/// host. It is read as `siteOf` (`ui/src/navigation.ts`) reads it for the
/// banner: up to `/`, `?`, `#` or `\`, after the last `@`, without the port.
/// A browser does not refuse an empty one: it skips the slashes and takes
/// the next word (`http:///C:/x` goes to the host `c`), so that nothing
/// true could be shown.
fn has_host(rest: &str) -> bool {
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or("")
    } else {
        host.split(':').next().unwrap_or("")
    };
    // An escape of ASCII counts for what it stands for, and a dot of
    // another script for a dot; what is left of a name has a letter or a
    // digit, if only in the escape of another script (`%D0%B0`). Whether
    // it leads anywhere (`0.0.0.0`) is not judged here.
    let mut host = decoded(host).to_ascii_uppercase();
    for dot in ["%E3%80%82", "%EF%BC%8E", "%EF%BD%A1"] {
        host = host.replace(dot, ".");
    }
    host.bytes().any(|b| b.is_ascii_alphanumeric())
}

/// The parameters of a `mailto:` handed over (RFC 6068, 2 and 4): who the
/// message is for, what it says, and the thread it answers. Any other is
/// refused, whatever its name: some mail programs have taken `attach=` or
/// `attachment=` as a file of the machine to join, and it would leave with
/// the message (ADR 0006).
const MAIL_PARAMETERS: [&str; 8] = [
    "to",
    "cc",
    "bcc",
    "subject",
    "body",
    "keywords",
    "in-reply-to",
    "references",
];

/// Times a `mailto:` address may be encoded over itself: an ordinary one is
/// once, a web address quoted in its text twice.
const MAX_DECODINGS: usize = 4;

/// Whether `rest`, a `mailto:` address without its scheme, has none but
/// [`MAIL_PARAMETERS`] and asks for no attachment, even to a program that
/// decodes the address before it cuts it; why not otherwise, in French.
fn mail_parameters(rest: &str) -> Result<(), String> {
    // Read as written, then decoded again and again, for a program that
    // decodes before it cuts. A trapped address could ask for thousands of
    // turns, for each of the thousands of links of a file: one that still
    // changes after `MAX_DECODINGS` is refused.
    let mut plain = rest.to_string();
    let mut turns = 0;
    loop {
        if plain
            .split(['?', '&', ';'])
            .filter_map(|part| part.split_once('='))
            .any(|(name, _)| parameter(name).starts_with("attach"))
        {
            return Err("l'adresse demande de joindre un fichier au message".into());
        }
        let next = decoded(&plain);
        if next == plain {
            break;
        }
        if turns == MAX_DECODINGS {
            return Err("l'adresse est encodée trop de fois".into());
        }
        turns += 1;
        plain = next;
    }
    let (_, query) = rest.split_once('?').unwrap_or((rest, ""));
    for part in query.split('&').filter(|part| !part.is_empty()) {
        let name = parameter(part.split('=').next().unwrap_or(""));
        if !MAIL_PARAMETERS.contains(&name.as_str()) {
            return Err(format!(
                "le paramètre « {} » d'un courriel n'est pas transmis par 4YouPDF",
                printable(&name)
            ));
        }
    }
    Ok(())
}

/// The name of a parameter as a mail program may read it: decoded, in lower
/// case, without spaces around, nor the `amp;` that an address copied from
/// a web page keeps after its `&`.
fn parameter(name: &str) -> String {
    let name = decoded(name).to_ascii_lowercase();
    let name = name.trim();
    name.strip_prefix("amp;").unwrap_or(name).trim().to_string()
}

/// `text` with its `%XX` escapes of ASCII read, once; any other stays.
fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let escape = rest
            .get(1..3)
            .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            .filter(u8::is_ascii);
        match escape {
            Some(byte) => {
                out.push(char::from(byte));
                rest = &rest[3..];
            }
            None => {
                out.push('%');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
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

    /// A box may list any number of references to one object that is long
    /// to go through: here 1 MiB of blanks, two hundred times.
    #[test]
    fn a_box_long_to_read_is_refused() {
        let file = |count: usize| {
            let numbers = "4 0 R ".repeat(count);
            let blanks = " ".repeat(1 << 20);
            format!(
                "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
                 2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
                 3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [{numbers}] >>\nendobj\n\
                 4 0 obj\n{blanks}9\nendobj\ntrailer\n<< /Root 1 0 R >>\n"
            )
        };
        assert_eq!(page_links(file(4).as_bytes(), "", 0).unwrap(), []);
        let Err(AppError::Other { message }) = page_links(file(200).as_bytes(), "", 0) else {
            panic!("not refused");
        };
        assert!(
            message.contains("the text this operation reads"),
            "{message}"
        );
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

    /// A PDF of `objects`, numbered from 1, the first its catalog.
    fn pdf_of(objects: &[String]) -> Vec<u8> {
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
        out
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
        std::fs::write(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/rotate-odd.pdf"),
            pdf_of(&objects),
        )
        .unwrap();
    }

    /// The addresses of `links-trapped.pdf`, top to bottom, and whether each
    /// may be opened.
    const TRAPPED: [(&str, bool); 6] = [
        ("mailto:a@exemple.fr?attach=C:/Users/x/secret.txt", false),
        (
            "mailto:a@exemple.fr?subject=x&%41ttachment=secret.txt",
            false,
        ),
        ("http:///C:/Windows/System32/calc.exe", false),
        ("https://:443/", false),
        (
            "mailto:a@exemple.fr?subject=Bonjour&body=A%20bient%C3%B4t",
            true,
        ),
        ("https://example.org/", true),
    ];

    /// Writes `tests/fixtures/links-trapped.pdf`: one page, a link for each
    /// address of [`TRAPPED`].
    #[test]
    #[ignore = "rewrites tests/fixtures/links-trapped.pdf"]
    fn generate_links_trapped() {
        let annots: Vec<String> = (0..TRAPPED.len())
            .map(|i| format!("{} 0 R", i + 4))
            .collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 400] /Resources << >> /Annots [{}] >>",
                annots.join(" ")
            ),
        ];
        for (i, (address, _)) in TRAPPED.iter().enumerate() {
            let top = 380 - 60 * i;
            objects.push(format!(
                "<< /Type /Annot /Subtype /Link /Rect [40 {} 360 {top}] /A << /S /URI /URI ({address}) >> >>",
                top - 40
            ));
        }
        std::fs::write(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/links-trapped.pdf"),
            pdf_of(&objects),
        )
        .unwrap();
    }

    /// The trapped links of a file are shown as not followed; the others
    /// keep their address, untouched.
    #[test]
    fn the_trapped_links_of_a_file_are_not_followed() {
        let links = page_links(&fixture("links-trapped.pdf"), "", 0).unwrap();
        assert_eq!(links.len(), TRAPPED.len());
        for (link, (address, opened)) in links.iter().zip(TRAPPED) {
            match &link.destination {
                Destination::Web { address: shown } => {
                    assert!(opened && shown == address, "{shown}")
                }
                Destination::Unsupported { .. } => assert!(!opened, "{address}"),
                Destination::Page { .. } => panic!("{address} leads to a page"),
            }
        }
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
            "https://exemple.fr:8443?x",
            "http://moi:secret@exemple.fr/",
            "http://localhost",
            "http://127.0.0.1/",
            "http://[::1]:80/",
            "https://%D0%B0pple.com/",
            "https://%65xemple.fr/",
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
            "http:///x",
            "http:///C:/Windows/System32/calc.exe",
            "https:///C:/x",
            "http:////exemple.fr/",
            "http://\\exemple.fr/",
            "http://:80/",
            "http://@/",
            "http://moi@/",
            "http://moi:secret@:80/x",
            "http://?exemple.fr",
            "http://#exemple.fr",
            "http://./",
            "http://%2E/",
            "http://%20/",
            "http://%E3%80%82/",
            "http://%ef%bd%a1/",
            "http://[]/",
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

    /// No `mailto:` asks the mail program for a file of the machine, however
    /// the parameter is written; an ordinary one is not touched.
    #[test]
    fn a_mail_address_never_asks_for_an_attachment() {
        for good in [
            "mailto:a@exemple.fr?subject=Bonjour&body=Une%20ligne%0D%0AAttachment:%20non",
            "mailto:a@exemple.fr,b@exemple.fr?cc=c@exemple.fr&bcc=d@exemple.fr",
            "MAILTO:?To=a@exemple.fr&SUBJECT=x",
            "mailto:a@exemple.fr?%73ubject=x",
            "mailto:a@exemple.fr?subject=x&amp;body=y",
            "mailto:a@exemple.fr?subject=R%26D%20attach%C3%A9%20=%20100%25&",
            "mailto:a@exemple.fr?subject=pourquoi?&body=attachement",
            "mailto:attach@exemple.fr",
            "mailto:a@exemple.fr?",
        ] {
            assert_eq!(web_address(good), Ok(()), "{good}");
        }
        for bad in [
            "mailto:a@exemple.fr?attach=C:/x",
            "mailto:a@exemple.fr?attachment=C:/x",
            "mailto:a@exemple.fr?subject=x&Attach=C:/x",
            "mailto:a@exemple.fr?%61ttach=C:/x",
            "mailto:a@exemple.fr?a%74tach%6Dent=C:/x",
            "mailto:a@exemple.fr?%20attach%20=C:/x",
            "mailto:a@exemple.fr?subject=x&amp;attach=C:/x",
            "mailto:a@exemple.fr?subject=x;attach=C:/x",
            "mailto:a@exemple.fr?subject=x?attach=C:/x",
            "mailto:a@exemple.fr?subject=x%26attach=C:/x",
            "mailto:a@exemple.fr?subject=x%26attachment=C:/x",
            "mailto:a@exemple.fr?subject=x%2526attach%253DC:/x",
            "mailto:a@exemple.fr%3Fattach=C:/x",
            "mailto:a@exemple.fr&attach=C:/x",
            "mailto:?attachments=C:/x",
            "mailto:a@exemple.fr?attach",
            "mailto:a@exemple.fr?X-Inconnu=1",
            "mailto:a@exemple.fr?%FFattach=1",
            "mailto:a@exemple.fr?=x",
        ] {
            assert!(web_address(bad).is_err(), "{bad}");
        }
        // Escapes of escapes: read up to MAX_DECODINGS, refused beyond, so
        // that a trapped address costs a few turns and not thousands.
        let nested = |times: usize| format!("mailto:a%{}41@exemple.fr", "25".repeat(times - 1));
        assert_eq!(web_address(&nested(MAX_DECODINGS)), Ok(()));
        for times in [MAX_DECODINGS + 1, MAX_ADDRESS_BYTES / 2 - 20] {
            let why = web_address(&nested(times)).unwrap_err();
            assert!(why.contains("trop de fois"), "{times}: {why}");
        }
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
            "mailto:a@b.fr?attach=C:/x",
            "http:///C:/x",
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
