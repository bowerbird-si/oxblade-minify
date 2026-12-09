//! The asset route's work on one file, without the framework: open, check and read the file a
//! request names, inside the storage directory.
//!
//! [`serve`] is what the route's handler calls once the framework decoded the request, and what the
//! `asset_path` fuzz target runs on random paths. The file is opened, checked and read through one
//! handle that can't leave the storage directory, so a missing file, a path that escapes, a symlink
//! that points outside, a directory and any other extension are refused alike, and no answer names
//! the path.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use cap_std::{ambient_authority, fs::Dir};

use crate::{css, javascript};

/// What an asset request is answered with.
pub enum Served {
    /// The whole file, in memory: minified unless the settings send it as it is.
    Content {
        /// The bytes to send.
        bytes: Vec<u8>,
        /// Whether the file is a script, which sets the content type.
        javascript: bool,
    },
    /// A file above the limit, to stream from its start.
    Large {
        /// The handle the file was validated and read through.
        file: cap_std::fs::File,
        /// The file's size.
        size: u64,
        /// Whether the file is a script, which sets the content type.
        javascript: bool,
    },
}

/// Why an asset request isn't answered with a file.
#[derive(Debug)]
#[non_exhaustive]
pub enum Refused {
    /// Nothing is served for this path: a missing file, one that escapes the storage directory, a
    /// directory, or a name without `.css` or `.js`. The answer is a 404 that names no path.
    NotFound,
    /// The file is a script and the settings ask for JavaScript obfuscation, which isn't ported
    /// (D20).
    Obfuscation,
    /// The file couldn't be opened or read. The error names no path.
    Unreadable(std::io::Error),
}

/// The settings the asset route reads.
#[derive(Clone, Copy, Debug)]
pub struct AssetSettings<'a> {
    /// `minify.assets_storage`, under the application's base directory. Its leading slashes don't
    /// count.
    pub storage: &'a str,
    /// `minify.max_asset_bytes`: a larger file is streamed as it is.
    pub max_bytes: u64,
    /// `minify.assets_enabled` at request time: with it off, the file is sent as it is.
    pub minify: bool,
    /// `minify.obfuscate`, which refuses a script.
    pub obfuscate: bool,
    /// `minify.insert_semicolon.css`.
    pub insert_semicolon_css: bool,
    /// `minify.insert_semicolon.js`.
    pub insert_semicolon_js: bool,
}

/// Opens, checks and reads the file a request names under `base`, and minifies it when the settings
/// say so.
///
/// At most `max_bytes` plus one byte are read. Up to the limit the content comes back minified;
/// above it, and when the file grew since it was opened, the handle comes back to stream from.
///
/// # Errors
///
/// [`Refused::NotFound`] for anything the route doesn't serve, [`Refused::Obfuscation`] for a
/// script with `obfuscate` on, and [`Refused::Unreadable`] for a file that fails while it's read.
pub fn serve(base: &Path, file: &str, settings: &AssetSettings<'_>) -> Result<Served, Refused> {
    // null bytes are never valid in a path
    if file.contains('\0') {
        return Err(Refused::NotFound);
    }

    let storage = base.join(settings.storage.trim_start_matches(['/', '\\']));
    let (mut file, javascript) = open(&storage, file.trim_start_matches(['/', '\\']))?;

    // up to the limit, plus one byte to know that there is more
    let limit = settings.max_bytes;
    let mut buffer = Vec::new();
    let read = (&file).take(limit.saturating_add(1)).read_to_end(&mut buffer);

    match read {
        // a file that passes the limit, or that grew since it was opened, is streamed as it is
        Ok(_) if buffer.len() as u64 > limit => {
            let size = file
                .metadata()
                .map_or(buffer.len() as u64, |metadata| metadata.len());

            if file.seek(SeekFrom::Start(0)).is_err() {
                return Err(Refused::NotFound);
            }

            Ok(Served::Large {
                file,
                size,
                javascript,
            })
        }
        // a file that can't be read is a server error, without the path in it
        Err(error) => Err(Refused::Unreadable(error)),
        // with assets off at request time the file is sent as it is, as in PHP
        Ok(_) if !settings.minify => Ok(Served::Content {
            bytes: buffer,
            javascript,
        }),
        Ok(_) if javascript && settings.obfuscate => Err(Refused::Obfuscation),
        Ok(_) => {
            let bytes = if javascript {
                javascript::replace(&buffer, settings.insert_semicolon_js)
            } else {
                css::replace(&buffer, settings.insert_semicolon_css)
            };

            Ok(Served::Content { bytes, javascript })
        }
    }
}

/// Opens the file through a directory handle that keeps it inside `storage`: its extension and
/// kind are checked on the resolved name, so a symlink can't disguise another file.
fn open(storage: &Path, file: &str) -> Result<(cap_std::fs::File, bool), Refused> {
    let dir = Dir::open_ambient_dir(storage, ambient_authority()).map_err(|_| Refused::NotFound)?;
    let resolved: PathBuf = dir.canonicalize(file).map_err(|_| Refused::NotFound)?;

    // the extension after the resolved name's last dot, lowercased: `.css` is `css`
    let javascript = match resolved
        .file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.rsplit_once('.'))
    {
        Some((_, extension)) if extension.eq_ignore_ascii_case("css") => false,
        Some((_, extension)) if extension.eq_ignore_ascii_case("js") => true,
        _ => return Err(Refused::NotFound),
    };

    let handle = dir.open(&resolved).map_err(|_| Refused::NotFound)?;

    if !handle.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(Refused::NotFound);
    }

    Ok((handle, javascript))
}
