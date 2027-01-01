//! The reader of content streams (`fyp_core::content`) on arbitrary bytes:
//! it always comes to an end, never panics, and keeps no more names than it
//! is allowed.
#![no_main]
use libfuzzer_sys::fuzz_target;

use fyp_core::content;

const MOST: usize = 1000;

fuzz_target!(|data: &[u8]| {
    let found = content::uses(data, MOST);
    assert!(!found.certain || found.names.len() <= MOST);
    // What follows can only add names: a page is never given less for a
    // content that goes on, unless its end was not certain.
    let longer = content::uses(&[data, b"\n/Name Do"].concat(), MOST + 1);
    assert!(!found.certain || !longer.certain || found.names.is_subset(&longer.names));
});
