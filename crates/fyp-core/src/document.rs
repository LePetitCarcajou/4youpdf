//! Document access: opens a file through its cross-reference table and reads
//! objects on demand (ISO 32000-2, 7.5 and 7.7), including objects stored
//! in object streams (7.5.7).
//!
//! Opening tries the declared table first and checks that every object it
//! lists is really where it says. When the table is missing, unreadable or
//! wrong, the index is rebuilt by scanning the file ([`crate::recover`]);
//! [`Document::reconstructed`] then tells why. A repaired file never passes
//! for a sound one.
//!
//! An encrypted file (ISO 32000-2, 7.6) is deciphered transparently: the
//! `/Encrypt` dictionary is read when the document opens, with the empty
//! password unless [`Document::open_with_password`] gives another, and
//! every string and stream handed out by [`Document::get`] is in the
//! clear. [`Document::encryption`] says whether that happened and how the
//! file was protected.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use crate::encryption::{Crypt, Encryption};
use crate::filters::{self, DecodeBudget, DecodeLimits, Spent};
use crate::lexer::{is_delimiter, is_whitespace, Lexer, Token};
use crate::object::{Dict, Name, ObjRef, Object};
use crate::parser::find;
use crate::parser::Parser;
use crate::recover;
use crate::version::{self, PdfVersion};
use crate::xref::{Xref, XrefEntry};
use crate::{Error, Result};

/// A PDF file opened through its cross-reference table. Objects are parsed
/// lazily from the borrowed input.
#[derive(Debug)]
pub struct Document<'a> {
    input: &'a [u8],
    version: PdfVersion,
    xref: Xref,
    limits: DecodeLimits,
    /// Why the declared cross-reference table was replaced by a scan of
    /// the file, if it was.
    reconstructed: Option<Error>,
    /// Offset of the newest section when `startxref` pointed elsewhere
    /// and the section was found nearby (see [`locate_section`]).
    relocated_startxref: Option<usize>,
    /// The security handler, when the file is encrypted.
    crypt: Option<Crypt>,
    /// Object streams already decoded. Decoding one is the expensive part;
    /// parsing an object out of it is cheap.
    object_streams: Mutex<StreamCache>,
    /// See [`Document::text_read`].
    text_read: AtomicUsize,
}

/// How many bytes filters go through while the parser reads one: decoding
/// counts that much less in [`Document::text_read`]. Measured in release on
/// 28 December 2026: some 30 MB/s for the parser, several hundred for
/// `/FlateDecode`; 8 is on the safe side of that. Data made on purpose can be
/// slower to inflate (empty deflate blocks), and is then under-counted.
const DECODING_SPEED: usize = 8;

/// Most bytes one operation goes through ([`Document::text_read`]): a fixed
/// part, four times the longest object of an object stream, about a second
/// of parsing, and a share for the size of the file. Without it, every page
/// of a small file can name one object that takes megabytes to read.
///
/// Checked around each read: one read alone may go past it, by what decoding
/// one object stream takes.
const MAX_TEXT: usize = 32 << 20;
const TEXT_FACTOR: usize = 16;

/// Bytes of decoded object streams that may be decoded a second time after
/// leaving the cache, as a multiple of [`DecodeLimits::max_retained`]. A
/// document whose object streams fit in the cache never decodes one twice,
/// and one that is read in full a dozen times stays under this; a page
/// tree going round streams that do not fit together would decode hundreds
/// of megabytes per page.
///
/// The same multiple of the file bounds what the filters take in meanwhile.
/// Streams read again only because they do not fit in the cache meet the
/// first bound first; those that are long to decode into nothing, this one.
const RELOAD_FACTOR: usize = 16;

/// Most bytes of an object stream one object may span: 4 times the largest
/// of the corpus (2 MB, qpdf `many-nulls.pdf`). Once parsed, an object takes
/// up to some 150 times its text (`[<<//>><<//>>...]`), and the text of a
/// compressed one costs next to nothing in the file.
const MAX_COMPRESSED_OBJECT: usize = 8 << 20;

/// Most memory an object takes for a byte of its text: a tree node and more
/// for the three bytes of `/ 0` or the four of `<<//`, rounded up.
const MOST_EXPANSION: usize = 512;

/// See [`Document::expansion_cap`]. In a sound file made of nothing but
/// small compressed dictionaries, such as the structure tree of a tagged
/// document, objects take some 20 times their text and the text deflates
/// some 6 times.
const EXPANSION_FACTOR: usize = 128;

/// The object streams a document keeps decoded, and the reason why the
/// others could not be: a stream that fails is not decoded again for the
/// next object it should hold. Bounded in bytes; the least recently used
/// leaves first.
#[derive(Debug, Clone)]
struct StreamCache {
    slots: BTreeMap<u32, Slot>,
    /// Object numbers of `slots` by [`Slot::used`], oldest first.
    order: BTreeMap<u64, u32>,
    clock: u64,
    /// Sum of [`Slot::weight`], never above `max_retained`.
    retained: usize,
    max_retained: usize,
    /// Streams decoded at least once, and what may still be spent on the
    /// first decoding of the others. What a caller let go of is decoded
    /// again for free ([`StreamCache::shrink`]): a document kept open for
    /// hours does not wear out, as long as its object streams fit in the
    /// cache together.
    loaded: BTreeSet<u32>,
    first_loads: DecodeBudget,
    /// Streams that left the cache, and what may still be spent on decoding
    /// such streams again.
    evicted: BTreeSet<u32>,
    reloads: DecodeBudget,
}

#[derive(Debug, Clone)]
struct Slot {
    stream: Result<Arc<ObjectStream>>,
    weight: usize,
    used: u64,
}

impl StreamCache {
    fn new(input_len: usize, limits: DecodeLimits) -> StreamCache {
        let max_retained = limits.max_retained;
        StreamCache {
            slots: BTreeMap::new(),
            order: BTreeMap::new(),
            clock: 0,
            retained: 0,
            max_retained,
            loaded: BTreeSet::new(),
            first_loads: DecodeBudget::new(input_len, limits),
            evicted: BTreeSet::new(),
            reloads: DecodeBudget::of(Spent {
                taken: input_len.saturating_mul(RELOAD_FACTOR),
                given: max_retained.saturating_mul(RELOAD_FACTOR),
            }),
        }
    }

    /// The outcome of loading `num`, if it is still known. An error when it
    /// is not and too much has been decoded already.
    fn get(&mut self, num: u32) -> Option<Result<Arc<ObjectStream>>> {
        if let Some(slot) = self.slots.get_mut(&num) {
            self.order.remove(&slot.used);
            self.clock += 1;
            slot.used = self.clock;
            self.order.insert(self.clock, num);
            return Some(slot.stream.clone());
        }
        let allowed = if self.evicted.contains(&num) {
            self.reloads
                .check("object streams decoded again after leaving the cache")
        } else if self.loaded.contains(&num) {
            Ok(())
        } else {
            self.first_loads
                .check("the object streams decoded for this document")
        };
        allowed.err().map(Err)
    }

    /// Remember the outcome of loading `num`, which cost `spent`, making room
    /// for it first.
    fn insert(&mut self, num: u32, stream: Result<Arc<ObjectStream>>, spent: Spent) {
        let weight = match &stream {
            Ok(stream) => stream.weight(),
            Err(error) => error_weight(error),
        };
        let spent = Spent {
            given: spent.given.max(weight),
            ..spent
        };
        if self.evicted.contains(&num) {
            self.reloads.spend(spent);
        } else if self.loaded.insert(num) {
            self.first_loads.spend(spent);
        }
        // Two threads may have loaded the same stream.
        self.remove(num);
        while self.retained.saturating_add(weight) > self.max_retained {
            let Some((_, &oldest)) = self.order.first_key_value() else {
                // Heavier than the whole cache: only an error can be
                // (`ObjectStream::from_decoded` checks), under a tiny limit.
                return;
            };
            self.remove(oldest);
            self.evicted.insert(oldest);
        }
        self.clock += 1;
        self.order.insert(self.clock, num);
        self.retained += weight;
        self.slots.insert(
            num,
            Slot {
                stream,
                weight,
                used: self.clock,
            },
        );
    }

    /// Let go of the least recently used streams until at most `max` bytes
    /// are kept. Asked for by the caller, not forced by the file: loading
    /// them again is not held against the document.
    fn shrink(&mut self, max: usize) {
        while self.retained > max {
            let Some((_, &oldest)) = self.order.first_key_value() else {
                return;
            };
            self.remove(oldest);
        }
    }

    fn remove(&mut self, num: u32) {
        if let Some(slot) = self.slots.remove(&num) {
            self.order.remove(&slot.used);
            self.retained = self.retained.saturating_sub(slot.weight);
        }
    }
}

/// What a remembered error costs: its texts may quote the file (a filter
/// name, for one).
fn error_weight(error: &Error) -> usize {
    size_of::<Slot>().saturating_add(error.to_string().len())
}

/// A decoded object stream (ISO 32000-2, 7.5.7): its data and, for each
/// object it holds, the object number and the absolute offset in `data`.
#[derive(Debug)]
pub(crate) struct ObjectStream {
    pub(crate) data: Vec<u8>,
    pub(crate) objects: Vec<(u32, usize)>,
    /// First offset listed for each object number, for the lookup by
    /// number when the index in the table is wrong. Keeps that fallback
    /// logarithmic on streams holding tens of thousands of objects.
    pub(crate) by_number: BTreeMap<u32, usize>,
}

/// Memory taken by one pair `objnum offset` of an object stream's header:
/// 16 bytes in `objects`, and up to some 30 in `by_number`.
const PAIR_WEIGHT: usize = 48;

impl ObjectStream {
    /// Bytes this stream keeps in memory, its index included.
    fn weight(&self) -> usize {
        self.data
            .len()
            .saturating_add(self.objects.len().saturating_mul(PAIR_WEIGHT))
    }

    /// What [`ObjectStream::from_decoded`] costs, counted as bytes decoded:
    /// at least the memory of the index, [`PAIR_WEIGHT`] for the four bytes
    /// a pair takes, kept or not. Reading pairs is slower than inflating them.
    pub(crate) fn header_cost(decoded: &[u8], first: usize) -> usize {
        if first > decoded.len() {
            return 0;
        }
        first.saturating_mul(PAIR_WEIGHT / 4)
    }

    /// Read the header of decoded object-stream data: `count` pairs
    /// `objnum offset`, offsets relative to `first` (ISO 32000-2, 7.5.7).
    /// A stream that would weigh more than `max_weight` bytes, index
    /// included, is an [`Error::LimitExceeded`].
    pub(crate) fn from_decoded(
        stream_num: u32,
        mut decoded: Vec<u8>,
        count: usize,
        first: usize,
        max_weight: usize,
    ) -> Result<ObjectStream> {
        let bad = |message: &str| Error::BadObjectStream {
            stream_num,
            message: message.into(),
        };
        if first > decoded.len() {
            return Err(bad("/First lies beyond the decoded data"));
        }
        // `count` comes from the file: never allocate from it. Each pair
        // consumes input, and the loop stops at the first token that is not
        // a pair, so it is bounded by the header's size.
        // A pair takes four bytes of header at least but far more in memory:
        // the index counts in the weight of the stream.
        let too_heavy = || Error::LimitExceeded {
            limit: max_weight,
            what: "a decoded object stream and its index",
        };
        let max_pairs = max_weight
            .checked_sub(decoded.len())
            .ok_or_else(too_heavy)?
            / PAIR_WEIGHT;
        let mut lexer = Lexer::new(decoded.get(..first).unwrap_or_default());
        let mut objects = Vec::new();
        for _ in 0..count {
            lexer.skip_whitespace_and_comments();
            let Token::Integer(num) = lexer.next_token()? else {
                break;
            };
            lexer.skip_whitespace_and_comments();
            let Token::Integer(rel) = lexer.next_token()? else {
                return Err(bad("object number without offset in the header"));
            };
            let num = u32::try_from(num).map_err(|_| bad("object number out of range"))?;
            let offset = usize::try_from(rel)
                .ok()
                .and_then(|rel| first.checked_add(rel))
                .filter(|&o| o <= decoded.len())
                .ok_or_else(|| bad(&format!("offset of object {num} lies beyond the data")))?;
            if objects.len() >= max_pairs {
                return Err(too_heavy());
            }
            objects.push((num, offset));
        }
        let mut by_number = BTreeMap::new();
        for &(num, offset) in &objects {
            by_number.entry(num).or_insert(offset);
        }
        // Vectors grow by doubling: give back what the weight ignores.
        decoded.shrink_to_fit();
        objects.shrink_to_fit();
        Ok(ObjectStream {
            data: decoded,
            objects,
            by_number,
        })
    }
}

impl Clone for Document<'_> {
    fn clone(&self) -> Self {
        Document {
            input: self.input,
            version: self.version,
            xref: self.xref.clone(),
            limits: self.limits,
            reconstructed: self.reconstructed.clone(),
            relocated_startxref: self.relocated_startxref,
            crypt: self.crypt.clone(),
            object_streams: Mutex::new(self.cache().clone()),
            text_read: AtomicUsize::new(self.text_read()),
        }
    }
}

/// A document read by one operation, whose time is bounded: past a limit that
/// grows with the size of the file, every object asked for is an
/// [`Error::LimitExceeded`]. Copies share the bound, which starts at
/// [`Document::reading`]. What other threads read from the document meanwhile
/// counts towards it.
#[derive(Debug, Clone, Copy)]
pub struct Reading<'d, 'a> {
    doc: &'d Document<'a>,
    /// [`Document::text_read`] when the operation started.
    start: usize,
    cap: usize,
}

impl<'d, 'a> Reading<'d, 'a> {
    /// The document, to read without this bound.
    pub fn document(&self) -> &'d Document<'a> {
        self.doc
    }

    /// [`Document::get`], within the bound.
    pub fn get(&self, r: ObjRef) -> Result<Option<Object>> {
        // Before too: a caller may pass over the error and ask again.
        self.check()?;
        let found = self.doc.get(r);
        // Whatever was found: a broken object takes as long to read.
        self.check()?;
        found
    }

    /// [`Document::resolve`], within the bound.
    pub fn resolve(&self, obj: &Object) -> Result<Object> {
        match obj {
            Object::Reference(r) => Ok(self.get(*r)?.unwrap_or(Object::Null)),
            other => Ok(other.clone()),
        }
    }

    /// [`Document::catalog`], within the bound.
    pub fn catalog(&self) -> Result<Dict> {
        self.check()?;
        let catalog = self.doc.catalog();
        self.check()?;
        catalog
    }

    fn check(&self) -> Result<()> {
        if self.doc.text_read().wrapping_sub(self.start) > self.cap {
            return Err(Error::LimitExceeded {
                limit: self.cap,
                what: "the text this operation reads",
            });
        }
        Ok(())
    }
}

impl<'a> Document<'a> {
    /// Check the header, then load the cross-reference chain announced by
    /// the last `startxref`, under the default [`DecodeLimits`]. Falls back
    /// to scanning the file when that chain cannot be used.
    pub fn open(input: &'a [u8]) -> Result<Document<'a>> {
        Document::open_with_limits(input, DecodeLimits::default())
    }

    /// Same as [`Document::open`] with explicit limits, applied to every
    /// stream decoded on behalf of the document (cross-reference streams,
    /// object streams, [`Document::decoded`]).
    pub fn open_with_limits(input: &'a [u8], limits: DecodeLimits) -> Result<Document<'a>> {
        Document::open_with(input, limits, b"")
    }

    /// Same as [`Document::open`] for an encrypted file whose user or
    /// owner password is not empty. The password is taken as bytes: for
    /// revisions 2 to 4 they are used as is (PDFDocEncoding, 7.6.4.3.2),
    /// for revisions 5 and 6 they must be UTF-8 (7.6.4.3.3).
    pub fn open_with_password(input: &'a [u8], password: &[u8]) -> Result<Document<'a>> {
        Document::open_with(input, DecodeLimits::default(), password)
    }

    /// The general form of [`Document::open`]: explicit limits and password.
    ///
    /// Fails with [`Error::BadHeader`] when the input is not a PDF at all,
    /// with [`Error::Unrecoverable`] when the declared table is unusable
    /// and the file holds no object to rebuild one from, with
    /// [`Error::BadEncryption`] when the file says it is encrypted but its
    /// `/Encrypt` dictionary cannot be used, and with
    /// [`Error::WrongPassword`] when `password` opens nothing.
    pub fn open_with(
        input: &'a [u8],
        limits: DecodeLimits,
        password: &[u8],
    ) -> Result<Document<'a>> {
        let info = version::quick_info(input)?;
        let mut relocated_startxref = None;
        let declared = match info.startxref {
            None => Err(Error::MissingStartxref),
            Some(startxref) => {
                let start = locate_section(input, startxref, info.header_offset);
                if start != startxref {
                    relocated_startxref = Some(start);
                }
                Xref::parse_with_limits(input, start, limits)
                    .and_then(|xref| verify(input, &xref).map(|()| xref))
            }
        };
        let (xref, reconstructed) = match declared {
            Ok(xref) => (xref, None),
            Err(declared) => {
                relocated_startxref = None;
                match recover::reconstruct(input, limits) {
                    Some(xref) => (xref, Some(declared)),
                    None => {
                        return Err(Error::Unrecoverable {
                            declared: Box::new(declared),
                        })
                    }
                }
            }
        };
        let mut doc = Document {
            input,
            version: info.version,
            xref,
            limits,
            reconstructed,
            relocated_startxref,
            crypt: None,
            object_streams: Mutex::new(StreamCache::new(input.len(), limits)),
            text_read: AtomicUsize::new(0),
        };
        // With `crypt` still unset, `resolve` returns the `/Encrypt`
        // dictionary as stored, which is what the handler needs (7.6.3).
        let crypt = Crypt::open(doc.trailer(), |o| doc.resolve(o), password)?;
        doc.crypt = crypt;
        Ok(doc)
    }

    /// Offset of the cross-reference section actually read when the
    /// declared `startxref` pointed at something else and the section was
    /// found nearby (offsets off by a few bytes, junk before the header).
    /// `None` when `startxref` was right, or when the file was scanned
    /// ([`Document::reconstructed`]). Such a file is not sound; callers
    /// that report on a file should say so.
    pub fn relocated_startxref(&self) -> Option<usize> {
        self.relocated_startxref
    }

    /// How the file is encrypted, or `None` for a file stored in the
    /// clear. When `Some`, every object [`Document::get`] returns has
    /// already been deciphered.
    pub fn encryption(&self) -> Option<Encryption> {
        self.crypt.as_ref().map(Crypt::info)
    }

    /// Why the cross-reference table was rebuilt by scanning the file
    /// ([`crate::recover`]), or `None` when the declared table was used as
    /// found. A repaired file must never pass for a sound one: callers that
    /// report on a file should show this.
    pub fn reconstructed(&self) -> Option<&Error> {
        self.reconstructed.as_ref()
    }

    /// Version declared in the header.
    pub fn version(&self) -> PdfVersion {
        self.version
    }

    /// Limits applied when decoding streams for this document.
    pub fn limits(&self) -> DecodeLimits {
        self.limits
    }

    /// Most memory one operation may spend on the objects of this document
    /// that it keeps or writes. Compressed objects cost next to nothing in
    /// the file, any number of table entries may lead to the same one, and
    /// pages share what they inherit: a few kilobytes can stand for
    /// gigabytes. A sound file, whose objects are all counted once or a few
    /// times, stays far below.
    pub(crate) fn expansion_cap(&self) -> usize {
        Document::expansion_cap_of(std::slice::from_ref(self))
    }

    /// [`Document::expansion_cap`] of an operation on several documents.
    /// Each brings a share for its size, but the fixed part counts once:
    /// tiny files, however many, get no more than one.
    pub(crate) fn expansion_cap_of(documents: &[Document<'_>]) -> usize {
        let fixed = documents
            .iter()
            .map(|doc| doc.limits.max_retained / 2)
            .max()
            .unwrap_or(0);
        documents.iter().fold(fixed, |cap, doc| {
            cap.saturating_add(doc.input.len().saturating_mul(EXPANSION_FACTOR))
        })
    }

    /// Most text one operation goes through, see [`MAX_TEXT`].
    pub(crate) fn text_cap(&self) -> usize {
        self.input
            .len()
            .saturating_mul(TEXT_FACTOR)
            .saturating_add(MAX_TEXT)
    }

    /// Start an operation that reads many objects: see [`Reading`].
    pub fn reading(&self) -> Reading<'_, 'a> {
        Reading {
            doc: self,
            start: self.text_read(),
            cap: self.text_cap(),
        }
    }

    /// Let go of the decoded object streams this document keeps, to make
    /// room while it stays open unused. Reading an object they hold decodes
    /// them again.
    pub fn release_decoded(&self) {
        self.shrink_decoded(0);
    }

    /// [`Document::release_decoded`], but for the `max` bytes most recently
    /// used.
    pub(crate) fn shrink_decoded(&self, max: usize) {
        self.cache().shrink(max);
    }

    /// Bytes of decoded object streams kept now.
    pub(crate) fn decoded_kept(&self) -> usize {
        self.cache().retained
    }

    /// What reading objects has cost since the document opened, in bytes gone
    /// through, wrapping around: those parsed, those looked at to tell where
    /// an object ends, those of a remembered error handed out again, and a
    /// share of those decoded ([`DECODING_SPEED`]).
    ///
    /// Only the difference between two readings means something: it is how a
    /// caller that reads many objects bounds its time ([`Reading`]). The
    /// size of what it gets does not tell: megabytes may be gone through for
    /// an object that ends in an error, or for a few bytes after white space,
    /// and only the document sees them go by. Counting never changes what is
    /// read. One counter for the whole document: what another thread reads
    /// meanwhile is in the difference too.
    pub(crate) fn text_read(&self) -> usize {
        self.text_read.load(Ordering::Relaxed)
    }

    fn count_text(&self, bytes: usize) {
        self.text_read.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Trailer of the newest cross-reference section (ISO 32000-2, 7.5.5).
    pub fn trailer(&self) -> &Dict {
        self.xref.trailer()
    }

    /// Cross-reference table merged across incremental updates.
    pub fn xref(&self) -> &Xref {
        &self.xref
    }

    /// Read object `r` where the table says it is: at a byte offset, or
    /// inside an object stream.
    ///
    /// `Ok(None)` when the table does not list `r` as stored with that
    /// generation: such a reference denotes the null object
    /// (ISO 32000-2, 7.3.10). If the object found at the offset is not `r`,
    /// the table is wrong and this is an [`Error::Syntax`].
    pub fn get(&self, r: ObjRef) -> Result<Option<Object>> {
        match self.xref.get(r.num) {
            Some(XrefEntry::InUse { offset, gen }) if gen == r.gen => {
                self.parse_at(offset, r).map(Some)
            }
            // Compressed objects always have generation 0 (7.5.8.3).
            Some(XrefEntry::InStream { stream_num, index }) if r.gen == 0 => {
                self.get_compressed(r.num, stream_num, index).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// Follow `obj` one level if it is a reference; a reference to a missing
    /// object gives `null`. Any other object is returned unchanged.
    pub fn resolve(&self, obj: &Object) -> Result<Object> {
        match obj {
            Object::Reference(r) => Ok(self.get(*r)?.unwrap_or(Object::Null)),
            other => Ok(other.clone()),
        }
    }

    /// Decoded data of a stream object: its `/Filter` chain applied under
    /// the document's limits, indirect `/Filter` and `/DecodeParms` values
    /// resolved. Anything but a stream is [`Error::BadStructure`].
    pub fn decoded(&self, obj: &Object) -> Result<Vec<u8>> {
        match obj {
            Object::Stream { dict, data } => {
                filters::decode_stream_with(dict, data, |o| self.resolve(o), self.limits)
            }
            _ => Err(structure("not a stream")),
        }
    }

    /// Document catalog, the trailer's `/Root` (ISO 32000-2, 7.7.2).
    pub fn catalog(&self) -> Result<Dict> {
        let root = self
            .trailer()
            .get(&Name::new("Root"))
            .ok_or_else(|| structure("trailer has no /Root"))?;
        self.resolve_dict(root, "/Root")
    }

    /// Number of pages: `/Count` of the root of the page tree
    /// (ISO 32000-2, 7.7.3.2).
    pub fn page_count(&self) -> Result<usize> {
        let catalog = self.catalog()?;
        let pages = catalog
            .get(&Name::new("Pages"))
            .ok_or_else(|| structure("catalog has no /Pages"))?;
        let pages = self.resolve_dict(pages, "/Pages")?;
        let count = pages
            .get(&Name::new("Count"))
            .ok_or_else(|| structure("page tree root has no /Count"))?;
        self.resolve(count)?
            .as_i64()
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| structure("page tree /Count is not a non-negative integer"))
    }

    fn resolve_dict(&self, obj: &Object, what: &str) -> Result<Dict> {
        match self.resolve(obj)? {
            Object::Dict(dict) => Ok(dict),
            _ => Err(structure(format!("{what} is not a dictionary"))),
        }
    }

    /// Parse the indirect object at `offset`, check it is `r`, and
    /// decipher it when the file is encrypted.
    fn parse_at(&self, offset: usize, r: ObjRef) -> Result<Object> {
        if offset >= self.input.len() {
            return Err(Error::BadXref {
                offset,
                message: format!("object {} {} lies beyond end of file", r.num, r.gen),
            });
        }
        let mut parser = Parser::at(self.input, offset);
        let parsed = parser.parse_indirect();
        self.count_text(parser.reached().saturating_sub(offset));
        let (found, obj) = parsed?;
        if found != r {
            return Err(Error::Syntax {
                offset,
                message: format!(
                    "xref points to object {} {}, found {} {}",
                    r.num, r.gen, found.num, found.gen
                ),
            });
        }
        Ok(match &self.crypt {
            Some(crypt) => crypt.decrypt_object(r, obj),
            None => obj,
        })
    }

    /// Like [`Document::resolve`], but only for objects stored at a byte
    /// offset. Used while loading an object stream, whose dictionary must
    /// not depend on another object stream (7.5.7: object streams cannot
    /// be nested); a reference into one gives `null`.
    fn resolve_top_level(&self, obj: &Object) -> Result<Object> {
        match obj {
            Object::Reference(r) => match self.xref.get(r.num) {
                Some(XrefEntry::InUse { offset, gen }) if gen == r.gen => self.parse_at(offset, *r),
                _ => Ok(Object::Null),
            },
            other => Ok(other.clone()),
        }
    }

    /// Object `num`, the `index`-th object of object stream `stream_num`.
    fn get_compressed(&self, num: u32, stream_num: u32, index: u32) -> Result<Object> {
        let stream = self.object_stream(stream_num)?;
        let bad = |message: String| Error::BadObjectStream {
            stream_num,
            message,
        };
        let at_index = usize::try_from(index)
            .ok()
            .and_then(|i| stream.objects.get(i))
            .filter(|(n, _)| *n == num);
        // Tolerance: an index that does not match is a writer's slip; the
        // object number list is authoritative (7.5.7).
        let offset = at_index
            .map(|&(_, offset)| offset)
            .or_else(|| stream.by_number.get(&num).copied())
            .ok_or_else(|| bad(format!("does not hold object {num}")))?;
        let end = offset.saturating_add(MAX_COMPRESSED_OBJECT);
        let cut = stream.data.get(..end);
        let mut parser = Parser::at(cut.unwrap_or(&stream.data), offset);
        let mut parsed = parser.parse_object();
        self.count_text(parser.reached().saturating_sub(offset));
        let (stopped, looked_at) = cut.map_or((false, 0), |cut| {
            stopped_by_the_cut(&parsed, &parser, cut, offset)
        });
        self.count_text(looked_at);
        if stopped {
            // The parser looks past the object, and may have stopped in a
            // neighbour that is too long itself: an object ends where the
            // next one starts (7.5.7). Without a neighbour before the cut,
            // the object is the one that is too long.
            let next = stream
                .objects
                .iter()
                .map(|&(_, start)| start)
                .filter(|&start| start > offset && start < end)
                .min()
                .and_then(|next| stream.data.get(..next))
                .ok_or(Error::LimitExceeded {
                    limit: MAX_COMPRESSED_OBJECT,
                    what: "an object stored in an object stream",
                })?;
            self.count_text(next.len().saturating_sub(offset));
            parsed = Parser::at(next, offset).parse_object();
        }
        let obj = parsed.map_err(|e| bad(format!("object {num} at offset {offset}: {e}")))?;
        if matches!(obj, Object::Stream { .. }) {
            return Err(bad(format!(
                "object {num} is a stream; streams cannot be inside an object stream"
            )));
        }
        // An operation holds several working copies of what it reads,
        // whatever the size of the file. Most objects are too short to
        // matter.
        let limit = self.limits.max_retained / 2;
        let longest = parser.pos().saturating_sub(offset);
        if longest.saturating_mul(MOST_EXPANSION) > limit && obj.footprint() > limit {
            return Err(Error::LimitExceeded {
                limit,
                what: "an object stored in an object stream, once read",
            });
        }
        Ok(obj)
    }

    /// Object stream `stream_num`, decoded and cached.
    fn object_stream(&self, stream_num: u32) -> Result<Arc<ObjectStream>> {
        let known = self.cache().get(stream_num);
        if let Some(known) = known {
            // Its texts, copied for each object asked for, may quote
            // megabytes of the file.
            if let Err(error) = &known {
                self.count_text(error_weight(error));
            }
            return known;
        }
        let mut spent = Spent::default();
        let stream = self
            .load_object_stream(stream_num, &mut spent)
            .map(Arc::new);
        self.cache().insert(stream_num, stream.clone(), spent);
        stream
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, StreamCache> {
        // A panic while the lock was held cannot happen in this crate.
        self.object_streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Read and decode object stream `stream_num` (7.5.7): a top-level
    /// stream whose data starts with `/N` pairs `objnum offset`, offsets
    /// relative to `/First`. `spent` gets what that cost, failure included.
    fn load_object_stream(&self, stream_num: u32, spent: &mut Spent) -> Result<ObjectStream> {
        count_load();
        let bad = |message: &str| Error::BadObjectStream {
            stream_num,
            message: message.into(),
        };
        let r = ObjRef {
            num: stream_num,
            gen: 0,
        };
        let (dict, data) = match self.xref.get(stream_num) {
            Some(XrefEntry::InUse { offset, gen: 0 }) => match self.parse_at(offset, r)? {
                Object::Stream { dict, data } => (dict, data),
                _ => return Err(bad("not a stream")),
            },
            Some(XrefEntry::InStream { .. }) => {
                return Err(bad(
                    "lies inside another object stream; object streams cannot be nested",
                ))
            }
            _ => return Err(bad("not listed in the cross-reference table")),
        };
        let int = |key: &str| -> Result<Option<usize>> {
            Ok(match dict.get(&Name::new(key)) {
                None => None,
                Some(obj) => Some(
                    self.resolve_top_level(obj)?
                        .as_i64()
                        .and_then(|v| usize::try_from(v).ok())
                        .ok_or_else(|| bad(&format!("/{key} is not a non-negative integer")))?,
                ),
            })
        };
        let numbers = || -> Result<(usize, usize)> {
            let count = int("N")?.ok_or_else(|| bad("no /N"))?;
            let first = int("First")?.ok_or_else(|| bad("no /First"))?;
            Ok((count, first))
        };
        // Read for nothing, but read: streams may overlap.
        let (count, first) = numbers().inspect_err(|_| {
            spent.taken = spent.taken.saturating_add(data.len());
        })?;
        let decoded = filters::decode_stream_counting(
            &dict,
            &data,
            |o| self.resolve_top_level(o),
            self.limits,
            spent,
        );
        self.count_text(data.len().saturating_add(spent.given) / DECODING_SPEED);
        let decoded = decoded?;
        let header = ObjectStream::header_cost(&decoded, first);
        spent.given = spent.given.saturating_add(header);
        ObjectStream::from_decoded(stream_num, decoded, count, first, self.limits.max_retained)
    }
}

/// Did parsing the object at `offset` of `cut` end because the data was cut
/// there, not because the object did? The parser looks one token past an
/// object, so reaching the cut proves nothing by itself: a short object may
/// be followed by megabytes of white space. Also gives how many bytes were
/// looked at to tell, whatever the answer ([`Document::text_read`]).
fn stopped_by_the_cut(
    parsed: &Result<Object>,
    parser: &Parser<'_>,
    cut: &[u8],
    offset: usize,
) -> (bool, usize) {
    match parsed {
        // These end with a delimiter of their own.
        Ok(Object::Array(_) | Object::Dict(_) | Object::Stream { .. } | Object::String(_)) => {
            (false, 0)
        }
        // A number, a name or a keyword ends where the next token starts:
        // without anything after it, its end may lie beyond the cut.
        Ok(_) => is_within_last_token(cut, offset),
        Err(Error::UnexpectedEof) => (true, 0),
        // Half a token, such as one `>` of two, reads as a syntax error.
        Err(_) => is_within_last_token(cut, parser.pos()),
    }
}

/// Does `cut` hold no token boundary after the one that starts at `pos`? And
/// how many bytes were looked at to tell.
fn is_within_last_token(cut: &[u8], pos: usize) -> (bool, usize) {
    let rest = cut.get(pos..).unwrap_or_default();
    let mut left = rest.iter();
    let within = left
        .by_ref()
        .skip_while(|&&b| is_whitespace(b))
        .skip(1)
        .all(|&b| !is_whitespace(b) && !is_delimiter(b));
    (within, rest.len().saturating_sub(left.len()))
}

/// Count the object streams loaded, for the tests of the cache.
#[cfg(test)]
fn count_load() {
    tests::LOADS.with(|total| total.set(total.get().saturating_add(1)));
}

#[cfg(not(test))]
fn count_load() {}

/// How far from the declared `startxref` a section is looked for.
const RELOCATION_WINDOW: usize = 512;

/// Where the newest cross-reference section really starts. `declared` is
/// what `startxref` says; when nothing starts there, the offset shifted by
/// the header's position is tried (junk before `%PDF` moves everything,
/// corpus: qpdf `leading-junk.pdf`), then the nearest `xref` keyword or
/// cross-reference stream within [`RELOCATION_WINDOW`] bytes (offsets off
/// by a few bytes, corpus: 16 files). A wrong pick is harmless: the
/// section is verified like any other, and the file is scanned if that
/// fails.
fn locate_section(input: &[u8], declared: usize, header_offset: usize) -> usize {
    if section_starts_at(input, declared) {
        return declared;
    }
    let shifted = declared.saturating_add(header_offset);
    if header_offset > 0 && section_starts_at(input, shifted) {
        return shifted;
    }
    let low = declared.saturating_sub(RELOCATION_WINDOW);
    let high = declared.saturating_add(RELOCATION_WINDOW).min(input.len());
    (low..high)
        .filter(|&at| section_starts_at(input, at))
        .min_by_key(|&at| at.abs_diff(declared))
        .unwrap_or(declared)
}

/// Does a cross-reference section start at `at`: the `xref` keyword as a
/// whole token, or an `n g obj` header followed by a `/XRef` dictionary?
fn section_starts_at(input: &[u8], at: usize) -> bool {
    let Some(rest) = input.get(at..) else {
        return false;
    };
    let before = at.checked_sub(1).and_then(|i| input.get(i)).copied();
    if rest.starts_with(b"xref") {
        let before_ok = before.is_none_or(|b| !b.is_ascii_alphanumeric());
        let after_ok = rest
            .get(4)
            .is_none_or(|&b| is_whitespace(b) || is_delimiter(b));
        return before_ok && after_ok;
    }
    if rest.first().is_some_and(u8::is_ascii_digit) && !before.is_some_and(|b| b.is_ascii_digit()) {
        let mut parser = Parser::at(input, at);
        if parser.parse_indirect_header().is_ok() {
            let end = parser.pos();
            let dict = input
                .get(end..end.saturating_add(512).min(input.len()))
                .unwrap_or_default();
            return find(dict, b"/XRef").is_some();
        }
    }
    false
}

/// Check that the declared table matches the file: every in-use entry has
/// its `n g obj` header at the announced offset, every compressed object
/// names an object stream stored at an offset, and the trailer's `/Root`
/// leads to a dictionary. Cheap (three tokens per object, one full parse
/// for the catalog) and decisive: any failure means the table is wrong
/// and the file must be scanned.
fn verify(input: &[u8], xref: &Xref) -> Result<()> {
    for (num, entry) in xref.entries() {
        match entry {
            XrefEntry::Free { .. } => {}
            XrefEntry::InUse { offset, gen } => {
                let found = Parser::at(input, offset).parse_indirect_header().ok();
                if found != Some(ObjRef { num, gen }) {
                    return Err(Error::BadXref {
                        offset,
                        message: match found {
                            Some(f) => format!(
                                "object {num} {gen} announced here, found {} {}",
                                f.num, f.gen
                            ),
                            None => format!("object {num} {gen} announced here, none found"),
                        },
                    });
                }
            }
            XrefEntry::InStream { stream_num, .. } => {
                if !matches!(xref.get(stream_num), Some(XrefEntry::InUse { .. })) {
                    return Err(Error::BadXref {
                        offset: 0,
                        message: format!(
                            "object {num} lies in object stream {stream_num}, which is not stored in the file"
                        ),
                    });
                }
            }
        }
    }
    // A table whose `/Root` leads nowhere is as wrong as one with a bad
    // offset: the scan may find a catalog (corpus: qpdf `issue-99.pdf`,
    // pdf.js `REDHAT-1531897-0.pdf`).
    match xref.trailer().get(&Name::new("Root")) {
        None => Err(structure("trailer has no /Root")),
        // Tolerated: a catalog written directly in the trailer (corpus:
        // pdf.js `issue9105_other.pdf`); the writer makes it indirect.
        Some(Object::Dict(_)) => Ok(()),
        Some(Object::Reference(r)) => match xref.get(r.num) {
            Some(XrefEntry::InUse { offset, gen }) if gen == r.gen => {
                match Parser::at(input, offset).parse_indirect() {
                    Ok((_, Object::Dict(_))) => Ok(()),
                    _ => Err(Error::BadXref {
                        offset,
                        message: format!(
                            "/Root {} {} announced here is not a readable dictionary",
                            r.num, r.gen
                        ),
                    }),
                }
            }
            Some(XrefEntry::InStream { .. }) if r.gen == 0 => Ok(()),
            _ => Err(Error::BadXref {
                offset: 0,
                message: format!("/Root {} {} is not listed in the table", r.num, r.gen),
            }),
        },
        Some(_) => Err(structure("/Root is neither a reference nor a dictionary")),
    }
}

fn structure(message: impl Into<String>) -> Error {
    Error::BadStructure {
        message: message.into(),
    }
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::io::Write;

    thread_local! {
        /// Object streams loaded on this thread, see [`count_load`].
        pub(super) static LOADS: Cell<usize> = const { Cell::new(0) };
    }

    /// Run `f`; also return how many object streams it loaded.
    fn loads<T>(f: impl FnOnce() -> T) -> (T, usize) {
        LOADS.with(|total| total.set(0));
        let result = f();
        (result, LOADS.with(Cell::get))
    }

    const CATALOG: &str = "<< /Type /Catalog /Pages 2 0 R >>";

    /// One-section PDF where `objects[i]` becomes object `i + 1`. `patch`
    /// may alter the offsets written to the xref to simulate broken tables.
    fn build(objects: &[&str], patch: impl FnOnce(&mut [usize])) -> Vec<u8> {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut offsets = Vec::new();
        for (i, body) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
        }
        patch(offsets.as_mut_slice());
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

    /// A stream object body with the given dictionary entries and raw data.
    fn stream(extra: &str, data: &[u8]) -> Vec<u8> {
        let mut out = format!("<< {extra} /Length {} >>\nstream\n", data.len()).into_bytes();
        out.extend_from_slice(data);
        out.extend_from_slice(b"\nendstream");
        out
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(data).expect("compress");
        enc.finish().expect("finish")
    }

    /// PDF whose objects are given as raw bodies, with an uncompressed
    /// cross-reference stream (`/W [1 4 2]`) as the last object. `rows`
    /// gives the xref entries for objects 1..=n as `(type, field2, field3)`;
    /// `None` means "type 1 at the object's real offset".
    fn build_with_xref_stream(
        objects: &[(u32, Vec<u8>)],
        rows: &[Option<(u8, u64, u64)>],
        size: u32,
    ) -> Vec<u8> {
        let mut out = b"%PDF-1.5\n".to_vec();
        let mut offsets = BTreeMap::new();
        for (num, body) in objects {
            offsets.insert(*num, out.len());
            out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref_num = size - 1;
        let startxref = out.len();
        let mut data = vec![0, 0, 0, 0, 0, 0xff, 0xff];
        for (i, row) in rows.iter().enumerate() {
            let num = u32::try_from(i + 1).unwrap();
            // `None`: type 1 at the object's real offset, or free when the
            // object was not written (a bogus offset would send the file
            // to the scan).
            let (t, f2, f3) = row.unwrap_or_else(|| match offsets.get(&num) {
                Some(&off) => (1, u64::try_from(off).unwrap(), 0),
                None => (0, 0, 0),
            });
            data.push(t);
            data.extend_from_slice(&u32::try_from(f2).unwrap().to_be_bytes());
            data.extend_from_slice(&u16::try_from(f3).unwrap().to_be_bytes());
        }
        // The xref stream lists itself.
        data.push(1);
        data.extend_from_slice(&u32::try_from(startxref).unwrap().to_be_bytes());
        data.extend_from_slice(&[0, 0]);
        out.extend_from_slice(format!("{xref_num} 0 obj\n").as_bytes());
        out.extend_from_slice(&stream(
            &format!("/Type /XRef /Size {size} /W [1 4 2] /Root 1 0 R"),
            &data,
        ));
        out.extend_from_slice(format!("\nendobj\nstartxref\n{startxref}\n%%EOF\n").as_bytes());
        out
    }

    /// Object stream body holding `objects` as `(num, source)`.
    fn object_stream(objects: &[(u32, &str)], flate: bool) -> Vec<u8> {
        let mut header = String::new();
        let mut body = String::new();
        for (num, src) in objects {
            header.push_str(&format!("{num} {} ", body.len()));
            body.push_str(src);
            body.push('\n');
        }
        let content = format!("{header}\n{body}");
        let first = header.len() + 1;
        let n = objects.len();
        if flate {
            stream(
                &format!("/Type /ObjStm /N {n} /First {first} /Filter /FlateDecode"),
                &zlib(content.as_bytes()),
            )
        } else {
            stream(
                &format!("/Type /ObjStm /N {n} /First {first}"),
                content.as_bytes(),
            )
        }
    }

    const PAGES: &str = "<< /Type /Pages /Kids [3 0 R] /Count 1 >>";
    const PAGE: &str = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>";

    #[test]
    fn indirect_count_is_resolved() {
        let file = build(
            &[CATALOG, "<< /Type /Pages /Kids [] /Count 3 0 R >>", "2"],
            |_| {},
        );
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.page_count(), Ok(2));
    }

    #[test]
    fn sound_table_is_used_as_is() {
        let file = build(&[CATALOG, "<< /Type /Pages /Kids [] /Count 0 >>"], |_| {});
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(doc.xref().kind(), crate::xref::SectionKind::Table);
    }

    #[test]
    fn wrong_offsets_trigger_reconstruction() {
        let file = build(&[CATALOG, "<< /Type /Pages /Kids [] /Count 0 >>"], |o| {
            o.swap(0, 1)
        });
        let doc = Document::open(&file).expect("open");
        assert!(
            matches!(doc.reconstructed(), Some(Error::BadXref { .. })),
            "{:?}",
            doc.reconstructed()
        );
        assert_eq!(doc.xref().kind(), crate::xref::SectionKind::Reconstructed);
        assert!(matches!(
            doc.get(ObjRef { num: 1, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
        assert_eq!(doc.page_count(), Ok(0));
        // Offset off by a few bytes, and offset beyond the end of file.
        for patch in [(|o: &mut [usize]| o[1] += 3) as fn(&mut [usize]), |o| {
            o[1] = 999_999_999
        }] {
            let file = build(&[CATALOG, "<< /Type /Pages /Kids [] /Count 0 >>"], patch);
            let doc = Document::open(&file).expect("open");
            assert!(matches!(doc.reconstructed(), Some(Error::BadXref { .. })));
            assert_eq!(doc.page_count(), Ok(0));
        }
    }

    #[test]
    fn unlisted_free_or_other_generation_is_null() {
        let file = build(&[CATALOG], |_| {});
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.get(ObjRef { num: 1, gen: 1 }), Ok(None));
        assert_eq!(doc.get(ObjRef { num: 0, gen: 65535 }), Ok(None));
        assert_eq!(doc.get(ObjRef { num: 9, gen: 0 }), Ok(None));
        assert_eq!(
            doc.resolve(&Object::Reference(ObjRef { num: 9, gen: 0 })),
            Ok(Object::Null)
        );
        assert_eq!(doc.resolve(&Object::Integer(7)), Ok(Object::Integer(7)));
    }

    #[test]
    fn broken_page_tree_is_an_error() {
        let negative = build(&[CATALOG, "<< /Type /Pages /Kids [] /Count -1 >>"], |_| {});
        let no_pages = build(&["<< /Type /Catalog >>"], |_| {});
        let root_not_dict = build(&["[1 2 3]"], |_| {});
        for file in [negative, no_pages, root_not_dict] {
            let doc = Document::open(&file).expect("open");
            let count = doc.page_count();
            assert!(
                matches!(count, Err(Error::BadStructure { .. })),
                "{count:?}"
            );
        }
        // A trailer without /Root sends the file to the scan; with no
        // object in it, there is nothing to rebuild from.
        let no_root = b"%PDF-1.7\nxref\n0 1\n0000000000 65535 f \ntrailer\n<< /Size 1 >>\nstartxref\n9\n%%EOF\n";
        let err = Document::open(no_root).map(|_| ()).unwrap_err();
        assert!(
            matches!(&err, Error::Unrecoverable { declared }
                if matches!(**declared, Error::BadStructure { .. })),
            "{err:?}"
        );
    }

    #[test]
    fn missing_startxref_is_repaired_when_objects_exist() {
        let file = b"%PDF-1.7\n1 0 obj << >> endobj\n";
        let doc = Document::open(file).expect("open");
        assert_eq!(doc.reconstructed(), Some(&Error::MissingStartxref));
        assert!(matches!(doc.catalog(), Err(Error::BadStructure { .. })));
        assert!(matches!(
            doc.get(ObjRef { num: 1, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
        let empty = b"%PDF-1.7\nnothing here\n";
        assert_eq!(
            Document::open(empty).map(|_| ()),
            Err(Error::Unrecoverable {
                declared: Box::new(Error::MissingStartxref)
            })
        );
        assert_eq!(
            Document::open(b"not a pdf").map(|_| ()),
            Err(Error::BadHeader)
        );
    }

    #[test]
    fn decoded_applies_filters_with_document_limits() {
        // Hex-encoded zlib data keeps the file ASCII for `build`.
        let hex: String = zlib(b"payload")
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            + ">";
        let body = String::from_utf8_lossy(&stream(
            "/Filter [/ASCIIHexDecode /FlateDecode]",
            hex.as_bytes(),
        ))
        .into_owned();
        let file = build(&[CATALOG, &body], |_| {});
        let doc = Document::open(&file).expect("open");
        let obj = doc.get(ObjRef { num: 2, gen: 0 }).unwrap().unwrap();
        assert_eq!(doc.decoded(&obj).unwrap(), b"payload");
        assert!(matches!(
            doc.decoded(&Object::Integer(1)),
            Err(Error::BadStructure { .. })
        ));
        let tight = DecodeLimits {
            max_output: 3,
            ..DecodeLimits::default()
        };
        let doc = Document::open_with_limits(&file, tight).expect("open");
        assert_eq!(doc.limits(), tight);
        assert!(matches!(
            doc.decoded(&obj),
            Err(Error::LimitExceeded { limit: 3, .. })
        ));
    }

    // --- Object streams (7.5.7) ---

    #[test]
    fn objects_come_out_of_a_flate_object_stream() {
        let objstm = object_stream(&[(1, CATALOG), (2, PAGES)], true);
        let file = build_with_xref_stream(
            &[(3, PAGE.into()), (4, objstm)],
            &[Some((2, 4, 0)), Some((2, 4, 1)), None, None],
            6,
        );
        let doc = Document::open(&file).expect("open");
        assert_eq!(
            doc.xref().get(1),
            Some(XrefEntry::InStream {
                stream_num: 4,
                index: 0
            })
        );
        assert_eq!(doc.page_count(), Ok(1));
        let catalog = doc.get(ObjRef { num: 1, gen: 0 }).unwrap().unwrap();
        assert_eq!(
            catalog.as_dict().unwrap().get(&Name::new("Type")),
            Some(&Object::Name(Name::new("Catalog")))
        );
        // Generation 1 of a compressed object does not exist.
        assert_eq!(doc.get(ObjRef { num: 1, gen: 1 }), Ok(None));
        // The stream is decoded once: the cache holds it after the first read.
        assert_eq!(doc.cache().slots.len(), 1);
        let _ = doc.get(ObjRef { num: 2, gen: 0 }).unwrap();
        assert_eq!(doc.cache().slots.len(), 1);
        // A clone carries the cache along.
        assert_eq!(doc.clone().cache().slots.len(), 1);
        // The xref stream itself is a readable stream object.
        assert!(matches!(
            doc.get(ObjRef { num: 5, gen: 0 }),
            Ok(Some(Object::Stream { .. }))
        ));
    }

    #[test]
    fn wrong_index_falls_back_to_the_object_number_list() {
        let objstm = object_stream(&[(1, CATALOG), (2, PAGES)], false);
        // Indexes swapped, and an index beyond the list.
        let file = build_with_xref_stream(
            &[(3, PAGE.into()), (4, objstm)],
            &[Some((2, 4, 1)), Some((2, 4, 9)), None, None],
            6,
        );
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.page_count(), Ok(1));
        assert!(matches!(
            doc.get(ObjRef { num: 2, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
    }

    #[test]
    fn object_stream_cannot_be_nested_or_hold_a_stream() {
        // Object 4 (the object stream holding 1 and 2) is itself declared
        // inside object stream 9, a real object stream holding object 8.
        let objstm = object_stream(&[(1, CATALOG), (2, PAGES)], true);
        let outer = object_stream(&[(8, "<< >>")], false);
        let free = Some((0, 0, 0));
        let file = build_with_xref_stream(
            &[(3, PAGE.into()), (4, objstm.clone()), (9, outer)],
            &[
                Some((2, 4, 0)),
                Some((2, 4, 1)),
                None,
                Some((2, 9, 0)),
                free,
                free,
                free,
                Some((2, 9, 0)),
                None,
            ],
            11,
        );
        // The table is wrong (7.5.7 forbids nesting), so the file is
        // scanned: object stream 4 is found at its real offset and object 1
        // is read from it.
        let doc = Document::open(&file).expect("open");
        assert!(
            matches!(doc.reconstructed(), Some(Error::BadXref { message, .. })
                if message.contains("object stream 4")),
            "{:?}",
            doc.reconstructed()
        );
        assert!(matches!(doc.xref().get(4), Some(XrefEntry::InUse { .. })));
        assert!(matches!(
            doc.get(ObjRef { num: 1, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
        assert_eq!(doc.page_count(), Ok(1));
        // Object 1 inside the object stream is a stream.
        let inner = String::from_utf8_lossy(&stream("/Length 1", b"x")).into_owned();
        let objstm = object_stream(&[(1, &inner), (2, PAGES)], false);
        let file = build_with_xref_stream(
            &[(3, PAGE.into()), (4, objstm)],
            &[Some((2, 4, 0)), Some((2, 4, 1)), None, None],
            6,
        );
        let doc = Document::open(&file).expect("open");
        let err = doc.get(ObjRef { num: 1, gen: 0 });
        assert!(
            matches!(err, Err(Error::BadObjectStream { stream_num: 4, .. })),
            "{err:?}"
        );
        // Object 2 in the same stream is still fine.
        assert!(matches!(
            doc.get(ObjRef { num: 2, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
    }

    #[test]
    fn malformed_object_streams() {
        let cases: Vec<(&str, Vec<u8>)> = vec![
            (
                "not a stream",
                b"<< /Type /ObjStm /N 1 /First 4 >>".to_vec(),
            ),
            ("no /N", stream("/Type /ObjStm /First 4", b"1 0 << >>")),
            ("no /First", stream("/Type /ObjStm /N 1", b"1 0 << >>")),
            (
                "/First beyond data",
                stream("/Type /ObjStm /N 1 /First 400", b"1 0 << >>"),
            ),
            (
                "negative /N",
                stream("/Type /ObjStm /N -1 /First 4", b"1 0 << >>"),
            ),
            (
                "offset beyond data",
                stream("/Type /ObjStm /N 1 /First 6", b"1 900 << >>"),
            ),
            (
                "header without offset",
                stream("/Type /ObjStm /N 1 /First 2", b"1 << >>"),
            ),
            (
                "object missing",
                stream("/Type /ObjStm /N 1 /First 4", b"7 0 << >>"),
            ),
            (
                "garbage object",
                stream("/Type /ObjStm /N 1 /First 4", b"1 0 >>"),
            ),
        ];
        for (what, objstm) in cases {
            let file = build_with_xref_stream(
                &[(3, PAGE.into()), (4, objstm)],
                &[Some((2, 4, 0)), None, None, None],
                6,
            );
            let doc = Document::open(&file).expect("open");
            let got = doc.get(ObjRef { num: 1, gen: 0 });
            assert!(
                matches!(got, Err(Error::BadObjectStream { stream_num: 4, .. })),
                "{what}: {got:?}"
            );
        }
        // Huge /N with a tiny header: no allocation, no hang.
        let objstm = stream("/Type /ObjStm /N 4000000000 /First 4", b"1 0 << /A 1 >>");
        let file = build_with_xref_stream(
            &[(3, PAGE.into()), (4, objstm)],
            &[Some((2, 4, 0)), None, None, None],
            6,
        );
        let doc = Document::open(&file).expect("open");
        assert!(matches!(
            doc.get(ObjRef { num: 1, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
        // Stream number not in the table: the table is wrong, the file is
        // scanned instead, and object 1 is simply not found.
        let file = build_with_xref_stream(
            &[(3, PAGE.into())],
            &[Some((2, 40, 0)), Some((0, 0, 0)), None, Some((0, 0, 0))],
            6,
        );
        let doc = Document::open(&file).expect("open");
        assert!(matches!(doc.reconstructed(), Some(Error::BadXref { .. })));
        assert_eq!(doc.get(ObjRef { num: 1, gen: 0 }), Ok(None));
    }

    #[test]
    fn object_stream_that_inflates_past_the_limit() {
        let zeros = vec![b' '; 1 << 20];
        let mut content = b"1 0 ".to_vec();
        content.extend_from_slice(&zeros);
        content.extend_from_slice(b"<< /Type /Catalog >>");
        let objstm = stream(
            "/Type /ObjStm /N 1 /First 4 /Filter /FlateDecode",
            &zlib(&content),
        );
        let file = build_with_xref_stream(
            &[(3, PAGE.into()), (4, objstm)],
            &[Some((2, 4, 0)), None, None, None],
            6,
        );
        let limits = DecodeLimits {
            max_output: 4096,
            ..DecodeLimits::default()
        };
        let doc = Document::open_with_limits(&file, limits).expect("open");
        assert!(matches!(
            doc.get(ObjRef { num: 1, gen: 0 }),
            Err(Error::LimitExceeded { limit: 4096, .. })
        ));
        let doc = Document::open(&file).expect("open");
        assert!(matches!(
            doc.get(ObjRef { num: 1, gen: 0 }),
            Ok(Some(Object::Dict(_)))
        ));
    }

    // --- Memory kept by a document (audit of 23 December 2026) ---

    const MIB: usize = 1 << 20;

    /// `count` pages, each alone in an object stream that inflates to `mib`
    /// MiB: page `10 + i` lies in stream `10 + count + i`.
    fn pages_in_padded_streams(count: u32, mib: usize) -> Vec<u8> {
        let kids: String = (0..count).map(|i| format!("{} 0 R ", 10 + i)).collect();
        let mut objects = vec![
            (1, CATALOG.as_bytes().to_vec()),
            (
                2,
                format!("<< /Type /Pages /Kids [{kids}] /Count {count} >>").into_bytes(),
            ),
        ];
        let mut rows: Vec<Option<(u8, u64, u64)>> = vec![None; 9];
        for i in 0..count {
            let header = format!("{} 0 ", 10 + i);
            let mut content = format!("{header}{PAGE}").into_bytes();
            content.resize(mib * MIB, b' ');
            objects.push((
                10 + count + i,
                stream(
                    &format!(
                        "/Type /ObjStm /N 1 /First {} /Filter /FlateDecode",
                        header.len()
                    ),
                    &zlib(&content),
                ),
            ));
            rows.push(Some((2, u64::from(10 + count + i), 0)));
        }
        rows.extend((0..count).map(|_| None));
        build_with_xref_stream(&objects, &rows, 11 + 2 * count)
    }

    fn page(num: u32) -> ObjRef {
        ObjRef { num, gen: 0 }
    }

    fn retained(doc: &Document<'_>) -> usize {
        let cache = doc.cache();
        let real: usize = cache
            .slots
            .values()
            .filter_map(|slot| slot.stream.as_ref().ok())
            .map(|stream| stream.data.capacity())
            .sum();
        assert!(real <= cache.retained, "{real} > {}", cache.retained);
        cache.retained
    }

    fn keeping(max_retained: usize) -> DecodeLimits {
        DecodeLimits {
            max_retained,
            ..DecodeLimits::default()
        }
    }

    #[test]
    fn decoded_object_streams_stay_under_the_retained_cap() {
        let file = pages_in_padded_streams(8, 3);
        assert!(file.len() < 100_000, "{}", file.len());
        // Without a tight cap everything is kept: 24 MiB for 8 pages.
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(crate::ops::pages(&doc).expect("pages").len(), 8);
        assert!(retained(&doc) >= 24 * MIB);
        // With one, the pages are the same and the oldest streams leave.
        let doc = Document::open_with_limits(&file, keeping(8 * MIB)).expect("open");
        for i in 0..8 {
            assert!(matches!(doc.get(page(10 + i)), Ok(Some(Object::Dict(_)))));
            assert!(retained(&doc) <= 8 * MIB);
        }
        let kept: Vec<u32> = doc.cache().slots.keys().copied().collect();
        assert_eq!(kept, [24, 25]);
        let out = crate::writer::Writer::new(doc.version())
            .write(&doc)
            .expect("write");
        assert_eq!(Document::open(&out).expect("reopen").page_count(), Ok(8));
        assert!(retained(&doc) <= 8 * MIB);
    }

    #[test]
    fn the_least_recently_used_stream_leaves_first() {
        let file = pages_in_padded_streams(3, 1);
        let doc = Document::open_with_limits(&file, keeping(5 * MIB / 2)).expect("open");
        let read = |num| {
            let (got, loads) = loads(|| doc.get(page(num)));
            assert!(matches!(got, Ok(Some(_))), "{got:?}");
            loads
        };
        assert_eq!([read(10), read(11), read(10)], [1, 1, 0]);
        // 11 is now the oldest: it makes room for 12.
        assert_eq!([read(12), read(10), read(11)], [1, 0, 1]);
    }

    #[test]
    fn a_stream_that_does_not_fit_alone_is_an_error_naming_the_limit() {
        let file = pages_in_padded_streams(1, 2);
        let doc = Document::open_with_limits(&file, keeping(MIB)).expect("open");
        let refused = Err(Error::LimitExceeded {
            limit: MIB,
            what: "a decoded object stream and its index",
        });
        assert_eq!(doc.get(page(10)), refused);
        // The index counts too: 1000 pairs weigh far more than their text.
        let decoded = b"7 0 ".repeat(1000);
        let load = |max| ObjectStream::from_decoded(1, decoded.clone(), 1000, decoded.len(), max);
        assert!(matches!(load(10_000), Err(Error::LimitExceeded { .. })));
        assert_eq!(load(100_000).expect("fits").weight(), 4000 + 48_000);
    }

    #[test]
    fn a_compressed_object_that_spans_too_much_is_an_error_naming_the_limit() {
        let refused = Err(Error::LimitExceeded {
            limit: MAX_COMPRESSED_OBJECT,
            what: "an object stored in an object stream",
        });
        let file_with = |object: &str| {
            let objects = [
                (1, CATALOG.as_bytes().to_vec()),
                (2, PAGES.as_bytes().to_vec()),
                (5, object_stream(&[(3, object), (4, "42")], true)),
            ];
            let rows = [None, None, Some((2, 5, 0)), Some((2, 5, 1)), None];
            build_with_xref_stream(&objects, &rows, 7)
        };
        // An array, and a number cut in two that would read as another.
        let padding = MAX_COMPRESSED_OBJECT - 2;
        for object in [
            format!("[{}]", "0 ".repeat(padding / 2 + 1)),
            format!("{}1234", " ".repeat(padding)),
        ] {
            let file = file_with(&object);
            assert!(file.len() < 100_000, "{}", file.len());
            let doc = Document::open(&file).expect("open");
            assert_eq!(doc.reconstructed(), None);
            assert_eq!(doc.get(page(3)), refused);
            // A rewrite does not drop it without a word.
            let written = crate::writer::Writer::new(doc.version()).write(&doc);
            assert_eq!(written.err(), refused.clone().err());
            // Its neighbour is untouched.
            assert_eq!(doc.get(page(4)), Ok(Some(Object::Integer(42))));
        }
        // Wherever the cut falls in a token, it is not a syntax error.
        let unit = "<</A true/B<00>/C(x)>>";
        for shift in 0..=unit.len() {
            let blanks = " ".repeat(MAX_COMPRESSED_OBJECT - 2 * unit.len() + shift);
            let file = file_with(&format!("[{blanks}{}]", unit.repeat(3)));
            let doc = Document::open(&file).expect("open");
            assert_eq!(doc.get(page(3)), refused, "cut {shift} bytes earlier");
        }
        // A syntax error far from the cut is still reported as such.
        let file = file_with("[1 2 >>");
        let doc = Document::open(&file).expect("open");
        assert!(matches!(
            doc.get(page(3)),
            Err(Error::BadObjectStream { .. })
        ));
    }

    #[test]
    fn a_short_object_before_megabytes_of_white_space_is_read() {
        let blanks = " ".repeat(MAX_COMPRESSED_OBJECT + 10);
        for (object, expected) in [
            ("<< /A 1 >>", None),
            ("42", Some(Object::Integer(42))),
            ("/Name", Some(Object::Name(Name::new("Name")))),
            ("null", Some(Object::Null)),
        ] {
            let data = format!("3 0 {object}{blanks}");
            let objects = [
                (1, CATALOG.as_bytes().to_vec()),
                (2, PAGES.as_bytes().to_vec()),
                (
                    4,
                    stream(
                        "/Type /ObjStm /N 1 /First 4 /Filter /FlateDecode",
                        &zlib(data.as_bytes()),
                    ),
                ),
            ];
            let file = build_with_xref_stream(&objects, &[None, None, Some((2, 4, 0)), None], 6);
            let doc = Document::open(&file).expect("open");
            assert_eq!(doc.reconstructed(), None);
            let got = doc.get(page(3)).expect(object).expect("listed");
            match expected {
                Some(expected) => assert_eq!(got, expected),
                None => assert!(got.as_dict().is_some(), "{got:?}"),
            }
        }
    }

    #[test]
    fn a_syntax_error_in_a_large_object_stream_is_not_a_limit() {
        // Object 3 is broken, at once or by never ending; object 4
        // follows, then megabytes.
        let filler = format!("({})", "x".repeat(MAX_COMPRESSED_OBJECT));
        for broken in ["<< /A [1 2 >>", "[1 2"] {
            let objects = [
                (1, CATALOG.as_bytes().to_vec()),
                (2, PAGES.as_bytes().to_vec()),
                (
                    5,
                    object_stream(&[(3, broken), (4, "42"), (6, &filler)], true),
                ),
            ];
            let rows = [None, None, Some((2, 5, 0)), Some((2, 5, 1)), None];
            let file = build_with_xref_stream(&objects, &rows, 7);
            let doc = Document::open(&file).expect("open");
            assert_eq!(doc.reconstructed(), None);
            assert!(matches!(
                doc.get(page(3)),
                Err(Error::BadObjectStream { stream_num: 5, .. })
            ));
            assert_eq!(doc.get(page(4)), Ok(Some(Object::Integer(42))));
            // As before, a rewrite leaves the broken object out.
            assert!(crate::writer::Writer::new(doc.version())
                .write(&doc)
                .is_ok());
        }
    }

    /// Twenty pages whose numbers all lead to one compressed object, `body`:
    /// 1 KB of file for each megabyte of `body` an operation would keep or
    /// write.
    fn twenty_numbers_for(body: &str) -> Vec<u8> {
        let kids = twenty_kids();
        let header: String = (10..30).map(|num| format!("{num} 0 ")).collect();
        let objects = [
            (1, CATALOG.as_bytes().to_vec()),
            (
                2,
                format!("<< /Type /Pages /Kids [{kids}] /Count 20 >>").into_bytes(),
            ),
            (
                30,
                stream(
                    &format!(
                        "/Type /ObjStm /N 20 /First {} /Filter /FlateDecode",
                        header.len()
                    ),
                    &zlib(format!("{header}{body}").as_bytes()),
                ),
            ),
        ];
        let mut rows: Vec<Option<(u8, u64, u64)>> = vec![None; 9];
        rows.extend((0..20).map(|i| Some((2, 30, i))));
        rows.push(None);
        let file = build_with_xref_stream(&objects, &rows, 32);
        assert!(file.len() < 10_000, "{}", file.len());
        file
    }

    fn twenty_kids() -> String {
        (10..30).map(|num| format!("{num} 0 R ")).collect()
    }

    fn assert_capped<T>(result: Result<T>, cap: usize) {
        assert!(
            matches!(result, Err(Error::LimitExceeded { limit, .. }) if limit == cap),
            "{:?}, not {cap}",
            result.map(|_| "a result")
        );
    }

    #[test]
    fn many_numbers_for_one_compressed_page_stop_at_the_expansion_cap() {
        let file = twenty_numbers_for(&format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /X ({}) >>",
            "x".repeat(MIB)
        ));
        // Enough room for one copy after another, not for all together.
        let doc = Document::open_with_limits(&file, keeping(20 * MIB)).expect("open");
        assert_eq!(doc.reconstructed(), None);
        let cap = doc.expansion_cap();
        assert!(cap < 11 * MIB, "{cap}");
        assert_capped(crate::ops::pages(&doc), cap);
        assert_capped(crate::ops::extract_pages(&doc, &[0]), cap);
        assert_capped(crate::writer::Writer::new(doc.version()).write(&doc), cap);
        // With room for all, every page is there.
        let doc = Document::open(&file).expect("open");
        assert_eq!(crate::ops::pages(&doc).expect("pages").len(), 20);
        assert!(crate::ops::rotate(&doc, &[0], 90).is_ok());
    }

    /// Nodes of the page tree nested in one another: what each leaves on
    /// the way down counts, before any page is reached.
    #[test]
    fn what_a_nested_page_tree_holds_counts_in_the_expansion_cap() {
        let huge = format!("[{}]", "0 ".repeat(MIB / 16));
        let kids = twenty_kids();
        for body in [
            format!("<< /Kids [{kids} {huge}] >>"),
            format!("<< /Kids [{kids}] /Resources {huge} >>"),
        ] {
            let file = twenty_numbers_for(&body);
            let doc = Document::open_with_limits(&file, keeping(20 * MIB)).expect("open");
            assert_eq!(doc.reconstructed(), None);
            assert_capped(crate::ops::pages(&doc), doc.expansion_cap());
        }
    }

    #[test]
    fn pages_full_of_tiny_dictionaries_stop_at_the_expansion_cap() {
        // 6 bytes of text each, a whole tree node in memory: 20 pages of
        // 96 KB of text take some 300 MiB.
        let file = twenty_numbers_for(&format!(
            "<< /Type /Page /Parent 2 0 R /X [{}] >>",
            "<<//>>".repeat(16 << 10)
        ));
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.reconstructed(), None);
        assert_capped(crate::ops::pages(&doc), doc.expansion_cap());
    }

    /// One sound page that names twenty copies of the same object.
    #[test]
    fn copies_of_one_compressed_object_stop_at_the_expansion_cap() {
        let file = twenty_numbers_for(&format!("({})", "x".repeat(MIB)));
        // The numbers of the pages now lead to strings: give the tree one
        // page of its own, of the same length.
        let kids = format!("/Kids [{}]", twenty_kids());
        let at = find(&file, kids.as_bytes()).expect("kids");
        let page = "/Kids [<< /Type /Page /MediaBox [0 0 9 9] /X [";
        let mut refs = String::new();
        while page.len() + refs.len() + "10 0 R ] >>]".len() <= kids.len() {
            refs.push_str(&format!("{} 0 R ", 10 + refs.len() / 7));
        }
        let mut patched = format!("{page}{refs}] >>]").into_bytes();
        patched.resize(kids.len(), b' ');
        let mut file = file;
        file[at..at + kids.len()].copy_from_slice(&patched);
        let copies = refs.len() / 7;
        assert!(copies >= 10, "{copies}");

        let doc = Document::open_with_limits(&file, keeping(8 * MIB)).expect("open");
        assert_eq!(doc.reconstructed(), None);
        let cap = doc.expansion_cap();
        assert!(cap < copies * MIB, "{cap}");
        assert_eq!(crate::ops::pages(&doc).expect("one page").len(), 1);
        assert_capped(crate::ops::extract_pages(&doc, &[0]), cap);
        assert_capped(crate::ops::merge(&[doc]), cap);
    }

    /// Nothing is compressed here: what a node hands down counts once per
    /// page that receives it, not once per node on the way.
    #[test]
    fn what_pages_inherit_counts_once_per_page() {
        let shared = format!("({})", "x".repeat(MIB / 8));
        let file_with = |pages: usize| {
            let kids = "<< /Type /Page /MediaBox [0 0 9 9] >> ".repeat(pages);
            build(
                &[
                    CATALOG,
                    &format!("<< /Type /Pages /Resources {shared} /Kids [3 0 R] /Count {pages} >>"),
                    // Redefines one attribute, hands down the other.
                    &format!("<< /Type /Pages /Rotate 90 /Kids [{kids}] /Count {pages} >>"),
                ],
                |_| {},
            )
        };
        let few = file_with(4);
        let doc = Document::open_with_limits(&few, keeping(MIB)).expect("open");
        let pages = crate::ops::pages(&doc).expect("pages");
        assert_eq!(pages.len(), 4);
        for page in pages {
            assert_eq!(
                page.dict.get(&Name::new("Rotate")),
                Some(&Object::Integer(90))
            );
            assert!(page.dict.contains_key(&Name::new("Resources")));
        }
        let many = file_with(400);
        let doc = Document::open_with_limits(&many, keeping(MIB)).expect("open");
        let cap = doc.expansion_cap();
        assert!(cap < 400 * MIB / 8, "{cap}");
        assert_capped(crate::ops::pages(&doc), cap);
    }

    /// Object 5, compressed, is `shared`; objects 10 to 29 are `item`, each
    /// with a `/Next`; `catalog` and `page` are entries of the catalog and
    /// of the only page.
    fn twenty_sharing(catalog: &str, page: &str, item: &str, shared: &str) -> Vec<u8> {
        twenty_sharing_two(catalog, page, item, [shared, "null"])
    }

    /// [`twenty_sharing`], object 6 being `shared[1]`.
    fn twenty_sharing_two(catalog: &str, page: &str, item: &str, shared: [&str; 2]) -> Vec<u8> {
        let mut objects = vec![
            (
                1,
                format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>").into_bytes(),
            ),
            (2, PAGES.into()),
            (
                3,
                format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] {page} >>").into_bytes(),
            ),
            (4, object_stream(&[(5, shared[0]), (6, shared[1])], true)),
        ];
        for num in 10..30 {
            let next = if num < 29 {
                format!("/Next {} 0 R", num + 1)
            } else {
                String::new()
            };
            objects.push((num, format!("<< {item} {next} >>").into_bytes()));
        }
        let mut rows: Vec<Option<(u8, u64, u64)>> = vec![None; 29];
        rows[4] = Some((2, 4, 0));
        rows[5] = Some((2, 4, 1));
        let file = build_with_xref_stream(&objects, &rows, 31);
        assert!(file.len() < 10_000, "{}", file.len());
        file
    }

    /// `read` succeeds with the default limits and hits the expansion cap
    /// when only 8 MiB may be kept.
    fn assert_fits_then_capped<T: std::fmt::Debug>(
        file: &[u8],
        read: impl Fn(&Document<'_>) -> Result<Vec<T>>,
    ) {
        let doc = Document::open(file).expect("open");
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(read(&doc).expect("fits").len(), 20);
        let doc = Document::open_with_limits(file, keeping(8 * MIB)).expect("open");
        assert_capped(read(&doc), doc.expansion_cap());
    }

    #[test]
    fn bookmarks_sharing_a_title_or_an_address_stop_at_the_expansion_cap() {
        use crate::navigation::outline;
        let root = "/Outlines << /First 10 0 R /Last 29 0 R >>";
        let title = format!("({})", "x".repeat(MIB));
        assert_fits_then_capped(&twenty_sharing(root, "", "/Title 5 0 R", &title), outline);
        let action = format!("<< /S /URI /URI (http:{}) >>", "x".repeat(MIB));
        assert_fits_then_capped(&twenty_sharing(root, "", "/A 5 0 R", &action), outline);
    }

    #[test]
    fn bookmarks_and_links_sharing_a_long_action_name_stop_at_the_expansion_cap() {
        let action = format!("<< /S /{} >>", "x".repeat(MIB));
        let root = "/Outlines << /First 10 0 R /Last 29 0 R >>";
        let file = twenty_sharing(root, "", "/A 5 0 R", &action);
        assert_fits_then_capped(&file, crate::navigation::outline);
        let annots: String = (10..30).map(|num| format!("{num} 0 R ")).collect();
        let file = twenty_sharing(
            "",
            &format!("/Annots [{annots}]"),
            "/Subtype /Link /Rect [0 0 9 9] /A 5 0 R",
            &action,
        );
        assert_fits_then_capped(&file, |doc| crate::navigation::links(doc, 0));
    }

    /// `heavy` merged after a sound document, whose catalog is the one
    /// copied: the budget of the merge alone can stop it.
    fn assert_later_document_capped(heavy: &[u8]) {
        let sound = build(&[CATALOG, PAGES, PAGE], |_| {});
        let docs = [&sound[..], heavy]
            .map(|file| Document::open_with_limits(file, keeping(8 * MIB)).expect("open"));
        // Refused while copying, before anything is written.
        let refused = Error::LimitExceeded {
            limit: Document::expansion_cap_of(&docs),
            what: "the objects this operation keeps in memory",
        };
        assert_eq!(crate::ops::merge(&docs).err(), Some(refused));
    }

    /// A form whose fields weigh 3 MiB: they are kept, and so is the form.
    #[test]
    fn heavy_form_fields_of_a_later_document_stop_a_merge() {
        let form = format!("<< /Fields [{}] >>", mebibyte_string("").repeat(3));
        assert_later_document_capped(&twenty_sharing("/AcroForm 5 0 R", "", "/T (a)", &form));
    }

    fn mebibyte_string(prefix: &str) -> String {
        format!("({prefix}{})", "x".repeat(MIB))
    }

    /// Two leaves of a name tree, 3 MiB of values in each.
    #[test]
    fn a_name_tree_of_heavy_values_stops_at_the_expansion_cap() {
        let leaves = ["a", "b"].map(|leaf| {
            let pairs: String = (0..3)
                .map(|i| format!("({leaf}{i}) {} ", mebibyte_string("")))
                .collect();
            format!("<< /Names [{pairs}] >>")
        });
        let file = twenty_sharing_two(
            "/Names << /Dests << /Kids [5 0 R 6 0 R] >> >> /Outlines << /First 10 0 R /Last 29 0 R >>",
            "",
            "/Dest (unknown)",
            [&leaves[0], &leaves[1]],
        );
        assert_fits_then_capped(&file, crate::navigation::outline);
        assert_later_document_capped(&file);
    }

    /// Too large to be read, anything on the way to a bookmark or a link is
    /// an error, not a shorter list (decision 1 of the session).
    #[test]
    fn what_a_limit_keeps_from_being_read_is_not_left_out_of_a_list() {
        let heavy = format!("<< /X [{}] >>", "<<//>>".repeat(MIB / 6));
        let refused = |catalog: &str, page: &str, item: &str| {
            let file = twenty_sharing(catalog, page, item, &heavy);
            let doc = Document::open_with_limits(&file, keeping(8 * MIB)).expect("open");
            if page.is_empty() {
                assert_capped(crate::navigation::outline(&doc), 4 * MIB);
            } else {
                assert_capped(crate::navigation::links(&doc, 0), 4 * MIB);
            }
        };
        refused("/Outlines 5 0 R", "", "/T (a)");
        refused("/Outlines << /First 5 0 R /Last 5 0 R >>", "", "/T (a)");
        let root = "/Outlines << /First 10 0 R /Last 29 0 R >>";
        for item in [
            "/Title 5 0 R",
            "/A 5 0 R",
            "/A << /S /URI /URI 5 0 R >>",
            "/A << /S /GoTo /D 5 0 R >>",
            "/Dest 5 0 R",
            "/Dest << /D 5 0 R >>",
            "/Dest [3 0 R /XYZ 5 0 R 0 0]",
        ] {
            refused(root, "", item);
        }
        for names in [
            "/Pages 5 0 R",
            "/Dests 5 0 R",
            "/Dests << /a 5 0 R >>",
            "/Names 5 0 R",
            "/Names << /Dests 5 0 R >>",
            "/Names << /Dests << /Names 5 0 R >> >>",
            "/Names << /Dests << /Kids 5 0 R >> >>",
            "/Names << /Dests << /Kids [5 0 R] >> >>",
            "/Names << /Dests << /Names [(a) 5 0 R] >> >>",
        ] {
            refused(&format!("{root} {names}"), "", "/Dest (a)");
        }
        refused("", "/Annots 5 0 R", "/T (a)");
        refused("", "/Annots [5 0 R]", "/T (a)");
        refused("", "/Annots [10 0 R]", "/Subtype /Link /Rect 5 0 R");
        refused("", "/Annots [10 0 R]", "/Subtype /Link /Rect [5 0 R 0 9 9]");
    }

    #[test]
    fn a_compressed_object_that_weighs_too_much_once_read_is_an_error() {
        let heavy = format!("[{}]", "<<//>>".repeat(MIB / 6));
        let file = twenty_sharing("", "", "/T (a)", &heavy);
        let doc = Document::open(&file).expect("open");
        assert!(matches!(doc.get(page(5)), Ok(Some(Object::Array(_)))));
        let doc = Document::open_with_limits(&file, keeping(8 * MIB)).expect("open");
        assert_capped(doc.get(page(5)), 4 * MIB);
    }

    #[test]
    fn links_sharing_an_address_stop_at_the_expansion_cap() {
        let annots: String = (10..30).map(|num| format!("{num} 0 R ")).collect();
        let action = format!("<< /S /URI /URI (http:{}) >>", "x".repeat(MIB));
        let file = twenty_sharing(
            "",
            &format!("/Annots [{annots}]"),
            "/Subtype /Link /Rect [0 0 9 9] /A 5 0 R",
            &action,
        );
        assert_fits_then_capped(&file, |doc| crate::navigation::links(doc, 0));
    }

    #[test]
    fn many_tiny_documents_do_not_add_up_their_expansion_caps() {
        let file = twenty_numbers_for(&format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /X ({}) >>",
            "x".repeat(MIB / 4)
        ));
        let open = || Document::open_with_limits(&file, keeping(16 * MIB)).expect("open");
        // 5 MiB of pages fit in 8, not five times that.
        assert!(crate::ops::pages(&open()).is_ok());
        let docs = [open(), open(), open(), open(), open()];
        let cap = Document::expansion_cap_of(&docs);
        assert!(cap < 16 * MIB, "{cap}");
        assert_capped(crate::ops::merge(&docs), cap);
        // Nor does one page taken a hundred times.
        let selection = [crate::ops::Selection::Pages(vec![0; 100])];
        let docs = [open()];
        assert_capped(
            crate::ops::merge_selected(&docs, &selection),
            docs[0].expansion_cap(),
        );
    }

    #[test]
    fn the_documents_of_a_merge_share_one_cache() {
        // Two streams of 4 MiB each, and room for 10 MiB.
        let file = pages_in_padded_streams(2, 4);
        let open = || Document::open_with_limits(&file, keeping(10 * MIB)).expect("open");
        let docs: Vec<_> = (0..5).map(|_| open()).collect();
        for doc in &docs {
            assert_eq!(crate::ops::pages(doc).expect("pages").len(), 2);
        }
        let held = || docs.iter().map(retained).sum::<usize>();
        assert!(held() >= 40 * MIB);
        let out = crate::ops::merge(&docs).expect("merge");
        assert_eq!(Document::open(&out).expect("reopen").page_count(), Ok(10));
        assert!(held() <= 10 * MIB, "{}", held());

        // Releasing is not held against the document: it reads on.
        let doc = open();
        for _ in 0..50 {
            assert!(matches!(doc.get(page(10)), Ok(Some(_))));
            doc.release_decoded();
            assert_eq!(retained(&doc), 0);
        }
    }

    #[test]
    fn writing_does_not_drop_what_a_limit_keeps_from_being_read() {
        // The page is sound; the object it refers to does not fit.
        let page_dict = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Extra 4 0 R >>";
        let mut huge = object_stream(&[(4, "(x)")], false);
        let build_with = |huge: &[u8]| {
            let objects = [
                (1, CATALOG.as_bytes().to_vec()),
                (2, PAGES.as_bytes().to_vec()),
                (3, page_dict.as_bytes().to_vec()),
                (5, huge.to_vec()),
            ];
            let rows = [None, None, None, Some((2, 5, 0)), None];
            build_with_xref_stream(&objects, &rows, 7)
        };
        let writes = |file: &[u8]| {
            let doc = Document::open_with_limits(file, keeping(200)).expect("open");
            assert_eq!(doc.reconstructed(), None);
            let rewritten = crate::writer::Writer::new(doc.version()).write(&doc);
            [
                rewritten.err(),
                crate::ops::extract_pages(&doc, &[0]).err(),
                crate::ops::merge(&[doc]).err(),
            ]
        };
        assert_eq!(writes(&build_with(&huge)), [None, None, None]);
        huge = object_stream(&[(4, &format!("({})", "x".repeat(200)))], true);
        for error in writes(&build_with(&huge)) {
            assert!(
                matches!(error, Some(Error::LimitExceeded { limit: 200, .. })),
                "{error:?}"
            );
        }
    }

    #[test]
    fn a_stream_that_fails_is_loaded_once() {
        // /First beyond the data: every object of the stream is lost.
        let broken = stream("/Type /ObjStm /N 100 /First 999", b"3 0 null");
        let objects = [
            (1, CATALOG.as_bytes().to_vec()),
            (2, PAGES.as_bytes().to_vec()),
            (103, broken),
        ];
        let mut rows = vec![None, None];
        rows.extend((0..100).map(|i| Some((2, 103, i))));
        rows.push(None);
        let file = build_with_xref_stream(&objects, &rows, 105);
        let doc = Document::open(&file).expect("open");
        assert_eq!(doc.reconstructed(), None);
        let ((), loads) = loads(|| {
            for num in 3..103 {
                assert!(matches!(
                    doc.get(page(num)),
                    Err(Error::BadObjectStream {
                        stream_num: 103,
                        ..
                    })
                ));
            }
        });
        assert_eq!(loads, 1);
    }

    #[test]
    fn going_round_streams_that_do_not_fit_together_ends() {
        let file = pages_in_padded_streams(2, 1);
        let doc = Document::open_with_limits(&file, keeping(3 * MIB / 2)).expect("open");
        let rounds = 3 * RELOAD_FACTOR;
        let (refused, loads) = loads(|| {
            (0..rounds)
                .flat_map(|_| [10, 11])
                .find_map(|num| doc.get(page(num)).err())
        });
        assert!(
            matches!(refused, Some(Error::LimitExceeded { what, .. }) if what.contains("again")),
            "{refused:?}"
        );
        // Two first loads, then reloads up to the allowance.
        assert!(loads <= 2 + RELOAD_FACTOR * 3 / 2 + 1, "{loads}");
        // What is still in the cache stays readable.
        assert!([10, 11].iter().any(|&num| doc.get(page(num)).is_ok()));
    }

    /// Streams that inflate to much: the first loads share one budget, and a
    /// caller that lets go of what was read does not use it up.
    #[test]
    fn what_object_streams_give_is_bounded_for_the_document() {
        const PAGES_IN_FILE: u32 = 40;
        let file = pages_in_padded_streams(PAGES_IN_FILE, 4);
        let limits = DecodeLimits {
            max_output: 8 * MIB,
            ..DecodeLimits::default()
        };
        let most = (8 * MIB + 128 * file.len()).div_ceil(4 * MIB);
        assert!(most < 20, "the premise: {most}");
        let doc = Document::open_with_limits(&file, limits).expect("open");
        let read = || {
            let all = (10..10 + PAGES_IN_FILE).map(|num| doc.get(page(num)));
            all.filter(Result::is_ok).count()
        };
        let (first, first_loads) = loads(read);
        assert!(first >= 2 && first <= most, "{first}, {most}");
        // A stream past the budget is refused without being looked at.
        assert_eq!(first_loads, first);
        for _ in 0..50 {
            doc.release_decoded();
            assert_eq!(read(), first);
        }
    }

    /// A stream that leaves the cache and comes back costs what its filters
    /// took and gave, even when what is kept of it is a short error.
    #[test]
    fn reading_a_failed_stream_again_costs_what_it_decoded() {
        let limits = keeping(1000);
        let failed = || Err(Error::UnexpectedEof);
        for spent in [
            Spent {
                taken: 0,
                given: 9000,
            },
            Spent {
                taken: 900,
                given: 0,
            },
        ] {
            let mut cache = StreamCache::new(100, limits);
            cache.insert(1, failed(), spent);
            cache.evicted.insert(1);
            cache.remove(1);
            let mut reloads = 0;
            while cache.get(1).is_none() {
                cache.insert(1, failed(), spent);
                cache.remove(1);
                reloads += 1;
            }
            // 16 times what the cache keeps, and 16 times the file.
            assert_eq!(reloads, 2, "{spent:?}");
        }
    }
}
