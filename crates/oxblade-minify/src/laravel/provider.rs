//! The service provider, PHP's `MinifyServiceProvider`.

use laravel::config::{Config, Env, app::App};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::laravel::{MinifyConfig, assets};

/// Registers the package: the `minify` configuration, the asset route when
/// `minify.assets_enabled` is on and `minify.assets_route` isn't empty, and, with the `blade`
/// feature, the `minify()` function for Blade templates.
///
/// Laravel for Rust has no package discovery: add the provider to the application's providers. Its
/// `config` hook reads the [`MinifyConfig`] section from the environment and, with the `blade`
/// feature, registers [`blade::register`](crate::blade::register), which takes effect when the
/// application runs `oxblade_laravel::BladeServiceProvider` too; its `register` hook adds
/// `GET /{assets_route}/{*file}`, handled by [`assets`]; its `boot` hook refuses
/// `minify.obfuscate = true`, which isn't ported (D20), and an empty `minify.assets_route`.
///
/// The middleware aren't registered by the provider: add [`MinifyHtml`](crate::laravel::MinifyHtml),
/// [`MinifyCss`](crate::laravel::MinifyCss) and [`MinifyJavascript`](crate::laravel::MinifyJavascript)
/// to the `web` group or to routes by hand, as PHP's README does.
#[derive(Clone, Copy, Debug)]
pub struct MinifyServiceProvider;

impl MinifyServiceProvider {
    /// Creates the provider.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

impl Default for MinifyServiceProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceProvider for MinifyServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);

        // the `minify()` function for Blade templates; it takes effect when the application runs
        // oxblade's service provider too
        #[cfg(feature = "blade")]
        oxblade_laravel::try_register_blade_extensions(config, |builder, _| {
            Ok(crate::blade::register(builder))
        });
    }

    fn register(&self, app: &mut Registrar) {
        let Some(config) = app
            .config()
            .get::<MinifyConfig>()
            .filter(|config| config.assets_enabled && route_prefix(&config.assets_route).is_some())
        else {
            return;
        };

        let uri = format!("/{}/{{*file}}", config.assets_route.trim_matches('/'));

        // as in PHP, the route runs in no middleware group
        app.routing().routes(move |route| {
            route.get(&uri, assets);
        });
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let Some(config) = app.config().get::<MinifyConfig>() else {
            return Ok(());
        };

        if config.obfuscate {
            return Err(laravel::Error::msg(
                "minify.obfuscate is on: JavaScript obfuscation isn't ported, so turn it off",
            ));
        }

        if config.assets_enabled && config.assets_route.trim_matches('/').is_empty() {
            return Err(laravel::Error::msg(
                "minify.assets_route is empty: it is the path prefix of the asset route, `_minify` by default",
            ));
        }

        if config.assets_enabled && route_prefix(&config.assets_route).is_none() {
            return Err(laravel::Error::msg(
                "minify.assets_route must contain literal path segments",
            ));
        }

        if config.assets_enabled
            && let Some(base) = app.config().get::<App>()
            && !crate::assets::valid_storage(&base.base_path, &config.assets_storage)
        {
            return Err(laravel::Error::msg(
                "minify.assets_storage must name a directory under the application base",
            ));
        }

        Ok(())
    }
}

/// The prefix is inserted into a router pattern, so accept only literal URL path segments.
fn route_prefix(route: &str) -> Option<&str> {
    let prefix = route.trim_matches('/');
    prefix
        .split('/')
        .all(|segment| {
            !matches!(segment, "" | "." | "..")
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._~!$&'()+,;=@".contains(&byte))
        })
        .then_some(prefix)
}
