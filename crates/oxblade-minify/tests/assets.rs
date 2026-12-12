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
    assert_eq!(cases.len(), 70, "conformance/fixtures/assets.json");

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

/// The helper and route agree about symlinks, and special files are never served.
#[cfg(unix)]
#[tokio::test]
async fn helper_and_route_refuse_absolute_links_and_fifos() {
    use oxblade_minify::laravel::{MinifyError, minify};
    use std::os::unix::fs::symlink;

    let base = tempfile::tempdir().unwrap();
    let resources = base.path().join("resources");
    std::fs::create_dir(&resources).unwrap();
    std::fs::write(resources.join("target.css"), b"a { color: red }").unwrap();
    symlink(resources.join("target.css"), resources.join("absolute.css")).unwrap();
    symlink("target.css", resources.join("relative.css")).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(resources.join("pipe.css"))
            .status()
            .unwrap()
            .success()
    );
    let app = support::builder(base.path(), oxblade_minify::laravel::MinifyConfig::default()).create();
    for file in ["absolute.css", "pipe.css"] {
        assert_eq!(
            app.scope(|| async { minify(file) }).await,
            Err(MinifyError::NotAnAsset)
        );
        assert_eq!(
            support::call(&app, "GET", &format!("/_minify/{file}"))
                .await
                .status,
            404
        );
    }
    assert!(app.scope(|| async { minify("relative.css") }).await.is_ok());
    assert_eq!(
        support::call(&app, "GET", "/_minify/relative.css").await.status,
        200
    );

    // Dot segments after a relative symlink resolve against the symlink target, not lexically.
    std::fs::create_dir_all(resources.join("nested/styles")).unwrap();
    std::fs::write(resources.join("app.css"), b".root { color: red }").unwrap();
    std::fs::write(resources.join("nested/app.css"), b".nested { color: blue }").unwrap();
    symlink("nested/styles", resources.join("alias")).unwrap();

    let url = app.scope(|| async { minify("alias/../app.css") }).await.unwrap();
    assert_eq!(url, "http://localhost/_minify/alias/%2E%2E/app.css");
    let answer = support::call(&app, "GET", "/_minify/alias/%2E%2E/app.css").await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, b".nested{color:blue}");

    // Storage configuration also resolves dot segments after relative symlinks against the target.
    std::fs::create_dir_all(base.path().join("assets")).unwrap();
    std::fs::write(base.path().join("assets/app.css"), b".root { color: red }").unwrap();
    std::fs::create_dir_all(base.path().join("nested/styles")).unwrap();
    std::fs::create_dir_all(base.path().join("nested/assets")).unwrap();
    std::fs::write(
        base.path().join("nested/assets/app.css"),
        b".nested { color: green }",
    )
    .unwrap();
    symlink("nested/styles", base.path().join("storage_alias")).unwrap();

    let storage_settings = oxblade_minify::laravel::MinifyConfig {
        assets_storage: "storage_alias/../assets".to_owned(),
        ..Default::default()
    };
    let storage_app = support::builder(base.path(), storage_settings).create();
    storage_app.boot().await.unwrap();
    let url = storage_app.scope(|| async { minify("app.css") }).await.unwrap();
    assert_eq!(url, "http://localhost/_minify/app.css");
    let answer = support::call(&storage_app, "GET", "/_minify/app.css").await;
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body, b".nested{color:green}");
}
