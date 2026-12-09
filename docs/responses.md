# Responses

Three middleware shrink every HTML response. This page says what each one changes, which responses are sent as they are, and how to keep a response, a path or one element out.

## The three middleware

| Middleware | PHP | What it changes |
| --- | --- | --- |
| `MinifyHtml` | `MinifyHtml` | The whitespace between tags, comments, and whitespace-only `<script>` and `<style>` content |
| `MinifyCss` | `MinifyCss` | The content of `<style>` elements |
| `MinifyJavascript` | `MinifyJavascript` | The content of `<script>` elements that hold JavaScript |

Use all three, or any subset, in a middleware group or on routes. The order decides the result, as in PHP: the middleware registered last handles the response first, and each one carries on from the previous one's output. With `MinifyHtml`, `MinifyCss`, `MinifyJavascript` appended to the `web` group in that order, JavaScript is minified first, then CSS, then the HTML.

The order changes little. A line break a script needs stays in every order: with

```js
let a = 1
let b = 2
```

in a script, the JavaScript stage keeps the line break, because automatic semicolon insertion needs it, and the HTML stage keeps it too:

```html
<script>let a=1
let b=2</script>
```

The HTML stage collapses the whitespace runs only of a `script` or `style` element that its own middleware minified before it, and a stage that runs after the HTML stage writes the line break PHP's DOM ends with.

## What is left alone

The middleware send a response as it is when:

- `minify.enabled` is off;
- its status is `1xx`, `204`, `205`, `206` or `304`;
- it carries `Content-Disposition`, `Content-Range`, `Trailer`, `Transfer-Encoding`, a `Content-Encoding` other than `identity`, one of `ETag`, `Last-Modified`, `Content-MD5`, `Content-Digest`, `Repr-Digest`, `Digest`, or a `Content-Security-Policy` with a `'sha256-'`, `'sha384-'` or `'sha512-'` hash, in a header or in a `<meta>` element. Minified bytes would no longer match what a validator or a hash was computed over;
- its `Content-Type` is set and isn't `text/html`: JSON, a download, anything else, or a value that is empty or only whitespace;
- the size of its body isn't known exactly, as for a streamed body or a file the framework sends later, or it is above `minify.max_response_bytes`;
- its body is empty, whitespace-only, or not a whole document. As in PHP, the document needs an `<html>`, a `<head>` and a `<body>` tag, in that order;
- it is marked [`SkipMinify`](#keep-one-response-as-it-is);
- its path matches a pattern in [`minify.ignore`](#keep-paths-as-they-are).

A body is read frame by frame, only after the size checks, and never past the limit, whatever its size hint says. A response marked `SkipMinify` or on an ignored path isn't read at all, and a body with trailers goes back as it was. A `Content-Length` the response already had follows the new body.

## What is never changed

Whatever the settings, the minifiers leave these as they are:

- the content of `pre`, `listing`, `textarea`, `xmp` and `plaintext`;
- attribute values;
- strings, template text and regular expressions in a script, and strings, comments and custom property values in a stylesheet;
- an `application/ld+json` script while `minify.skip_ld_json` is on, and any `<script>` whose `type` isn't a JavaScript MIME type, such as a JSON data block, an import map or a template;
- a `<script>` or `<style>` with the attribute `ignore--minify`, as in PHP.

## Keep one element as it is

Mark any element with `ignore--minify` and its whole content stays as it is: the whitespace, the comments, and the scripts and styles inside it. PHP honours the attribute on `script` and `style` only.

```html
<p>a   b</p>
<div class="ascii" ignore--minify>
    +---+
    | a |
    +---+
  </div>
```

```html
<p>a b</p><div class="ascii" ignore--minify>
    +---+
    | a |
    +---+
  </div>
```

The content runs to the end tag that closes the element. An element that is never closed keeps everything up to the end of the page, and an element without an end tag, such as `img`, has no content to keep. At most 64 marked elements are open at once; the attribute on later ones doesn't count. Directive replacement isn't minification, so it still applies inside a marked element.

`pre` and `textarea` need no attribute: their content is always kept.

## Keep one response as it is

PHP skips a response whose view data has `ignore_minify => true`. Laravel for Rust gives a package no way to read a response's view data, so the opt-out is a `SkipMinify` response extension:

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

With `report()` behind the three middleware, the body arrives exactly as written. The marker belongs to one response: the next response is minified again.

## Keep paths as they are

`minify.ignore` holds patterns for paths that aren't minified:

```dotenv
MINIFY_IGNORE=admin/*,internal/*
```

With `admin/*`, `/admin/users` is sent as it is and `/users` is minified. A pattern matches the way PHP's `$request->is()` does:

- the path is percent-decoded once and its slashes at both ends don't count; the root page is `/`;
- the pattern matches the whole path, with `*` standing for any run of characters: `admin/*` matches `admin/users` but not `admin`;
- matching is case-sensitive, and an empty pattern matches nothing.

Set the same patterns in code with `config.section_mut::<MinifyConfig>().ignore`. In PHP the setting is read once and cached for the life of the worker; here every request reads the configuration.

## The whitespace rule

The default keeps the page as a browser shows it. Whitespace goes wherever it makes no difference and collapses to one space wherever it separates inline content:

| Markup | Result |
| --- | --- |
| `<p>\n text\n</p>` | `<p>text</p>` |
| `<ul>\n  <li>Item</li>\n</ul>` | `<ul><li>Item</li></ul>` |
| `<a href="/a">A</a>\n<a href="/b">B</a>` | `<a href="/a">A</a> <a href="/b">B</a>` |
| `<a> Home </a>` | `<a> Home </a>` |

PHP removes the spaces of the last two rows too, which glues two links and drops the spaces around a word. To get PHP's bytes from a direct call, choose `Policy::Php`; the middleware always use the default:

```rust
use oxblade_minify::html::{self, Options, Policy};

let page = b"<nav>\n    <a href=\"/a\">A</a>\n    <a href=\"/b\">B</a>\n</nav>\n";

html::replace(page, &Options::default());
// <nav><a href="/a">A</a> <a href="/b">B</a></nav>

html::replace(page, &Options { policy: Policy::Php, ..Options::default() });
// <nav><a href="/a">A</a><a href="/b">B</a></nav>
```

[Differences from PHP](differences.md) lists every other place where the output differs.

## Limits

Two settings bound the work, because the middleware run over every response:

- `minify.max_response_bytes` (1 MiB): a body above it is sent as it is.
- `minify.max_asset_bytes` (2 MiB): a served file above it is streamed as it is.

Raise them in [Configuration](configuration.md). PHP's limit is the PCRE backtrack limit, where its HTML stage silently gives up.

## Minify without a request

The same three stages run over any page, with the application's settings or the defaults:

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

For `<html><head></head><body>\n    <h1>  Title </h1>\n    <!-- a note -->\n    <script>\n        var a = 1;\n    </script>\n</body></html>\n` that returns:

```html
<html><head></head><body><h1>Title</h1><script>var a=1;</script></body></html>
```

`document::minify` minifies only a whole document, as the middleware do; anything else comes back
as it is. The only error is `document::Error::Obfuscation`, for options with `obfuscate` on.
