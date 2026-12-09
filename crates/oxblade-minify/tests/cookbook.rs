//! The code the cookbook and the getting-started page show, run here.
#![cfg(feature = "laravel")]
#![allow(dead_code, reason = "the cookbook's functions are examples")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails on invalid setup"
)]

mod support;

use laravel::Application;
use laravel::http::Response;
use laravel::testing::MakesHttpRequests;
use laravel::view::Html;
use oxblade_minify::document::{self, Stage};
use oxblade_minify::html::{self, Options as HtmlOptions, Policy};
use oxblade_minify::laravel::{
    MinifyConfig, MinifyCss, MinifyHtml, MinifyJavascript, MinifyServiceProvider, SkipMinify, minify,
};

/// Minify a page the way the middleware would, outside a request.
fn minify_page(page: &[u8]) -> Result<Vec<u8>, oxblade_minify::document::Error> {
    // PHP: the three middleware, in the order of the README for Laravel 11+
    let options = MinifyConfig::default().options(vec![Stage::Html, Stage::Css, Stage::Javascript]);

    document::minify(page, &options)
}

/// A page that opts out of minification.
fn report() -> Response {
    let mut response = Response::new(Html::raw(
        "<!DOCTYPE html><html lang=\"en\"><head></head><body>\n    <h1>Report</h1>\n</body></html>\n"
            .to_owned(),
    ));

    // PHP: view('report', ['ignore_minify' => true])
    response.extensions_mut().insert(SkipMinify);

    response
}

/// An application with the provider, the middleware in the `web` group and the given settings.
fn application(
    base: &std::path::Path,
    configure: impl FnOnce(&mut MinifyConfig) + 'static,
) -> laravel::Application {
    Application::configure()
        .for_testing(base)
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_config(move |config, _| configure(config.section_mut::<MinifyConfig>()))
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(MinifyHtml).append(MinifyCss).append(MinifyJavascript);
            });
        })
        .create()
}

#[test]
fn a_page_is_minified_outside_a_request() {
    let page = b"<html><head></head><body>\n    <h1>  Title </h1>\n    <!-- a note -->\n    <script>\n        var a = 1;\n    </script>\n</body></html>\n";

    assert_eq!(
        minify_page(page).unwrap(),
        b"<html><head></head><body><h1>Title</h1><script>var a=1;</script></body></html>".to_vec()
    );
}

#[tokio::test]
async fn one_response_is_left_alone() {
    let base = tempfile::tempdir().unwrap();
    let app = Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(MinifyHtml).append(MinifyCss).append(MinifyJavascript);
            });
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/report", || async { report() });
            });
        })
        .create();

    let response = app.get("/report").await;

    assert_eq!(
        response.text(),
        "<!DOCTYPE html><html lang=\"en\"><head></head><body>\n    <h1>Report</h1>\n</body></html>\n"
    );
}

#[tokio::test]
async fn paths_are_ignored_through_the_environment() {
    let base = tempfile::tempdir().unwrap();
    let app = Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_env("MINIFY_IGNORE", "admin/*,internal/*")
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(MinifyHtml).append(MinifyCss).append(MinifyJavascript);
            });
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/{*path}", |request: laravel::http::Request| async move {
                    Html::raw(format!(
                        "<!DOCTYPE html><html lang=\"en\"><head></head><body>\n    <h1>{}</h1>\n</body></html>\n",
                        request.path()
                    ))
                });
            });
        })
        .create();

    assert_eq!(
        app.get("/admin/users").await.text(),
        "<!DOCTYPE html><html lang=\"en\"><head></head><body>\n    <h1>/admin/users</h1>\n</body></html>\n"
    );
    assert_eq!(
        app.get("/users").await.text(),
        "<!DOCTYPE html><html lang=\"en\"><head></head><body><h1>/users</h1></body></html>"
    );
}

#[test]
fn whitespace_sensitive_markup_is_kept() {
    let page = b"<html><head></head><body>\n  <div class=\"ascii\" ignore--minify>\n    +---+\n    | a |\n    +---+\n  </div>\n</body></html>\n";

    assert_eq!(
        minify_page(page).unwrap(),
        b"<html><head></head><body><div class=\"ascii\" ignore--minify>\n    +---+\n    | a |\n    +---+\n  </div></body></html>".to_vec()
    );
}

#[test]
fn phps_whitespace_rules_are_available() {
    let page = b"<nav>\n    <a href=\"/a\">A</a>\n    <a href=\"/b\">B</a>\n</nav>\n";

    // the default keeps one space between two inline elements
    assert_eq!(
        html::replace(page, &HtmlOptions::default()),
        b"<nav><a href=\"/a\">A</a> <a href=\"/b\">B</a></nav>".to_vec()
    );

    // PHP's rules: the space goes, and so does the newline after the doctype-less page
    assert_eq!(
        html::replace(
            page,
            &HtmlOptions {
                policy: Policy::Php,
                ..HtmlOptions::default()
            }
        ),
        b"<nav><a href=\"/a\">A</a><a href=\"/b\">B</a></nav>".to_vec()
    );
}

#[tokio::test]
async fn the_asset_route_is_configured_in_code() {
    let base = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(base.path().join("public/assets/css")).unwrap();
    std::fs::write(
        base.path().join("public/assets/css/app.css"),
        ".a {\n    color: red\n}\n",
    )
    .unwrap();

    let app = Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_config(|config, _| {
            let minify = config.section_mut::<MinifyConfig>();
            minify.assets_route = "assets".to_owned();
            minify.assets_storage = "public/assets".to_owned();
        })
        .create();

    let url = app.scope(async || minify("css/app.css")).await.unwrap();
    assert_eq!(url, "http://localhost/assets/css/app.css");

    let answer = support::call(&app, "GET", "/assets/css/app.css").await;
    assert_eq!(answer.body, b".a{color:red}");
}

#[tokio::test]
async fn scripts_get_their_semicolons() {
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("assets")["default"]);

    let app = application(base.path(), |minify| minify.insert_semicolon_js = true);

    let answer = support::call(&app, "GET", "/_minify/js/with-semicolon.js").await;
    assert_eq!(answer.body, b"var a=1;var b=2;");
}

/// The handler of the assets page: a missing file fails the request with the helper's message.
async fn linked_page() -> laravel::Result<Html> {
    // PHP: minify('css/app.css'), which throws when there is no such file
    let url = minify("css/missing.css").map_err(|error| laravel::Error::msg(error.to_string()))?;

    Ok(Html::raw(format!("<link rel=\"stylesheet\" href=\"{url}\">")))
}

#[tokio::test]
async fn a_missing_file_fails_the_request() {
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("helper")["helper"]);

    let app = support::builder(base.path(), MinifyConfig::default())
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/linked", linked_page);
            });
        })
        .create();

    let response = app.get("/linked").await;
    assert_eq!(response.status(), 500);
    assert!(
        response.text().contains("No stylesheet or script of that name"),
        "{}",
        response.text()
    );

    // the route sets the two headers PHP's sets, and no cache control
    let asset = support::call(&app, "GET", "/_minify/css/app.css").await;
    assert!(
        asset.headers.get("cache-control").is_none(),
        "{:?}",
        asset.headers
    );
    assert_eq!(
        asset.headers.get("content-type").unwrap(),
        "text/css; charset=UTF-8"
    );
    assert_eq!(asset.headers.get("x-content-type-options").unwrap(), "nosniff");
}

/// The first handler of the assets page.
async fn linked() -> Html {
    // PHP: <link rel="stylesheet" href="{{ minify('css/app.css') }}">
    Html::raw(format!(
        "<!DOCTYPE html><html lang=\"en\"><head><link rel=\"stylesheet\" href=\"{}\"></head><body></body></html>",
        minify("css/app.css").unwrap_or_default()
    ))
}

#[tokio::test]
async fn a_handler_links_a_stylesheet() {
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("helper")["helper"]);

    let app = support::builder(base.path(), MinifyConfig::default())
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/linked", linked);
            });
        })
        .create();

    assert_eq!(
        app.get("/linked").await.text(),
        "<!DOCTYPE html><html lang=\"en\"><head><link rel=\"stylesheet\" href=\"http://localhost/_minify/css/app.css\"></head><body></body></html>"
    );
}
