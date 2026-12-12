//! `document::minify`, the pipeline of the three middleware, on random pages with random settings:
//! no panic, and an output within the budget.
//!
//! The first byte picks the settings: three bits for the stages (the HTML bit also enables directive replacement), in registration order, and one
//! each for the whitespace policy, comment removal, the two semicolon inserters and `skip_ld_json`.
//! The rest of the input is the page.

#![no_main]

use libfuzzer_sys::fuzz_target;
use oxblade_minify::document::{DirectiveReplacement, Options, Stage};
use oxblade_minify::html::Policy;

/// The largest input, and what an output may be: four times its input.
const LIMIT: usize = 64 * 1024;

fuzz_target!(|data: &[u8]| {
    let Some((&settings, page)) = data.split_first() else {
        return;
    };

    if page.len() > LIMIT {
        return;
    }

    let stages = [
        (Stage::Html, 1 << 0),
        (Stage::Css, 1 << 1),
        (Stage::Javascript, 1 << 2),
    ]
    .into_iter()
    .filter(|(_, bit)| settings & bit != 0)
    .map(|(stage, _)| stage)
    .collect();

    let options = Options {
        stages,
        directives: DirectiveReplacement {
            enabled: settings & 1 != 0,
            directives: vec![("@".to_owned(), "x-on:".to_owned())],
            keep: vec!["@vite".to_owned()],
        },
        policy: if settings & (1 << 3) == 0 {
            Policy::Safe
        } else {
            Policy::Php
        },
        remove_comments: settings & (1 << 4) != 0,
        insert_semicolon_css: settings & (1 << 5) != 0,
        insert_semicolon_js: settings & (1 << 6) != 0,
        skip_ld_json: settings & (1 << 7) != 0,
        ..Options::default()
    };

    let out = oxblade_minify::document::minify(page, &options).unwrap_or_default();

    assert!(
        out.len() <= page.len().saturating_mul(4) + 64,
        "{} bytes in, {} out",
        page.len(),
        out.len()
    );
});
