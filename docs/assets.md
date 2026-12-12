# Assets

One route serves the stylesheets and scripts of a directory minified, and `minify()` builds the URL of a file for a template.

## The asset route

`MinifyServiceProvider` registers `GET /_minify/{file}`, which answers `HEAD` as well, when `minify.assets_enabled` is on. As in PHP, the route runs in no middleware group.

For `resources/css/app.css` in the application's base directory:

```text
GET /_minify/css/app.css
```

```http
Content-Type: text/css; charset=UTF-8
X-Content-Type-Options: nosniff

.a{color:#abc;margin:0}
```

The route serves a file when all of this holds:

- it is under `minify.assets_storage` (`resources`) in the application's base directory, after the path is resolved: a symlink counts for what it points to, so one that leaves the directory is refused;
- it is a regular file, not a directory;
- its name ends in `.css` or `.js`, in any letter case.

Anything else answers `404`, and the answer names no path: a missing file, an escaping dot segment, a symlink to a file outside, a `.txt` or a `.blade.php` file, or the bare `/_minify`. The path is used as the router decoded it and isn't decoded again.

A stylesheet comes back through `css::replace`, a script through `javascript::replace`, each with its `insert_semicolon` setting. A file larger than `minify.max_asset_bytes` (2 MiB) is streamed as it is, with its `Content-Length`.

With `minify.assets_enabled` off when the request arrives, the file is sent as it is. The configuration of a Laravel for Rust application doesn't change while it runs, so that only happens with a route added by hand.

A script is never obfuscated: with `minify.obfuscate` on, the application doesn't start.

## Change the prefix or the directory

`minify.assets_route` sets the prefix and `minify.assets_storage` the directory. Storage is resolved from the application's base directory and cannot escape it. A literal `.` selects the base directory. Use literal URL segments for the prefix, such as `static/assets`:

```dotenv
MINIFY_ASSETS_ROUTE=assets
MINIFY_ASSETS_STORAGE=public/assets
```

`/assets/css/app.css` then serves `public/assets/css/app.css`.

## Link a file from a handler

`minify()` takes a path under the storage directory and returns the URL of the asset route for it. Leading slashes and backslashes don't count:

```rust
use laravel::view::Html;
use oxblade_minify::laravel::minify;

async fn page() -> Html {
    // PHP: <link rel="stylesheet" href="{{ minify('css/app.css') }}">
    Html::raw(format!(
        "<!DOCTYPE html><html lang=\"en\"><head><link rel=\"stylesheet\" href=\"{}\"></head><body></body></html>",
        minify("css/app.css").unwrap_or_default()
    ))
}
```

```html
<!DOCTYPE html><html lang="en"><head><link rel="stylesheet" href="http://localhost/_minify/css/app.css"></head><body></body></html>
```

The URL starts with the request origin when called during a request. It uses `APP_URL` outside request context. `minify()` needs the application's context, as `url::route()` does: call it while a request is handled or inside `Application::scope`. Outside an application it panics.

### Errors

PHP's `minify()` throws for a file that doesn't exist and for anything else it can't build a URL for. To fail the request the same way, turn the error into the framework's:

```rust
use laravel::view::Html;
use oxblade_minify::laravel::minify;

async fn page() -> laravel::Result<Html> {
    // PHP: minify('css/app.css'), which throws when there is no such file
    let url = minify("css/app.css").map_err(|error| laravel::Error::msg(error.to_string()))?;

    Ok(Html::raw(format!("<link rel=\"stylesheet\" href=\"{url}\">")))
}
```

| Error | When |
| --- | --- |
| `MinifyError::AssetsDisabled` | `minify.assets_enabled` is off. The message is PHP's: "Minify assets is disabled" |
| `MinifyError::NotAnAsset` | Nothing under the storage directory has that name, or the route wouldn't serve it: a directory, a file that isn't `.css` or `.js`, or a path that leaves the directory |
| `MinifyError::NoRoute` | The asset route isn't registered: the application needs `MinifyServiceProvider` |

PHP builds a URL for a directory, a text file or a path that leaves the directory, and its route then answers `404`. `minify()` refuses those with `MinifyError::NotAnAsset` instead.

The framework escapes URLs its own way: a dot segment in a path comes out as `%2E%2E`, and `/css/../css/app.css` gives `http://localhost/_minify/css/%2E%2E/css/app.css`, which the route answers with the same file. A dot segment that escapes storage is refused. Relative symlinks are resolved through storage when their targets remain inside storage.

## Cache headers

The route sets `Content-Type` and `X-Content-Type-Options`, as PHP's does, and no `Cache-Control`; the framework adds its usual headers. Add the cache headers your application needs, on the route or at your web server. What a file's body depends on is the file itself and the two `insert_semicolon` settings.
