//! The asset route: `GET /{assets_route}/{*file}`, PHP's `HttpConnectionHandler`.
//!
//! Only `.css` and `.js` files under `minify.assets_storage` are served, minified, with
//! `minify.insert_semicolon.css` and `.js`. The file is opened, checked and read through one handle
//! that can't leave the storage directory: a missing file, a path that escapes, a symlink that
//! points outside, a directory, or any other extension answers `404`, without the path in the
//! message. A file larger than `minify.max_asset_bytes` is sent as it is (D14). With
//! `minify.assets_enabled` off at request time, the file is sent as it is, as in PHP. With
//! `minify.obfuscate` on, a script is refused: obfuscation isn't ported (D20).

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use cap_std::{ambient_authority, fs::Dir};
use laravel::axum::body::Body;
use laravel::config::{Section, app::App};
use laravel::http::{Response, header};
use laravel::routing::Params;

use crate::laravel::MinifyConfig;
use crate::{css, javascript};

/// The asset route's handler, as PHP's `HttpConnectionHandler` is.
pub async fn assets(
    Params(file): Params<String>,
    config: Section<MinifyConfig>,
    app: Section<App>,
) -> laravel::Result<Response> {
    let base = app.base_path.clone();

    // the file is opened, checked and read away from the async workers
    tokio::task::spawn_blocking(move || serve(&base, &file, &config))
        .await
        .map_err(|_| laravel::Error::msg("the asset couldn't be read"))?
}

/// What was read of an asset.
enum Served {
    /// The whole file, in memory and minified unless it is sent as it is.
    Content(Vec<u8>),
    /// A file past the limit, to stream from its start.
    Large(cap_std::fs::File, u64),
}

fn serve(base: &Path, file: &str, config: &MinifyConfig) -> laravel::Result<Response> {
    // null bytes are never valid in a path
    if file.contains('\0') {
        return Err(laravel::abort(404));
    }

    let storage = base.join(config.assets_storage.trim_start_matches(['/', '\\']));
    let (mut file, javascript) = open(&storage, file.trim_start_matches(['/', '\\']))?;
    let limit = config.max_asset_bytes;

    // up to the limit, plus one byte to know that there is more
    let mut buffer = Vec::new();
    let mut reader = (&file).take(limit.saturating_add(1));
    let read = reader.read_to_end(&mut buffer);

    let served = match read {
        // a file that passes the limit, or that grew since it was opened, is streamed as it is
        Ok(_) if buffer.len() as u64 > limit => {
            let size = file
                .metadata()
                .map_or(buffer.len() as u64, |metadata| metadata.len());
            file.seek(SeekFrom::Start(0)).map_err(|_| not_found())?;
            Served::Large(file, size)
        }
        Ok(_) => Served::Content(buffer),
        // a file that can't be read is a server error, without the path in it
        Err(error) => {
            return Err(laravel::Error::msg(format!(
                "the asset couldn't be read: {error}"
            )));
        }
    };

    let (body, size) = match served {
        Served::Large(file, size) => {
            let file = tokio::fs::File::from_std(file.into_std());
            (
                Body::from_stream(tokio_util::io::ReaderStream::new(file)),
                Some(size),
            )
        }
        Served::Content(content) => (Body::from(minified(content, javascript, config)?), None),
    };

    response(body, size, javascript)
}

/// Opens the file through a directory handle that keeps it inside `storage`: its extension and
/// kind are checked on the resolved name, so a symlink can't disguise another file.
fn open(storage: &Path, file: &str) -> laravel::Result<(cap_std::fs::File, bool)> {
    let dir = Dir::open_ambient_dir(storage, ambient_authority()).map_err(|_| not_found())?;
    let resolved: PathBuf = dir.canonicalize(file).map_err(|_| not_found())?;

    // the extension after the resolved name's last dot, lowercased: `.css` is `css`
    let javascript = match resolved
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.rsplit_once('.'))
    {
        Some((_, extension)) if extension.eq_ignore_ascii_case("css") => false,
        Some((_, extension)) if extension.eq_ignore_ascii_case("js") => true,
        _ => return Err(not_found()),
    };

    let handle = dir.open(&resolved).map_err(|_| not_found())?;

    if !handle.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(not_found());
    }

    Ok((handle, javascript))
}

/// The content of an asset within the limit, as the route sends it.
fn minified(content: Vec<u8>, javascript: bool, config: &MinifyConfig) -> laravel::Result<Vec<u8>> {
    if !config.assets_enabled {
        return Ok(content);
    }

    if javascript {
        if config.obfuscate {
            return Err(laravel::Error::msg(
                "minify.obfuscate is on: JavaScript obfuscation isn't ported",
            ));
        }

        return Ok(javascript::replace(&content, config.insert_semicolon_js));
    }

    Ok(css::replace(&content, config.insert_semicolon_css))
}

/// The route's answer: `200` with PHP's two headers.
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

/// The route's `404`, which names no path.
fn not_found() -> laravel::Error {
    laravel::abort(404)
}
