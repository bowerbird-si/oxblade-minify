//! Laravel applications for the adapter's fixture tests: the probe routes of the HTTP cases, the
//! files of the asset and helper cases, and the settings a case gives.

#![cfg(feature = "laravel")]
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers fail on invalid setup"
)]

use std::path::{Path, PathBuf};

use base64::Engine as _;
use http_body_util::BodyExt as _;
use laravel::axum::body::Body;
use laravel::axum::http::{HeaderMap, HeaderName, HeaderValue};
use laravel::container::Inject;
use laravel::foundation::{Application, ApplicationBuilder};
use laravel::http::{File, IntoResponse, Json, MiddlewareGroup, Response, Streamed, header};
use laravel::routing::Router;
use oxblade_minify::laravel::{
    MinifyConfig, MinifyCss, MinifyHtml, MinifyJavascript, MinifyServiceProvider, SkipMinify, assets,
};
use serde_json::{Value, json};
use tower::ServiceExt as _;

/// A document to minify: whole, and different once minified.
pub const PAGE: &[u8] = b"<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <title>Demo</title>\n</head>\n<body>\n    <h1>Title</h1>\n    <!-- a comment -->\n    <p>First</p>\n</body>\n</html>\n";

/// `PAGE` after the HTML stage.
pub const PAGE_MINIFIED: &[u8] = b"<!DOCTYPE html><html lang=\"en\"><head><title>Demo</title></head><body><h1>Title</h1><p>First</p></body></html>";

/// The document all HTTP cases answer, before its stages.
pub const HTTP_PAGE: &str = "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n    <meta charset=\"utf-8\">\n    <title>Demo</title>\n<link rel=\"stylesheet\" href=\"a.css\"></head>\n<body>\n<div class=\"wrap\">\n    <h1>Title</h1>\n    <p>First</p>\n    <!-- a comment -->\n    <p>Second</p>\n</div>\n</body>\n</html>\n";

/// A byte string of a case or a fixture: itself, or what its `base64` object holds.
pub fn bytes(value: &Value) -> Vec<u8> {
    match value {
        Value::String(text) => text.as_bytes().to_vec(),
        Value::Object(encoded) => base64::engine::general_purpose::STANDARD
            .decode(encoded["base64"].as_str().unwrap_or_default())
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// What a probe route answers, from the case in progress. PHP's probe routes read the same plan.
pub struct Plan {
    /// The document of the case.
    pub html: Vec<u8>,
    /// The kind of answer: `page`, `view`, `json`, `file`, `download`, `stream`, `empty`, `blank`
    /// or `redirect`.
    pub kind: String,
    /// The status of the answer.
    pub status: u16,
    /// The headers the case gives the answer.
    pub headers: Vec<(String, String)>,
    /// PHP's view data `ignore_minify => true`. The framework doesn't let a package read a
    /// response's view data, so the port's marker takes its place (D23).
    pub skip: bool,
    /// The file of the `file` and `download` answers.
    pub file: PathBuf,
}

/// The probe route's answer, as PHP's probe answers.
pub async fn answer(inject: Inject<Plan>) -> Response {
    let plan = &*inject;
    let html = plan.html.clone();
    let mut response = match plan.kind.as_str() {
        "json" => Json(json!({ "html": String::from_utf8_lossy(&html) })).into_response(),
        "file" => File::new(&plan.file).content_type("text/html").into_response(),
        "download" => File::download(&plan.file).name("page.html").into_response(),
        "stream" => Streamed::new(futures_util::stream::once(async move { html }))
            .content_type("text/html")
            .into_response(),
        _ => page(html, plan.status),
    };

    if plan.kind == "redirect" {
        response.headers_mut().insert(
            header::LOCATION,
            HeaderValue::from_static("https://example.com/next"),
        );
    }

    for (name, value) in &plan.headers {
        let name = HeaderName::try_from(name.as_str()).expect("the case names a header");
        let value = HeaderValue::try_from(value.as_str()).expect("the case gives a header value");
        response.headers_mut().insert(name, value);
    }

    if plan.skip {
        response.extensions_mut().insert(SkipMinify);
    }

    response
}

/// An HTML answer, as Symfony's `Response` gives it: `text/html; charset=UTF-8`.
pub fn page(html: impl Into<Body>, status: u16) -> Response {
    let response = laravel::axum::http::Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=UTF-8")
        .body(html.into())
        .expect("a status and a content type are valid");

    Response::from_http(response)
}

/// The `minify` settings a case gives, in PHP's keys, over PHP's defaults.
pub fn settings(config: Option<&Value>) -> MinifyConfig {
    let mut settings = MinifyConfig::default();

    for (key, value) in config.and_then(Value::as_object).into_iter().flatten() {
        match key.as_str() {
            "enabled" => settings.enabled = value.as_bool() == Some(true),
            "ignore" => {
                settings.ignore = value
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect();
            }
            "obfuscate" => settings.obfuscate = value.as_bool() == Some(true),
            "insert_semicolon" => {
                settings.insert_semicolon_css = value["css"].as_bool() == Some(true);
                settings.insert_semicolon_js = value["js"].as_bool() == Some(true);
            }
            "assets_enabled" => settings.assets_enabled = value.as_bool() == Some(true),
            "assets_route" => settings.assets_route = value.as_str().unwrap_or_default().to_owned(),
            "assets_storage" => settings.assets_storage = value.as_str().unwrap_or_default().to_owned(),
            other => panic!("no `minify` setting `{other}`"),
        }
    }

    settings
}

/// An application on `base` with the package's provider and the given `minify` settings.
pub fn builder(base: &Path, settings: MinifyConfig) -> ApplicationBuilder {
    Application::configure()
        .for_testing(base)
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_config(move |config, _| *config.section_mut::<MinifyConfig>() = settings)
}

/// The three middleware of a case, in its registration order.
pub fn group(names: &[Value]) -> MiddlewareGroup {
    let mut group = MiddlewareGroup::new();

    for name in names.iter().filter_map(Value::as_str) {
        match name {
            "MinifyHtml" => {
                group.append(MinifyHtml);
            }
            "MinifyCss" => {
                group.append(MinifyCss);
            }
            "MinifyJavascript" => {
                group.append(MinifyJavascript);
            }
            other => panic!("no middleware `{other}`"),
        }
    }

    group
}

/// An application with PHP's probe routes: `/`, `/probe` and everything under `/probe` answer
/// the case, behind its middleware. `web` puts them in the `web` group with the middleware
/// appended to it, as PHP's probe does for a `web_group` case.
pub fn probe(builder: ApplicationBuilder, plan: Plan, names: Vec<Value>, web: bool) -> ApplicationBuilder {
    builder
        .with_services(|services| {
            services.instance(plan);
        })
        .with_middleware({
            let names = names.clone();
            move |middleware, _| {
                if web {
                    middleware.web(|group| append(group, &names));
                }
            }
        })
        .with_routing(move |routes, _| {
            let register = move |route: &mut Router| {
                for uri in ["/", "/probe", "/probe/{*any}"] {
                    if web || names.is_empty() {
                        route.get(uri, answer);
                    } else {
                        route.get(uri, answer).middleware(group(&names));
                    }
                }
            };

            if web {
                routes.web(register);
            } else {
                routes.routes(register);
            }
        })
}

fn append(group: &mut MiddlewareGroup, names: &[Value]) {
    for name in names {
        match name.as_str() {
            Some("MinifyHtml") => {
                group.append(MinifyHtml);
            }
            Some("MinifyCss") => {
                group.append(MinifyCss);
            }
            Some("MinifyJavascript") => {
                group.append(MinifyJavascript);
            }
            _ => {}
        }
    }
}

/// An application with the asset route and the case's settings. A case with `runtime_config`
/// changes the settings after the provider registered the route (PHP's `assets_enabled => false`
/// at request time); the application's settings can't change after that, so the route is added by
/// hand, as the provider adds it while the setting is on.
pub fn asset_route(
    builder: ApplicationBuilder,
    settings: &MinifyConfig,
    runtime: Option<&Value>,
) -> ApplicationBuilder {
    let uri = format!("/{}/{{*file}}", settings.assets_route.trim_matches('/'));

    match runtime
        .and_then(|runtime| runtime.get("assets_enabled"))
        .and_then(Value::as_bool)
    {
        Some(false) => builder.with_routing(move |routes, _| {
            routes.routes(move |route| {
                route.get(&uri, assets);
            });
        }),
        _ => builder,
    }
}

/// The file trees of a case group: `conformance/cases/<group>.json` holds them.
pub fn trees(group: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/cases")
        .join(format!("{group}.json"));

    let cases: Value = serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("{}: {error}", path.display()));

    cases["trees"].clone()
}

/// Writes a tree under `base`: its files, its symlinks, and its empty directories.
pub fn plant(base: &Path, tree: &Value) {
    for (path, content) in tree["files"].as_object().into_iter().flatten() {
        let path = base.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes(content)).unwrap();
    }

    for (link, target) in tree["symlinks"].as_object().into_iter().flatten() {
        let path = base.join(link);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target.as_str().unwrap_or_default(), &path).unwrap();
    }

    for directory in tree["directories"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        std::fs::create_dir_all(base.join(directory)).unwrap();
    }
}

/// What the application answered to a request.
pub struct Answer {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

/// Sends a request through the application's router, and reads the whole answer, bytes included.
pub async fn call(app: &Application, method: &str, uri: &str) -> Answer {
    app.boot().await.expect("the application boots");

    let request = laravel::axum::http::Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "localhost")
        .body(Body::empty())
        .unwrap_or_else(|error| panic!("the request `{method} {uri}` is invalid: {error}"));

    let response = app
        .clone()
        .into_router()
        .oneshot(request)
        .await
        .unwrap_or_else(|error| match error {});

    let (parts, body) = response.into_parts();
    let body = body
        .collect()
        .await
        .expect("the answer's body is read")
        .to_bytes();

    Answer {
        status: parts.status.as_u16(),
        headers: parts.headers,
        body: body.to_vec(),
    }
}

/// A header of an answer, as text.
pub fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}
