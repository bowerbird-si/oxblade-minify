//! Rust port of fahlisaputra/laravel-minify: minify HTML responses, inline CSS and inline JS, and serve
//! minified CSS and JS assets. Community package, not affiliated with Laravel.
//!
//! Upstream: <https://github.com/fahlisaputra/laravel-minify>
//!
//! The minifiers, the HTML stage and the document pipeline work on bytes and have no dependencies;
//! the Laravel adapter is behind the `laravel` feature.
//!
//! ```
//! assert_eq!(oxblade_minify::css::replace(b".a { color: #aabbcc; margin: 0 0 0 0; }", false), b".a{color:#abc;margin:0}");
//! assert_eq!(oxblade_minify::javascript::replace(b"var a = 1;\nvar b = 2;\n", false), b"var a=1;var b=2;");
//! assert_eq!(oxblade_minify::html::replace(b"<p>Hello\n  <b>world</b>  !</p>\n", &oxblade_minify::html::Options::default()), b"<p>Hello <b>world</b> !</p>");
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(feature = "assets")]
pub mod assets;
#[cfg(feature = "blade")]
pub mod blade;
pub mod css;
pub mod document;
pub mod html;
pub mod javascript;
#[cfg(feature = "laravel")]
pub mod laravel;
pub mod response;

/// The version of this crate.
///
/// ```
/// assert!(!oxblade_minify::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
