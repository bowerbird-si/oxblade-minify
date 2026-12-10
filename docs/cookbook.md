# Cookbook

Tested oxblade-minify recipes for HTML/CSS/JS middleware, skipping routes, asset URLs and error handling.

Each recipe is tested in [`crates/oxblade-minify/tests/cookbook.rs`](https://github.com/bowerbird-si/oxblade-minify/blob/main/crates/oxblade-minify/tests/cookbook.rs).

They assume the setup of [Getting started](getting-started.md): the provider, and `MinifyHtml`, `MinifyCss` and `MinifyJavascript` in the `web` group.

## Minify a page outside a request

Render a page to a string in a test, a queue job or a command, and minify it the way the middleware would.

```rust
use oxblade_minify::document::{self, Stage};
use oxblade_minify::laravel::MinifyConfig;

/// Minify a page the way the middleware would, outside a request.
fn minify_page(page: &[u8]) -> Result<Vec<u8>, oxblade_minify::document::Error> {
    // PHP: the three middleware, in the order of the README for Laravel 11+
    let options = MinifyConfig::default().options(vec![Stage::Html, Stage::Css, Stage::Javascript]);

    document::minify(page, &options)
}
```

```rust
let page = b"<html><head></head><body>\n    <h1>  Title </h1>\n    <!-- a note -->\n    <script>\n        var a = 1;\n    </script>\n</body></html>\n";

minify_page(page)
// <html><head></head><body><h1>Title</h1><script>var a=1;</script></body></html>
```

`MinifyConfig::default()` holds PHP's defaults. With the application's own settings in a scope, read them with `laravel::config().section::<MinifyConfig>()`. The order of the stages is the registration order: the last one handles the page first.

The call doesn't check a status, headers or a size, as the middleware do. It minifies only a whole document; anything else comes back as it is.

## Leave one response as it is

A report, a code sample or a page with hand-tuned markup stays as written.

```rust
use laravel::http::Response;
use laravel::view::Html;
use oxblade_minify::laravel::SkipMinify;

fn report() -> Response {
    let mut response = Response::new(Html::raw("<!DOCTYPE html><html lang=\"en\"><head></head><body>\n    <h1>Report</h1>\n</body></html>\n".to_owned()));

    // PHP: view('report', ['ignore_minify' => true])
    response.extensions_mut().insert(SkipMinify);

    response
}
```

Behind the three middleware, `/report` arrives with its indentation and its line breaks. The marker belongs to that response only; the next response is minified again. PHP reads `ignore_minify` from the view data, which Laravel for Rust doesn't expose to a package: see [Differences from PHP](differences.md#some-responses-are-left-alone).

## Skip paths with an environment variable

Keep an admin area or a debug page out of minification without touching its code:

```dotenv
MINIFY_IGNORE=admin/*,internal/*
```

`/admin/users` is then sent as it is and `/users` is minified. The patterns follow PHP's `$request->is()`: the path without its slashes, matched whole, with `*` for any run of characters, case-sensitively. [Keep paths as they are](responses.md#keep-paths-as-they-are) has the rules.

## Keep whitespace-sensitive markup

ASCII art, aligned columns or preformatted code in an element other than `pre`:

```rust
let page = b"<html><head></head><body>\n  <div class=\"ascii\" ignore--minify>\n    +---+\n    | a |\n    +---+\n  </div>\n</body></html>\n";

minify_page(page)
```

The page, and what comes back:

```html
<html><head></head><body>
  <div class="ascii" ignore--minify>
    +---+
    | a |
    +---+
  </div>
</body></html>
```

```html
<html><head></head><body><div class="ascii" ignore--minify>
    +---+
    | a |
    +---+
  </div></body></html>
```

The whitespace around the element goes; the element's own content stays.

The attribute keeps the element's whole content, comments and scripts included, until the end tag that closes it. `pre`, `textarea`, `xmp` and `plaintext` need no attribute. Don't leave the element unclosed: everything up to the end of the page is then kept.

## Get PHP's whitespace

A page must match what the PHP package produced, glued links included, for instance during a move from PHP:

```rust
use oxblade_minify::html::{self, Options, Policy};

let page = b"<nav>\n    <a href=\"/a\">A</a>\n    <a href=\"/b\">B</a>\n</nav>\n";

html::replace(page, &Options::default());
// <nav><a href="/a">A</a> <a href="/b">B</a></nav>

html::replace(page, &Options { policy: Policy::Php, ..Options::default() });
// <nav><a href="/a">A</a><a href="/b">B</a></nav>
```

The middleware always use the default, which keeps a space between inline elements. `Policy::Php` applies PHP's whitespace rules only; its other guards, for literals, `pre` content and attribute values, stay.

## Move the asset route

Serve assets from `public/assets` under `/assets`:

```rust
use laravel::Application;
use oxblade_minify::laravel::{MinifyConfig, MinifyServiceProvider};

let _builder = Application::configure()
    .with_providers(|providers| {
        providers.add(MinifyServiceProvider::new());
    })
    .with_config(|config, _| {
        let minify = config.section_mut::<MinifyConfig>();
        minify.assets_route = "assets".to_owned();
        minify.assets_storage = "public/assets".to_owned();
    });
```

`minify("css/app.css")` then returns `http://localhost/assets/css/app.css`, and `GET /assets/css/app.css` serves `public/assets/css/app.css` minified. The same two keys are `MINIFY_ASSETS_ROUTE` and `MINIFY_ASSETS_STORAGE`. [Assets](assets.md) has the route's rules.

## Insert semicolons into served scripts

A script written without semicolons at line ends can break once its line breaks are gone:

```dotenv
MINIFY_JS_SEMICOLON=true
```

`var a = 1\nvar b = 2\n` is then served as `var a=1;var b=2;` instead of `var a=1\nvar b=2`. The setting applies to inline scripts and served files alike; `MINIFY_CSS_SEMICOLON` is its counterpart for stylesheets. Without it, a line break between two statements is kept, because automatic semicolon insertion may need it.

## Fail a request for a missing asset

A typo in a template shouldn't quietly render a link to nothing:

```rust
use laravel::view::Html;
use oxblade_minify::laravel::minify;

async fn page() -> laravel::Result<Html> {
    // PHP: minify('css/app.css'), which throws when there is no such file
    let url = minify("css/app.css").map_err(|error| laravel::Error::msg(error.to_string()))?;

    Ok(Html::raw(format!("<link rel=\"stylesheet\" href=\"{url}\">")))
}
```

For a file that isn't there the request fails with a `500` and "No stylesheet or script of that name is under the assets directory", as PHP's throws. To link the file itself instead when assets are switched off, match `MinifyError::AssetsDisabled`; [Assets](assets.md#errors) lists the three errors.
