# Getting started

Add oxblade-minify to an application, register its middleware, and see a page come out minified.

## Install

The crate isn't released yet, so take it from GitHub:

```toml
[dependencies]
oxblade-minify = { git = "https://github.com/bowerbird-si/oxblade-minify" }
```

The `laravel` feature is on by default. It brings the middleware, the service provider, the asset route and the `minify()` helper, and needs Laravel for Rust 0.2. Without it the crate is the three minifiers, with no dependencies: [Minify without a request](responses.md#minify-without-a-request).

## Register the middleware

In `src/app.rs`, add `MinifyServiceProvider` to the providers and the three middleware to the `web` group, in this order:

```rust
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
```

That is the order of the PHP package's README for Laravel 11 and later, so a response is minified the same way: JavaScript first, then CSS, then the HTML. The provider reads the `minify` settings from the environment, with PHP's defaults. [Configuration](configuration.md) lists them.

## What a response becomes

A `text/html` response that is a whole document comes out with its whitespace and comments removed, its inline `<style>` and `<script>` minified, and every other byte as it was:

```html
<!DOCTYPE html>
<html lang="en">
<head>
    <style>
        h1 { color: #aabbcc }
    </style>
</head>
<body>
    <h1>Title</h1>
    <!-- a comment -->
    <script>
        var a = 1;
    </script>
</body>
</html>
```

```html
<!DOCTYPE html><html lang="en"><head><style>h1{color:#abc}</style></head><body><h1>Title</h1><script>var a=1;</script></body></html>
```

`pre` and `textarea` content, attribute values and everything inside an element marked `ignore--minify` stay as they are. JSON responses, downloads, streamed bodies and responses with an `ETag` or a `Content-Range` are sent untouched. [Responses](responses.md) has the whole list.

## Where to go from here

[Assets](assets.md) shows the route that serves `resources/css/app.css` minified at `/_minify/css/app.css`, [Cookbook](cookbook.md) has worked recipes, and [Migrating from PHP](migrating-from-php.md) maps each call of the PHP package to its equivalent.
