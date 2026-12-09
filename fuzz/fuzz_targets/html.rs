//! `html::replace` under both whitespace policies, with and without comment removal, on random
//! markup: no panic, and an output within the budget.

#![no_main]

use libfuzzer_sys::fuzz_target;
use oxblade_minify::html::{Options, Policy};

/// The largest input, and what an output may be: four times its input, as in the document pipeline.
const LIMIT: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    if data.len() > LIMIT {
        return;
    }

    for policy in [Policy::Safe, Policy::Php] {
        for remove_comments in [true, false] {
            let out = oxblade_minify::html::replace(data, &Options { policy, remove_comments });

            assert!(out.len() <= data.len().saturating_mul(4) + 64, "{} bytes in, {} out", data.len(), out.len());
        }
    }
});
