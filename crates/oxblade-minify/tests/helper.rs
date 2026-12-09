//! `minify($file)` in a Laravel for Rust application, against the helper fixtures: PHP's URLs and
//! exceptions.

#![cfg(feature = "laravel")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails on invalid setup"
)]

mod common;
mod support;

use common::cases;
use oxblade_minify::laravel::{MinifyError, minify};

/// The cases where PHP builds a URL for something its route then refuses: a directory, a file
/// that isn't a stylesheet or a script, or a path outside the storage directory. The helper checks
/// that the route would serve the file, and refuses (D21).
const REFUSED: &[&str] = &[
    "directory",
    "directory-with-slash",
    "not-an-asset",
    "view-file",
    "empty",
    "outside-storage",
];

/// The case whose URL differs by the framework's escaping: a dot segment comes out as `%2E%2E`
/// (D21). `a_dot_segment_url_still_serves` in `tests/laravel.rs` requests it.
const ESCAPED: &[&str] = &["dot-segments"];

#[tokio::test]
async fn matches_php() {
    let trees = support::trees("helper");
    let cases = cases("helper");
    assert_eq!(cases.len(), 19, "conformance/fixtures/helper.json");

    for case in &cases {
        let id = case.id.as_str();
        let label = case.label();
        let base = tempfile::tempdir().unwrap();
        support::plant(base.path(), &trees["helper"]);

        let app = support::builder(base.path(), support::settings(case.case.get("config"))).create();
        let file = case.text("file").unwrap_or_default().to_owned();
        let result = app.scope(async || minify(&file)).await;

        let php_url = case.text("url");
        let php_error = case.text("error");

        match (result, php_url, php_error) {
            (Ok(url), Some(php), None) if ESCAPED.contains(&id) => {
                assert_eq!(
                    url, "http://localhost/_minify/css/%2E%2E/css/app.css",
                    "{label}: the escaping isn't the framework's"
                );
                assert_eq!(
                    php, "http://localhost/_minify/css/../css/app.css",
                    "{label}: PHP's URL"
                );
            }
            (Ok(url), Some(php), None) => assert_eq!(url, php, "{label}: the URL isn't PHP's"),
            (Err(MinifyError::NotAnAsset), Some(php), None) => {
                assert!(
                    REFUSED.contains(&id),
                    "{label}: PHP builds {php:?} and the port refuses"
                );
            }
            (Err(error @ MinifyError::AssetsDisabled), None, Some(php)) => {
                // PHP: "Exception: Minify assets is disabled"
                assert_eq!(
                    php,
                    format!("Exception: {error}"),
                    "{label}: the message isn't PHP's"
                );
            }
            (Err(error @ MinifyError::NotAnAsset), None, Some(_)) => {
                // PHP: "Cannot create minified route. File … not found", with the path in it
                assert_eq!(error, MinifyError::NotAnAsset, "{label}: a missing file");
            }
            (result, php_url, php_error) => {
                panic!("{label}: the port gives {result:?}, PHP {php_url:?} {php_error:?}")
            }
        }
    }
}
