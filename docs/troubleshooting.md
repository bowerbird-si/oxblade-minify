# Troubleshooting

Symptoms with their cause and fix. [Differences from PHP](differences.md) explains the behaviour behind most of them.

## A page isn't minified

The middleware send a response as it is when one of [these rules](responses.md#what-is-left-alone) applies. In the order they're checked:

1. `MINIFY_ENABLED` is `false`.
2. The status is `1xx`, `204`, `206` or `304`, or the response carries `Content-Disposition`, `Content-Range`, `Trailer`, `Transfer-Encoding`, a `Content-Encoding` other than `identity`, an `ETag`, `Content-MD5`, `Content-Digest`, `Repr-Digest`, `Digest`, or a `Content-Security-Policy` with a script hash.
3. The `Content-Type` isn't `text/html`.
4. The body's size isn't known exactly, as for a streamed body, or it is above `MINIFY_MAX_RESPONSE_BYTES` (1 MiB). Raise the limit for bigger pages.
5. The body is empty, whitespace-only, or not a whole document. As in PHP, the page needs an `<html>`, a `<head>` and a `<body>` tag, in that order. A fragment returned by a partial view, or a page built by JavaScript from an empty shell, has nothing to minify.
6. The response is marked `SkipMinify`.
7. The path matches a pattern in `MINIFY_IGNORE`.

To see which one applies, send the response without the middleware and compare headers, or test the page with `document::minify`: a page that comes back from that call unchanged isn't a whole document.

## The layout changed

The port removes whitespace only where a browser with default styling shows none of it, and keeps one space wherever inline content is separated. When a page still looks different:

- **Text lost its indentation or line breaks.** Whitespace inside ordinary elements collapses to single spaces, as in every HTML minifier. For preformatted text use `pre`, `textarea`, `xmp` or `plaintext`, whose content is always kept, or mark the element `ignore--minify`.
- **CSS makes whitespace significant.** `white-space: pre` or `pre-wrap` on an element that isn't `pre` needs `ignore--minify` on that element:

```html
<div class="code-line" ignore--minify>    keep leading spaces</div>
```
- **A script or stylesheet behaves differently.** The port keeps what PHP damaged: a line break where automatic semicolon insertion needs one, two `+` or `-` signs apart, the contents of strings and templates. Code that worked by accident with PHP's output, such as `return` on one line and `{` on the next meaning `return {…}`, now does what it is written to do.

## A script or style isn't minified

- Its `type` isn't a JavaScript MIME type: a JSON data block, an import map or a template is left alone.
- It is `application/ld+json` and `MINIFY_SKIP_LD_JSON` is on, the default.
- It has the attribute `ignore--minify`, or sits inside an element that has it.
- Its content is only whitespace: it goes, and there is nothing else to do.
- The JavaScript middleware isn't registered, or runs after the HTML middleware, which leaves element contents to it.

## The application doesn't start

The message says which setting to change:

| Message | Fix |
| --- | --- |
| `minify.obfuscate is on: JavaScript obfuscation isn't ported, so turn it off` | Set `MINIFY_OBFUSCATE=false` or unset it. PHP's default was `true` |
| `minify.assets_route is empty` | Give `assets_route` a prefix, `_minify` by default |
| `` `MINIFY_MAX_RESPONSE_BYTES` is set to `abc`, which is invalid `` | Give the variable a whole number of bytes |
| `` `MINIFY_ENABLED` is set to `maybe`, which is invalid `` | Use `true`, `1`, `on` or `yes`, or `false`, `0`, `off` or `no` |

## `/_minify/…` answers 404

The route answers 404, without naming the path, when:

- `MINIFY_ASSETS_ENABLED` is `false`, which removes the route;
- the prefix isn't `MINIFY_ASSETS_ROUTE`;
- the file isn't under `MINIFY_ASSETS_STORAGE` (`resources`) in the application's base directory, or a symlink to it points outside that directory;
- the name doesn't end in `.css` or `.js`, or the path names a directory;
- the URL is the bare prefix, `/_minify`.

A file larger than `MINIFY_MAX_ASSET_BYTES` (2 MiB) is sent as it is, not refused. [Assets](assets.md) has the rules.

## `minify()` returns an error

| Error | Cause |
| --- | --- |
| `MinifyError::AssetsDisabled` | `MINIFY_ASSETS_ENABLED` is `false`. The message is PHP's: "Minify assets is disabled" |
| `MinifyError::NotAnAsset` | The path names nothing under the storage directory, or something the route wouldn't serve: a directory, a file that isn't `.css` or `.js`, or a path that leaves the directory |
| `MinifyError::NoRoute` | `MinifyServiceProvider` isn't in the application's providers |

A template that shows an empty `href` called `minify()` and dropped the error with `unwrap_or_default`. Handle it as in [Fail a request for a missing asset](cookbook.md#fail-a-request-for-a-missing-asset).

## `minify()` panics

It needs the application's context, as `url::route()` does. Call it while a request is handled, or inside `Application::scope`.

## A request fails with "the response body couldn't be read"

The body of a response with a known size failed while the middleware read it. The handler that built the body reports the cause; look at its error, or at the stream it returned.

## The output isn't what PHP produced

[Byte for byte, the port matches PHP only where PHP's output is right](differences.md). The usual causes are a page PHP rewrote through its DOM parser, whitespace next to inline elements, and a script or stylesheet PHP altered.
