# Migrating from PHP

Move an application from fahlisaputra/laravel-minify to oxblade-minify: what to install, each call's equivalent, and the places where the result differs.

## Register the package

Composer registers PHP's provider and helper by itself. Laravel for Rust has no package discovery, so add the provider and the middleware yourself. PHP's README for Laravel 11 and later:

```php
->withMiddleware(function (Middleware $middleware) {
    $middleware->web(append: [
        \Fahlisaputra\Minify\Middleware\MinifyHtml::class,
        \Fahlisaputra\Minify\Middleware\MinifyCss::class,
        \Fahlisaputra\Minify\Middleware\MinifyJavascript::class,
    ]);
})
```

The same in `src/app.rs`:

```rust
use laravel::Application;
use oxblade_minify::laravel::{MinifyCss, MinifyHtml, MinifyJavascript, MinifyServiceProvider};

fn main() {
    let _builder = Application::configure()
        .with_providers(|providers| {
            providers.add(MinifyServiceProvider::new());
        })
        .with_middleware(|middleware, _| {
            middleware.web(|web| {
                web.append(MinifyHtml).append(MinifyCss).append(MinifyJavascript);
            });
        });
}
```

Keep the three middleware in the order your PHP application had them. With the README's order for Laravel 11 a response is minified JavaScript first, then CSS, then HTML; the README's order for Laravel 10, `MinifyCss`, `MinifyJavascript`, `MinifyHtml`, minifies the HTML first. The port reproduces both.

## Configuration

There is no `config/minify.php` to publish. Every key of that file has an environment variable with the same name, or a field of `MinifyConfig`:

| `config/minify.php` | Environment variable | `MinifyConfig` |
| --- | --- | --- |
| `enabled` | `MINIFY_ENABLED` | `enabled` |
| `assets_enabled` | `MINIFY_ASSETS_ENABLED` | `assets_enabled` |
| `assets_route` | `MINIFY_ASSETS_ROUTE` | `assets_route` |
| `assets_storage` | `MINIFY_ASSETS_STORAGE` | `assets_storage` |
| `insert_semicolon.css` | `MINIFY_CSS_SEMICOLON` | `insert_semicolon_css` |
| `insert_semicolon.js` | `MINIFY_JS_SEMICOLON` | `insert_semicolon_js` |
| `remove_comments` | `MINIFY_REMOVE_COMMENTS` | `remove_comments` |
| `obfuscate` | `MINIFY_OBFUSCATE` | `obfuscate` |
| `skip_ld_json` | `MINIFY_SKIP_LD_JSON` | `skip_ld_json` |
| `ignore` | `MINIFY_IGNORE` | `ignore` |
| `enable_directive_replacement` | `MINIFY_ENABLE_DIRECTIVE_REPLACEMENT` | `enable_directive_replacement` |
| `directives` | | `directives` |
| `keep_directives` | | `keep_directives` |

The defaults are PHP's, with one exception: `obfuscate` is `false`, and `true` stops the application. [Configuration](configuration.md) has every setting.

## Calls

| PHP | Rust |
| --- | --- |
| `CSS::replace($css)` | `oxblade_minify::css::replace(&[u8], insert_semicolon)` |
| `Javascript::replace($js)` | `oxblade_minify::javascript::replace(&[u8], insert_semicolon)` |
| `MinifyHtml::replace($html)` | `oxblade_minify::html::replace(&[u8], &html::Options { policy: Policy::Php, .. })` |
| the three middleware over one response | `oxblade_minify::document::minify(&[u8], &document::Options)` |
| `MinifyHtml`, `MinifyCss`, `MinifyJavascript` | `oxblade_minify::laravel::{MinifyHtml, MinifyCss, MinifyJavascript}` |
| `MinifyServiceProvider` | `oxblade_minify::laravel::MinifyServiceProvider` |
| `route('minify.assets', ['file' => 'css/app.css'])` | `minify("css/app.css")` |
| `minify('css/app.css')` | `minify("css/app.css")`, a `Result<String, MinifyError>` |
| `view('welcome', ['ignore_minify' => true])` | a `SkipMinify` response extension |
| `config('minify.enabled')` | `laravel::config().section::<MinifyConfig>().enabled` |

`CSS::replace` and `Javascript::replace` take the semicolon flag as PHP's second argument has it; `MinifyHtml::replace` is protected in PHP, so PHP reaches it through the middleware.

## Templates

In a Blade template PHP writes:

```html
<link rel="stylesheet" href="{{ minify('/css/app.css') }}">
```

With the `blade` feature and `oxblade_laravel::BladeServiceProvider` in the application, the same line works in an oxblade template:

```toml
[dependencies]
oxblade-minify = { git = "https://github.com/bowerbird-si/oxblade-minify", features = ["blade"] }
```

```html
<link rel="stylesheet" href="{{ minify('css/app.css') }}">
```

Without the `blade` feature, call `minify()` in the handler and pass the URL to the view. A file the route wouldn't serve fails the template with the helper's message, where PHP throws.

## Skip a view

PHP reads `ignore_minify` from the view data. The port takes a response extension instead:

```php
return view('report', ['ignore_minify' => true]);
```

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

[Differences from PHP](differences.md#some-responses-are-left-alone) says why Laravel for Rust needs the marker.

## Traps

- **Obfuscation.** `MINIFY_OBFUSCATE` is `true` by default in PHP. Carry the key over as `false`, or leave it unset: with `true` the application doesn't start.
- **Inline styles.** PHP inserts semicolons into every inline `<style>`, whatever the setting. The port follows `MINIFY_CSS_SEMICOLON` there; set it to `true` if inline styles relied on it.
- **Large pages.** PHP silently drops its HTML stage above the PCRE backtrack limit. The port minifies up to `MINIFY_MAX_RESPONSE_BYTES` (1 MiB) and sends larger bodies as they are; raise the limit for bigger pages.
- **Validators and caches.** PHP minifies a response with an `ETag` or a `Content-Range`. The port sends such a response as it is, which keeps the validator true.
- **Whitespace.** Two inline elements written on separate lines are glued by PHP and keep a space in the port. Check templates whose layout depended on the glued result.
- **The `ignore` patterns** work as before: the path without its slashes, `*` as a wildcard, matched whole.
- **`minify()` checks more.** PHP builds a URL for a directory or a text file and its route answers 404. The port returns `MinifyError::NotAnAsset` for those.

[Differences from PHP](differences.md) lists every difference with its reason.
