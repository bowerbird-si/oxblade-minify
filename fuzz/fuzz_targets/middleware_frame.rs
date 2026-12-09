//! The skip rule of the middleware on random statuses and headers (`response::eligible`): no panic,
//! and the answers the rule promises.
//!
//! The input is a frame: two bytes of status, little-endian, then a name and a value, each ending
//! in a NUL byte, as often as they come.

#![no_main]

use libfuzzer_sys::fuzz_target;
use oxblade_minify::response::eligible;

fuzz_target!(|data: &[u8]| {
    let Some(status) = data.first_chunk::<2>() else {
        return;
    };
    let status = u16::from_le_bytes(*status);

    let mut headers = Vec::new();
    let mut field = &data[2..];

    while let Some((name, rest)) = split(field) {
        let Some((value, rest)) = split(rest) else {
            break;
        };

        headers.push((name, value));
        field = rest;
    }

    let minified = eligible(status, headers.iter().copied());

    // a bodyless or partial status is never minified
    if (100..200).contains(&status) || matches!(status, 204 | 206 | 304) {
        assert!(!minified, "status {status} with {} headers is minified", headers.len());
    }

    for (name, _) in &headers {
        // a response that carries one of these is never minified, whatever its case
        for refused in [
            &b"content-disposition"[..],
            b"content-range",
            b"trailer",
            b"transfer-encoding",
            b"etag",
            b"content-md5",
            b"content-digest",
            b"repr-digest",
            b"digest",
        ] {
            if name.eq_ignore_ascii_case(refused) {
                assert!(!minified, "status {status} with a `{refused:?}` header is minified");
            }
        }
    }

    // an ordinary page is
    if status == 200 && headers.is_empty() {
        assert!(minified);
    }
});

/// The field that starts at `field` and ends before its first NUL byte, and what follows it.
fn split(field: &[u8]) -> Option<(&[u8], &[u8])> {
    let end = field.iter().position(|&byte| byte == 0)?;

    Some((&field[..end], &field[end + 1..]))
}
