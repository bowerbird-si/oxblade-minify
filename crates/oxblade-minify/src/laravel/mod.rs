//! Laravel for Rust: the service provider, the three middleware, the asset route and the `minify`
//! helper.
//!
//! Translated from `MinifyServiceProvider`, `MinifyHtml`, `MinifyCss`, `MinifyJavascript`,
//! `HttpConnectionHandler` and `minify()` of fahlisaputra/laravel-minify 1.2.5 (MIT licence; its
//! notice is in `NOTICE`). Laravel for Rust has no package discovery: add
//! [`MinifyServiceProvider`] to the application's providers, and the middleware to a group or to
//! routes by hand:
//!
//! ```ignore
//! use oxblade_minify::laravel::{MinifyCss, MinifyHtml, MinifyJavascript, MinifyServiceProvider};
//!
//! let app = laravel::Application::configure()
//!     .with_providers(|providers| providers.add(MinifyServiceProvider::new()))
//!     .with_middleware(|middleware, _| {
//!         middleware.web(|web| {
//!             web.append(MinifyHtml).append(MinifyCss).append(MinifyJavascript);
//!         });
//!     })
//!     .create();
//! ```
//!
//! The configuration is PHP's `minify` section, as [`MinifyConfig`]. A template links a stylesheet
//! or a script through [`minify`], or the asset route's URL: `/_minify/css/app.css` for
//! `resources/css/app.css`.

mod assets;
mod config;
mod helper;
mod middleware;
mod provider;

pub use self::assets::assets;
pub use self::config::MinifyConfig;
pub use self::helper::{MinifyError, minify};
pub use self::middleware::{MinifyCss, MinifyHtml, MinifyJavascript, SkipMinify};
pub use self::provider::MinifyServiceProvider;

pub use crate::response::ignored;
