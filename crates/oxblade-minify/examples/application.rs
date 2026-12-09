//! The application setup the README shows: the provider, the middleware and the `minify()` helper.
//! It needs an application to run, so CI builds it and doesn't run it.

use laravel::Application;
use oxblade_minify::laravel::{MinifyCss, MinifyHtml, MinifyJavascript, MinifyServiceProvider, minify};

fn main() {
    let _builder = Application::configure()
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_middleware(|middleware, _| {
            // PHP's README for Laravel 11+: the last one registered handles the response first
            middleware.web(|web| {
                web.append(MinifyHtml).append(MinifyCss).append(MinifyJavascript);
            });
        })
        .with_routing(|routes, _| {
            routes.web(|route| {
                route.get("/", || async { stylesheet() });
            });
        });
}

/// PHP: `minify('css/app.css')`
fn stylesheet() -> String {
    minify("css/app.css").unwrap_or_default()
}
