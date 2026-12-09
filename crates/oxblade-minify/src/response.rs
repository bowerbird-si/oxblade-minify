//! Which responses the middleware minify, as far as their status and headers say.
//!
//! PHP's `Minifier::shouldProcessMinify` goes by the response's class: it skips a JSON, a file and
//! a streamed response, and minifies every other response, whatever it carries. The port goes by
//! what the response says it is, so the rule works on a status and on header bytes, with no
//! framework: the `middleware_frame` fuzz target runs it on random ones.

/// Whether a response with this status and these headers is minified.
///
/// It isn't when its status is bodyless or partial (1xx, 204, 205, 206, 304), or when it carries
/// `Content-Disposition` (a download), `Content-Range`, `Trailer`, `Transfer-Encoding`, a
/// `Content-Encoding` other than `identity`, one of `ETag`, `Last-Modified`, `Content-MD5`,
/// `Content-Digest`, `Repr-Digest` and `Digest`, or a `Content-Security-Policy` or
/// `Content-Security-Policy-Report-Only` with a `'sha256-'`, `'sha384-'` or `'sha512-'` hash:
/// minified bytes would no longer match what a validator or a hash was computed over (D12). It
/// isn't either when its `Content-Type` is set and isn't `text/html`.
///
/// `headers` yields each header's name and value as bytes; names and values are compared without
/// regard to letter case.
pub fn eligible(
    status: u16,
    headers: impl IntoIterator<Item = (impl AsRef<[u8]>, impl AsRef<[u8]>)>,
) -> bool {
    // informational, no content, reset content, partial content, not modified
    if (100..200).contains(&status) || matches!(status, 204 | 205 | 206 | 304) {
        return false;
    }

    for (name, value) in headers {
        let name = name.as_ref();
        let value = value.as_ref();

        const NEVER: [&[u8]; 10] = [
            b"content-disposition",
            b"content-range",
            b"trailer",
            b"transfer-encoding",
            b"etag",
            b"last-modified",
            b"content-md5",
            b"content-digest",
            b"repr-digest",
            b"digest",
        ];

        if NEVER.iter().any(|refused| eq(name, refused)) {
            return false;
        }

        const HASHES: [&[u8]; 3] = [b"'sha256-", b"'sha384-", b"'sha512-"];

        if eq(name, b"content-encoding") {
            if !eq(value, b"identity") {
                return false;
            }
        } else if eq(name, b"content-security-policy") || eq(name, b"content-security-policy-report-only") {
            if HASHES.iter().any(|hash| contains(value, hash)) {
                return false;
            }
        } else if eq(name, b"content-type") && !trimmed(value).is_empty() && !is_html(value) {
            return false;
        }
    }

    true
}

/// Whether a `Content-Type` value names `text/html`: its essence, before any parameter, is exactly
/// that. `text/htmlish` is another type.
fn is_html(value: &[u8]) -> bool {
    let value = trimmed(value);
    let end = value.iter().position(|&byte| byte == b';').unwrap_or(value.len());

    eq(trimmed(&value[..end]), b"text/html")
}

/// A header value without the whitespace at its ends.
fn trimmed(value: &[u8]) -> &[u8] {
    let start = value
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'\t'))
        .unwrap_or(value.len());
    let end = value
        .iter()
        .rposition(|byte| !matches!(byte, b' ' | b'\t'))
        .map_or(start, |at| at + 1);

    &value[start..end]
}

/// Whether two byte strings are equal, ASCII letter case aside.
fn eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len() && left.iter().zip(right).all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Whether `value` contains `part`, ASCII letter case aside.
fn contains(value: &[u8], part: &[u8]) -> bool {
    value.windows(part.len()).any(|window| eq(window, part))
}
