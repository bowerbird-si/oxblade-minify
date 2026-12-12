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
//!   (`ETag`, `Last-Modified`, `Content-MD5`, `Content-Digest`, `Repr-Digest`, `Digest`), or a
//!   `Content-Security-Policy` with a hash of a script (D12);
//! - its `Content-Type` is set and isn't `text/html`;
//! - its body's size isn't known exactly or passes `minify.max_response_bytes`: a streamed or a
//!   pending file response, or one too large to be worth it (D14);
//! - its body is empty, or whitespace-only, or not a whole document;
//! - the response carries a [`SkipMinify`] extension, which takes the place of PHP's view data
//!   `ignore_minify => true` (D23);
//! - its path matches a `minify.ignore` pattern.
//!
//! An opt-out and an ignored path are answered before the body is read. Otherwise the body is read
//! frame by frame, and never past the limit, whatever its size hint says: a frame that goes past
//! it, or isn't data but a trailer, ends the reading, and the response goes on with the frames that
//! were read in front of the rest. A body that can't be read becomes the framework's error.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};

use http_body::Body as _;
use http_body::Frame;
use http_body_util::BodyExt as _;
use laravel::http::{Middleware, Next, Request, Response};

use crate::document::{self, Pipeline, Stage};
use crate::laravel::MinifyConfig;
use crate::response::{eligible, ignored};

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
    if !config.enabled || !eligible(response.status().as_u16(), response.headers()) {
        return Ok(());
    }

    let (mut parts, body) = std::mem::take(response).into_http().into_parts();

    // an opt-out and an ignored path are answered before the body is read
    if parts.extensions.get::<SkipMinify>().is_some() || ignored(path, &config.ignore) {
        *response = rebuilt(parts, body);
        return Ok(());
    }

    // the size has to be known exactly, and within the limit, before any of the body is read
    if !body
        .size_hint()
        .exact()
        .is_some_and(|size| size <= config.max_response_bytes)
    {
        *response = rebuilt(parts, body);
        return Ok(());
    }

    let mut read = Read {
        data: Vec::new(),
        frame: None,
        rest: Some(body),
    };

    while let Some(mut body) = read.rest.take() {
        let frame = body.frame().await;
        read.rest = Some(body);

        match frame {
            Some(Ok(frame)) => {
                // a frame that isn't data is a trailer, which a minified body couldn't carry
                let data = match frame.into_data() {
                    Ok(data) => data,
                    Err(frame) => {
                        read.frame = Some(frame);
                        break;
                    }
                };

                let limit = usize::try_from(config.max_response_bytes).unwrap_or(usize::MAX);

                if read.data.len().saturating_add(data.len()) > limit {
                    read.frame = Some(Frame::data(data));
                    break;
                }

                read.data.extend_from_slice(&data);
            }
            Some(Err(_)) => {
                return Err(laravel::Error::msg("the response body couldn't be read"));
            }
            None => {
                read.rest = None;
            }
        }
    }

    // read to its end: the bytes are the document. Otherwise the body goes back as it was
    let bytes = (read.rest.is_none() && read.frame.is_none()).then(|| std::mem::take(&mut read.data));

    let Some(bytes) = bytes else {
        *response = rebuilt(parts, laravel::axum::body::Body::new(read));
        return Ok(());
    };

    // an empty body, or not a whole document
    if bytes.is_empty() || !document::is_document(&bytes) {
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

/// A body read for minification, to be put back when the reading stopped before its end: the data
/// read so far, the frame that stopped the reading, and the rest of the body.
struct Read {
    data: Vec<u8>,
    frame: Option<Frame<laravel::axum::body::Bytes>>,
    rest: Option<laravel::axum::body::Body>,
}

impl http_body::Body for Read {
    type Data = laravel::axum::body::Bytes;
    type Error = <laravel::axum::body::Body as http_body::Body>::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();

        if !this.data.is_empty() {
            let data = std::mem::take(&mut this.data);
            return Poll::Ready(Some(Ok(Frame::data(laravel::axum::body::Bytes::from(data)))));
        }

        if let Some(frame) = this.frame.take() {
            return Poll::Ready(Some(Ok(frame)));
        }

        match this.rest.as_mut() {
            Some(rest) => Pin::new(rest).poll_frame(cx),
            None => Poll::Ready(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::convert::Infallible;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use laravel::axum::body::{Body, Bytes};
    use laravel::http::{HeaderMap, HeaderValue};

    use super::*;

    struct Frames {
        items: VecDeque<Frame<Bytes>>,
        polled: Arc<AtomicUsize>,
    }

    impl http_body::Body for Frames {
        type Data = Bytes;
        type Error = Infallible;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
            self.polled.fetch_add(1, Ordering::Relaxed);
            Poll::Ready(self.items.pop_front().map(Ok))
        }

        fn size_hint(&self) -> http_body::SizeHint {
            http_body::SizeHint::with_exact(1)
        }
    }

    #[tokio::test]
    async fn stopping_at_the_limit_or_at_trailers_replays_every_frame() -> laravel::Result<()> {
        for stop_at_trailer in [false, true] {
            let count = Arc::new(AtomicUsize::new(0));
            let first = Bytes::from_static(b"<html>");
            let last = Bytes::from_static(b"</html>");
            let mut trailer = HeaderMap::new();
            trailer.insert("x-test", HeaderValue::from_static("preserved"));
            let second = if stop_at_trailer {
                Frame::trailers(trailer.clone())
            } else {
                Frame::data(Bytes::from_static(b"<body>0123456789</body>"))
            };
            let mut response = Response::from_http(laravel::axum::http::Response::new(Body::new(Frames {
                items: VecDeque::from([Frame::data(first.clone()), second, Frame::data(last.clone())]),
                polled: Arc::clone(&count),
            })));
            process(
                Stage::Html,
                &mut response,
                &SharedPipeline::default(),
                &MinifyConfig {
                    max_response_bytes: 8,
                    ..MinifyConfig::default()
                },
                "/",
            )
            .await?;
            assert_eq!(count.load(Ordering::Relaxed), 2);

            let mut body = response.into_http().into_body();
            let first_out = body.frame().await.transpose().map_err(laravel::Error::from)?;
            assert_eq!(first_out.as_ref().and_then(Frame::data_ref), Some(&first));
            let second_out = body.frame().await.transpose().map_err(laravel::Error::from)?;
            if stop_at_trailer {
                assert_eq!(second_out.as_ref().and_then(Frame::trailers_ref), Some(&trailer));
            } else {
                assert_eq!(
                    second_out.as_ref().and_then(Frame::data_ref).map(Bytes::as_ref),
                    Some(b"<body>0123456789</body>".as_slice())
                );
            }
            let last_out = body.frame().await.transpose().map_err(laravel::Error::from)?;
            assert_eq!(last_out.as_ref().and_then(Frame::data_ref), Some(&last));
            assert!(body.frame().await.is_none());
        }
        Ok(())
    }
}
