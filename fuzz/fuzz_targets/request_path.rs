//! Exercise the middleware's percent decoder and wildcard matcher together.
#![no_main]

use libfuzzer_sys::fuzz_target;
use oxblade_minify::response::ignored;

fuzz_target!(|input: &str| {
    if input.len() > 8192 {
        return;
    }
    let mut fields = input.split('\0');
    let path = fields.next().unwrap_or_default();
    let patterns = fields.take(16).map(str::to_owned).collect::<Vec<_>>();
    let _ = ignored(path, &patterns);
});
