//! The `minify()` function in Blade templates: with the public engine, and in an application
//! whose provider registers it.
#![cfg(feature = "blade")]
#![allow(clippy::unwrap_used, reason = "test helpers fail on invalid setup")]

mod support;

use laravel::testing::MakesHttpRequests;
use oxblade::{engine::Environment, error::Error, loader::MemoryLoader, value::ValueMap};
use oxblade_laravel::{BladeEngine, BladeServiceProvider};
use oxblade_minify::{
    blade,
    laravel::{MinifyConfig, MinifyServiceProvider},
};

fn environment() -> Environment<MemoryLoader> {
    blade::register(Environment::builder(MemoryLoader::new())).build()
}

/// Renders a template with the public engine, inside an application on the helper's tree.
async fn render(template: &str, settings: MinifyConfig) -> Result<String, Error> {
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("helper")["helper"]);
    let app = support::builder(base.path(), settings).create();
    let template = template.to_owned();

    app.scope(async move || environment().render_str(&template, ValueMap::new()))
        .await
}

/// The function writes the URL of the asset route, as `{{ minify('css/app.css') }}` does in PHP.
#[tokio::test]
async fn the_function_writes_the_url_of_the_asset_route() {
    let rendered = render(
        "{{ minify('css/app.css') }}|{{ minify('/js/app.js') }}|{{ minify('css/nested/theme.css') }}",
        MinifyConfig::default(),
    )
    .await
    .unwrap();

    assert_eq!(
        rendered,
        "http://localhost/_minify/css/app.css|http://localhost/_minify/js/app.js|http://localhost/_minify/css/nested/theme.css"
    );

    let custom = render(
        "{{ minify('private.css') }}",
        MinifyConfig {
            assets_route: "assets".to_owned(),
            assets_storage: "storage/assets".to_owned(),
            ..MinifyConfig::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(custom, "http://localhost/assets/private.css");
}

/// The function fails the template with the helper's message: a file the route wouldn't serve,
/// assets switched off, or no path at all.
#[tokio::test]
async fn the_function_fails_the_template_as_the_helper_does() {
    let missing = render("{{ minify('css/missing.css') }}", MinifyConfig::default())
        .await
        .unwrap_err();
    assert!(
        missing
            .to_string()
            .contains("No stylesheet or script of that name is under the assets directory"),
        "{missing}"
    );

    let not_an_asset = render("{{ minify('notes.txt') }}", MinifyConfig::default())
        .await
        .unwrap_err();
    assert!(
        not_an_asset
            .to_string()
            .contains("No stylesheet or script of that name"),
        "{not_an_asset}"
    );

    let disabled = render(
        "{{ minify('css/app.css') }}",
        MinifyConfig {
            assets_enabled: false,
            ..MinifyConfig::default()
        },
    )
    .await
    .unwrap_err();
    assert!(
        disabled.to_string().contains("Minify assets is disabled"),
        "{disabled}"
    );

    let no_path = render("{{ minify() }}", MinifyConfig::default())
        .await
        .unwrap_err();
    assert!(
        no_path
            .to_string()
            .contains("minify() needs the path of a stylesheet or a script"),
        "{no_path}"
    );
}

/// `provider.config` with the `blade` feature: the provider registers the function with the
/// application's Blade engine, so a view can call it.
#[tokio::test]
async fn the_provider_registers_the_function_in_an_application() {
    let base = tempfile::tempdir().unwrap();
    support::plant(base.path(), &support::trees("helper")["helper"]);
    std::fs::create_dir_all(base.path().join("resources/views")).unwrap();
    std::fs::write(
        base.path().join("resources/views/asset.blade.html"),
        "<link rel=\"stylesheet\" href=\"{{ minify('css/app.css') }}\">\n",
    )
    .unwrap();

    let app = laravel::Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
            providers.add(BladeServiceProvider::new(
                |_: oxblade_laravel::InjectedServices| BladeEngine::new(),
            ));
        })
        .with_routing(|routes, _| {
            routes.routes(|route| {
                route.get("/asset", asset);
            });
        })
        .create();

    let response = app.get("/asset").await;
    response.assert_ok();
    assert_eq!(
        response.text(),
        "<link rel=\"stylesheet\" href=\"http://localhost/_minify/css/app.css\">\n"
    );
}

async fn asset() -> laravel::Result<laravel::view::Html> {
    laravel::view::view("asset", laravel::view::ViewData::new()).render()
}
