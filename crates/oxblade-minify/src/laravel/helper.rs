//! `minify($file)`: the URL of the asset route for a file under `minify.assets_storage`.

use std::path::Path;

use laravel::config::app::App;

use crate::laravel::{MinifyConfig, assets};

/// Why [`minify`] can't build a URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MinifyError {
    /// `minify.assets_enabled` is off. PHP throws "Minify assets is disabled".
    AssetsDisabled,
    /// Nothing under `minify.assets_storage` has that name, or the asset route wouldn't serve it:
    /// a directory, a file that isn't `.css` or `.js`, or a path that leaves the directory. PHP
    /// only checks that something exists, and builds a URL that then fails (D21).
    NotAnAsset,
    /// The asset route isn't registered: the application needs
    /// [`MinifyServiceProvider`](super::MinifyServiceProvider).
    NoRoute,
}

impl core::fmt::Display for MinifyError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            MinifyError::AssetsDisabled => write!(f, "Minify assets is disabled"),
            MinifyError::NotAnAsset => write!(
                f,
                "No stylesheet or script of that name is under the assets directory"
            ),
            MinifyError::NoRoute => write!(
                f,
                "The asset route isn't registered: add the MinifyServiceProvider"
            ),
        }
    }
}

impl core::error::Error for MinifyError {}

/// The URL of the asset route for a file under `minify.assets_storage`, such as
/// `http://localhost/_minify/css/app.css` for `css/app.css`. Leading slashes and backslashes don't
/// count.
///
/// The file has to be one the route serves: a `.css` or `.js` file inside the directory, symlinks
/// included when they resolve through relative links inside the storage directory. PHP checks
/// existence only (D21). The URL uses the request origin in request context, and APP_URL otherwise.
///
/// It needs the application's context, as `url::route` does, and panics outside one. In a Blade
/// template the function is `{{ minify('css/app.css') }}`.
///
/// ```no_run
/// use oxblade_minify::laravel::minify;
///
/// async fn page() -> String {
///     let stylesheet = minify("css/app.css").unwrap_or_default();
///     format!(r#"<link rel="stylesheet" href="{stylesheet}">"#)
/// }
/// ```
///
/// # Errors
///
/// [`MinifyError::AssetsDisabled`] when `minify.assets_enabled` is off, [`MinifyError::NotAnAsset`]
/// when the file isn't served, and [`MinifyError::NoRoute`] when the route is missing.
pub fn minify(file: &str) -> Result<String, MinifyError> {
    let config = laravel::config::config();
    let section = config.get::<MinifyConfig>().cloned().unwrap_or_default();

    if !section.assets_enabled {
        return Err(MinifyError::AssetsDisabled);
    }

    let base = config
        .get::<App>()
        .map_or(Path::new("."), |app| app.base_path.as_path());
    let (path, _, _) =
        crate::assets::resolve(base, &section.assets_storage, file).map_err(|_| MinifyError::NotAnAsset)?;
    let file = path
        .iter()
        .map(|part| part.to_str().ok_or(MinifyError::NotAnAsset))
        .collect::<Result<Vec<_>, _>>()?
        .join("/");

    laravel::url::route(assets, [("file", file.as_str())]).map_err(|_| MinifyError::NoRoute)
}
