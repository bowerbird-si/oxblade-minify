//! Rust port of fahlisaputra/laravel-minify: minify HTML responses, inline CSS and inline JS, and serve minified CSS and JS assets. Community package, not affiliated with Laravel.
//!
//! Upstream: <https://github.com/fahlisaputra/laravel-minify>
//!
//! ```
//! assert_eq!(oxblade_minify::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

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
