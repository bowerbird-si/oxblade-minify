//! The skip rule on a status and header bytes alone: `response::eligible`, D12 and D14.

use oxblade_minify::response::eligible;

/// A page's status and headers: minified.
#[test]
fn a_page_is_minified() {
    let no_headers: [(&[u8], &[u8]); 0] = [];
    assert!(eligible(200, no_headers));
    assert!(eligible(
        201,
        [(b"content-type", &b"text/html; charset=UTF-8"[..])]
    ));
    assert!(eligible(302, [(b"content-type", &b"TEXT/HTML"[..])]));
    assert!(eligible(200, [(b"content-encoding", &b"identity"[..])]));
    assert!(eligible(
        200,
        [(b"content-security-policy", &b"default-src 'self'"[..])]
    ));
}

/// `middleware.skip.*` and D12: what the headers say the middleware can't minify.
#[test]
fn what_the_headers_refuse_is_refused() {
    for (name, value) in [
        (&b"content-disposition"[..], &b"attachment"[..]),
        (b"content-range", b"bytes 0-4/10"),
        (b"trailer", b"X-Checksum"),
        (b"transfer-encoding", b"chunked"),
        (b"content-encoding", b"gzip"),
        (b"etag", b"\"abc\""),
        (b"last-modified", b"Tue, 09 Dec 2026 00:00:00 GMT"),
        (b"content-md5", b"abc"),
        (b"content-digest", b"sha-256=:abc:"),
        (b"repr-digest", b"sha-256=:abc:"),
        (b"digest", b"sha-256=:abc:"),
        (b"content-security-policy", b"script-src 'sha256-abc'"),
        (b"content-security-policy-report-only", b"script-src 'sha384-abc'"),
        (b"content-type", b"application/json"),
        (b"content-type", b"text/htmlish"),
        (b"content-type", b"text/xhtml"),
        (b"content-type", b""),
        (b"content-type", b" \t"),
    ] {
        assert!(
            !eligible(200, [(name, value)]),
            "{}",
            String::from_utf8_lossy(name)
        );
    }
}

/// `middleware.skip.*`: the statuses without a page in them.
#[test]
fn what_the_status_refuses_is_refused() {
    let no_headers: [(&[u8], &[u8]); 0] = [];
    for status in [100, 101, 204, 205, 206, 304] {
        assert!(!eligible(status, no_headers), "{status}");
    }
}
