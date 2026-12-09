//! The `minify` configuration section: PHP's keys, defaults and environment names, and two limits
//! the port adds.

use laravel::config::Section;

use crate::document::{self, DirectiveReplacement, Policy};

/// The `minify` configuration. Each field reads its environment variable and falls back to PHP's
/// default, except `obfuscate`: PHP's default is `true`, the port's is `false` (D20).
///
/// ```
/// use oxblade_minify::laravel::MinifyConfig;
///
/// let config = MinifyConfig::default();
/// assert!(config.enabled);
/// assert_eq!(config.assets_route, "_minify");
/// assert!(!config.obfuscate);
/// ```
#[derive(Clone, Debug, Section)]
pub struct MinifyConfig {
    /// Whether responses are minified at all (`minify.enabled`, `MINIFY_ENABLED`).
    #[env("MINIFY_ENABLED", default = true)]
    pub enabled: bool,

    /// Whether the asset route is registered and minifies (`minify.assets_enabled`,
    /// `MINIFY_ASSETS_ENABLED`).
    #[env("MINIFY_ASSETS_ENABLED", default = true)]
    pub assets_enabled: bool,

    /// The path prefix of the asset route (`minify.assets_route`, `MINIFY_ASSETS_ROUTE`).
    #[env("MINIFY_ASSETS_ROUTE", default = "_minify")]
    pub assets_route: String,

    /// The directory the asset route serves, under the application's base path
    /// (`minify.assets_storage`, `MINIFY_ASSETS_STORAGE`). Its leading slashes don't count.
    #[env("MINIFY_ASSETS_STORAGE", default = "resources")]
    pub assets_storage: String,

    /// Whether the semicolon inserter runs on stylesheets (`minify.insert_semicolon.css`,
    /// `MINIFY_CSS_SEMICOLON`). PHP ignores it for inline styles and always inserts (D18).
    #[env("MINIFY_CSS_SEMICOLON", default = false)]
    pub insert_semicolon_css: bool,

    /// Whether the semicolon inserter runs on scripts (`minify.insert_semicolon.js`,
    /// `MINIFY_JS_SEMICOLON`).
    #[env("MINIFY_JS_SEMICOLON", default = false)]
    pub insert_semicolon_js: bool,

    /// Whether comments go (`minify.remove_comments`, `MINIFY_REMOVE_COMMENTS`).
    #[env("MINIFY_REMOVE_COMMENTS", default = true)]
    pub remove_comments: bool,

    /// JavaScript obfuscation (`minify.obfuscate`, `MINIFY_OBFUSCATE`). It isn't ported (D20): the
    /// provider refuses to boot, the JavaScript middleware and the asset route answer an error,
    /// when it is on.
    #[env("MINIFY_OBFUSCATE", default = false)]
    pub obfuscate: bool,

    /// Whether `application/ld+json` scripts are left alone (`minify.skip_ld_json`,
    /// `MINIFY_SKIP_LD_JSON`).
    #[env("MINIFY_SKIP_LD_JSON", default = true)]
    pub skip_ld_json: bool,

    /// The paths that aren't minified (`minify.ignore`, `MINIFY_IGNORE`, comma-separated): each
    /// matches the decoded path without its slashes, with `*` as a wildcard.
    #[env("MINIFY_IGNORE", separator = ",", default = vec![])]
    pub ignore: Vec<String>,

    /// Whether directives are replaced (`minify.enable_directive_replacement`,
    /// `MINIFY_ENABLE_DIRECTIVE_REPLACEMENT`).
    #[env("MINIFY_ENABLE_DIRECTIVE_REPLACEMENT", default = false)]
    pub enable_directive_replacement: bool,

    /// What is replaced with what, from `<body` on (`minify.directives`).
    #[section(default = vec![("@".to_owned(), "x-on:".to_owned())])]
    pub directives: Vec<(String, String)>,

    /// The directives that stay (`minify.keep_directives`).
    #[section(default = vec!["@vite".to_owned()])]
    pub keep_directives: Vec<String>,

    /// The largest response body, in bytes, that is minified (`MINIFY_MAX_RESPONSE_BYTES`). A body
    /// without an exact size, such as a streamed one, is never minified. The port's addition (D14).
    #[env("MINIFY_MAX_RESPONSE_BYTES", default = 1_048_576)]
    pub max_response_bytes: u64,

    /// The largest asset file, in bytes, that is minified (`MINIFY_MAX_ASSET_BYTES`); a larger file
    /// is sent as it is. The port's addition (D14).
    #[env("MINIFY_MAX_ASSET_BYTES", default = 2_097_152)]
    pub max_asset_bytes: u64,
}

impl MinifyConfig {
    /// What the document pipeline does with a response under this configuration.
    ///
    /// `stages` are the registered middleware, in registration order.
    #[must_use]
    pub fn options(&self, stages: Vec<document::Stage>) -> document::Options {
        document::Options {
            enabled: self.enabled,
            stages,
            remove_comments: self.remove_comments,
            insert_semicolon_css: self.insert_semicolon_css,
            insert_semicolon_js: self.insert_semicolon_js,
            skip_ld_json: self.skip_ld_json,
            obfuscate: false,
            directives: DirectiveReplacement {
                enabled: self.enable_directive_replacement,
                directives: self.directives.clone(),
                keep: self.keep_directives.clone(),
            },
            policy: Policy::Safe,
        }
    }
}
