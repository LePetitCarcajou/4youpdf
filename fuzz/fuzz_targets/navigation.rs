//! The navigation reading of the core on arbitrary bytes, as `fyp outline`
//! and `fyp links` apply it: `Document::open`, then
//! `navigation::outline` (outline items, their loops and depth, named
//! destinations through `/Dests` and the name tree, actions), then
//! `navigation::links` on every page, and `text_string` on the input
//! itself. Any byte sequence yields Ok or Err, never a panic or a hang.
//! Seeded from tests/fixtures and tests/corpus (fuzz/README.md).
#![no_main]
use libfuzzer_sys::fuzz_target;

use fyp_core::document::Document;
use fyp_core::filters::DecodeLimits;
use fyp_core::{navigation, ops};

/// Ceiling on decoded data, as for the `document` target.
const LIMITS: DecodeLimits = DecodeLimits {
    max_output: 16 << 20,
    max_retained: 32 << 20,
};

/// Pages whose links are read: enough for every seed, and a file of
/// thousands of empty pages stays fast.
const MAX_PAGES: usize = 256;

fuzz_target!(|data: &[u8]| {
    let _ = navigation::text_string(data);
    let Ok(doc) = Document::open_with_limits(data, LIMITS) else {
        return;
    };
    let _ = navigation::outline(&doc);
    let count = ops::pages(&doc).map_or(0, |p| p.len()).min(MAX_PAGES);
    for index in 0..count {
        let _ = navigation::links(&doc, index);
    }
});
