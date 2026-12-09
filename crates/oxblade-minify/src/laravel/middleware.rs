//! The three middleware: [`MinifyHtml`], [`MinifyCss`] and [`MinifyJavascript`], PHP's middleware of
//! the same names.
//!
//! Add them to a middleware group or to routes, in any order and subset. They share one
//! [`Pipeline`] per request, which gives the rule of PHP's shared DOM: the middleware registered
//! last handles the response first, and the HTML stage collapses the whitespace only of the
//! `style` and `script` elements whose own stage already minified them.
//!
//! A response is left alone when:
//!
//! - `minify.enabled` is off;
//! - it carries `Content-Disposition` (a download), `Content-Range`, `Trailer`,
//!   `Transfer-Encoding`, a `Content-Encoding` other than `identity`, a validator or a digest
//!   (`ETag`, `Content-MD5`, `Content-Digest`, `Repr-Digest`, `Digest`), or a
//!   `Content-Security-Policy` with a hash of a script (D12);
//! - its `Content-Type` is set and isn't `text/html`;
//! - its body's size isn't known exactly or passes `minify.max_response_bytes`: a streamed or a
//!   pending file response, or one too large to be worth it (D14);
//! - its body is empty, or whitespace-only, or not a whole document;
//! - the response carries a [`SkipMinify`] extension, which takes the place of PHP's view data
//!   `ignore_minify => true` (D23);
//! - its path matches a `minify.ignore` pattern.
//!
//! The body is read only after the size checks, and never past the limit. A body that can't be read
//! becomes the framework's error.

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use http_body::Body as _;
use http_body_util::BodyExt as _;
use laravel::http::{Middleware, Next, Request, Response};

use crate::document::{self, Pipeline, Stage};
use crate::laravel::MinifyConfig;

/// The minification state of one request, shared by its minify middleware through the request's
/// extensions.
#[derive(Clone, Default)]
pub(super) struct SharedPipeline(Arc<Mutex<Pipeline>>);

impl SharedPipeline {
    fn lock(&self) -> std::sync::MutexGuard<'_, Pipeline> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A response extension that tells the minify middleware to leave the response alone.
///
/// PHP's way is view data: `ignore_minify => true` makes `MinifyHtml` skip the response. The
/// framework doesn't let a package read what a response was rendered with, so the port takes a
/// marker the handler adds itself (D23):
///
/// ```ignore
/// let mut response = Response::new(view("page", data! { "html" => markup }));
/// response.extensions_mut().insert(SkipMinify);
/// ```
///
/// Unlike PHP's flag, which a strict `=== true` makes of the JSON boolean alone, the marker can't
/// be set to anything but present or absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkipMinify;

/// Minifies the whitespace and comments of HTML responses, as PHP's `MinifyHtml` does.
///
/// `style` and `script` contents are left to their own middleware, except that whitespace-only
/// content goes, and that the whitespace runs of an element the CSS or the JavaScript middleware
/// already minified collapse outside literals.
#[derive(Clone, Copy, Debug, Default)]
pub struct MinifyHtml;

impl Middleware for MinifyHtml {
    fn handle(&self, request: Request, next: Next) -> impl Future<Output = laravel::Result<Response>> + Send {
        minify(Stage::Html, request, next)
    }
}

/// Minifies the content of `style` elements, as PHP's `MinifyCss` does.
///
/// An element with whitespace-only content or an `ignore--minify` attribute is left alone. Unlike
/// PHP, the middleware follows `minify.insert_semicolon.css` (D18).
#[derive(Clone, Copy, Debug, Default)]
pub struct MinifyCss;

impl Middleware for MinifyCss {
    fn handle(&self, request: Request, next: Next) -> impl Future<Output = laravel::Result<Response>> + Send {
        minify(Stage::Css, request, next)
    }
}

/// Minifies the content of `script` elements, as PHP's `MinifyJavascript` does.
///
/// An element with whitespace-only content, an `ignore--minify` attribute, a type that isn't
/// JavaScript (D19), or the type `application/ld+json` while `minify.skip_ld_json` is on, is left
/// alone. With `minify.obfuscate` on, the middleware answers an error: obfuscation isn't ported
/// (D20).
#[derive(Clone, Copy, Debug, Default)]
pub struct MinifyJavascript;

impl Middleware for MinifyJavascript {
    fn handle(&self, request: Request, next: Next) -> impl Future<Output = laravel::Result<Response>> + Send {
        minify(Stage::Javascript, request, next)
    }
}

async fn minify(stage: Stage, mut request: Request, next: Next) -> laravel::Result<Response> {
    // before the rest of the stack runs: this request's pipeline and its configuration
    let (pipeline, config) = {
        let extensions = request.extensions_mut();
        // the settings are read per request, as PHP reads them; without an application there are PHP's defaults
        let config = laravel::context::Context::current()
            .map(|_| laravel::config())
            .and_then(|config| config.get::<MinifyConfig>().cloned())
            .unwrap_or_default();
        let pipeline = extensions.get_or_insert_default::<SharedPipeline>().clone();
        (pipeline, config)
    };
    let path = request.path().to_owned();

    let mut response = next.run(request).await;

    process(stage, &mut response, &pipeline, &config, &path).await?;

    Ok(response)
}

async fn process(
    stage: Stage,
    response: &mut Response,
    pipeline: &SharedPipeline,
    config: &MinifyConfig,
    path: &str,
) -> laravel::Result<()> {
    if !config.enabled || !eligible(response) {
        return Ok(());
    }

    let (mut parts, body) = std::mem::take(response).into_http().into_parts();

    // the size has to be known exactly, and within the limit, before any of the body is read
    if !body
        .size_hint()
        .exact()
        .is_some_and(|size| size <= config.max_response_bytes)
    {
        *response = rebuilt(parts, body);
        return Ok(());
    }

    let bytes = match body.collect().await {
        Ok(collected) => collected.to_bytes(),
        Err(error) => {
            return Err(laravel::Error::msg(format!(
                "the response body couldn't be read: {error}"
            )));
        }
    };

    // an empty body, a response that opts out, an ignored path, or not a whole document
    let opts_out = parts.extensions.get::<SkipMinify>().is_some();

    if bytes.is_empty() || opts_out || ignored(path, &config.ignore) || !document::is_document(&bytes) {
        *response = rebuilt(parts, laravel::axum::body::Body::from(bytes));
        return Ok(());
    }

    let mut options = config.options(Vec::new());

    // obfuscation is refused where PHP would obfuscate
    options.obfuscate = config.obfuscate && stage == Stage::Javascript;

    let minified = pipeline
        .lock()
        .run(stage, &bytes, &options)
        .map_err(|error| laravel::Error::msg(error.to_string()))?;

    if minified != bytes && parts.headers.contains_key(laravel::http::header::CONTENT_LENGTH) {
        let length = laravel::http::HeaderValue::from_str(&minified.len().to_string())
            .map_err(|_| laravel::Error::msg("a content length couldn't be written"))?;
        parts
            .headers
            .insert(laravel::http::header::CONTENT_LENGTH, length);
    }

    *response = rebuilt(parts, laravel::axum::body::Body::from(minified));

    Ok(())
}

/// The response put together again, with another body.
fn rebuilt(parts: laravel::axum::http::response::Parts, body: laravel::axum::body::Body) -> Response {
    Response::from_http(laravel::axum::http::Response::from_parts(parts, body))
}

/// Whether a response may be minified as far as its status and headers go.
fn eligible(response: &Response) -> bool {
    use laravel::http::StatusCode;

    let status = response.status();

    if status.is_informational()
        || matches!(
            status,
            StatusCode::NO_CONTENT | StatusCode::PARTIAL_CONTENT | StatusCode::NOT_MODIFIED
        )
    {
        return false;
    }

    let headers = response.headers();

    for name in [
        "content-disposition",
        "content-range",
        "trailer",
        "transfer-encoding",
        "etag",
        "content-md5",
        "content-digest",
        "repr-digest",
        "digest",
    ] {
        if headers.contains_key(name) {
            return false;
        }
    }

    let encoding = headers
        .get("content-encoding")
        .and_then(|value| value.to_str().ok());

    if encoding.is_some_and(|encoding| !encoding.eq_ignore_ascii_case("identity")) {
        return false;
    }

    let policy = headers
        .get("content-security-policy")
        .and_then(|value| value.to_str().ok());

    if policy.is_some_and(|policy| {
        ["'sha256-", "'sha384-", "'sha512-"]
            .iter()
            .any(|hash| policy.contains(hash))
    }) {
        return false;
    }

    // PHP's cases are JSON and downloads; any other type than HTML is left alone too
    let content_type = headers.get("content-type").and_then(|value| value.to_str().ok());

    !content_type.is_some_and(|content_type| !content_type.to_ascii_lowercase().starts_with("text/html"))
}

/// Whether a path matches a `minify.ignore` pattern, as Laravel's `$request->is()` matches it: the
/// path is percent-decoded once and trimmed of its slashes (`/` stands for the root), and a pattern
/// matches it whole, with `*` as a wildcard. Matching is case-sensitive, and a path that isn't
/// valid UTF-8 once decoded matches nothing.
#[must_use]
pub fn ignored(path: &str, patterns: &[String]) -> bool {
    let Some(path) = decoded(path) else {
        return false;
    };

    let path = path.trim_matches('/');
    let path = if path.is_empty() { "/" } else { path };

    patterns.iter().any(|pattern| matches(pattern, path))
}

/// The path with its `%XX` escapes decoded; `None` when the result isn't UTF-8.
fn decoded(path: &str) -> Option<String> {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }

    let bytes = path.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;

    while at < bytes.len() {
        if bytes[at] == b'%' {
            let high = bytes.get(at + 1).and_then(|&byte| hex(byte));
            let low = bytes.get(at + 2).and_then(|&byte| hex(byte));

            if let (Some(high), Some(low)) = (high, low) {
                out.push(high * 16 + low);
                at += 3;
                continue;
            }
        }

        out.push(bytes[at]);
        at += 1;
    }

    String::from_utf8(out).ok()
}

/// Whether a value matches a pattern the way Laravel's `Str::is` matches it.
fn matches(pattern: &str, value: &str) -> bool {
    if pattern == "*" || pattern == value {
        return true;
    }

    let mut pieces = pattern.split('*');
    let Some(mut rest) = value.strip_prefix(pieces.next().unwrap_or_default()) else {
        return false;
    };

    let mut piece = pieces.next();

    while let Some(current) = piece {
        match pieces.next() {
            // the last piece ends the value
            None => return rest.ends_with(current),
            Some(next) => match rest.split_once(current) {
                Some((_, after)) => {
                    rest = after;
                    piece = Some(next);
                }
                None => return false,
            },
        }
    }

    // the pattern has no `*`: it has to be the whole value
    rest.is_empty()
}
