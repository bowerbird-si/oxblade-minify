//! The asset route in a Laravel for Rust application, against the asset fixtures: what PHP's
//! route answers to the same requests.

#![cfg(feature = "laravel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails on invalid setup"
)]

mod common;
mod support;

use common::{Case, cases};

/// The cases whose status differs from PHP's by a recorded difference: Laravel 13 fails with a
/// 500 on the bare prefix, and the port has no route there, a 404 (D21).
const DIVERGED: &[&str] = &["bare-prefix", "bare-prefix-slash"];

#[tokio::test]
async fn matches_php() {
    let trees = support::trees("assets");
    let cases = cases("assets");
    assert_eq!(cases.len(), 68, "conformance/fixtures/assets.json");

    for case in &cases {
        answer(case, &trees).await;
    }
}

async fn answer(case: &Case, trees: &serde_json::Value) {
    let id = case.id.as_str();
    let label = case.label();
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &trees[case.text("tree").unwrap_or("default")]);

    let mut settings = support::settings(case.case.get("config"));
    let runtime = case.case.get("runtime_config");

    // `assets_enabled => false` at request time: the provider registered the route while it was on
    if runtime.and_then(|runtime| runtime["assets_enabled"].as_bool()) == Some(false) {
        settings.assets_enabled = false;
    }

    // JavaScript obfuscation isn't ported: an application that asks for it doesn't boot (D20)
    if case.text("assert") == Some("unsupported") {
        let refused = support::builder(base.path(), settings)
            .create()
            .boot()
            .await
            .err()
            .map(|error| error.to_string());
        assert!(
            refused.as_deref().is_some_and(|error| error.contains("obfuscat")),
            "{label}: {refused:?}"
        );
        return;
    }

    let app = support::asset_route(
        support::builder(base.path(), settings.clone()),
        &settings,
        runtime,
    )
    .create();

    let answer = support::call(
        &app,
        case.text("method").unwrap_or("GET"),
        case.text("uri").unwrap_or_default(),
    )
    .await;

    if DIVERGED.contains(&id) {
        assert_eq!(answer.status, 404, "{label}: the bare prefix answers a 404");
    } else {
        assert_eq!(
            u64::from(answer.status),
            case.case["status"].as_u64().unwrap_or_default(),
            "{label}: the status isn't PHP's"
        );
    }

    match case.text("assert").unwrap_or("status") {
        "php" => {
            let content_type = case.case["headers"]["content-type"].as_str().unwrap_or_default();
            assert_eq!(
                support::text(&answer.headers, "content-type"),
                Some(content_type),
                "{label}: content type"
            );
            assert_eq!(
                support::text(&answer.headers, "x-content-type-options"),
                Some("nosniff"),
                "{label}: nosniff"
            );
            assert_eq!(answer.body, case.bytes("body"), "{label}: the body isn't PHP's");
        }
        "status" => {}
        other => panic!("{label}: no assert `{other}`"),
    }
}

/// `route.read-error`: PHP sends an empty `200` for a file it can't read. A file the port can't
/// open answers `404`, like every other file it won't serve; one that fails while it is read is
/// the framework's error. Neither names the path (D21). The check is skipped for a user that
/// reads any file whatever its permission bits, such as root in a container.
#[tokio::test]
async fn a_file_that_cannot_be_opened_is_not_found() {
    use std::os::unix::fs::PermissionsExt as _;

    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("assets")["default"]);

    let locked = base.path().join("resources/css/locked.css");
    std::fs::write(&locked, b".l { color: red }\n").unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();

    if std::fs::read(&locked).is_ok() {
        eprintln!("skipped: this user reads a file whatever its permission bits");
        return;
    }

    let app = support::builder(base.path(), oxblade_minify::laravel::MinifyConfig::default()).create();
    let answer = support::call(&app, "GET", "/_minify/css/locked.css").await;

    assert_eq!(answer.status, 404);
    assert!(
        !String::from_utf8_lossy(&answer.body).contains("locked.css"),
        "the answer names no path"
    );
}
