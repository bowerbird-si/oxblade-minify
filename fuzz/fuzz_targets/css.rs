//! `css::replace`, with and without the semicolon inserter, and `css::collapse_whitespace`, on
//! random stylesheets: no panic, and an output within the budget.

#![no_main]

use libfuzzer_sys::fuzz_target;

/// The largest input, and what an output may be: four times its input, as in the document pipeline.
const LIMIT: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    if data.len() > LIMIT {
        return;
    }

    for out in [
        oxblade_minify::css::replace(data, false),
        oxblade_minify::css::replace(data, true),
        oxblade_minify::css::collapse_whitespace(data),
    ] {
        assert!(out.len() <= data.len().saturating_mul(4) + 64, "{} bytes in, {} out", data.len(), out.len());
    }
});
