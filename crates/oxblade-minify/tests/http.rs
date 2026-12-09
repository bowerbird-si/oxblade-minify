//! The middleware in a Laravel for Rust application, against the HTTP fixtures: what PHP's
//! application answers to the same requests.

#![cfg(feature = "laravel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails on invalid setup"
)]

mod common;
mod support;

use std::path::Path;

use common::{Case, cases};
use laravel::http::Method;
use laravel::testing::{MakesHttpRequests, TestResponse};

/// What the case's probe route answers, as PHP's probe answers it.
fn plan(case: &Case, base: &Path) -> support::Plan {
    let kind = case.text("kind").unwrap_or("page").to_owned();

    support::Plan {
        html: match kind.as_str() {
            "empty" => Vec::new(),
            "blank" => b"\n  \n".to_vec(),
            _ => case.bytes("html"),
        },
        status: if kind == "redirect" {
            302
        } else {
            u16::try_from(case.case["status"].as_u64().unwrap_or(200)).unwrap()
        },
        headers: case.case["headers"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.clone(), value.as_str().unwrap_or_default().to_owned()))
            .collect(),
        skip: case.case["view_data"]["ignore_minify"].as_bool() == Some(true),
        file: base.join("storage/page.html"),
        kind,
    }
}

/// Sends a case's request to an application with PHP's probe routes, behind the case's middleware
/// or behind none.
async fn request(case: &Case, base: &Path, middleware: bool) -> TestResponse {
    let plan = plan(case, base);

    // the file answers read the case's document from the application's storage directory
    std::fs::create_dir_all(base.join("storage")).unwrap();
    std::fs::write(&plan.file, &plan.html).unwrap();

    let names = if middleware {
        case.case["middleware"].as_array().cloned().unwrap_or_default()
    } else {
        Vec::new()
    };
    let app = support::probe(
        support::builder(base, support::settings(case.case.get("config"))),
        plan,
        names,
        case.flag("web_group"),
    )
    .create();

    let method = Method::from_bytes(case.text("method").unwrap_or("GET").as_bytes()).unwrap();
    app.request(method, case.text("uri").unwrap_or("/probe")).await
}

/// Every case: the status and the content type are PHP's, and the body is what the case asserts.
/// PHP answers the same request twice, with and without the middleware, and records whether the
/// body changed; the port does the same.
#[tokio::test]
async fn matches_php() {
    let cases = cases("http");
    assert_eq!(cases.len(), 62, "conformance/fixtures/http.json");

    for case in &cases {
        let label = case.label();
        let base = tempfile::tempdir().unwrap();
        let with = request(case, base.path(), true).await;
        let without = request(case, base.path(), false).await;

        // the middleware never changes what routes the response
        assert_eq!(
            with.status(),
            without.status(),
            "{label}: the middleware changed the status"
        );
        assert_eq!(
            with.header("location"),
            without.header("location"),
            "{label}: the middleware changed the location"
        );
        assert_eq!(
            u64::from(with.status().as_u16()),
            case.case["status"].as_u64().unwrap_or_default(),
            "{label}: the status isn't PHP's"
        );

        let kind = case.text("kind").unwrap_or("page");

        if !matches!(kind, "file" | "download") {
            let media = |value: &str| {
                value
                    .split(';')
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_ascii_lowercase()
            };

            if let (Some(php), Some(port)) = (
                case.case["headers"]["content-type"].as_str(),
                with.header("content-type"),
            ) {
                assert_eq!(media(port), media(php), "{label}: the content type isn't PHP's");
            }
        }

        let body = with.text();
        let input = plan(case, base.path()).html;

        match case.text("assert").unwrap_or("php") {
            "php" => {
                assert_eq!(
                    body.as_bytes(),
                    case.bytes("body"),
                    "{label}: the body isn't PHP's"
                );
                assert_ne!(
                    body,
                    without.text(),
                    "{label}: the middleware left the response alone"
                );
                assert!(case.flag("changed"), "{label}: PHP changed the body");
            }
            "untouched" => {
                assert_eq!(body, without.text(), "{label}: the middleware changed the body");

                // a guard case is one PHP does change: the fixture shows it
                if case.text("guard").is_some() {
                    assert!(case.flag("changed"), "{label}: the guard needs PHP to minify");
                } else if !matches!(kind, "json" | "file" | "stream" | "download") {
                    assert_eq!(
                        body.as_bytes(),
                        input,
                        "{label}: the body isn't what the route answered"
                    );
                }
            }
            "changed" => {
                assert_eq!(
                    body != without.text(),
                    case.flag("changed"),
                    "{label}: the body changed, or didn't"
                );
            }
            "status" => {}
            other => panic!("{label}: no assert `{other}`"),
        }
    }
}
