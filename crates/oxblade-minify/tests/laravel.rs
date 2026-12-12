//! The adapter in a Laravel for Rust application, beyond the fixtures: the settings and where
//! they come from, the responses the middleware leaves alone, the size limit, the pipeline a
//! request owns, the asset limit, and the helper outside an application.

#![cfg(feature = "laravel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails on invalid setup"
)]

mod support;

use laravel::axum::http::{HeaderName, HeaderValue};
use laravel::foundation::{Application, ApplicationBuilder};
use laravel::http::{Download, File, IntoMiddleware, IntoResponse, Request, Response, Streamed, header};
use laravel::routing::Handler;
use laravel::testing::{MakesHttpRequests, TestResponse};
use oxblade_minify::laravel::{
    MinifyConfig, MinifyCss, MinifyHtml, MinifyJavascript, MinifyServiceProvider, SkipMinify, assets,
    ignored, minify,
};

const ALL: (MinifyHtml, MinifyCss, MinifyJavascript) = (MinifyHtml, MinifyCss, MinifyJavascript);

/// An application builder with the provider and PHP's default settings, on a fresh directory.
fn application() -> (tempfile::TempDir, ApplicationBuilder) {
    let base = tempfile::tempdir().unwrap();
    let builder = Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        });
    (base, builder)
}

/// The application, with `/probe/<name>` answering `<name>` behind the three middleware and
/// `/plain/<name>` answering the same behind none.
fn canned(builder: ApplicationBuilder) -> Application {
    builder
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/probe/{*name}", answer).middleware(ALL);
                route.get("/plain/{*name}", answer);
            });
        })
        .create()
}

/// One answer per name, each a kind of response for the skip rules.
async fn answer(request: Request) -> Response {
    let name = request.path().rsplit('/').next().unwrap_or_default().to_owned();
    let page = |body: Vec<u8>, status: u16| support::page(body, status);

    let mut response = match name.as_str() {
        "created" => page(support::PAGE.to_vec(), 201),
        "moved" => page(support::PAGE.to_vec(), 302),
        "no-content" => page(Vec::new(), 204),
        "partial" => page(support::PAGE.to_vec(), 206),
        "not-modified" => page(support::PAGE.to_vec(), 304),
        "download" => Download::new("page.html", support::PAGE.to_vec()).into_response(),
        "stream" => Streamed::new(futures_util::stream::once(async { support::PAGE.to_vec() }))
            .content_type("text/html; charset=UTF-8")
            .into_response(),
        "file" => File::new(std::path::Path::new(&laravel::config().app.base_path).join("storage/page.html"))
            .content_type("text/html; charset=UTF-8")
            .into_response(),
        "empty" => page(Vec::new(), 200),
        "blank" => page(b"\n  \t\n".to_vec(), 200),
        "fragment" => page(b"<div>\n    <p>Just a fragment</p>\n</div>\n".to_vec(), 200),
        "large" => page(document(1_048_577), 200),
        // every other name answers the page, with the headers below
        _ => page(support::PAGE.to_vec(), 200),
    };

    if name == "no-content-type" {
        response.headers_mut().remove(header::CONTENT_TYPE);
    }

    let headers: Vec<(&str, String)> = match name.as_str() {
        "partial" => vec![("content-range", "bytes 0-50/100".to_owned())],
        "etag" => vec![("etag", "\"abc123\"".to_owned())],
        "content-md5" => vec![("content-md5", "Q2hlY2sgSW50ZWdyaXR5IQ==".to_owned())],
        "content-digest" => vec![("content-digest", "sha-256=:AAAAAAAA:".to_owned())],
        "repr-digest" => vec![("repr-digest", "sha-256=:AAAAAAAA:".to_owned())],
        "digest" => vec![("digest", "sha-256=:AAAAAAAA:".to_owned())],
        "content-range" => vec![("content-range", "bytes 0-50/100".to_owned())],
        "trailer" => vec![("trailer", "X-Checksum".to_owned())],
        "transfer-encoding" => vec![("transfer-encoding", "chunked".to_owned())],
        "gzip" => vec![("content-encoding", "gzip".to_owned())],
        "identity" => vec![("content-encoding", "identity".to_owned())],
        "csp-hash" => vec![(
            "content-security-policy",
            "script-src 'sha256-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA='".to_owned(),
        )],
        "csp" => vec![(
            "content-security-policy",
            "script-src 'self' 'nonce-abc'".to_owned(),
        )],
        "text" => vec![("content-type", "text/plain; charset=UTF-8".to_owned())],
        "xhtml" => vec![("content-type", "application/xhtml+xml".to_owned())],
        "attachment" => vec![(
            "content-disposition",
            "attachment; filename=\"page.html\"".to_owned(),
        )],
        "length" => vec![("content-length", support::PAGE.len().to_string())],
        _ => Vec::new(),
    };

    for (name, value) in headers {
        response.headers_mut().insert(
            HeaderName::from_static(name),
            HeaderValue::from_str(&value).unwrap(),
        );
    }

    response
}

/// A whole document of exactly `len` bytes, longer than its minified form.
fn document(len: usize) -> Vec<u8> {
    let head = b"<html><head><title>T</title></head><body><p>x</p>";
    let tail = b"</p></body></html>";
    let mut document = head.to_vec();
    document.resize(len - tail.len(), b' ');
    document.extend_from_slice(tail);
    document
}

async fn through<H, T>(middleware: impl IntoMiddleware + 'static, answer: H) -> TestResponse
where
    H: Handler<T>,
    T: 'static,
{
    let (_, builder) = application();
    builder
        .with_routing(move |routes, _| {
            routes.routes(move |route| {
                route.get("/page", answer).middleware(middleware);
            });
        })
        .create()
        .get("/page")
        .await
}

/// `middleware.skip.*` and D12: nothing here is minified. PHP skips its cases because of the
/// response's class; the port goes by what the response says it is.
#[tokio::test]
async fn responses_that_arent_pages_are_left_alone() {
    let (base, builder) = application();
    std::fs::create_dir_all(base.path().join("storage")).unwrap();
    std::fs::write(base.path().join("storage/page.html"), support::PAGE).unwrap();
    let app = canned(builder);

    for name in [
        "no-content",
        "partial",
        "not-modified",
        "etag",
        "content-md5",
        "content-digest",
        "repr-digest",
        "digest",
        "content-range",
        "trailer",
        "transfer-encoding",
        "gzip",
        "csp-hash",
        "text",
        "xhtml",
        "attachment",
        "download",
        "stream",
        "file",
        "empty",
        "blank",
        "fragment",
        "large",
    ] {
        let with = app.get(format!("/probe/{name}")).await;
        let without = app.get(format!("/plain/{name}")).await;

        assert_eq!(with.status(), without.status(), "{name}: the status changed");
        assert_eq!(
            with.header("location"),
            without.header("location"),
            "{name}: a header changed"
        );
        assert_eq!(with.text(), without.text(), "{name}: the body changed");
        assert_ne!(
            with.text().as_bytes(),
            support::PAGE_MINIFIED,
            "{name}: the page was minified"
        );
    }

    // the file and stream answers do carry the page: they were skipped, not missing
    for name in ["file", "stream"] {
        assert_eq!(
            app.get(format!("/probe/{name}")).await.text().as_bytes(),
            support::PAGE,
            "{name}"
        );
    }
}

/// `middleware.html`: the statuses and headers PHP minifies, it minifies too.
#[tokio::test]
async fn pages_are_minified_whatever_their_status_and_harmless_headers() {
    let (_, builder) = application();
    let app = canned(builder);

    for name in ["page", "created", "moved", "no-content-type", "identity", "csp"] {
        let with = app.get(format!("/probe/{name}")).await;
        let without = app.get(format!("/plain/{name}")).await;

        assert_eq!(with.status(), without.status(), "{name}: the status changed");
        assert_eq!(
            without.text().as_bytes(),
            support::PAGE,
            "{name}: the route's answer"
        );
        assert_eq!(
            with.text().as_bytes(),
            support::PAGE_MINIFIED,
            "{name}: not minified"
        );
    }
}

/// A `HEAD` request gets the status of the `GET` answer and no body.
#[tokio::test]
async fn a_head_request_is_answered() {
    let (_, builder) = application();
    let app = canned(builder);

    let head = app.request(laravel::http::Method::HEAD, "/probe/page").await;
    assert_eq!(head.status(), 200);
    assert!(head.text().is_empty());
}

/// A `Content-Length` the route set follows the new body.
#[tokio::test]
async fn a_content_length_follows_the_new_body() {
    let with = through(ALL, length).await;

    assert_eq!(with.text().as_bytes(), support::PAGE_MINIFIED);
    assert_eq!(
        with.header("content-length"),
        Some(support::PAGE_MINIFIED.len().to_string()).as_deref()
    );
}

async fn length() -> Response {
    let mut response = support::page(support::PAGE, 200);
    response
        .headers_mut()
        .insert(header::CONTENT_LENGTH, HeaderValue::from(support::PAGE.len()));
    response
}

const SCRIPT: &[u8] = b"<html><head></head><body><script>\nvar a = 1;\n</script></body></html>";
const SCRIPT_MINIFIED: &[u8] = b"<html><head></head><body><script>var a=1;</script></body></html>";

/// `middleware.state-per-request` and `middleware.skip.view-data` (D23): a response marked
/// [`SkipMinify`] is left alone, and doesn't mark the requests after it.
#[tokio::test]
async fn a_marked_response_is_left_alone_and_the_pipeline_stays_with_its_request() {
    let (_, builder) = application();
    let app = builder
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/first", script).middleware(ALL);
                route.get("/marked", marked).middleware(ALL);
                route.get("/again", script).middleware(MinifyJavascript);
            });
        })
        .create();

    let first = app.get("/first").await;
    assert_eq!(first.text().as_bytes(), SCRIPT_MINIFIED);

    let marked = app.get("/marked").await;
    assert_eq!(marked.status(), 200);
    assert_eq!(
        marked.text().as_bytes(),
        SCRIPT,
        "the marker leaves the response alone"
    );

    let again = app.get("/again").await;
    assert_eq!(
        again.text().as_bytes(),
        SCRIPT_MINIFIED,
        "the JS-only response must not inherit the previous HTML stage and append a newline"
    );
}

async fn script() -> Response {
    support::page(SCRIPT, 200)
}

async fn marked() -> Response {
    let mut response = support::page(SCRIPT, 200);
    response.extensions_mut().insert(SkipMinify);
    response
}

/// `middleware.pipeline-order` at the middleware: the HTML stage collapses the whitespace of a
/// script only when the JavaScript middleware handled the response before it.
#[tokio::test]
async fn the_middleware_share_the_pipeline_of_their_request() {
    let collapsed = through((MinifyHtml, MinifyJavascript), newlines).await;
    let kept = through((MinifyJavascript, MinifyHtml), newlines).await;

    // the JavaScript stage kept the line break `let` needs, and the HTML stage keeps it too: with
    // a space instead, the script would stop being one
    assert_eq!(
        collapsed.text(),
        "<html><head></head><body><script>let a=1\nlet b=2</script></body></html>"
    );
    // the stage after the HTML stage writes the line break PHP's DOM ends with
    assert_eq!(
        kept.text(),
        "<html><head></head><body><script>let a=1\nlet b=2</script></body></html>\n"
    );
}

/// A body whose size hint says one byte and that holds a page: what a producer that miscounts
/// sends.
struct Lying(Option<Vec<u8>>);

impl http_body::Body for Lying {
    type Data = laravel::axum::body::Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(
            self.get_mut()
                .0
                .take()
                .map(|data| Ok(http_body::Frame::data(data.into()))),
        )
    }

    fn size_hint(&self) -> http_body::SizeHint {
        let mut hint = http_body::SizeHint::default();
        hint.set_exact(1);
        hint
    }
}

async fn lying() -> Response {
    Response::from_http(laravel::axum::http::Response::new(
        laravel::axum::body::Body::new(Lying(Some(support::PAGE.to_vec()))),
    ))
}

async fn marked_lying() -> Response {
    let mut response = lying().await;
    response.extensions_mut().insert(SkipMinify);
    response
}

async fn with_trailers() -> Response {
    use http_body_util::BodyExt as _;

    let trailers = laravel::axum::body::Body::from(support::PAGE.to_vec())
        .with_trailers(async { Some(Ok(laravel::axum::http::HeaderMap::new())) });

    Response::from_http(laravel::axum::http::Response::new(
        laravel::axum::body::Body::new(trailers),
    ))
}

/// `guard.size-limits` (D14) and `SkipMinify` (D23): the body is read frame by frame and never
/// past the limit, whatever its size hint says; a marked response isn't read at all; a response
/// with trailers goes back as it was, since a minified body couldn't carry them.
#[tokio::test]
async fn a_body_is_read_only_as_far_as_the_limit_and_never_for_a_marked_response() {
    let (_, builder) = application();
    let app = builder
        .with_env("MINIFY_MAX_RESPONSE_BYTES", "8")
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/lying", lying).middleware(ALL);
                route.get("/marked", marked_lying).middleware(ALL);
                route.get("/trailers", with_trailers).middleware(ALL);
            });
        })
        .create();

    let lying = app.get("/lying").await;
    assert_eq!(
        lying.text().as_bytes(),
        support::PAGE,
        "past the limit as it streams: as it is"
    );

    let marked = app.get("/marked").await;
    assert_eq!(marked.text().as_bytes(), support::PAGE, "marked: as it is");

    let trailers = app.get("/trailers").await;
    assert_eq!(
        trailers.text().as_bytes(),
        support::PAGE,
        "with trailers: as it was"
    );
}

async fn script_with_head() -> Response {
    support::page(SCRIPT, 200)
}

async fn newlines() -> Response {
    support::page(
        "<html><head></head><body><script>let a = 1\nlet b = 2</script></body></html>",
        200,
    )
}

/// `middleware.skip.ignore`: the path is decoded once, trimmed of its slashes, and matched whole,
/// with `*` as a wildcard and case-sensitively. A path that isn't UTF-8 once decoded matches nothing.
#[test]
fn ignore_patterns_match_decoded_paths() {
    let patterns = |patterns: &[&str]| {
        patterns
            .iter()
            .map(|pattern| (*pattern).to_owned())
            .collect::<Vec<_>>()
    };

    assert!(ignored("/admin/users", &patterns(&["admin/*"])));
    assert!(!ignored("/admin", &patterns(&["/admin"])));
    assert!(ignored("/a%2Fb", &patterns(&["a/b"])));
    assert!(!ignored("/a%2Fb", &patterns(&["a%2Fb"])));
    assert!(ignored("/", &patterns(&["*"])));
    assert!(ignored("/", &patterns(&["/"])));
    assert!(ignored("/", &patterns(&["/*"])));
    assert!(!ignored("/", &patterns(&[""])));
    assert!(ignored("/probe/download/x/file", &patterns(&["*/download/*"])));
    assert!(!ignored("/probe/Admin", &patterns(&["probe/admin"])));
    assert!(
        !ignored("/probe/%FF", &patterns(&["*"])),
        "not UTF-8 once decoded"
    );
    assert!(
        !ignored("/probe/%C3%BC/x", &patterns(&["probe/%C3%BC"])),
        "a pattern isn't decoded"
    );
}

/// `config.*`: every setting reads its environment variable; the limits too.
#[tokio::test]
async fn settings_come_from_the_environment() {
    let (_, builder) = application();
    let app = builder
        .with_envs([
            ("MINIFY_ENABLED", "false"),
            ("MINIFY_ASSETS_ENABLED", "false"),
            ("MINIFY_ASSETS_ROUTE", "assets"),
            ("MINIFY_ASSETS_STORAGE", "public/assets"),
            ("MINIFY_CSS_SEMICOLON", "true"),
            ("MINIFY_JS_SEMICOLON", "true"),
            ("MINIFY_REMOVE_COMMENTS", "false"),
            ("MINIFY_OBFUSCATE", "false"),
            ("MINIFY_SKIP_LD_JSON", "false"),
            ("MINIFY_IGNORE", "admin/*,probe/x"),
            ("MINIFY_ENABLE_DIRECTIVE_REPLACEMENT", "true"),
            ("MINIFY_MAX_RESPONSE_BYTES", "2048"),
            ("MINIFY_MAX_ASSET_BYTES", "4096"),
        ])
        .create();

    let config = app.config().section::<MinifyConfig>();

    assert!(!config.enabled);
    assert!(!config.assets_enabled);
    assert_eq!(config.assets_route, "assets");
    assert_eq!(config.assets_storage, "public/assets");
    assert!(config.insert_semicolon_css);
    assert!(config.insert_semicolon_js);
    assert!(!config.remove_comments);
    assert!(!config.obfuscate);
    assert!(!config.skip_ld_json);
    assert_eq!(config.ignore, ["admin/*", "probe/x"]);
    assert!(config.enable_directive_replacement);
    assert_eq!(config.max_response_bytes, 2048);
    assert_eq!(config.max_asset_bytes, 4096);

    // `route.assets-disabled`: with assets disabled the provider registers no route
    app.get("/assets/css/app.css").await.assert_status(404);
}

/// The defaults are PHP's, except `obfuscate` (D20).
#[test]
fn the_defaults_are_phps() {
    let config = MinifyConfig::default();

    assert!(config.enabled);
    assert!(config.assets_enabled);
    assert_eq!(config.assets_route, "_minify");
    assert_eq!(config.assets_storage, "resources");
    assert!(!config.insert_semicolon_css);
    assert!(!config.insert_semicolon_js);
    assert!(config.remove_comments);
    assert!(!config.obfuscate, "D20");
    assert!(config.skip_ld_json);
    assert!(config.ignore.is_empty());
    assert!(!config.enable_directive_replacement);
    assert_eq!(config.directives, [("@".to_owned(), "x-on:".to_owned())]);
    assert_eq!(config.keep_directives, ["@vite"]);
    assert_eq!(config.max_response_bytes, 1 << 20);
    assert_eq!(config.max_asset_bytes, 2 << 20);
}

/// `guard.size-limits` (D14): a body is minified up to `max_response_bytes` and sent as it is above.
#[tokio::test]
async fn a_body_over_the_limit_is_sent_as_it_is() {
    let (_, builder) = application();
    let app = builder
        .with_env("MINIFY_MAX_RESPONSE_BYTES", "1024")
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/at", at_limit).middleware(ALL);
                route.get("/over", over_limit).middleware(ALL);
            });
        })
        .create();

    let at = app.get("/at").await;
    assert_eq!(
        at.text().as_bytes(),
        b"<html><head><title>T</title></head><body><p>x</p></p></body></html>",
        "at the limit: minified"
    );

    let over = app.get("/over").await;
    assert_eq!(over.text().as_bytes(), document(1025), "one byte over: as it is");
}

async fn at_limit() -> Response {
    support::page(document(1024), 200)
}

async fn over_limit() -> Response {
    support::page(document(1025), 200)
}

/// `guard.size-limits` (D14) for assets: a file is minified up to `max_asset_bytes` and streamed
/// as it is above, with its length.
#[tokio::test]
async fn an_asset_over_the_limit_is_sent_as_it_is() {
    let (base, builder) = application();
    support::plant(base.path(), &support::trees("assets")["default"]);
    // sixteen bytes: exactly the limit
    std::fs::write(base.path().join("resources/css/small.css"), b".c{color:red}   ").unwrap();

    let app = builder.with_env("MINIFY_MAX_ASSET_BYTES", "16").create();

    let small = support::call(&app, "GET", "/_minify/css/small.css").await;
    assert_eq!(small.status, 200);
    assert_eq!(small.body, b".c{color:red}", "at the limit: minified");

    let app_css = std::fs::read(base.path().join("resources/css/app.css")).unwrap();
    let large = support::call(&app, "GET", "/_minify/css/app.css").await;
    assert_eq!(large.status, 200);
    assert_eq!(large.body, app_css, "over the limit: as it is");
    assert_eq!(
        support::text(&large.headers, "content-length"),
        Some(app_css.len().to_string()).as_deref()
    );
    assert_eq!(
        support::text(&large.headers, "content-type"),
        Some("text/css; charset=UTF-8")
    );
}

/// Both the helper and the route keep `%2E%2E` URL spelling and serve the same file (D21).
#[tokio::test]
async fn a_dot_segment_url_still_serves_the_file() {
    let (base, builder) = application();
    support::plant(base.path(), &support::trees("assets")["default"]);
    let app = builder.create();

    let url = app.scope(async || minify("/css/../css/app.css")).await.unwrap();
    assert_eq!(url, "http://localhost/_minify/css/%2E%2E/css/app.css");

    let answer = support::call(&app, "GET", "/_minify/css/%2E%2E/css/app.css").await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, b".a{color:#abc;margin:0}");
}

/// `middleware.obfuscate` and `route.minify` without the provider: the JavaScript middleware and a
/// served script are refused, a stylesheet isn't. There is no silent fallback (D20).
#[tokio::test]
async fn obfuscation_is_refused_without_the_provider() {
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("assets")["default"]);

    let app = Application::configure()
        .for_testing(base.path())
        .with_env("MINIFY_OBFUSCATE", "true")
        .with_config(|config, _| {
            config.set(MinifyConfig {
                obfuscate: true,
                ..MinifyConfig::default()
            });
        })
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/_minify/{*file}", assets);
                route.get("/page", script_with_head).middleware(ALL);
            });
        })
        .create();

    let page = support::call(&app, "GET", "/page").await;
    assert_eq!(page.status, 500, "the JavaScript middleware refuses");
    let script = support::call(&app, "GET", "/_minify/js/app.js").await;
    assert_eq!(script.status, 500, "the asset route refuses a script");

    let stylesheet = support::call(&app, "GET", "/_minify/css/app.css").await;
    assert_eq!(stylesheet.status, 200, "a stylesheet is never obfuscated");
    assert_eq!(stylesheet.body, b".a{color:#abc;margin:0}");
}

/// `helper.minify` needs the application's context, as `url::route` does.
#[test]
#[should_panic(expected = "inside the application")]
fn the_helper_needs_an_application() {
    let _ = minify("css/app.css");
}

/// `helper.minify-errors` beyond the fixtures: a directory and a missing file aren't served.
#[tokio::test]
async fn the_helper_refuses_what_its_route_would_refuse() {
    let (base, builder) = application();
    support::plant(base.path(), &support::trees("helper")["helper"]);
    let app = builder.create();

    let (directory, missing) = app
        .scope(async || (minify("/css"), minify("/css/missing.css")))
        .await;

    assert_eq!(directory, Err(oxblade_minify::laravel::MinifyError::NotAnAsset));
    assert_eq!(missing, Err(oxblade_minify::laravel::MinifyError::NotAnAsset));
}

/// An empty `minify.assets_route` would make a route out of only slashes. An empty environment
/// variable counts as unset, so it comes from code; the provider registers nothing then, and the
/// application doesn't boot.
#[tokio::test]
async fn an_empty_assets_route_stops_the_application() {
    let (_, builder) = application();
    let refused = builder
        .with_config(|config, _| {
            config.section_mut::<MinifyConfig>().assets_route = String::new();
        })
        .create()
        .boot()
        .await
        .err()
        .map(|error| error.to_string());

    assert!(
        refused
            .as_deref()
            .is_some_and(|error| error.contains("minify.assets_route is empty")),
        "{refused:?}"
    );
}

/// A value a setting can't hold stops the application before it boots, with a message that names
/// the variable.
#[tokio::test]
async fn invalid_settings_stop_the_application() {
    let (_, builder) = application();
    let bytes = builder
        .with_env("MINIFY_MAX_RESPONSE_BYTES", "abc")
        .try_create()
        .err()
        .map(|error| error.to_string());
    assert!(
        bytes
            .as_deref()
            .is_some_and(|error| error.contains("`MINIFY_MAX_RESPONSE_BYTES` is set to `abc`")),
        "{bytes:?}"
    );

    let (_, builder) = application();
    let flag = builder
        .with_env("MINIFY_ENABLED", "maybe")
        .try_create()
        .err()
        .map(|error| error.to_string());
    assert!(
        flag.as_deref()
            .is_some_and(|error| error.contains("`MINIFY_ENABLED` is set to `maybe`")),
        "{flag:?}"
    );
}

/// The provider rejects router syntax and storage paths outside the application base.
#[tokio::test]
async fn invalid_asset_settings_stop_the_application() {
    for (field, value) in [("route", "{section}"), ("storage", ".."), ("storage", "")] {
        let (_, builder) = application();
        let error = builder
            .with_config(move |config, _| {
                let config = config.section_mut::<MinifyConfig>();
                match field {
                    "route" => config.assets_route = value.to_owned(),
                    _ => config.assets_storage = value.to_owned(),
                }
            })
            .create()
            .boot()
            .await
            .err()
            .map(|error| error.to_string());
        assert!(error.is_some_and(|error| error.contains(&format!("minify.assets_{field}"))));
    }
}
