//! Navigation, read-only: the outline of a document (its bookmarks,
//! ISO 32000-2, 12.3.3) and the links of each page (link annotations,
//! 12.5.6.5), with the place each one leads to.
//!
//! Both readings share one [`Target`]: a page of the document and the view
//! to show it with (12.3.2.2), a web address, or the name of what is not
//! followed. A bookmark or a link whose target cannot be followed (another
//! action than `/GoTo` and `/URI`, a page that does not exist, a named
//! destination nobody defines) is kept, with an [`Target::Unsupported`]
//! target: reading never fails because of one.
//!
//! Reading is tolerant and bounded. An outline item reached twice (a loop
//! of `/Next` or `/First`) is taken once; the depth and the number of
//! items are capped by [`MAX_OUTLINE_DEPTH`] and [`MAX_OUTLINE_ITEMS`], and
//! the name trees of named destinations (7.9.6) by [`MAX_NAME_TREE_DEPTH`]
//! and [`MAX_NAME_TREE_ENTRIES`]: past a cap, reading stops there, without
//! error. The memory of what a reading keeps (titles, addresses, name
//! tree) is capped too: a small file whose bookmarks all share one huge
//! compressed title is an [`Error::LimitExceeded`].
//! So is one bookmark or link too large to be read: only a broken object
//! is skipped.
//!
//! Nothing here opens an address: a web address is handed out as text,
//! and only `http`, `https` and `mailto` ones (ADR 0006).

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::document::{Document, Reading};
use crate::object::{Dict, Name, ObjRef, Object};
use crate::ops::Budget;
use crate::{ops, Error, Result};

/// Deepest outline level read: items nested deeper are left out. An
/// estimate, not yet measured on the corpus (its report gives the deepest
/// outline met): real outlines are expected to stay within a dozen levels,
/// and 64 keeps a hostile nesting cheap.
pub const MAX_OUTLINE_DEPTH: usize = 64;

/// Most outline items read; past this cap reading stops. An estimate, not
/// yet measured on the corpus (its report gives the largest outline met),
/// well above what a long manual is expected to hold.
pub const MAX_OUTLINE_ITEMS: usize = 100_000;

/// Deepest node of a name tree (7.9.6) read. Name trees are meant to be
/// balanced, hence shallow; an estimate, not yet measured on the corpus.
pub const MAX_NAME_TREE_DEPTH: usize = 64;

/// Most entries read from the name tree of named destinations
/// (7.9.6, 12.3.2.3). Generated documents can hold one named destination
/// per figure, table or citation; a million is a ceiling on the memory a
/// hostile tree can claim. An estimate, not yet measured on the corpus.
pub const MAX_NAME_TREE_ENTRIES: usize = 1_000_000;

/// [`Target::Unsupported`] of an outline item or a link that leads
/// nowhere: neither `/Dest` nor `/A` (12.3.3, 12.5.6.5).
pub const NO_TARGET: &str = "no target";

/// [`Target::Unsupported`] of a destination whose page is not a page of
/// the document (12.3.2.2).
pub const MISSING_PAGE: &str = "missing page";

/// [`Target::Unsupported`] of a named destination that neither `/Dests`
/// nor the `/Dests` name tree defines (12.3.2.3).
pub const UNKNOWN_NAME: &str = "unknown named destination";

/// [`Target::Unsupported`] of a web address without a scheme, relative to
/// a base the core does not apply (12.6.4.8).
pub const RELATIVE_URI: &str = "relative URI";

/// [`Target::Unsupported`] of a destination or an action that does not
/// have the shape the standard gives it.
pub const MALFORMED: &str = "malformed";

/// Schemes rendered as [`Target::Uri`]; any other is unsupported.
const URI_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// Longest URI scheme kept in an [`Target::Unsupported`] reason.
const MAX_SCHEME_LEN: usize = 32;

/// One bookmark of the outline, in reading order.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    /// The title, decoded by [`text_string`]; empty when unreadable.
    pub title: String,
    /// Nesting level: 0 for a top-level bookmark, 1 for its children...
    pub level: usize,
    /// Where the bookmark leads.
    pub target: Target,
}

/// A link of a page: a clickable area and where it leads (12.5.6.5).
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// The clickable area, in default user space units.
    pub rect: Rect,
    /// Where the link leads.
    pub target: Target,
}

/// A rectangle normalised so that `left <= right` and `bottom <= top`
/// (ISO 32000-2, 7.9.5: any two diagonally opposite corners may be given).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Lower-left x.
    pub left: f64,
    /// Lower-left y.
    pub bottom: f64,
    /// Upper-right x.
    pub right: f64,
    /// Upper-right y.
    pub top: f64,
}

/// Where a bookmark or a link leads.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A page of this document, 0-based, and the view to show it with.
    Page {
        /// Index of the page, from 0.
        index: usize,
        /// How to show the page (12.3.2.2).
        view: View,
    },
    /// A web address (`http`, `https` or `mailto`), never opened by the
    /// core (12.6.4.8, ADR 0006). Always visible ASCII: any other byte is
    /// percent-encoded, so that what is shown is what would be followed.
    Uri(String),
    /// A target not followed, with what it is: an action name such as
    /// `/Launch`, a URI scheme such as `javascript:`, or one of
    /// [`NO_TARGET`], [`MISSING_PAGE`], [`UNKNOWN_NAME`], [`RELATIVE_URI`],
    /// [`MALFORMED`]. Always printable ASCII.
    Unsupported(String),
}

/// The view of a destination (ISO 32000-2, 12.3.2.2). `None`
/// stands for `null`: that coordinate or the zoom stays as it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum View {
    /// `/XYZ left top zoom`. A zoom of 0 is `null` (12.3.2.2). Also the
    /// view of a destination whose view is missing or unknown: the page,
    /// nothing else changed.
    Xyz {
        /// Left edge of the window.
        left: Option<f64>,
        /// Top edge of the window.
        top: Option<f64>,
        /// Zoom factor, 1 for 100 %.
        zoom: Option<f64>,
    },
    /// `/Fit`: the whole page in the window.
    Fit,
    /// `/FitH top`: the page width in the window.
    FitH {
        /// Top edge of the window.
        top: Option<f64>,
    },
    /// `/FitV left`: the page height in the window.
    FitV {
        /// Left edge of the window.
        left: Option<f64>,
    },
    /// `/FitR left bottom right top`: this rectangle in the window.
    FitR {
        /// The rectangle, normalised.
        rect: Rect,
    },
    /// `/FitB`: the bounding box of the page content in the window.
    FitB,
    /// `/FitBH top`: the width of the bounding box in the window.
    FitBH {
        /// Top edge of the window.
        top: Option<f64>,
    },
    /// `/FitBV left`: the height of the bounding box in the window.
    FitBV {
        /// Left edge of the window.
        left: Option<f64>,
    },
}

/// The outline of `doc` in reading order (depth first), each item with
/// its level (ISO 32000-2, 12.3.3). Empty when the catalog has no
/// `/Outlines`. Fails when the catalog cannot be read, or when the outline
/// would take more memory, or more time to read, than the file can account
/// for ([`Error::LimitExceeded`]).
pub fn outline(doc: &Document<'_>) -> Result<Vec<OutlineItem>> {
    let doc = &doc.reading();
    let catalog = doc.catalog()?;
    let Some(root) = catalog.get(&Name::new("Outlines")) else {
        return Ok(Vec::new());
    };
    let mut visited = HashSet::new();
    // An item pointing back at the root is not an item.
    if let Object::Reference(r) = root {
        visited.insert(*r);
    }
    let Some(Object::Dict(root)) = readable(doc, root)? else {
        return Ok(Vec::new());
    };
    // A broken page tree leaves the bookmarks readable, their pages
    // unsupported.
    let pages = unless_limit(ops::pages_within(doc))?.unwrap_or_default();
    let mut targets = Targets::new(*doc, &catalog, &pages)?;
    let mut items = Vec::new();
    // Explicit stack: a deep outline must not overflow ours. `/Next` is
    // pushed before `/First`, so that children come before siblings.
    let mut stack = Vec::new();
    if let Some(first) = root.get(&Name::new("First")) {
        targets.budget.spend(first.footprint())?;
        stack.push((first.clone(), 0));
    }
    while let Some((node, level)) = stack.pop() {
        if items.len() >= MAX_OUTLINE_ITEMS {
            break;
        }
        let Some(item) = node_dict(doc, node, &mut visited)? else {
            continue;
        };
        let title = match entry(doc, &item, "Title")? {
            Some(Object::String(bytes)) => text_string(&bytes),
            _ => String::new(),
        };
        targets
            .budget
            .spend(size_of::<OutlineItem>().saturating_add(title.capacity()))?;
        let target = targets.of(&item)?;
        items.push(OutlineItem {
            title,
            level,
            target,
        });
        if let Some(next) = item.get(&Name::new("Next")) {
            targets.budget.spend(next.footprint())?;
            stack.push((next.clone(), level));
        }
        if level + 1 < MAX_OUTLINE_DEPTH {
            if let Some(first) = item.get(&Name::new("First")) {
                targets.budget.spend(first.footprint())?;
                stack.push((first.clone(), level + 1));
            }
        }
    }
    Ok(items)
}

/// The links of page `page_index` (0-based) of `doc`, in the order of its
/// `/Annots` (ISO 32000-2, 12.5.6.5). A link without a usable `/Rect`
/// cannot be clicked and is left out; an annotation listed twice is taken
/// once. [`Error::NoSuchPage`] when the page does not exist,
/// [`Error::LimitExceeded`] when its links would take more memory, or more
/// time to read, than the file can account for. For the links of several
/// pages, a [`LinkReader`] reads the page tree once.
pub fn links(doc: &Document<'_>, page_index: usize) -> Result<Vec<Link>> {
    LinkReader::new(doc)?.links(page_index)
}

/// Reads the links of the pages of one document. The page tree and the named
/// destinations are read once, and the limits hold for all the pages
/// together: reading every page costs what the file can account for, not that
/// many times the page tree.
#[derive(Debug)]
pub struct LinkReader<'d, 'a> {
    doc: Reading<'d, 'a>,
    pages: Vec<ops::Page>,
    /// Made for the first page that has annotations.
    targets: Option<Targets<'d, 'a>>,
}

impl<'d, 'a> LinkReader<'d, 'a> {
    /// Read the page tree of `doc`. Fails as [`ops::pages`] does.
    pub fn new(doc: &'d Document<'a>) -> Result<Self> {
        let doc = doc.reading();
        Ok(LinkReader {
            doc,
            pages: ops::pages_within(&doc)?,
            targets: None,
        })
    }

    /// The pages of the document, as [`ops::pages`] gives them.
    pub fn pages(&self) -> &[ops::Page] {
        &self.pages
    }

    /// What bounds this reader, for a caller that reads more of the pages.
    pub fn reading(&self) -> Reading<'d, 'a> {
        self.doc
    }

    /// The links of page `page_index`, as [`links`] gives them. After an
    /// [`Error::LimitExceeded`], the other pages may give the same.
    pub fn links(&mut self, page_index: usize) -> Result<Vec<Link>> {
        let doc = &self.doc;
        let page = self.pages.get(page_index).ok_or(Error::NoSuchPage {
            index: page_index,
            count: self.pages.len(),
        })?;
        let Some(Object::Array(annots)) = entry(doc, &page.dict, "Annots")? else {
            return Ok(Vec::new());
        };
        let targets = match self.targets.take() {
            Some(targets) => targets,
            None => Targets::new(*doc, &doc.catalog()?, &self.pages)?,
        };
        let targets = self.targets.insert(targets);
        let mut seen = HashSet::new();
        let mut links = Vec::new();
        for annot in annots {
            let Some(annot) = node_dict(doc, annot, &mut seen)? else {
                continue;
            };
            if !is_name(annot.get(&Name::new("Subtype")), b"Link") {
                continue;
            }
            let Some(rect) = rect(doc, &annot)? else {
                continue;
            };
            targets.budget.spend(size_of::<Link>())?;
            let target = targets.of(&annot)?;
            links.push(Link { rect, target });
        }
        Ok(links)
    }
}

/// Decode a text string (ISO 32000-2, 7.9.2.2): UTF-16BE after the
/// `FE FF` byte order mark, UTF-8 after `EF BB BF` (PDF 2.0), otherwise
/// PDFDocEncoding (annex D.3). Never fails: an invalid sequence or an
/// undefined code becomes U+FFFD. The language escape sequences of
/// Unicode strings (7.9.2.2.1, `ESC lang ESC`) are removed.
pub fn text_string(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_be_bytes(pair));
        let text: String = char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        without_language_escapes(&text)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        without_language_escapes(&String::from_utf8_lossy(rest))
    } else {
        bytes.iter().map(|&b| pdf_doc_char(b)).collect()
    }
}

/// Remove each `ESC ... ESC` span: a language and country code that
/// marks the text after it (7.9.2.2.1), not part of the text. An `ESC`
/// left open is dropped alone.
fn without_language_escapes(text: &str) -> String {
    const ESC: char = '\u{1b}';
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(ESC) {
        out.push_str(&rest[..start]);
        let after = &rest[start + ESC.len_utf8()..];
        rest = match after.find(ESC) {
            Some(end) => &after[end + ESC.len_utf8()..],
            None => after,
        };
    }
    out.push_str(rest);
    out
}

/// One byte of PDFDocEncoding (ISO 32000-2, annex D.3).
fn pdf_doc_char(b: u8) -> char {
    const UNDEFINED: char = char::REPLACEMENT_CHARACTER;
    // 0x18–0x1F: spacing accents; 0x80–0xA0: typographic signs.
    const LOW: [char; 8] = [
        '\u{02D8}', '\u{02C7}', '\u{02C6}', '\u{02D9}', '\u{02DD}', '\u{02DB}', '\u{02DA}',
        '\u{02DC}',
    ];
    const HIGH: [char; 33] = [
        '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{0192}',
        '\u{2044}', '\u{2039}', '\u{203A}', '\u{2212}', '\u{2030}', '\u{201E}', '\u{201C}',
        '\u{201D}', '\u{2018}', '\u{2019}', '\u{201A}', '\u{2122}', '\u{FB01}', '\u{FB02}',
        '\u{0141}', '\u{0152}', '\u{0160}', '\u{0178}', '\u{017D}', '\u{0131}', '\u{0142}',
        '\u{0153}', '\u{0161}', '\u{017E}', UNDEFINED, '\u{20AC}',
    ];
    match b {
        0x09 | 0x0A | 0x0D | 0x20..=0x7E | 0xA1..=0xAC | 0xAE..=0xFF => char::from(b),
        0x18..=0x1F => LOW[usize::from(b - 0x18)],
        0x80..=0xA0 => HIGH[usize::from(b - 0x80)],
        _ => UNDEFINED,
    }
}

/// `None` for what cannot be read, except past a limit: that is an error,
/// or a bookmark would vanish without a word.
fn unless_limit<T>(read: Result<T>) -> Result<Option<T>> {
    match read {
        Err(e @ Error::LimitExceeded { .. }) => Err(e),
        other => Ok(other.ok()),
    }
}

/// `obj`, references followed (see [`unless_limit`]).
fn readable(doc: &Reading<'_, '_>, obj: &Object) -> Result<Option<Object>> {
    unless_limit(doc.resolve(obj))
}

/// The value of `key` in `dict`, references followed.
fn entry(doc: &Reading<'_, '_>, dict: &Dict, key: &str) -> Result<Option<Object>> {
    match dict.get(&Name::new(key)) {
        Some(value) => readable(doc, value),
        None => Ok(None),
    }
}

/// The dictionary behind a node of a linked structure, unless it was
/// reached already (by reference) or is not a dictionary. An object that
/// is broken is skipped like a missing one.
fn node_dict(
    doc: &Reading<'_, '_>,
    node: Object,
    visited: &mut HashSet<ObjRef>,
) -> Result<Option<Dict>> {
    Ok(match node {
        Object::Reference(r) => {
            if !visited.insert(r) {
                return Ok(None);
            }
            match unless_limit(doc.get(r))? {
                Some(Some(Object::Dict(dict))) => Some(dict),
                _ => None,
            }
        }
        Object::Dict(dict) => Some(dict),
        _ => None,
    })
}

fn is_name(obj: Option<&Object>, name: &[u8]) -> bool {
    matches!(obj, Some(Object::Name(n)) if n.0 == name)
}

/// A finite number, references followed.
fn number(doc: &Reading<'_, '_>, obj: &Object) -> Result<Option<f64>> {
    Ok(match readable(doc, obj)? {
        Some(Object::Integer(i)) => Some(i as f64),
        Some(Object::Real(r)) if r.is_finite() => Some(r),
        _ => None,
    })
}

/// The `/Rect` of an annotation (7.9.5), an array of four finite numbers.
fn rect(doc: &Reading<'_, '_>, annot: &Dict) -> Result<Option<Rect>> {
    match entry(doc, annot, "Rect")? {
        Some(Object::Array(items)) => rect_of(doc, &items),
        _ => Ok(None),
    }
}

fn rect_of(doc: &Reading<'_, '_>, items: &[Object]) -> Result<Option<Rect>> {
    let [a, b, c, d] = items else {
        return Ok(None);
    };
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
        number(doc, a)?,
        number(doc, b)?,
        number(doc, c)?,
        number(doc, d)?,
    ) else {
        return Ok(None);
    };
    Ok(Some(Rect {
        left: x1.min(x2),
        bottom: y1.min(y2),
        right: x1.max(x2),
        top: y1.max(y2),
    }))
}

/// Resolves the targets of the bookmarks and links of one document: the
/// page of a destination, named destinations, actions.
#[derive(Debug)]
struct Targets<'d, 'a> {
    doc: Reading<'d, 'a>,
    /// Page objects, to their index.
    pages: HashMap<ObjRef, usize>,
    page_count: usize,
    /// `/Dests` of the catalog (PDF 1.1, 12.3.2.3).
    old_dests: Option<Dict>,
    /// The `/Dests` entry of the catalog's `/Names` (7.9.6), read on
    /// first use.
    name_tree: Option<Object>,
    names: Option<Result<BTreeMap<Vec<u8>, Object>>>,
    /// The targets of the names already followed. The value of a name may
    /// take megabytes, and any number of links may share it.
    followed: HashMap<Vec<u8>, Target>,
    /// For the name tree and for what the caller keeps: addresses here,
    /// titles in [`outline`].
    budget: Budget,
}

impl<'d, 'a> Targets<'d, 'a> {
    fn new(doc: Reading<'d, 'a>, catalog: &Dict, pages: &[ops::Page]) -> Result<Self> {
        let old_dests = match entry(&doc, catalog, "Dests")? {
            Some(Object::Dict(dict)) => Some(dict),
            _ => None,
        };
        let name_tree = match entry(&doc, catalog, "Names")? {
            Some(Object::Dict(mut names)) => names.remove(&Name::new("Dests")),
            _ => None,
        };
        Ok(Targets {
            doc,
            pages: pages
                .iter()
                .enumerate()
                .filter_map(|(i, p)| p.reference.map(|r| (r, i)))
                .collect(),
            page_count: pages.len(),
            old_dests,
            name_tree,
            names: None,
            followed: HashMap::new(),
            budget: Budget::new(doc.document().expansion_cap()),
        })
    }

    /// Target of an outline item or a link annotation: its action `/A`,
    /// else its destination `/Dest` (both may not be present together,
    /// 12.3.3 and 12.5.6.5; when both are, the action is taken).
    fn of(&mut self, dict: &Dict) -> Result<Target> {
        if let Some(action) = dict.get(&Name::new("A")) {
            return self.action(action);
        }
        if let Some(dest) = dict.get(&Name::new("Dest")) {
            return self.destination(dest);
        }
        Ok(unsupported(NO_TARGET))
    }

    /// An action dictionary (12.6.4): `/GoTo` (12.6.4.2) and `/URI`
    /// (12.6.4.8) are followed, any other is named. `/Next` is ignored.
    fn action(&mut self, obj: &Object) -> Result<Target> {
        let Some(Object::Dict(action)) = readable(&self.doc, obj)? else {
            return Ok(unsupported(MALFORMED));
        };
        let Some(Object::Name(kind)) = action.get(&Name::new("S")) else {
            return Ok(unsupported(MALFORMED));
        };
        Ok(match kind.0.as_slice() {
            b"GoTo" => match action.get(&Name::new("D")) {
                Some(dest) => self.destination(dest)?,
                None => unsupported(MALFORMED),
            },
            b"URI" => match entry(&self.doc, &action, "URI")? {
                Some(Object::String(bytes)) => self.kept(uri(&bytes))?,
                _ => unsupported(MALFORMED),
            },
            other if !other.is_empty() && other.iter().all(u8::is_ascii_graphic) => {
                let name = format!("/{}", String::from_utf8_lossy(other));
                self.kept(Target::Unsupported(name))?
            }
            _ => unsupported(MALFORMED),
        })
    }

    /// `target`, the text it carries spent.
    fn kept(&mut self, target: Target) -> Result<Target> {
        if let Target::Uri(text) | Target::Unsupported(text) = &target {
            self.budget.spend(text.capacity())?;
        }
        Ok(target)
    }

    /// A destination (12.3.2): an explicit array, or a name or a string
    /// naming one (12.3.2.3). A dictionary holding the array in `/D` is
    /// accepted too.
    fn destination(&mut self, obj: &Object) -> Result<Target> {
        match readable(&self.doc, obj)? {
            Some(Object::Name(name)) => self.named(&name.0),
            Some(Object::String(bytes)) => self.named(&bytes),
            Some(value) => self.explicit_or_d(value),
            None => Ok(unsupported(MALFORMED)),
        }
    }

    /// The value of a named destination: an array, or a dictionary with
    /// the array in `/D` (12.3.2.3). Never a name again: one level only.
    fn explicit_or_d(&self, value: Object) -> Result<Target> {
        let array = match value {
            Object::Array(items) => items,
            Object::Dict(dict) => match entry(&self.doc, &dict, "D")? {
                Some(Object::Array(items)) => items,
                _ => return Ok(unsupported(MALFORMED)),
            },
            _ => return Ok(unsupported(MALFORMED)),
        };
        self.explicit(&array)
    }

    /// An explicit destination `[page /View numbers...]` (12.3.2.2). The
    /// page is a reference to a page object; an integer, which the
    /// standard keeps for remote destinations, is read as a 0-based index
    /// when it falls within the document, as the major readers do.
    fn explicit(&self, items: &[Object]) -> Result<Target> {
        let index = match items.first() {
            Some(Object::Reference(r)) => self.pages.get(r).copied(),
            Some(Object::Integer(i)) => usize::try_from(*i).ok().filter(|&i| i < self.page_count),
            _ => None,
        };
        Ok(match index {
            Some(index) => Target::Page {
                index,
                view: self.view(items.get(1..).unwrap_or_default())?,
            },
            None => unsupported(MISSING_PAGE),
        })
    }

    /// The view after the page of an explicit destination (12.3.2.2).
    /// Missing or unknown: [`View::Xyz`] with nothing set.
    fn view(&self, items: &[Object]) -> Result<View> {
        let keep = View::Xyz {
            left: None,
            top: None,
            zoom: None,
        };
        let Some((Object::Name(kind), args)) = items.split_first() else {
            return Ok(keep);
        };
        let arg = |i: usize| match args.get(i) {
            Some(arg) => number(&self.doc, arg),
            None => Ok(None),
        };
        Ok(match kind.0.as_slice() {
            b"XYZ" => View::Xyz {
                left: arg(0)?,
                top: arg(1)?,
                // "A zoom value of 0 has the same meaning as a null value."
                zoom: arg(2)?.filter(|&z| z != 0.0),
            },
            b"Fit" => View::Fit,
            b"FitH" => View::FitH { top: arg(0)? },
            b"FitV" => View::FitV { left: arg(0)? },
            b"FitR" => match rect_of(&self.doc, args.get(..4).unwrap_or_default())? {
                Some(rect) => View::FitR { rect },
                None => keep,
            },
            b"FitB" => View::FitB,
            b"FitBH" => View::FitBH { top: arg(0)? },
            b"FitBV" => View::FitBV { left: arg(0)? },
            _ => keep,
        })
    }

    /// A named destination: `/Dests` of the catalog first, keyed by name
    /// (PDF 1.1), then the `/Dests` name tree, keyed by string (7.9.6).
    /// Either spelling of the name is looked up in both.
    fn named(&mut self, key: &[u8]) -> Result<Target> {
        if let Some(target) = self.followed.get(key) {
            return Ok(target.clone());
        }
        let old = self
            .old_dests
            .as_ref()
            .and_then(|d| d.get(&Name(key.to_vec())))
            .cloned();
        let value = match old {
            Some(value) => Some(value),
            None => self.name_tree()?.get(key).cloned(),
        };
        let Some(value) = value else {
            return Ok(unsupported(UNKNOWN_NAME));
        };
        let target = match readable(&self.doc, &value)? {
            Some(value) => self.explicit_or_d(value)?,
            None => unsupported(MALFORMED),
        };
        self.budget
            .spend(size_of::<(Vec<u8>, Target)>().saturating_add(key.len()))?;
        self.followed.insert(key.to_vec(), target.clone());
        Ok(target)
    }

    /// The entries of the `/Dests` name tree, read once (7.9.6). Every
    /// node is visited once and `/Limits` is ignored, so a tree with
    /// wrong limits or a cycle still gives what it holds; depth and
    /// entries are capped. The first value of a key wins. A limit met once is
    /// met by every name after it: half a tree would pass names for unknown.
    fn name_tree(&mut self) -> Result<&BTreeMap<Vec<u8>, Object>> {
        let names = match self.names.take() {
            Some(names) => names,
            None => self.read_name_tree(),
        };
        self.names.insert(names).as_ref().map_err(Clone::clone)
    }

    fn read_name_tree(&mut self) -> Result<BTreeMap<Vec<u8>, Object>> {
        let doc = &self.doc;
        let mut names = BTreeMap::new();
        let mut visited = HashSet::new();
        let mut stack: Vec<(Object, usize)> =
            self.name_tree.take().into_iter().map(|r| (r, 0)).collect();
        while let Some((node, depth)) = stack.pop() {
            if names.len() >= MAX_NAME_TREE_ENTRIES {
                break;
            }
            let Some(node) = node_dict(doc, node, &mut visited)? else {
                continue;
            };
            if let Some(Object::Array(pairs)) = entry(doc, &node, "Names")? {
                for [key, value] in pairs.as_chunks::<2>().0 {
                    if names.len() >= MAX_NAME_TREE_ENTRIES {
                        break;
                    }
                    let Object::String(key) = key else {
                        continue;
                    };
                    if let Entry::Vacant(slot) = names.entry(key.clone()) {
                        self.budget.spend_pair(key, value)?;
                        slot.insert(value.clone());
                    }
                }
            }
            if depth + 1 < MAX_NAME_TREE_DEPTH {
                if let Some(Object::Array(kids)) = entry(doc, &node, "Kids")? {
                    for kid in &kids {
                        self.budget.spend(kid.footprint())?;
                    }
                    stack.extend(kids.into_iter().rev().map(|kid| (kid, depth + 1)));
                }
            }
        }
        Ok(names)
    }
}

fn unsupported(reason: &str) -> Target {
    Target::Unsupported(reason.to_string())
}

/// A `/URI` action's address (12.6.4.8): rendered only for the schemes
/// of [`URI_SCHEMES`], never opened. The standard asks for 7-bit ASCII;
/// any byte outside visible ASCII is percent-encoded (RFC 3986, 2.1), so
/// that the address shown is the address followed: no invisible,
/// direction-reversing or look-alike character survives. Control
/// characters, read as UTF-8, make it malformed.
fn uri(bytes: &[u8]) -> Target {
    if String::from_utf8_lossy(bytes).chars().any(char::is_control) {
        return unsupported(MALFORMED);
    }
    let text = percent_encoded(bytes);
    // RFC 3986, 3.1: ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"
    let scheme = text.split_once(':').map(|(s, _)| s).filter(|s| {
        s.starts_with(|c: char| c.is_ascii_alphabetic())
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    match scheme {
        None => unsupported(RELATIVE_URI),
        Some(s) if URI_SCHEMES.iter().any(|k| s.eq_ignore_ascii_case(k)) => Target::Uri(text),
        Some(s) if s.len() <= MAX_SCHEME_LEN => {
            Target::Unsupported(format!("{}:", s.to_ascii_lowercase()))
        }
        Some(_) => unsupported(MALFORMED),
    }
}

/// `bytes` with every byte outside visible ASCII (`!` to `~`) written as
/// `%XX` (RFC 3986, 2.1). A `%` already there is kept as written.
fn percent_encoded(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if b.is_ascii_graphic() {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_strings_are_decoded_by_their_byte_order_mark() {
        // UTF-16BE "Été ✓" with its BOM.
        let utf16 = [
            0xFE, 0xFF, 0x00, 0xC9, 0x00, 0x74, 0x00, 0xE9, 0x00, 0x20, 0x27, 0x13,
        ];
        assert_eq!(text_string(&utf16), "Été ✓");
        // A surrogate pair, then a lone trailing byte, which is dropped.
        assert_eq!(
            text_string(&[0xFE, 0xFF, 0xD8, 0x3D, 0xDE, 0x00, 0x41]),
            "😀"
        );
        // An unpaired surrogate.
        assert_eq!(
            text_string(&[0xFE, 0xFF, 0xD8, 0x3D, 0x00, 0x41]),
            "\u{FFFD}A"
        );
        assert_eq!(text_string(&[0xEF, 0xBB, 0xBF, 0xC3, 0xA9]), "é");
        assert_eq!(text_string(b"plain"), "plain");
        assert_eq!(text_string(&[]), "");
        assert_eq!(text_string(&[0xFE, 0xFF]), "");
    }

    #[test]
    fn pdf_doc_encoding_follows_annex_d() {
        assert_eq!(text_string(&[0x80, 0x92, 0xA0, 0xE9]), "•™€é");
        assert_eq!(text_string(&[0x18, 0x1F]), "˘˜");
        assert_eq!(text_string(&[0x9F, 0xAD, 0x7F, 0x00]), "\u{FFFD}".repeat(4));
        assert_eq!(text_string(b"a\tb\nc\rd"), "a\tb\nc\rd");
        // Every byte decodes to something: no panic on the whole range.
        let all: Vec<u8> = (0..=255).collect();
        assert_eq!(text_string(&all).chars().count(), 256);
    }

    #[test]
    fn language_escapes_are_removed() {
        // UTF-16BE: ESC "fr" ESC "Oui".
        let bytes = [
            0xFE, 0xFF, 0x00, 0x1B, 0x00, 0x66, 0x00, 0x72, 0x00, 0x1B, 0x00, 0x4F, 0x00, 0x75,
            0x00, 0x69,
        ];
        assert_eq!(text_string(&bytes), "Oui");
        assert_eq!(text_string(b"\xEF\xBB\xBFa\x1bb"), "ab");
    }

    #[test]
    fn only_web_and_mail_addresses_are_followed() {
        let followed = |s: &str| uri(s.as_bytes());
        assert_eq!(
            followed("https://example.org/"),
            Target::Uri("https://example.org/".into())
        );
        assert_eq!(followed("HTTP://x"), Target::Uri("HTTP://x".into()));
        assert_eq!(followed("mailto:a@b"), Target::Uri("mailto:a@b".into()));
        assert_eq!(followed("javascript:alert(1)"), unsupported("javascript:"));
        assert_eq!(followed("FILE:///etc/passwd"), unsupported("file:"));
        assert_eq!(followed("page2.html"), unsupported(RELATIVE_URI));
        assert_eq!(followed(" https://x"), unsupported(RELATIVE_URI));
        assert_eq!(followed("https://x\n"), unsupported(MALFORMED));
        assert_eq!(followed("http://\u{1b}[2J"), unsupported(MALFORMED));
        assert_eq!(
            followed(&format!("{}:x", "a".repeat(40))),
            unsupported(MALFORMED)
        );
    }

    /// Every single byte after a web address: the result is malformed or
    /// visible ASCII, never anything else (C1 bytes such as 0x85 or 0x9B
    /// are not UTF-8, so they pass the control check and are encoded).
    #[test]
    fn a_rendered_address_is_always_visible_ascii() {
        for b in 0..=255u8 {
            let mut bytes = b"http://x/".to_vec();
            bytes.push(b);
            match uri(&bytes) {
                Target::Uri(out) => {
                    assert!(out.bytes().all(|c| c.is_ascii_graphic()), "{b:#04x}: {out}");
                }
                other => assert_eq!(other, unsupported(MALFORMED), "{b:#04x}"),
            }
        }
    }

    /// An address is shown before it is opened (session v0.6.0-B): what is
    /// shown must be what would be followed. Everything outside visible
    /// ASCII is percent-encoded (RFC 3986, 2.1), so that no invisible,
    /// direction-reversing or look-alike character survives.
    #[test]
    fn an_address_cannot_be_disguised() {
        let followed = |s: &str| uri(s.as_bytes());
        let uri_of = |s: &str| Target::Uri(s.into());
        // Right-to-left override: "https://exa\u{202E}gro.elpmaxe" would
        // read "https://exaexample.org" on screen.
        assert_eq!(
            followed("https://exa\u{202E}gro.elpmaxe"),
            uri_of("https://exa%E2%80%AEgro.elpmaxe")
        );
        assert_eq!(
            followed("https://bank.example\u{200B}.evil.test/"),
            uri_of("https://bank.example%E2%80%8B.evil.test/")
        );
        assert_eq!(
            followed("https://ok.test evil.test"),
            uri_of("https://ok.test%20evil.test")
        );
        // Cyrillic "а" that looks like a Latin "a".
        assert_eq!(
            followed("https://p\u{0430}ypal.test/"),
            uri_of("https://p%D0%B0ypal.test/")
        );
        assert_eq!(
            followed("https://fr.wikipedia.org/wiki/Été"),
            uri_of("https://fr.wikipedia.org/wiki/%C3%89t%C3%A9")
        );
        // Bytes that are not UTF-8 are encoded as they are.
        assert_eq!(uri(b"http://x/\xff"), uri_of("http://x/%FF"));
        // Visible ASCII, already encoded or not, is left as written.
        let plain = "https://example.org/a%20b?q=1&r=[2]#~x";
        assert_eq!(followed(plain), uri_of(plain));
        // Whatever is rendered is visible ASCII.
        for input in [
            "mailto:é@x",
            "http://\u{2066}x\u{2069}",
            "https://\u{FEFF}x",
        ] {
            let out = followed(input);
            assert!(
                matches!(&out, Target::Uri(u) if u.bytes().all(|b| b.is_ascii_graphic())),
                "{input}: {out:?}"
            );
        }
    }
}
