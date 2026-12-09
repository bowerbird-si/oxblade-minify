# Threat model

The package has two parts that touch untrusted data: the response middleware, which rewrites every
HTML response, and the asset route, which opens a file named by the request. JavaScript
obfuscation is not ported (decision 0005), so the package never generates code.

## Trust boundaries

| Trusted | Untrusted |
| --- | --- |
| The application's configuration: `MinifyConfig`, the base path | The request path of the asset route |
| The asset tree: its files, and the directories that lead to them, are not writable by an untrusted party | Every response body, which can contain what a user submitted |
| The application's own scripts and stylesheets as sources | What the minifiers make of a body: their output is only as trustworthy as their input |
| | Asset contents, as for any file a server sends: minifying a file must not give it a new meaning |

Adversaries: a remote client that calls the asset route with a crafted path; a remote user whose
input ends up in a page that the middleware minifies; a remote client that makes the server
minify very large inputs.

## Assets

The files outside the asset tree (sources, credentials, logs); the pages the application sends,
which must render and behave as they would without minification; the server's memory and
processor time.

## Threats and mitigations

| Threat | Mitigation | Where |
| --- | --- | --- |
| Read a file outside the asset tree through `file`: `..`, an absolute path, a symlink, percent-encoded variants, a NUL byte, a Windows separator | The parameter is used as the router decoded it and never decoded again. Leading slashes and backslashes are removed. The storage directory is opened once and every path is resolved and opened relative to that handle, so the operating system keeps the open inside the directory whatever the path or a symlink says. Only a regular file with extension `css` or `js`, taken from the resolved name, is served. | `assets::serve` |
| Swap a path or a symlink between the check and the read | Validation, reading and streaming all use the one handle that the confined open produced. The worst outcome is a different file that is still inside the asset tree. | `assets::serve` |
| Learn whether a file exists, or where the application keeps its files | Missing, forbidden and wrong-type files all answer the same 404, whose body is the framework's. A file that fails while it is read is the framework's error. No path is put in a response or a log. | `assets::serve`, `laravel/assets` |
| Make the browser treat an asset as something else | `X-Content-Type-Options: nosniff` and the exact content type, as in PHP. | `laravel/assets` |
| Exhaust memory or time with a large response or file | The body's size must be known exactly and be at most `max_response_bytes` before anything is read, and it is then read frame by frame and never past that limit, whatever the size hint said; files are read to at most `max_asset_bytes` and streamed above it, from the validated handle, on a blocking thread. Every scanner makes one pass; a scan that fails, such as one for the end of a string, a comment or a tag the document ends inside, doesn't start again at every byte after it; nesting has a depth cap; a page whose directive replacement would grow it past four times its size goes as it is, before it grows that far. | decision 0006 |
| Trigger catastrophic backtracking | There is no regular-expression engine in the package; the scanners are hand-written, and a test compares the time two sizes take, eight times apart, for every one of them over every shape that ever made a scan start over. | decision 0003 |
| Make the stage track more and more elements | At most 64 elements marked `ignore--minify` are open at once; the attribute on later ones doesn't count. | `html::ignored_subtrees` |
| Crash the worker with malformed input | Safe Rust only (`#![forbid(unsafe_code)]`); fuzz targets for the HTML, CSS and JavaScript scanners, the document pipeline, the skip rule's statuses and headers and the asset route's paths, with seed corpora committed. | `fuzz/` |
| Turn minification into a mutation: create or remove a tag, an attribute or a boundary a browser didn't see | The tokenizer follows the browser's rules for where a tag, a comment, a `script` or `style` ends; a construct it can't end is text, which a browser shows none of. Attribute values are never changed. Entities are never decoded, and a text `<` or `&` is written as one only where a removed comment could have turned it into markup. Text is only ever trimmed, collapsed or copied. The text of `pre`, `textarea`, `xmp` and `plaintext` is only copied, and under the default policy so is the text of `title`, `iframe`, `noembed` and `noframes` and the markup of a page that contains a vertical tab, which isn't whitespace to a browser. | `html`, `document` |
| Change what a script or stylesheet does | The JavaScript and CSS rewrites only remove whitespace and comments where that can't matter, and leave ambiguous syntax alone. Automatic semicolon insertion is never defeated: a line break stays where the grammar needs it. Literal contents are never changed. | `javascript`, `css` |
| Break a page's security policy or its caches | Responses that carry a validator, a digest, a byte range, a non-identity encoding, trailers, a `Content-Disposition`, or a `Content-Security-Policy` with inline hashes, in a header or in a `<meta>` element, are sent as they are, as are bodyless and partial statuses and anything whose content type isn't exactly `text/html`. `Content-Length` follows the new body. | `response::eligible`, `document::hashes_in_meta`, `laravel` middleware |
| Turn configuration into code or an unexpected path | `assets_route` becomes part of a route URI and is checked by the framework when the route is registered. `assets_storage` is always joined under the application's base path, so an absolute value cannot replace the root. `obfuscate = true` is refused rather than ignored. | `MinifyServiceProvider` |
| Use the package as an open redirect or a script generator | `minify()` only builds the URL of a file the route would serve; the URL is the framework's, with its escaping. Nothing in the package generates script. | `laravel::minify` |

## Assumptions

- The asset tree and its parent directories are not writable by anyone who isn't trusted with the
  application's code. Someone who can write there can already choose what the route serves.
- The framework decodes route parameters once and rejects paths that aren't valid UTF-8 before the
  handler runs.
- The minifiers' guarantees are about preserving meaning, not about sanitizing: untrusted markup
  must be escaped by the application before it reaches a response, as without this package.

## What is checked before a release

The two independent reviews (`review-port` and a security review), the fuzz targets run on their
corpora, and the tests named in `parity.toml` for every `guard.*` row.
