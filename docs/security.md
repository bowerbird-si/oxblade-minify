# Security

What oxblade-minify promises about the untrusted data it handles, and what stays with the application.

The package has two parts that take input from outside: the middleware, which rewrites every HTML response, and the asset route, which opens a file that a request names. The design record is [`design/threat-model.md`](../design/threat-model.md).

## Trust boundaries

| Trusted | Untrusted |
| --- | --- |
| The application's configuration and its base directory | The path of a request to the asset route |
| The asset directory and the directories above it: only someone trusted with the application's code can write there | Every response body, which can contain what a user submitted |
| The application's own scripts and stylesheets | What the minifiers make of a body: their output is only as trustworthy as their input |

## What the package enforces

**The asset route can't leave its directory.** The storage directory is opened once and every path is resolved and opened relative to that handle, so the operating system keeps the open inside the directory whatever the path or a symlink says. `..`, an absolute path, a backslash, a percent-encoded variant, a NUL byte and a symlink to the outside all answer the same 404, whose body is the framework's and names no path. Only a regular file named `*.css` or `*.js` is served, with `X-Content-Type-Options: nosniff` and the exact content type. Validation, reading and streaming all use the one handle the confined open produced.

**Minification doesn't generate code.** The package ships no packer and no `eval`. Its rewrites only remove whitespace and comments where that can't matter, and leave ambiguous syntax alone. Literal contents are never changed, entities are never decoded or encoded, and attribute values are never touched. A tokenizer rule follows the browser's for where a tag, a comment or a `script` ends; a construct it can't end is copied unchanged.

**Work is bounded.** A body is read only when its size is known exactly and is at most `minify.max_response_bytes`; a file is read to at most `minify.max_asset_bytes` and streamed above that. Every scanner makes one pass and no search scans a byte twice. There is no regular-expression engine in the package, so nothing can backtrack catastrophically: PHP's 1.2.5 is a ReDoS security release of the expressions this port replaces. Nesting has a depth cap, a stage that would grow its output past four times its input returns the input, and at most 64 elements marked `ignore--minify` are tracked at once.

**Validators stay true.** A response with an `ETag`, a digest, a byte range, a trailer, a non-identity encoding, a `Content-Disposition`, or a `Content-Security-Policy` that hashes its scripts is sent as it is. Minified bytes would no longer match what the validator or the hash was computed over.

**The configuration can't become a path.** `assets_storage` is always joined under the application's base directory, so an absolute value can't replace the root. `assets_route` becomes part of a route URI that the framework validates when the route is registered, and an empty one stops the application. `obfuscate = true` is refused at startup rather than ignored.

**No unsafe code.** The crate is `#![forbid(unsafe_code)]`, and its minifiers have no dependencies.

**It's fuzzed.** The minifiers, the pipeline, the skip rule and the asset route's file logic have fuzz targets under `fuzz/`, with seed inputs written from the conformance cases. They fail on a panic, on an output past the budget, and when the skip rule minifies a response it shouldn't or the asset route serves a file it shouldn't. [`fuzz/README.md`](https://github.com/bowerbird-si/oxblade-minify/blob/main/fuzz/README.md) says how to run them.

## What the application must still do

- **Escape what users submit.** The minifiers preserve meaning; they don't sanitize. Untrusted markup must be escaped by the application before it reaches a response, as without this package.
- **Keep the asset directory to assets.** Don't let anyone upload into `minify.assets_storage` or the directories above it. Someone who can write there can choose what the route serves.
- **Set cache headers yourself.** The asset route sends none. Add the `Cache-Control` your application needs, on the route or at your web server.
- **Compute content security policy hashes for the final bytes.** The middleware rewrites inline scripts, so a hash of the template's script wouldn't match. Responses that carry such a hash are skipped entirely; a nonce keeps working, because the attribute isn't touched.
- **Send large bodies as they are.** A streamed response and a body above the limit aren't minified. Raise `max_response_bytes` only for pages you know.

## Reporting a vulnerability

See the [security policy](../SECURITY.md).
