//! The asset route: `GET /{assets_route}/{*file}`, PHP's `HttpConnectionHandler`.
//!
//! Only `.css` and `.js` files under `minify.assets_storage` are served, minified, with
//! `minify.insert_semicolon.css` and `.js`. The file is opened, checked and read through one handle
//! that can't leave the storage directory: a missing file, a path that escapes, a symlink that
//! points outside, a directory, or any other extension answers `404`, without the path in the
//! message. A file larger than `minify.max_asset_bytes` is sent as it is (D14). With
//! `minify.assets_enabled` off at request time, the file is sent as it is, as in PHP. With
//! `minify.obfuscate` on, a script is refused: obfuscation isn't ported (D20).

use std::path::Path;

use laravel::axum::body::Body;
use laravel::config::{Section, app::App};
use laravel::http::{Response, header};
use laravel::routing::Params;

use crate::assets::{AssetSettings, Refused, Served, serve};
use crate::laravel::MinifyConfig;

/// The asset route's handler, as PHP's `HttpConnectionHandler` is.
///
/// It takes the file as the framework decoded it, and reads it from `minify.assets_storage` under
/// the application's base directory. The file is opened, checked and read away from the async
/// workers; a request that asks for anything the route doesn't serve answers `404`.
pub async fn assets(
    Params(file): Params<String>,
    config: Section<MinifyConfig>,
    app: Section<App>,
) -> laravel::Result<Response> {
    let base = app.base_path.clone();

    // the file is opened, checked and read away from the async workers
    tokio::task::spawn_blocking(move || answer(&base, &file, &config))
        .await
        .map_err(|_| laravel::Error::msg("the asset couldn't be read"))?
}

/// What the route answers for one request.
fn answer(base: &Path, file: &str, config: &MinifyConfig) -> laravel::Result<Response> {
    let settings = AssetSettings {
        storage: &config.assets_storage,
        max_bytes: config.max_asset_bytes,
        minify: config.assets_enabled,
        obfuscate: config.obfuscate,
        insert_semicolon_css: config.insert_semicolon_css,
        insert_semicolon_js: config.insert_semicolon_js,
    };

    match serve(base, file, &settings).map_err(refused)? {
        Served::Content { bytes, javascript } => response(Body::from(bytes), None, javascript),
        Served::Large {
            file,
            size,
            javascript,
        } => {
            let file = tokio::fs::File::from_std(file.into_std());
            let body = Body::from_stream(tokio_util::io::ReaderStream::new(file));

            response(body, Some(size), javascript)
        }
    }
}

/// The framework's error for a refused request. None of the three names the path.
fn refused(refused: Refused) -> laravel::Error {
    match refused {
        Refused::NotFound => laravel::abort(404),
        Refused::Obfuscation => {
            laravel::Error::msg("minify.obfuscate is on: JavaScript obfuscation isn't ported")
        }
        Refused::Unreadable(error) => laravel::Error::msg(format!("the asset couldn't be read: {error}")),
    }
}

/// The route's answer: `200` with PHP's two headers, and the length of a file that is streamed.
fn response(body: Body, size: Option<u64>, javascript: bool) -> laravel::Result<Response> {
    let mut builder = laravel::axum::http::Response::builder()
        .status(200)
        .header(
            header::CONTENT_TYPE,
            if javascript {
                "application/javascript; charset=UTF-8"
            } else {
                "text/css; charset=UTF-8"
            },
        )
        .header("x-content-type-options", "nosniff");

    if let Some(size) = size {
        builder = builder.header(header::CONTENT_LENGTH, size);
    }

    builder
        .body(body)
        .map(Response::from_http)
        .map_err(|_| laravel::Error::msg("the asset couldn't be answered"))
}
