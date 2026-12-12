//! The asset route's work on one file, without the framework: open, check and read the file a
//! request names, inside the storage directory.
//!
//! [`serve`] is what the route's handler calls once the framework decoded the request, and what the
//! `asset_path` fuzz target runs on random paths. The file is opened, checked and read through one
//! handle that can't leave the storage directory, so a missing file, a path that escapes, a symlink
//! that points outside, a directory and any other extension are refused alike, and no answer names
//! the path.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::OpenOptions;
#[cfg(unix)]
use cap_std::fs::OpenOptionsExt as _;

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
    let (_, mut file, javascript) = resolve(base, settings.storage, file)?;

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

/// A relative path with redundant separators and dot segments removed.
#[cfg(feature = "laravel")]
fn normalized(path: &str) -> Option<PathBuf> {
    let path = path.trim_start_matches(['/', '\\']);
    if path.is_empty() || path.contains('\0') {
        return None;
    }

    let mut relative = PathBuf::new();
    for component in Path::new(path).components() {
        match component {
            Component::Normal(segment) => relative.push(segment),
            Component::CurDir => {}
            Component::ParentDir if relative.pop() => {}
            _ => return None,
        }
    }

    Some(relative)
}

/// Resolve storage relative to the application through the confined base handle, without
/// pre-stripping dot segments so symlink traversal (for example `alias/../assets` where
/// `alias -> nested/styles`) follows filesystem semantics while staying inside `base`.
fn storage_dir(base: &Path, storage: &str) -> std::io::Result<Dir> {
    let raw = storage.trim_start_matches(['/', '\\']);
    if raw.is_empty() || raw.contains('\0') {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let dir = Dir::open_ambient_dir(base, ambient_authority())?;
    if storage.trim_matches(['/', '\\']) == "." {
        // A literal "." explicitly selects the base, as in PHP.
        return Ok(dir);
    }
    let resolved = dir.canonicalize(raw)?;
    if resolved.as_os_str().is_empty() || resolved == Path::new(".") {
        return Ok(dir);
    }
    dir.open_dir(resolved)
}

#[cfg(feature = "laravel")]
pub(crate) fn valid_storage(base: &Path, storage: &str) -> bool {
    match storage_dir(base, storage) {
        Ok(_) => true,
        // The application can create the directory after boot, as long as the path does not
        // lexically escape the application base.
        Err(error) => error.kind() == std::io::ErrorKind::NotFound && normalized(storage).is_some(),
    }
}

/// Open the asset through the confined storage directory handle without pre-stripping dot segments,
/// so symlink traversal (for example `alias/../app.css` where `alias -> nested/styles`) follows
/// filesystem semantics while staying inside storage.
pub(crate) fn resolve(
    base: &Path,
    storage: &str,
    file: &str,
) -> Result<(PathBuf, cap_std::fs::File, bool), Refused> {
    if file.ends_with('/') || file.ends_with('\\') {
        return Err(Refused::NotFound);
    }
    let raw = file.trim_start_matches(['/', '\\']);
    if raw.is_empty() || raw.contains('\0') {
        return Err(Refused::NotFound);
    }
    let dir = storage_dir(base, storage).map_err(|_| Refused::NotFound)?;
    let resolved = dir.canonicalize(raw).map_err(|_| Refused::NotFound)?;
    let name = resolved.file_name().ok_or(Refused::NotFound)?;

    // The extension after the resolved name's last dot, lowercased: ".css" is "css".
    let javascript = match name.to_str().and_then(|name| name.rsplit_once('.')) {
        Some((_, extension)) if extension.eq_ignore_ascii_case("css") => false,
        Some((_, extension)) if extension.eq_ignore_ascii_case("js") => true,
        _ => return Err(Refused::NotFound),
    };

    // Refuse a symlink introduced anywhere in the canonical path after resolution.
    let mut parent = dir;
    for segment in resolved.parent().into_iter().flat_map(Path::components) {
        parent = parent
            .open_dir_nofollow(segment.as_os_str())
            .map_err(|_| Refused::NotFound)?;
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    options.custom_flags(libc::O_NONBLOCK);

    if !parent
        .symlink_metadata(name)
        .is_ok_and(|metadata| metadata.is_file())
    {
        return Err(Refused::NotFound);
    }
    let handle = parent.open_with(name, &options).map_err(|_| Refused::NotFound)?;
    if !handle.metadata().is_ok_and(|metadata| metadata.is_file()) {
        return Err(Refused::NotFound);
    }

    Ok((resolved, handle, javascript))
}
