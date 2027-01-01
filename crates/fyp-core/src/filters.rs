//! Standard stream filters (ISO 32000-2, 7.4).
//!
//! Implemented: `FlateDecode` (7.4.4) with the TIFF and PNG predictors
//! (7.4.4.4), `ASCIIHexDecode` (7.4.2), `ASCII85Decode` (7.4.3) and
//! `RunLengthDecode` (7.4.5). `LZWDecode` (7.4.4), the image filters
//! (7.4.6 to 7.4.9) and non-identity `Crypt` filters (7.4.10) report
//! [`Error::Unsupported`].
//!
//! Every decoder is bounded: the amount of decoded data never exceeds
//! [`DecodeLimits::max_output`], whatever the input claims, so a small
//! hostile stream cannot inflate into gigabytes ([`Error::LimitExceeded`]).
//! A chain of filters is bounded too, in length ([`MAX_FILTERS`]) and in what
//! its filters hand to one another: the work spent on a stream follows its
//! size in the file, its last filter aside. The streams that hold the
//! structure of a file are bounded together ([`DecodeBudget`]).
//!
//! Tolerance, in line with the rest of the reader: leading whitespace before
//! zlib data, corrupt or truncated tails after some data was produced, and
//! raw deflate data without the zlib header are all accepted, as the major
//! readers do. Truly undecodable data is [`Error::Filter`].

use std::io::Read;

use flate2::read::{DeflateDecoder, ZlibDecoder};

use crate::lexer::is_whitespace;
use crate::object::{Dict, Name, Object};
use crate::{Error, Result};

/// Default ceiling on decoded data: 256 MiB.
pub const DEFAULT_MAX_OUTPUT: usize = 256 * 1024 * 1024;

/// Default ceiling on the decoded data a document keeps: 512 MiB, some 40
/// times the largest need of the corpus (13 MB decoded, pdf.js
/// `bug1978317.pdf`). Twice [`DEFAULT_MAX_OUTPUT`], so that two streams of
/// the largest size allowed can be read in turn without being decoded again
/// each time.
pub const DEFAULT_MAX_RETAINED: usize = 512 * 1024 * 1024;

/// Most filters one stream may name. Real files chain two at most (the whole
/// corpus, 1 January 2027); the standard gives no maximum (ISO 32000-2,
/// 7.4.1).
pub const MAX_FILTERS: usize = 10;

/// Most bytes the filters of a stream hand to one another, all together: a
/// fixed part, and a share for the bytes of the stream in the file. Only the
/// output of the last filter is useful and may be large; data made to be
/// filtered again is encoded, and about as long as what it comes from. In the
/// corpus it is at most 8.6 times as long, and 129 kB longer. Some data takes
/// microseconds per byte to inflate into nothing (empty deflate blocks): more
/// would let a file of a few hundred bytes hold the reader for minutes.
const MAX_HANDED: usize = 64 << 10;
const HANDED_FACTOR: usize = 16;

/// Bounds applied while decoding (protection against hostile files).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodeLimits {
    /// Maximum size, in bytes, of the output of any single filter stage. Also
    /// the fixed part of what the cross-reference and object streams of a
    /// document may decode to, all together; the rest follows the size of
    /// the file.
    pub max_output: usize,
    /// Maximum size, in bytes, of the decoded object streams (ISO 32000-2,
    /// 7.5.7) one [`crate::document::Document`] keeps at any time, their
    /// index included. The least recently used ones leave first; a stream
    /// that does not fit alone is an [`Error::LimitExceeded`].
    pub max_retained: usize,
}

impl Default for DecodeLimits {
    fn default() -> Self {
        DecodeLimits {
            max_output: DEFAULT_MAX_OUTPUT,
            max_retained: DEFAULT_MAX_RETAINED,
        }
    }
}

/// Apply the `/Filter` chain of a stream dictionary to its raw `data`, with
/// the matching `/DecodeParms`, under the default [`DecodeLimits`].
///
/// `resolve` follows indirect references found in the dictionary (the
/// document layer passes [`crate::document::Document::resolve`]; callers
/// without a document pass `|o| Ok(o.clone())`, in which case references
/// are treated as `null`).
pub fn decode_stream<R>(dict: &Dict, data: &[u8], resolve: R) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    decode_stream_with(dict, data, resolve, DecodeLimits::default())
}

/// Same as [`decode_stream`] with explicit limits.
pub fn decode_stream_with<R>(
    dict: &Dict,
    data: &[u8],
    resolve: R,
    limits: DecodeLimits,
) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    decode_stream_counting(dict, data, resolve, limits, &mut Spent::default())
}

/// Most bytes one byte of deflated data stands for (RFC 1951: 258 for two
/// bits), rounded up.
pub(crate) const MOST_INFLATION: usize = 1040;

/// What decoding cost, in bytes, which the size of the result does not tell.
/// Two counts, for neither bounds the other: a byte given costs about a
/// nanosecond, but empty deflate blocks take microseconds per byte and give
/// nothing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Spent {
    /// Bytes the filters took in: those of the stream, then what each filter
    /// handed to the next.
    pub(crate) taken: usize,
    /// Bytes the filters gave. One that failed counts for what it inflated,
    /// or for its limit when it met it. Work slower than inflating, such as
    /// that of a predictor, counts as the bytes inflated in the same time.
    pub(crate) given: usize,
}

/// What undoing a predictor costs for each of its bytes, in bytes inflated:
/// 16 to 19 ns were measured on 1 January 2027, for samples of one bit
/// (TIFF) and rows of one byte (PNG).
const PREDICTOR_COST: usize = 16;

/// What decoding the streams that hold the structure of a file may still
/// cost, all together: a fixed part, and a share for the size of the file.
/// Each stream has its own limits, but a file of a few kilobytes may hold
/// dozens, or make them overlap.
#[derive(Debug, Clone)]
pub(crate) struct DecodeBudget {
    most: Spent,
    left: Spent,
}

/// The fixed part and the share for the filters' input. Streams that do not
/// overlap take in no more than the file, and what their filters hand to one
/// another. Before any filter, those of a real file of the corpus hold 0.93
/// times its size at most (1 January 2027).
const MIN_TAKEN: usize = 64 << 10;
const TAKEN_FACTOR: usize = 4;

/// The share for the filters' output, next to
/// [`DecodeLimits::max_output`]. A real file of the corpus gives 8.5 times
/// its size at most.
const GIVEN_FACTOR: usize = 128;

impl DecodeBudget {
    /// The budget of one reading of the structure of a file of `input_len`
    /// bytes.
    pub(crate) fn new(input_len: usize, limits: DecodeLimits) -> DecodeBudget {
        DecodeBudget::of(Spent {
            taken: input_len
                .saturating_mul(TAKEN_FACTOR)
                .saturating_add(MIN_TAKEN),
            given: input_len
                .saturating_mul(GIVEN_FACTOR)
                .saturating_add(limits.max_output),
        })
    }

    pub(crate) fn of(most: Spent) -> DecodeBudget {
        DecodeBudget { most, left: most }
    }

    /// An error once the budget is used up, naming `what` it was for. To be
    /// asked before the next stream is even parsed: parsing copies its data.
    /// The budget may be exceeded by one stream, which has its own limits.
    pub(crate) fn check(&self, what: &'static str) -> Result<()> {
        let limit = if self.left.taken == 0 {
            self.most.taken
        } else if self.left.given == 0 {
            self.most.given
        } else {
            return Ok(());
        };
        Err(Error::LimitExceeded { limit, what })
    }

    pub(crate) fn spend(&mut self, spent: Spent) {
        self.left.taken = self.left.taken.saturating_sub(spent.taken);
        self.left.given = self.left.given.saturating_sub(spent.given);
    }
}

/// [`decode_stream_with`], adding to `spent` what each filter took and gave,
/// whether it succeeded or not.
pub(crate) fn decode_stream_counting<R>(
    dict: &Dict,
    data: &[u8],
    resolve: R,
    limits: DecodeLimits,
    spent: &mut Spent,
) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    decode_chain(dict, data, resolve, limits, spent, false)
}

/// The one loop over the filters of a stream, with its limits. `whole`: see
/// [`decode_stream_whole`].
fn decode_chain<R>(
    dict: &Dict,
    data: &[u8],
    resolve: R,
    limits: DecodeLimits,
    spent: &mut Spent,
    whole: bool,
) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    // Whoever reads the stream has copied it, decoded or not.
    spent.taken = spent.taken.saturating_add(data.len());
    let chain = filter_chain(dict, &resolve)?;
    let mut current = data.to_vec();
    let most_handed = data
        .len()
        .saturating_mul(HANDED_FACTOR)
        .saturating_add(MAX_HANDED)
        .min(limits.max_output);
    let mut may_hand = most_handed;
    for (i, (name, parms)) in chain.iter().enumerate() {
        let is_last = i + 1 == chain.len();
        let limits = DecodeLimits {
            max_output: if is_last { limits.max_output } else { may_hand },
            ..limits
        };
        if whole && !is_complete(name, &current, limits) {
            return Err(Error::Filter {
                filter: name.as_str_lossy(),
                message: "data without its end".into(),
            });
        }
        if i > 0 {
            spent.taken = spent.taken.saturating_add(current.len());
        }
        let mut work = PredictorWork::default();
        let applied = apply_filter(name, parms.as_ref(), &current, &resolve, limits, &mut work);
        let given = match &applied {
            // PNG rows lose a byte each, which was inflated too.
            Ok(out) => out.len().max(work.inflated),
            // The predictor is what failed, everything once inflated.
            Err(_) if work.inflated > 0 => work.inflated,
            Err(Error::LimitExceeded { .. }) => limits.max_output,
            Err(_) => 0,
        };
        let undone = work.undone.saturating_mul(PREDICTOR_COST);
        spent.given = spent.given.saturating_add(given).saturating_add(undone);
        current = match applied {
            Ok(out) if out.len() <= limits.max_output => out,
            Ok(_) | Err(Error::LimitExceeded { .. }) if !is_last => {
                return Err(Error::LimitExceeded {
                    limit: most_handed,
                    what: "data the filters of a stream hand to one another",
                });
            }
            Ok(_) => return Err(limit(limits, "decoded stream data")),
            Err(e) => return Err(e),
        };
        if !is_last {
            may_hand = may_hand.saturating_sub(current.len());
        }
    }
    Ok(current)
}

/// The filters of a stream with their parameters, in application order
/// (ISO 32000-2, 7.4.1: `/Filter` is a name or an array of names,
/// `/DecodeParms` a dictionary or an array with one item per filter).
fn filter_chain<R>(dict: &Dict, resolve: &R) -> Result<Vec<(Name, Option<Dict>)>>
where
    R: Fn(&Object) -> Result<Object>,
{
    let filters = match dict.get(&Name::new("Filter")).map(resolve).transpose()? {
        None | Some(Object::Null) => return Ok(Vec::new()),
        Some(Object::Name(n)) => vec![n],
        // A limit like the others, so that no caller takes the stream for a
        // broken one and goes on without it: nothing of it is decoded.
        Some(Object::Array(items)) if items.len() > MAX_FILTERS => {
            return Err(Error::LimitExceeded {
                limit: 0,
                what: "data of a stream with more than 10 filters",
            })
        }
        Some(Object::Array(items)) => items
            .iter()
            .map(|item| match resolve(item)? {
                Object::Name(n) => Ok(n),
                _ => Err(Error::Filter {
                    filter: "/Filter".into(),
                    message: "array holds something that is not a filter name".into(),
                }),
            })
            .collect::<Result<Vec<_>>>()?,
        Some(_) => {
            return Err(Error::Filter {
                filter: "/Filter".into(),
                message: "must be a name or an array of names".into(),
            })
        }
    };
    // `/DP` is the inline-image abbreviation (8.9.7); tolerated here.
    let parms_entry = dict
        .get(&Name::new("DecodeParms"))
        .or_else(|| dict.get(&Name::new("DP")));
    let mut parms: Vec<Option<Dict>> = match parms_entry.map(resolve).transpose()? {
        Some(Object::Dict(d)) => vec![Some(d)],
        // Parameters past the last filter serve nothing, and each may be a
        // reference to an object long to read.
        Some(Object::Array(items)) => items
            .iter()
            .take(filters.len())
            .map(|item| match resolve(item)? {
                Object::Dict(d) => Ok(Some(d)),
                _ => Ok(None),
            })
            .collect::<Result<Vec<_>>>()?,
        // Missing, `null` or junk: no parameters.
        _ => Vec::new(),
    };
    // Tolerance: a lone dictionary next to several filters belongs to the
    // one that takes parameters (predictors of Flate/LZW), not to the first.
    if parms.len() == 1 && filters.len() > 1 {
        if let Some(pos) = filters.iter().position(takes_predictor) {
            let lone = parms.pop().flatten();
            parms = vec![None; filters.len()];
            if let Some(slot) = parms.get_mut(pos) {
                *slot = lone;
            }
        }
    }
    let mut parms = parms.into_iter();
    Ok(filters
        .into_iter()
        .map(|name| {
            let p = parms.next().flatten();
            (name, p)
        })
        .collect())
}

fn takes_predictor(name: &Name) -> bool {
    matches!(
        name.0.as_slice(),
        b"FlateDecode" | b"Fl" | b"LZWDecode" | b"LZW"
    )
}

/// One filter stage. Abbreviated names come from inline images
/// (ISO 32000-2, table 92) and are tolerated on ordinary streams.
fn apply_filter<R>(
    name: &Name,
    parms: Option<&Dict>,
    data: &[u8],
    resolve: &R,
    limits: DecodeLimits,
    work: &mut PredictorWork,
) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    match name.0.as_slice() {
        b"FlateDecode" | b"Fl" => {
            let out = flate_decode(data, limits)?;
            work.inflated = out.len();
            apply_predictor_parms(out, parms, resolve, &mut work.undone)
        }
        b"LZWDecode" | b"LZW" => Err(Error::Unsupported {
            feature: "LZWDecode filter (ISO 32000-2, 7.4.4)",
        }),
        b"ASCIIHexDecode" | b"AHx" => Ok(ascii_hex_decode(data)),
        b"ASCII85Decode" | b"A85" => ascii85_decode(data),
        b"RunLengthDecode" | b"RL" => run_length_decode(data, limits),
        b"Crypt" => Ok(data.to_vec()),
        b"CCITTFaxDecode" | b"CCF" => Err(Error::Unsupported {
            feature: "CCITTFaxDecode filter (ISO 32000-2, 7.4.6)",
        }),
        b"JBIG2Decode" => Err(Error::Unsupported {
            feature: "JBIG2Decode filter (ISO 32000-2, 7.4.7)",
        }),
        b"DCTDecode" | b"DCT" => Err(Error::Unsupported {
            feature: "DCTDecode filter (ISO 32000-2, 7.4.8)",
        }),
        b"JPXDecode" => Err(Error::Unsupported {
            feature: "JPXDecode filter (ISO 32000-2, 7.4.9)",
        }),
        _ => Err(Error::Filter {
            filter: name.as_str_lossy(),
            message: "unknown filter".into(),
        }),
    }
}

// ---------------------------------------------------------------------------
// FlateDecode (ISO 32000-2, 7.4.4)
// ---------------------------------------------------------------------------

/// Inflate zlib data, bounded by `limits.max_output`.
///
/// Tolerance: leading whitespace is skipped; data that fails after some
/// output was produced yields that output (truncated streams are common);
/// data without a zlib header is retried as raw deflate.
pub fn flate_decode(data: &[u8], limits: DecodeLimits) -> Result<Vec<u8>> {
    let start = data
        .iter()
        .position(|&b| !is_whitespace(b))
        .unwrap_or(data.len());
    let trimmed = data.get(start..).unwrap_or_default();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let (out, failed) = inflate_bounded(ZlibDecoder::new(trimmed), limits)?;
    if !failed || !out.is_empty() {
        return Ok(out);
    }
    let (out, failed) = inflate_bounded(DeflateDecoder::new(data), limits)?;
    if !failed || !out.is_empty() {
        return Ok(out);
    }
    Err(Error::Filter {
        filter: "FlateDecode".into(),
        message: "corrupt deflate data".into(),
    })
}

/// Read everything `reader` yields, up to the limit. Returns the bytes and
/// whether the reader failed (after producing them). Only a size overrun is
/// an error here: callers decide what a corrupt tail means.
fn inflate_bounded<R: Read>(reader: R, limits: DecodeLimits) -> Result<(Vec<u8>, bool)> {
    let cap = u64::try_from(limits.max_output)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut out = Vec::new();
    let failed = reader.take(cap).read_to_end(&mut out).is_err();
    if out.len() > limits.max_output {
        return Err(limit(limits, "inflated FlateDecode data"));
    }
    Ok((out, failed))
}

// ---------------------------------------------------------------------------
// Predictors (ISO 32000-2, 7.4.4.4)
// ---------------------------------------------------------------------------

/// Predictor parameters from `/DecodeParms` (ISO 32000-2, table 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Predictor {
    /// 1 (none), 2 (TIFF) or 10 to 15 (PNG).
    pub predictor: u8,
    /// Interleaved colour components per sample (`/Colors`, default 1).
    pub colors: usize,
    /// Bits per component: 1, 2, 4, 8 or 16 (`/BitsPerComponent`, default 8).
    pub bits_per_component: usize,
    /// Samples per row (`/Columns`, default 1).
    pub columns: usize,
}

/// Upper bound on `/Colors`. The standard allows more than 4 since PDF 1.5
/// but gives no maximum; this keeps row sizes sane on hostile input.
const MAX_COLORS: usize = 256;

/// What a filter that takes a predictor went through, for [`Spent`].
#[derive(Default)]
struct PredictorWork {
    /// Bytes inflated, before any predictor.
    inflated: usize,
    /// Those a predictor was then undone on.
    undone: usize,
}

fn apply_predictor_parms<R>(
    data: Vec<u8>,
    parms: Option<&Dict>,
    resolve: &R,
    undone: &mut usize,
) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    let Some(parms) = parms else {
        return Ok(data);
    };
    let int = |key: &str, default: i64| -> Result<i64> {
        match parms.get(&Name::new(key)).map(resolve).transpose()? {
            Some(Object::Integer(i)) => Ok(i),
            _ => Ok(default),
        }
    };
    let predictor = int("Predictor", 1)?;
    if predictor == 1 {
        return Ok(data);
    }
    let bad = |message: &str| Error::Filter {
        filter: "Predictor".into(),
        message: message.into(),
    };
    let predictor = match predictor {
        2 | 10..=15 => u8::try_from(predictor).map_err(|_| bad("value out of range"))?,
        _ => return Err(bad("unknown /Predictor value")),
    };
    let colors = usize::try_from(int("Colors", 1)?)
        .ok()
        .filter(|c| (1..=MAX_COLORS).contains(c))
        .ok_or_else(|| bad("/Colors out of range"))?;
    let bits_per_component = usize::try_from(int("BitsPerComponent", 8)?)
        .ok()
        .filter(|b| matches!(b, 1 | 2 | 4 | 8 | 16))
        .ok_or_else(|| bad("/BitsPerComponent must be 1, 2, 4, 8 or 16"))?;
    let columns = usize::try_from(int("Columns", 1)?)
        .ok()
        .filter(|&c| c >= 1)
        .ok_or_else(|| bad("/Columns must be at least 1"))?;
    *undone = data.len();
    apply_predictor(
        &data,
        Predictor {
            predictor,
            colors,
            bits_per_component,
            columns,
        },
    )
}

/// Undo a TIFF (2) or PNG (10 to 15) predictor. Predictor 1 returns the
/// input unchanged.
pub fn apply_predictor(data: &[u8], p: Predictor) -> Result<Vec<u8>> {
    let bad = |message: &str| Error::Filter {
        filter: "Predictor".into(),
        message: message.into(),
    };
    if !(1..=MAX_COLORS).contains(&p.colors)
        || !matches!(p.bits_per_component, 1 | 2 | 4 | 8 | 16)
        || p.columns == 0
    {
        return Err(bad("invalid predictor parameters"));
    }
    let bits_per_pixel = p
        .colors
        .checked_mul(p.bits_per_component)
        .ok_or_else(|| bad("row too wide"))?;
    let row_bits = bits_per_pixel
        .checked_mul(p.columns)
        .ok_or_else(|| bad("row too wide"))?;
    let row_len = row_bits.div_ceil(8);
    // Bytes per pixel, rounded up, as PNG defines it.
    let bpp = bits_per_pixel.div_ceil(8);
    match p.predictor {
        1 => Ok(data.to_vec()),
        2 => Ok(tiff_unpredict(data, row_len, p)),
        10..=15 => png_unpredict(data, row_len, bpp),
        _ => Err(bad("unknown /Predictor value")),
    }
}

/// PNG predictors: each row starts with a filter-type byte, 0 to 4
/// (ISO 32000-2, table 10; PNG specification, "Filter Algorithms"). The
/// `/Predictor` value only sets the encoder's choice; the decoder reads the
/// type byte of every row.
fn png_unpredict(data: &[u8], row_len: usize, bpp: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len());
    let mut prev: Vec<u8> = Vec::new();
    let stride = row_len.saturating_add(1);
    for chunk in data.chunks(stride) {
        let Some((&filter_type, row)) = chunk.split_first() else {
            break;
        };
        let mut cur = Vec::with_capacity(row.len());
        for (i, &raw) in row.iter().enumerate() {
            let left = i
                .checked_sub(bpp)
                .and_then(|j| cur.get(j))
                .copied()
                .unwrap_or(0);
            let up = prev.get(i).copied().unwrap_or(0);
            let up_left = i
                .checked_sub(bpp)
                .and_then(|j| prev.get(j))
                .copied()
                .unwrap_or(0);
            let predicted = match filter_type {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, up_left),
                other => {
                    return Err(Error::Filter {
                        filter: "Predictor".into(),
                        message: format!("unknown PNG filter type {other}"),
                    })
                }
            };
            cur.push(raw.wrapping_add(predicted));
        }
        out.extend_from_slice(&cur);
        prev = cur;
    }
    Ok(out)
}

/// Paeth predictor (PNG specification, filter type 4).
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i16::from(a) + i16::from(b) - i16::from(c);
    let pa = (p - i16::from(a)).abs();
    let pb = (p - i16::from(b)).abs();
    let pc = (p - i16::from(c)).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// TIFF predictor 2: horizontal differencing, each sample is the difference
/// with the sample of the same component to its left (TIFF 6.0, section 14).
fn tiff_unpredict(data: &[u8], row_len: usize, p: Predictor) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    let row_len = row_len.max(1);
    for row in data.chunks(row_len) {
        match p.bits_per_component {
            8 => {
                let mut cur: Vec<u8> = Vec::with_capacity(row.len());
                for (i, &raw) in row.iter().enumerate() {
                    let left = i
                        .checked_sub(p.colors)
                        .and_then(|j| cur.get(j))
                        .copied()
                        .unwrap_or(0);
                    cur.push(raw.wrapping_add(left));
                }
                out.extend_from_slice(&cur);
            }
            16 => {
                let mut cur: Vec<u16> = Vec::with_capacity(row.len() / 2);
                let (pairs, odd) = row.as_chunks::<2>();
                for pair in pairs {
                    let raw = pair.iter().fold(0u16, |acc, &b| (acc << 8) | u16::from(b));
                    let left = cur
                        .len()
                        .checked_sub(p.colors)
                        .and_then(|j| cur.get(j))
                        .copied()
                        .unwrap_or(0);
                    cur.push(raw.wrapping_add(left));
                }
                out.extend(cur.iter().flat_map(|v| v.to_be_bytes()));
                // A dangling odd byte cannot be a sample: keep it as is.
                out.extend_from_slice(odd);
            }
            bits => {
                // 1, 2 or 4 bits: unpack the samples, add, repack.
                let per_byte = 8 / bits;
                let mask = (1u8 << bits) - 1;
                let wanted = p.colors.saturating_mul(p.columns);
                let mut samples: Vec<u8> = Vec::with_capacity(row.len() * per_byte);
                for &byte in row {
                    for k in (0..per_byte).rev() {
                        if samples.len() == wanted {
                            break;
                        }
                        let raw = (byte >> (k * bits)) & mask;
                        let left = samples
                            .len()
                            .checked_sub(p.colors)
                            .and_then(|j| samples.get(j))
                            .copied()
                            .unwrap_or(0);
                        samples.push(raw.wrapping_add(left) & mask);
                    }
                }
                for group in samples.chunks(per_byte) {
                    let mut byte = 0u8;
                    for k in 0..per_byte {
                        let s = group.get(k).copied().unwrap_or(0);
                        byte |= s << ((per_byte - 1 - k) * bits);
                    }
                    out.push(byte);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// ASCIIHexDecode (ISO 32000-2, 7.4.2)
// ---------------------------------------------------------------------------

/// Decode hexadecimal text up to the `>` end-of-data marker. Whitespace is
/// skipped; so is any other non-hex byte (tolerance, as pdf.js does). An odd
/// trailing digit is taken as the high nibble of a final byte.
pub fn ascii_hex_decode(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() / 2);
    let mut high: Option<u8> = None;
    for &b in data {
        if b == b'>' {
            break;
        }
        let Some(digit) = hex_digit(b) else {
            continue;
        };
        match high.take() {
            None => high = Some(digit),
            Some(h) => out.push((h << 4) | digit),
        }
    }
    if let Some(h) = high {
        out.push(h << 4);
    }
    out
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// ASCII85Decode (ISO 32000-2, 7.4.3)
// ---------------------------------------------------------------------------

/// Decode base-85 text up to the `~>` end-of-data marker. Tolerates a
/// leading `<~` (the Adobe convention outside PDF) and a missing marker.
pub fn ascii85_decode(data: &[u8]) -> Result<Vec<u8>> {
    let bad = |message: &str| Error::Filter {
        filter: "ASCII85Decode".into(),
        message: message.into(),
    };
    let start = data
        .iter()
        .position(|&b| !is_whitespace(b))
        .unwrap_or(data.len());
    let body = data.get(start..).unwrap_or_default();
    let body = body.strip_prefix(b"<~").unwrap_or(body);
    let mut out = Vec::with_capacity(body.len() / 5 * 4);
    let mut acc: u32 = 0;
    let mut count = 0usize;
    for &b in body {
        match b {
            b'~' => break,
            b'z' if count == 0 => out.extend_from_slice(&[0, 0, 0, 0]),
            b'z' => return Err(bad("`z` inside a group")),
            b'!'..=b'u' => {
                acc = acc
                    .checked_mul(85)
                    .and_then(|v| v.checked_add(u32::from(b - b'!')))
                    .ok_or_else(|| bad("group value exceeds 2^32"))?;
                count += 1;
                if count == 5 {
                    out.extend_from_slice(&acc.to_be_bytes());
                    acc = 0;
                    count = 0;
                }
            }
            b if is_whitespace(b) => {}
            _ => return Err(bad("byte outside the `!`..`u` range")),
        }
    }
    // Final partial group: pad with `u`, keep count - 1 bytes.
    match count {
        0 => {}
        1 => return Err(bad("final group has a single character")),
        n => {
            for _ in n..5 {
                acc = acc
                    .checked_mul(85)
                    .and_then(|v| v.checked_add(84))
                    .ok_or_else(|| bad("group value exceeds 2^32"))?;
            }
            out.extend_from_slice(acc.to_be_bytes().get(..n - 1).unwrap_or_default());
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Decoding that admits no loss
// ---------------------------------------------------------------------------

/// [`decode_stream_with`] for a caller that must not take a part for the
/// whole: data that stops before its filter says it ends, which the tolerant
/// reading yields as it is, is an [`Error::Filter`]. A wrong or missing
/// checksum after complete deflate data (RFC 1950) loses nothing and is
/// accepted.
pub(crate) fn decode_stream_whole<R>(
    dict: &Dict,
    data: &[u8],
    resolve: R,
    limits: DecodeLimits,
) -> Result<Vec<u8>>
where
    R: Fn(&Object) -> Result<Object>,
{
    decode_chain(dict, data, resolve, limits, &mut Spent::default(), true)
}

/// Whether `data` holds the end-of-data mark of filter `name`. A filter with
/// no such mark, or that is not implemented, is left to [`apply_filter`].
fn is_complete(name: &Name, data: &[u8], limits: DecodeLimits) -> bool {
    match name.0.as_slice() {
        b"FlateDecode" | b"Fl" => deflate_ends(data, limits),
        b"ASCIIHexDecode" | b"AHx" => data.contains(&b'>'),
        b"ASCII85Decode" | b"A85" => data.contains(&b'~'),
        b"RunLengthDecode" | b"RL" => {
            let mut at = 0usize;
            loop {
                at = match data.get(at) {
                    None => return false,
                    Some(128) => return true,
                    Some(&length @ 0..=127) => at.saturating_add(usize::from(length) + 2),
                    Some(_) => at.saturating_add(2),
                };
            }
        }
        _ => true,
    }
}

/// Whether the zlib data [`flate_decode`] reads reaches its last block
/// (RFC 1951, 3.2.3), or stops after an empty stored block: some programs,
/// Acrobat among them, flush their data that way and never close it. A cut
/// elsewhere does not look like that. Nothing is kept of what it inflates
/// to; an empty stream has nothing to lose. Past the limit it is left to the
/// decoding to say so.
fn deflate_ends(data: &[u8], limits: DecodeLimits) -> bool {
    let start = data
        .iter()
        .position(|&b| !is_whitespace(b))
        .unwrap_or(data.len());
    let zlib = data.get(start..).unwrap_or_default();
    // Without a sound header, `flate_decode` reads raw deflate data.
    let sound = matches!(zlib, [method, flags, ..]
        if method & 0x0F == 8 && (u16::from(*method) << 8 | u16::from(*flags)) % 31 == 0);
    let mut rest = if sound {
        zlib.get(2..).unwrap_or_default()
    } else {
        data
    };
    if zlib.is_empty() {
        return true;
    }
    let mut state = flate2::Decompress::new(false);
    let mut sink = vec![0u8; 32 * 1024];
    loop {
        let (taken, given) = (state.total_in(), state.total_out());
        match state.decompress(rest, &mut sink, flate2::FlushDecompress::None) {
            Ok(flate2::Status::StreamEnd) => return true,
            Err(_) => return false,
            Ok(_) => {}
        }
        let step = usize::try_from(state.total_in() - taken).unwrap_or(usize::MAX);
        rest = rest.get(step..).unwrap_or_default();
        if step == 0 && state.total_out() == given {
            return rest.is_empty() && data.ends_with(&[0, 0, 0xFF, 0xFF]);
        }
        if state.total_out() > u64::try_from(limits.max_output).unwrap_or(u64::MAX) {
            return true;
        }
    }
}

// ---------------------------------------------------------------------------
// RunLengthDecode (ISO 32000-2, 7.4.5)
// ---------------------------------------------------------------------------

/// Decode run-length data up to the 128 end-of-data byte. A run cut short
/// by the end of input yields what was there (tolerance). Output is bounded
/// by `limits.max_output`: a run byte expands 128-fold.
pub fn run_length_decode(data: &[u8], limits: DecodeLimits) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut bytes = data.iter().copied();
    while let Some(length) = bytes.next() {
        match length {
            128 => break,
            0..=127 => {
                let n = usize::from(length) + 1;
                out.extend(bytes.by_ref().take(n));
            }
            _ => {
                let Some(b) = bytes.next() else {
                    break;
                };
                let n = 257 - usize::from(length);
                out.extend(std::iter::repeat_n(b, n));
            }
        }
        if out.len() > limits.max_output {
            return Err(limit(limits, "RunLengthDecode output"));
        }
    }
    Ok(out)
}

fn limit(limits: DecodeLimits, what: &'static str) -> Error {
    Error::LimitExceeded {
        limit: limits.max_output,
        what,
    }
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::parser::Parser;
    use std::io::Write;

    fn direct(o: &Object) -> Result<Object> {
        Ok(o.clone())
    }

    fn dict(src: &str) -> Dict {
        match Parser::new(src.as_bytes()).parse_object().expect("dict") {
            Object::Dict(d) => d,
            other => panic!("not a dict: {other:?}"),
        }
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(data).expect("compress");
        enc.finish().expect("finish")
    }

    const NO_LIMIT: DecodeLimits = DecodeLimits {
        max_output: usize::MAX,
        max_retained: usize::MAX,
    };

    // --- ASCIIHexDecode ---

    #[test]
    fn hex_known_vectors() {
        assert_eq!(ascii_hex_decode(b"48656C6C6F>"), b"Hello");
        assert_eq!(ascii_hex_decode(b"48 65\n6c 6C\t6f >"), b"Hello");
        // Odd digit count: last digit is the high nibble (7.4.2).
        assert_eq!(ascii_hex_decode(b"4>"), b"\x40");
        assert_eq!(ascii_hex_decode(b"414>"), b"\x41\x40");
        // No EOD marker, junk ignored.
        assert_eq!(ascii_hex_decode(b"41x42"), b"AB");
        assert_eq!(ascii_hex_decode(b""), b"");
        assert_eq!(ascii_hex_decode(b">"), b"");
    }

    // --- ASCII85Decode ---

    #[test]
    fn ascii85_known_vectors() {
        assert_eq!(
            ascii85_decode(b"87cURD_*#4DfTZ)~>").unwrap(),
            b"Hello, World"
        );
        // Full groups only.
        assert_eq!(ascii85_decode(b"87cURDZ~>").unwrap(), b"Hello");
        assert_eq!(ascii85_decode(b"87cURD_*#4DfTZ)").unwrap(), b"Hello, World");
        // `z` shorthand and whitespace anywhere.
        assert_eq!(ascii85_decode(b"z\n87cU\rR~>").unwrap(), b"\0\0\0\0Hell");
        assert_eq!(
            ascii85_decode(b"<~87cURD_*#4DfTZ)~>").unwrap(),
            b"Hello, World"
        );
        // Partial groups of 2, 3 and 4 characters.
        assert_eq!(ascii85_decode(b"5l~>").unwrap(), b"A");
        assert_eq!(ascii85_decode(b"5sb~>").unwrap(), b"AB");
        assert_eq!(ascii85_decode(b"5sdp~>").unwrap(), b"ABC");
        assert_eq!(ascii85_decode(b"~>").unwrap(), b"");
        // Max group value.
        assert_eq!(ascii85_decode(b"s8W-!~>").unwrap(), b"\xff\xff\xff\xff");
    }

    #[test]
    fn ascii85_errors() {
        assert!(matches!(
            ascii85_decode(b"87cUv~>"),
            Err(Error::Filter { .. })
        ));
        assert!(matches!(ascii85_decode(b"5~>"), Err(Error::Filter { .. })));
        assert!(matches!(
            ascii85_decode(b"87czR~>"),
            Err(Error::Filter { .. })
        ));
        // Group above 2^32 - 1.
        assert!(matches!(
            ascii85_decode(b"uuuuu~>"),
            Err(Error::Filter { .. })
        ));
    }

    // --- RunLengthDecode ---

    #[test]
    fn run_length_known_vectors() {
        // Literal run of 3, repeat `b` 4 times, EOD, ignored tail.
        let data = b"\x02abc\xfdb\x80zzz";
        assert_eq!(run_length_decode(data, NO_LIMIT).unwrap(), b"abcbbbb");
        assert_eq!(run_length_decode(b"", NO_LIMIT).unwrap(), b"");
        assert_eq!(run_length_decode(b"\x80", NO_LIMIT).unwrap(), b"");
        // Truncated literal run: what was there.
        assert_eq!(run_length_decode(b"\x05ab", NO_LIMIT).unwrap(), b"ab");
        // Truncated repeat run: nothing to repeat.
        assert_eq!(run_length_decode(b"\xfd", NO_LIMIT).unwrap(), b"");
        // Longest runs.
        let long = run_length_decode(b"\x81x", NO_LIMIT).unwrap();
        assert_eq!(long, vec![b'x'; 128]);
    }

    #[test]
    fn run_length_respects_limit() {
        let limits = DecodeLimits {
            max_output: 200,
            ..DecodeLimits::default()
        };
        // 128 + 49 = 177 bytes: under the limit.
        assert!(run_length_decode(b"\x81x\xd0y", limits).is_ok());
        assert_eq!(
            run_length_decode(b"\x81x\x81y", limits),
            Err(Error::LimitExceeded {
                limit: 200,
                what: "RunLengthDecode output"
            })
        );
    }

    // --- FlateDecode ---

    #[test]
    fn flate_round_trip_and_tolerances() {
        let text = b"Hello, Flate! Hello, Flate! Hello, Flate!";
        let z = zlib(text);
        assert_eq!(flate_decode(&z, NO_LIMIT).unwrap(), text);
        // Known vector: zlib of "hello" with default settings.
        let known = b"\x78\x9c\xcb\x48\xcd\xc9\xc9\x07\x00\x06\x2c\x02\x15";
        assert_eq!(flate_decode(known, NO_LIMIT).unwrap(), b"hello");
        // Leading whitespace before the header.
        let mut padded = b"\r\n ".to_vec();
        padded.extend_from_slice(&z);
        assert_eq!(flate_decode(&padded, NO_LIMIT).unwrap(), text);
        // Truncated tail: the data decoded so far.
        let cut = &z[..z.len() - 4];
        let partial = flate_decode(cut, NO_LIMIT).unwrap();
        assert!(text.starts_with(&partial), "{partial:?}");
        // Raw deflate without zlib header.
        let raw = &z[2..z.len() - 4];
        assert_eq!(flate_decode(raw, NO_LIMIT).unwrap(), text);
        assert_eq!(flate_decode(b"", NO_LIMIT).unwrap(), b"");
        assert!(matches!(
            flate_decode(b"\xff\xff\xff\xff", NO_LIMIT),
            Err(Error::Filter { .. })
        ));
    }

    #[test]
    fn flate_bomb_hits_the_limit() {
        let zeros = vec![0u8; 1 << 20];
        let bomb = zlib(&zeros);
        assert!(bomb.len() < 2048, "compressed size {}", bomb.len());
        let limits = DecodeLimits {
            max_output: 4096,
            ..DecodeLimits::default()
        };
        assert_eq!(
            flate_decode(&bomb, limits),
            Err(Error::LimitExceeded {
                limit: 4096,
                what: "inflated FlateDecode data"
            })
        );
        let exact = DecodeLimits {
            max_output: zeros.len(),
            ..DecodeLimits::default()
        };
        assert_eq!(flate_decode(&bomb, exact).unwrap().len(), zeros.len());
        assert_eq!(DecodeLimits::default().max_output, 256 * 1024 * 1024);
    }

    // --- Predictors ---

    fn png(rows: &[&[u8]]) -> Vec<u8> {
        rows.concat()
    }

    #[test]
    fn png_predictor_all_filter_types() {
        // 2 columns, 1 colour, 8 bits: rows of 2 bytes, bpp = 1.
        let p = Predictor {
            predictor: 12,
            colors: 1,
            bits_per_component: 8,
            columns: 2,
        };
        let data = png(&[
            &[0, 10, 20], // None
            &[1, 5, 3],   // Sub: 5, 8
            &[2, 1, 2],   // Up: 6, 10
            &[3, 4, 251], // Average: (0+6)/2+4 = 7, (7+10)/2+251 = 8+251 = 3
            &[4, 2, 250], // Paeth: left 0 up 7 ul 0 -> 7+2 = 9; a=9 b=3 c=7 -> p=5 pa=4 pb=2 pc=2 -> b=3 -> 253
        ]);
        assert_eq!(
            apply_predictor(&data, p).unwrap(),
            vec![10, 20, 5, 8, 6, 10, 7, 3, 9, 253]
        );
    }

    #[test]
    fn png_predictor_multi_byte_pixels() {
        // 2 colours × 8 bits: bpp = 2, so Sub looks 2 bytes back.
        let p = Predictor {
            predictor: 11,
            colors: 2,
            bits_per_component: 8,
            columns: 2,
        };
        let data = png(&[&[1, 1, 2, 3, 4]]);
        assert_eq!(apply_predictor(&data, p).unwrap(), vec![1, 2, 4, 6]);
        // 16-bit single colour: bpp = 2 as well.
        let p16 = Predictor {
            bits_per_component: 16,
            colors: 1,
            ..p
        };
        assert_eq!(apply_predictor(&data, p16).unwrap(), vec![1, 2, 4, 6]);
        // 1-bit, 12 columns: rows of 2 bytes, bpp = 1.
        let p1 = Predictor {
            bits_per_component: 1,
            colors: 1,
            columns: 12,
            predictor: 10,
        };
        assert_eq!(
            apply_predictor(&[1, 0x0f, 0x01], p1).unwrap(),
            vec![0x0f, 0x10]
        );
    }

    #[test]
    fn png_predictor_edge_cases() {
        let p = Predictor {
            predictor: 12,
            colors: 1,
            bits_per_component: 8,
            columns: 3,
        };
        // Short last row: decoded as far as it goes.
        assert_eq!(
            apply_predictor(&[2, 1, 2, 3, 2, 1], p).unwrap(),
            vec![1, 2, 3, 2]
        );
        assert_eq!(apply_predictor(&[], p).unwrap(), Vec::<u8>::new());
        assert!(matches!(
            apply_predictor(&[9, 1, 2, 3], p),
            Err(Error::Filter { .. })
        ));
        let huge = Predictor {
            columns: usize::MAX,
            ..p
        };
        assert!(matches!(
            apply_predictor(&[2, 1], huge),
            Err(Error::Filter { .. })
        ));
        let none = Predictor { predictor: 1, ..p };
        assert_eq!(apply_predictor(&[2, 1], none).unwrap(), vec![2, 1]);
    }

    #[test]
    fn tiff_predictor_8_16_and_sub_byte() {
        let p8 = Predictor {
            predictor: 2,
            colors: 2,
            bits_per_component: 8,
            columns: 3,
        };
        // Two rows of 3 RG pixels.
        let data = [10, 20, 1, 1, 1, 1, 5, 5, 250, 250, 1, 1];
        assert_eq!(
            apply_predictor(&data, p8).unwrap(),
            vec![10, 20, 11, 21, 12, 22, 5, 5, 255, 255, 0, 0]
        );
        let p16 = Predictor {
            colors: 1,
            bits_per_component: 16,
            columns: 3,
            predictor: 2,
        };
        let data = [0x01, 0x00, 0x00, 0xff, 0xff, 0x01];
        assert_eq!(
            apply_predictor(&data, p16).unwrap(),
            vec![0x01, 0x00, 0x01, 0xff, 0x01, 0x00]
        );
        let p4 = Predictor {
            colors: 1,
            bits_per_component: 4,
            columns: 4,
            predictor: 2,
        };
        // Samples 1,1,1,1 -> 1,2,3,4 ; next row 15,1,0,0 -> 15,0,0,0.
        assert_eq!(
            apply_predictor(&[0x11, 0x11, 0xf1, 0x00], p4).unwrap(),
            vec![0x12, 0x34, 0xf0, 0x00]
        );
        let p1 = Predictor {
            colors: 1,
            bits_per_component: 1,
            columns: 8,
            predictor: 2,
        };
        // 1 0 0 0 0 0 0 0 -> all ones (running xor-like add mod 2).
        assert_eq!(apply_predictor(&[0x80], p1).unwrap(), vec![0xff]);
        // Odd trailing byte with 16-bit samples is kept.
        assert_eq!(
            apply_predictor(&[0x00, 0x01, 0x07], p16).unwrap(),
            vec![0x00, 0x01, 0x07]
        );
    }

    // --- decode_stream ---

    #[test]
    fn decode_stream_chain_and_parms() {
        let text = b"chained filters";
        let hex: Vec<u8> = zlib(text)
            .iter()
            .flat_map(|b| format!("{b:02X}").into_bytes())
            .chain(b">".iter().copied())
            .collect();
        let d = dict("<< /Filter [/ASCIIHexDecode /FlateDecode] >>");
        assert_eq!(decode_stream(&d, &hex, direct).unwrap(), text);
        // Single name, no parms.
        let d = dict("<< /Filter /ASCIIHexDecode >>");
        assert_eq!(decode_stream(&d, b"41 42>", direct).unwrap(), b"AB");
        // No filter: identity.
        let d = dict("<< /Length 3 >>");
        assert_eq!(decode_stream(&d, b"raw", direct).unwrap(), b"raw");
        let d = dict("<< /Filter null >>");
        assert_eq!(decode_stream(&d, b"raw", direct).unwrap(), b"raw");
        // Flate + PNG Up predictor through /DecodeParms.
        let rows = png(&[&[2, 1, 2], &[2, 1, 1]]);
        let d = dict("<< /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns 2 >> >>");
        assert_eq!(
            decode_stream(&d, &zlib(&rows), direct).unwrap(),
            vec![1, 2, 2, 3]
        );
        // Array of parms with null for the hex stage.
        let d = dict("<< /Filter [/AHx /Fl] /DecodeParms [null << /Predictor 12 /Columns 2 >>] >>");
        let hex_rows: Vec<u8> = zlib(&rows)
            .iter()
            .flat_map(|b| format!("{b:02x}").into_bytes())
            .collect();
        assert_eq!(
            decode_stream(&d, &hex_rows, direct).unwrap(),
            vec![1, 2, 2, 3]
        );
        // Lone dict next to two filters goes to the Flate stage.
        let d = dict("<< /Filter [/AHx /Fl] /DecodeParms << /Predictor 12 /Columns 2 >> >>");
        assert_eq!(
            decode_stream(&d, &hex_rows, direct).unwrap(),
            vec![1, 2, 2, 3]
        );
        // Identity crypt filter.
        let d = dict("<< /Filter /Crypt /DecodeParms << /Name /Identity >> >>");
        assert_eq!(decode_stream(&d, b"same", direct).unwrap(), b"same");
    }

    #[test]
    fn decode_stream_resolves_references() {
        let d = dict("<< /Filter 9 0 R >>");
        let resolve = |o: &Object| match o {
            Object::Reference(_) => Ok(Object::Name(Name::new("ASCIIHexDecode"))),
            other => Ok(other.clone()),
        };
        assert_eq!(decode_stream(&d, b"41>", resolve).unwrap(), b"A");
        // With the direct resolver a reference stays a reference: error.
        assert!(matches!(
            decode_stream(&d, b"41>", direct),
            Err(Error::Filter { .. })
        ));
    }

    #[test]
    fn decode_stream_unknown_and_unsupported() {
        let d = dict("<< /Filter /LZWDecode >>");
        assert!(matches!(
            decode_stream(&d, b"", direct),
            Err(Error::Unsupported { .. })
        ));
        let d = dict("<< /Filter /DCTDecode >>");
        assert!(matches!(
            decode_stream(&d, b"", direct),
            Err(Error::Unsupported { .. })
        ));
        // A named crypt filter is applied by `Document` when the object is
        // read (see `encryption`); here it is the identity (7.4.10).
        let d = dict("<< /Filter /Crypt /DecodeParms << /Name /StdCF >> >>");
        assert_eq!(decode_stream(&d, b"raw", direct).unwrap(), b"raw");
        let d = dict("<< /Filter /Bogus >>");
        assert!(matches!(
            decode_stream(&d, b"", direct),
            Err(Error::Filter { .. })
        ));
        let d = dict("<< /Filter 42 >>");
        assert!(matches!(
            decode_stream(&d, b"", direct),
            Err(Error::Filter { .. })
        ));
        let d = dict("<< /Filter /FlateDecode /DecodeParms << /Predictor 12 /Columns -1 >> >>");
        assert!(matches!(
            decode_stream(&d, &zlib(b"x"), direct),
            Err(Error::Filter { .. })
        ));
        let d = dict("<< /Filter /FlateDecode /DecodeParms << /Predictor 7 >> >>");
        assert!(matches!(
            decode_stream(&d, &zlib(b"x"), direct),
            Err(Error::Filter { .. })
        ));
    }

    #[test]
    fn decode_stream_limit() {
        let d = dict("<< /Filter /FlateDecode >>");
        let bomb = zlib(&vec![0u8; 1 << 20]);
        let limits = DecodeLimits {
            max_output: 1000,
            ..DecodeLimits::default()
        };
        assert!(matches!(
            decode_stream_with(&d, &bomb, direct, limits),
            Err(Error::LimitExceeded { limit: 1000, .. })
        ));
    }

    /// Data cut anywhere is refused; what only its checksum lacks, or that
    /// ends on a flush, is whole.
    #[test]
    fn data_without_its_end_is_not_taken_for_the_whole() {
        let whole = |filter: &str, data: &[u8]| {
            let dict = dict(&format!("<< /Filter /{filter} >>"));
            decode_stream_whole(&dict, data, direct, DecodeLimits::default())
        };
        let text: Vec<u8> = (0..5000u32)
            .flat_map(|i| (i * i).to_string().into_bytes())
            .collect();
        let packed = zlib(&text);
        assert_eq!(whole("FlateDecode", &packed).as_ref(), Ok(&text));
        let bare = &packed[..packed.len() - 4];
        assert_eq!(whole("FlateDecode", bare).as_ref(), Ok(&text));
        assert_eq!(whole("FlateDecode", b""), Ok(Vec::new()));
        for cut in [3, 100, packed.len() / 2, packed.len() - 5] {
            assert!(whole("FlateDecode", &packed[..cut]).is_err(), "{cut}");
        }
        let mut flushed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        flushed.write_all(&text).expect("compress");
        flushed.flush().expect("flush");
        assert_eq!(whole("FlateDecode", flushed.get_ref()).as_ref(), Ok(&text));
        let raw = &packed[2..packed.len() - 4];
        assert_eq!(whole("FlateDecode", raw).as_ref(), Ok(&text));
        assert_eq!(whole("AHx", b"41 42>"), Ok(b"AB".to_vec()));
        assert!(whole("AHx", b"41 42").is_err());
        assert!(whole("A85", b"87cUR").is_err());
        assert_eq!(whole("RL", b"\x01ab\xFFc\x80"), Ok(b"abcc".to_vec()));
        assert!(whole("RL", b"\x05ab").is_err());
        assert!(whole("RL", b"\x01ab").is_err());
        assert!(whole("LZWDecode", b"").is_err());
    }

    /// The end of a bomb is not looked for past the limit.
    #[test]
    fn looking_for_the_end_stops_at_the_limit() {
        let packed = zlib(&vec![0; 8 << 20]);
        let tight = DecodeLimits {
            max_output: 1 << 16,
            ..DecodeLimits::default()
        };
        let found = decode_stream_whole(&dict("<< /Filter /Fl >>"), &packed, direct, tight);
        assert!(matches!(found, Err(Error::LimitExceeded { .. })));
    }

    /// The reading that admits no loss goes through the same limits.
    #[test]
    fn a_chain_read_whole_has_the_same_limits() {
        let whole = |filters: &str, data: &[u8]| {
            let d = dict(&format!("<< /Filter [{filters}] >>"));
            decode_stream_whole(&d, data, direct, DecodeLimits::default())
        };
        let big = vec![b' '; 8 << 20];
        let bomb = zlib(&big);
        assert_eq!(whole("/Fl /Fl", &zlib(&bomb)).as_ref(), Ok(&big));
        for (filters, why) in [
            ("/Fl /Crypt".to_string(), "hand to one another"),
            ("/Fl /Fl".to_string(), "hand to one another"),
            ("/Crypt ".repeat(MAX_FILTERS + 1), "10 filters"),
        ] {
            assert!(
                matches!(whole(&filters, &bomb), Err(Error::LimitExceeded { what, .. }) if what.contains(why)),
                "{filters}"
            );
        }
    }

    /// Ten filters are applied, eleven are not even looked at.
    #[test]
    fn a_stream_names_ten_filters_at_most() {
        let named = |count: usize| dict(&format!("<< /Filter [{}] >>", "/Crypt ".repeat(count)));
        assert_eq!(
            decode_stream(&named(MAX_FILTERS), b"x", direct),
            Ok(b"x".to_vec())
        );
        let resolved = std::cell::Cell::new(0);
        let counting = |o: &Object| {
            resolved.set(resolved.get() + 1);
            direct(o)
        };
        let refused = decode_stream(&named(MAX_FILTERS + 1), b"x", counting);
        assert!(matches!(
            refused,
            Err(Error::LimitExceeded { what, .. }) if what.contains(&format!("{MAX_FILTERS} filters"))
        ));
        assert_eq!(resolved.get(), 1, "only the array itself");
    }

    /// Parameters without a filter are not read: a thousand references to one
    /// long object would have it read a thousand times.
    #[test]
    fn parameters_past_the_last_filter_are_not_resolved() {
        let resolved = std::cell::Cell::new(0);
        let counting = |o: &Object| {
            resolved.set(resolved.get() + 1);
            direct(o)
        };
        let d = dict(&format!(
            "<< /Filter [/Crypt] /DecodeParms [{}] >>",
            "6 0 R ".repeat(1000)
        ));
        assert_eq!(decode_stream(&d, b"x", counting), Ok(b"x".to_vec()));
        assert_eq!(resolved.get(), 4, "two arrays, a filter, its parameters");
    }

    /// What goes from one filter to the next is bounded by the size of the
    /// stream, all filters together; what the last one gives is not.
    #[test]
    fn filters_hand_little_to_one_another() {
        let decode = |filters: &str, data: &[u8]| {
            let mut spent = Spent::default();
            let d = dict(&format!("<< /Filter [{filters}] >>"));
            let limits = DecodeLimits::default();
            let out = decode_stream_counting(&d, data, direct, limits, &mut spent);
            (out, spent)
        };
        let most = |data: &[u8]| MAX_HANDED + HANDED_FACTOR * data.len();
        let big = vec![b' '; 8 << 20];
        let bomb = zlib(&big);
        assert_eq!(decode("/Fl", &bomb).0.as_ref(), Ok(&big));
        // Compressed twice, as some programs do: what is handed is short.
        assert_eq!(decode("/Fl /Fl", &zlib(&bomb)).0.as_ref(), Ok(&big));
        for filters in ["/Fl /Crypt", "/Fl /AHx", "/Fl /Fl", "/Crypt /Fl /RL"] {
            let (out, spent) = decode(filters, &bomb);
            assert!(
                matches!(out, Err(Error::LimitExceeded { what, .. }) if what.contains("hand to one another")),
                "{filters}"
            );
            // `/Crypt` first gives the stream as it is.
            assert!(spent.taken <= 2 * bomb.len(), "{filters}");
            assert!(spent.given <= bomb.len() + most(&bomb), "{filters}");
        }
        // Filters without a limit of their own: `z` stands for four bytes.
        let zeros = vec![b'z'; 40_000];
        assert!(decode("/A85 /Crypt", &zeros).0.is_ok());
        // Each hand-over is allowed, not all of them together.
        let part = zlib(&vec![b' '; 30_000]);
        let (out, spent) = decode("/Fl /Crypt /Crypt", &part);
        assert!(out.is_ok());
        let each = Spent {
            taken: part.len() + 2 * 30_000,
            given: 3 * 30_000,
        };
        assert_eq!(spent, each, "each filter counts");
        let (out, spent) = decode("/Fl /Crypt /Crypt /Crypt", &part);
        // The limit itself, not what was left of it.
        assert!(matches!(out, Err(Error::LimitExceeded { limit, .. }) if limit == most(&part)));
        // The copy that goes past the limit is made, and counted.
        assert!(spent.given <= 2 * most(&part));
    }

    /// A stream that fails costs what it gave until then, no more: a broken
    /// one must not use up what a document may decode.
    #[test]
    fn a_failure_costs_what_was_decoded() {
        let spent = |entries: &str, data: &[u8]| {
            let mut spent = Spent::default();
            let limits = DecodeLimits::default();
            let d = dict(&format!("<< {entries} >>"));
            assert!(decode_stream_counting(&d, data, direct, limits, &mut spent).is_err());
            (spent.taken, spent.given)
        };
        let junk = [0xFF; 1000];
        assert_eq!(spent("/Filter /FlateDecode", &junk), (1000, 0));
        assert_eq!(spent("/Filter /LZWDecode", &junk), (1000, 0));
        // The predictor fails, everything once inflated.
        let data = zlib(&[0; 5000]);
        let bad = "/Filter /FlateDecode /DecodeParms << /Predictor 99 >>";
        assert_eq!(spent(bad, &data), (data.len(), 5000));
        // Refused before any filter: the stream was read all the same.
        assert_eq!(spent("/Filter 7", &junk), (1000, 0));
    }

    /// Undoing a predictor takes longer than inflating, and may give less
    /// than what was inflated.
    #[test]
    fn a_predictor_costs_more_than_what_it_gives() {
        let data = zlib(&[0; 6000]);
        for (parms, given) in [
            (
                "/Predictor 2 /Colors 1 /BitsPerComponent 1 /Columns 80",
                6000,
            ),
            ("/Predictor 12 /Columns 1", 3000),
        ] {
            let mut spent = Spent::default();
            let limits = DecodeLimits::default();
            let d = dict(&format!(
                "<< /Filter /FlateDecode /DecodeParms << {parms} >> >>"
            ));
            let out = decode_stream_counting(&d, &data, direct, limits, &mut spent);
            assert_eq!(out.map(|out| out.len()), Ok(given));
            assert_eq!(spent.given, 6000 * (1 + PREDICTOR_COST), "{parms}");
        }
    }

    #[test]
    fn a_budget_lets_the_last_stream_past_its_end_and_no_other() {
        let limits = DecodeLimits {
            max_output: 1000,
            ..DecodeLimits::default()
        };
        let mut budget = DecodeBudget::new(10, limits);
        let (taken, given) = (MIN_TAKEN + 40, 1000 + 1280);
        budget.spend(Spent {
            taken: taken - 1,
            given: given - 1,
        });
        assert_eq!(budget.check("x"), Ok(()));
        let refused = |limit| Err(Error::LimitExceeded { limit, what: "x" });
        let mut other = budget.clone();
        other.spend(Spent { taken: 9, given: 0 });
        assert_eq!(other.check("x"), refused(taken));
        budget.spend(Spent { taken: 0, given: 9 });
        assert_eq!(budget.check("x"), refused(given));
    }
}
