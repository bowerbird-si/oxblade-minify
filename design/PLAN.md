# Plan: oxblade-minify

A Rust port of [`fahlisaputra/laravel-minify`](https://github.com/fahlisaputra/laravel-minify)
v1.2.5 (commit `5b7e810a1f51334a4343404ee387608b719fdd7a`, MIT) for Laravel for Rust 0.2.

Revision 3, after the build: revision 2 followed the read-only review by Codex `gpt-6.2-sol`
(xhigh), whose changes section 9 lists; what the build changed is at the end of section 9.
"Verified" below means: produced by running the pinned PHP package locally on PHP 8.5.12 with
libxml2 2.9.14 and PCRE2 10.45, or read from its source at the pinned commit. Committed fixtures
come from the image pinned in `parity.toml` (PHP 8.4, PCRE2 10.44, libxml2 2.9.14).

## 1. Goal

- Response middleware that minifies HTML, inline CSS and inline JS, the routes and paths it skips,
  its configuration, the asset route for CSS and JS files, and the `minify()` URL helper.
- Byte-identical to PHP's output where PHP's output is correct. Where PHP is lossy or buggy, the
  port keeps correct output and records a deliberate difference (section 4).
- Linear-time work with input and output budgets: this code touches every response.
- Not ported: JavaScript obfuscation (section 3.10).

## 2. What PHP 1.2.5 does

Three middleware share a per-request state object: `MinifyHtml`, `MinifyCss`, `MinifyJavascript`.

1. **Skipping** (`Minifier::shouldProcessMinify`), in this order: `minify.enabled` is false; the
   response is a `JsonResponse`, `BinaryFileResponse` or `StreamedResponse`; the response's
   original view data has `ignore_minify === true` (strict); a pattern in `minify.ignore` matches
   the request (`$request->is()`): the path is percent-decoded once, trimmed of slashes at both
   ends (`/` for the root page), and matched anchored and case-sensitive, with `*` as a wildcard.
   Verified: `admin/*` matches `/admin/users`; `/admin` does not match `/admin`; `a/b` matches
   `/a%2Fb`; `*`, `/` and `/*` match `/`, an empty pattern doesn't. Then: empty or whitespace-only
   content; content that doesn't match
   `/<html[^>]*>.*<head[^>]*>.*<\/head[^>]*>.*<body[^>]*>.*<\/body[^>]*>.*<\/html[^>]*>/is`.
   `enabled` and `ignore` are cached in static properties, so a long-running worker keeps the first
   request's values, and once the shared DOM exists a later `false` from this check is ignored.
2. **Directive replacement** when `enable_directive_replacement` is true: only the part after the
   first lowercase `<body` found by `explode` (source: `Minifier::replaceDirectives`). Verified by
   the fixtures `guard-directives-uppercase-body` and `guard-directives-second-body`: an uppercase
   `<BODY>` leaves no second part and the middleware throws `Undefined array key 1` (a 500 in an
   application), and a second `<body`, even inside a script string in the head, is where the part
   it keeps ends: the real body is dropped. Keep directives are
   masked, the `directives` map is applied with plain string replacement, the masks are removed.
   Each middleware calls it, but once the shared DOM exists the result is discarded, so it applies
   once per response.
3. **DOM**: `DOMDocument::loadHTML` (libxml2, an HTML 4 parser) and `saveHtml()` after each
   middleware.
4. **Stages** on the response path (the reverse of the registration order):
   - `MinifyJavascript`: every non-empty `<script>` without `ignore--minify`, of any type: verified,
     an `application/json` data block, a module and an import map are all minified and packed.
     Only `type="application/ld+json"` is skipped, when `skip_ld_json` is true. Then
     `Javascript::obfuscate` when `obfuscate` is true (the default).
   - `MinifyCss`: every non-empty `<style>` without `ignore--minify`. It passes the wrong flag
     (`$this->state->minifyCssHasBeenUsed`, just set to `true`), so `CSS::replace` always inserts
     semicolons in inline styles, whatever `insert_semicolon.css` says. Verified on valid CSS:
     `a:hover,\na:focus {…}` becomes `a:hover,;a:focus{…}` (the rule no longer applies) and
     `color: red; /* primary */` becomes `color:red;;`. The asset route honours the setting.
   - `MinifyHtml`: comments removed unless `remove_comments` is false, then ten regular
     expressions over the serialized document. `<script>` and `<style>` contents are backed up and
     restored only when the other middleware did not already run for them.
5. **Order dependence.** With the README's Laravel 11+ order (`MinifyHtml, MinifyCss,
   MinifyJavascript` appended to `web`) the response path is JS, CSS, HTML, and the HTML
   expressions also run over the already-minified script and style contents: remaining whitespace
   runs collapse to one space, inside literals too (`'a  b'` becomes `'a b'`); verified,
   `let a = 1\nlet b = 2` becomes `let a=1 let b=2`. With the README's Laravel 10 order, HTML runs
   first and restores element contents byte for byte. With `MinifyJavascript` alone the newline
   stays.
6. **HTML expressions.** Verified rules for a document without raw `<` or `>` in its text:
   - A whitespace run between two tags is removed when it contains a newline or has two or more
     characters. One other character is kept between an end tag and a start tag, removed between
     any other pair.
   - A run after a start tag is removed (leading whitespace in an element) and a run before an end
     tag is removed. Any other run becomes one space.
   - The "start tag" of these rules is `(<[^\/]*?>)`: a start tag with a `/` before its `>` doesn't
     count, so after `<a href="/foo">` a single space stays (verified:
     `<a href="/foo"> before </a>` becomes `<a href="/foo"> before</a>`).
   - `img` and `input` are wrapped in a dummy end tag, so a single space after them stays.
   - Comment removal takes the whitespace around the comment with it: `Hello <!-- c --> world`
     becomes `Helloworld`; `</span> <!-- c --> <span>` becomes `</span><span>`.
   - Kept comments lose their inner whitespace runs; the whitespace around them depends on what
     precedes them.
   - Whitespace runs collapse everywhere, inside attribute values too; `&nbsp;&nbsp;&nbsp;x`
     becomes `&nbsp; &nbsp;x`.
   - `MinifyHtml::replace` applies its expressions to script and style contents when those stages
     already ran (see 5), so `'a  b'` in a script becomes `'a b'`.
7. **Helpers.** `CSS::replace` and `Javascript::replace` are regular-expression passes. Verified
   where they are wrong:
   - CSS: `'a\'b'` destroys the rest of the rule; `url("x(y).png")` becomes the invalid
     `url(x(y).png)`; `@charset "UTF-8"` becomes `@charset UTF-8`; `grid-template-areas: "a"`
     loses its required quotes; strings and comments are rewritten by the later rules
     (`content: " 0.5 0px #aabbcc"` becomes `" .5 0 #abc"`); `--origin: 0 0` becomes `--origin: 0`.
   - JS: `1 - -1` becomes `1--1`, `b + +c` becomes `b++c`; `x\n!y` becomes `x!y`, `x\n'strict'`
     becomes `x'strict'`, `x\n++y` becomes `x++y`, `x\n/re/` becomes `x/re/`, `return\n{…}`
     becomes `return{…}`, `x++\n(y)` becomes `x++(y)`; `1 .toString()` and `1\n.toString()` become
     `1.toString()`; `x +/* note */+y` becomes `x++y` and `b\n/* note */c` becomes `bc`; `/;}/`
     becomes `/}/` and `"a;}"` becomes `"a}"`; template text is rewritten
     (`` `hi ${ x } there` `` becomes `` `hi ${x}there` ``); with `insert_semicolon`, newlines go
     inside template literals and `'a//b'` loses its end.
8. **Size.** The HTML expressions stop at PHP's `pcre.backtrack_limit` and the page is then sent
   with the HTML stage skipped. Where that happens depends on the content: between 0.7 MB and
   1.4 MB in our probes and the review's.
9. **Asset route** `GET` and `HEAD /{assets_route}/{file?}` with `where('file', '(.*)')`, named
   `minify.assets`, registered without middleware when `assets_enabled` is true. The controller
   rejects a NUL byte, resolves the storage directory and the file with `realpath`, serves only a
   regular file whose resolved path is inside the resolved storage directory and whose lowercase
   extension is `css` or `js` (`pathinfo`: `.css` has extension `css`), and answers 404 otherwise.
   Content type `text/css; charset=UTF-8` or `application/javascript; charset=UTF-8`, plus
   `X-Content-Type-Options: nosniff`. With `assets_enabled` false at request time the file is sent
   as it is. The capture is decoded once by Laravel. The bare `/_minify` raises
   `ArgumentCountError` in Laravel 13 (a 500). An unreadable file is a 500 too: Laravel turns the
   warning of the failed read into an exception.
10. **Helper** `minify($file)`: throws when assets are disabled or `file_exists` fails for the file
    under the storage directory, otherwise returns `route('minify.assets', ['file' => $file])` with
    leading slashes and backslashes removed. It checks existence only, not type, extension or
    containment.
11. **Provider**: merges `config/minify.php`, registered by Composer's package discovery.
12. **Obfuscator** `JsObfuscator`: its header names
    nicxlau/hunter-php-javascript-obfuscator as the source. That repository has no licence file.

## 3. Design

### 3.1 Principles

1. **No DOM round trip.** PHP's output is libxml2's serialization of the page: `é` becomes
   `&eacute;` (or `&Atilde;&copy;` when the document doesn't declare UTF-8), `viewBox` becomes
   `viewbox`, `<br/>` loses its slash, `<path/>` becomes `<path></path>`, `<source>` swallows its
   siblings, stray text in `<head>` is moved into a `<p>` in `<body>`, and `@click` attributes are
   dropped. The port tokenizes the document and copies every byte it doesn't minify. **Byte parity
   with PHP is claimed only for documents that round-trip through PHP's DOM unchanged**
   (`saveHtml(loadHtml($x)) === $x`) and contain none of the constructs of section 4; the generator
   records the first flag for each document fixture and cases cover documents on both sides of it.
2. **PHP's rules as hand-written linear-time scanners.** No regex engine: `regex` can't express
   the lookarounds, `fancy-regex` and PCRE2 backtrack (the 1.2.5 release is a ReDoS security
   release of these expressions), and a C dependency doesn't belong in a middleware. Each PHP
   expression becomes one pass with the same leftmost-first alternative order and the same
   consumption of prior matches. Where a rule's applicability depends on syntax PHP can't see
   (a regex literal or a template in JS, a string in CSS), a lexer decides; ambiguous constructs
   are left unchanged. Every scanner is covered by a committed differential corpus (5.3) and a
   timing test on adversarial input, not by a claim.
3. **Guards only where PHP's output is wrong.** Each guard is one deliberate difference with a
   fixture that shows PHP's output and a test that shows the port's.
4. **Bytes in, bytes out.** PHP minifies bytes: the engine works on `&[u8]` and treats whitespace
   as the six ASCII characters PCRE's `\s` matches. `&str` wrappers return `String`.
5. **Bounded work.** One pass per stage, no recursion without a depth cap, an input limit and an
   output budget after which a response or asset is sent as it is.

### 3.2 Crate and name

One crate, `oxblade-minify`. The minifiers have no dependencies; the Laravel adapter is a Cargo
feature. Decision `0001` records the exception to the kit's naming rule (`laravel-rust-<thing>`):
the maintainers approved `oxblade-<thing>` for ports of the Blade ecosystem packages.

| Feature | Adds | Default |
| --- | --- | --- |
| `assets` | `cap-std = "4"`: the asset route's work on a file, `assets::serve`, without the framework | no |
| `laravel` | `assets`, `laravel-rust = { version = "0.2", default-features = false }`, `http-body = "1"`, `http-body-util = "0.1"`, `tokio = { version = "1", default-features = false, features = ["fs"] }`, `tokio-util = { version = "0.7", default-features = false, features = ["io"] }`: middleware, provider, asset route handler, `minify`, `MinifyConfig` | yes |
| `blade` | `laravel`, `oxblade = "0.5"`, `oxblade-laravel = "0.5"`: the `minify()` function for oxblade templates | no |

All of them are already in the framework's dependency graph.

```text
crates/oxblade-minify/src/
  lib.rs          the modules, version()
  css.rs          CSS::replace: 11 passes and the semicolon inserter
  javascript.rs   Javascript::replace: lexer, token rewrite, semicolon inserter
  html.rs         tokenizer, whitespace policies, comment rules
  document.rs     the whole-document pipeline the middleware share, one stage at a time
  response.rs     which statuses and headers a response may carry and still be minified
  assets.rs       the asset route's work on a file, without the framework (feature `assets`)
  blade.rs        the minify() function for oxblade templates (feature `blade`)
  laravel/        MinifyHtml, MinifyCss, MinifyJavascript, MinifyServiceProvider, MinifyConfig,
                  the assets handler, minify()
fuzz/             separate workspace: libFuzzer targets with committed seed corpora

### 3.3 Public API (names go to the Opus pass)

| PHP | Rust |
| --- | --- |
| `CSS::replace($css, $allowInsertSemicolon)` | `oxblade_minify::css::replace(&[u8], insert_semicolon) -> Vec<u8>` |
| `Javascript::replace($js, $allowInsertSemicolon)` | `javascript::replace(&[u8], insert_semicolon) -> Vec<u8>` |
| `MinifyHtml::replace` (protected) | `html::replace(&[u8], &html::Options) -> Vec<u8>`, with `html::Options { policy: Policy::Safe or Policy::Php, remove_comments }` |
| the three middleware together | `document::minify(&[u8], &document::Options) -> Result<Vec<u8>, document::Error>`, with the stages in `Options::stages`, in registration order; `document::Pipeline::run(stage, body, options)` runs them one at a time |
| `MinifyHtml`, `MinifyCss`, `MinifyJavascript` | `oxblade_minify::laravel::{MinifyHtml, MinifyCss, MinifyJavascript}` |
| `MinifyServiceProvider` | `laravel::MinifyServiceProvider` |
| `HttpConnectionHandler` | `laravel::assets(Params(file): Params<String>, Section<MinifyConfig>, Section<App>)` |
| the status and header checks of `Minifier::shouldProcessMinify` | `oxblade_minify::response::eligible(status, headers) -> bool`, without the framework |
| `HttpConnectionHandler`'s work on the file | `assets::serve(base, file, &AssetSettings) -> Result<Served, Refused>`, without the framework (feature `assets`) |
| `minify($file)` | `laravel::minify(file) -> Result<String, MinifyError>`; in Blade `{{ minify("css/app.css") }}` (feature `blade`) |
| `ignore_minify => true` in the view data | a `laravel::SkipMinify` response extension (D23) |
| `config('minify.*')` | `MinifyConfig`, a typed section; `MinifyConfig::options(stages)` are its `document::Options` |

### 3.4 HTML stage (`html.rs`)

**Tokenizer.** Text; start tag (attribute values may contain `>`; a `>` where a value should be
ends the tag, and an `=` where an attribute starts is part of its name, as in a browser); end tag;
comment (ended as a
browser ends it: `<!-->` and `<!--->` are whole comments, any other ends at `-->` or `--!>`);
doctype and other `<!…>` and `<?…>` constructs; raw text (`script`, `style`, `xmp`,
`iframe`, `noembed`, `noframes`, until the matching end tag); RCDATA (`title`, `textarea`);
`plaintext` to the end of the input. A construct the tokenizer can't end (no `>` before the end
of the input) is text, as it is to a browser, which shows none of it. An element with the
attribute `ignore--minify` keeps its whole
subtree as it is, whatever the element (an addition: PHP honours the attribute on `script` and
`style` only), which is the way out for `white-space: pre` content. The content runs to the end
tag that closes the element, or to the end of the page; at most 64 marked elements are open at
once, so a page can't make the stage track more and more of them. Directive replacement, which
isn't minification, still applies inside.

**Whitespace policies.** The tokenizer produces a stream of tokens with, for each whitespace run,
its left and right neighbours. Two policies decide every run; the default one is new, the other
is PHP's.

*Safe (default).* A run is removed when whitespace there is insignificant under the default
stylesheet's block and inline model, and collapses to one space everywhere else.

| Element class | Examples | Before the start tag and after the end tag | After the start tag and before the end tag |
| --- | --- | --- | --- |
| block | `div`, `p`, `ul`, `li`, `h1`, `table`, `tr`, `td`, `form`, `body`, `html`, `option` | a run next to it is removed | a run next to it is removed |
| inline block container | `button`, `select`, `object`, `iframe`, `canvas`, `video`, `svg`, `math` | as inline content | a run next to it is removed |
| inline text | `a`, `span`, `b`, `em`, `label`, `code`, and every unknown element such as `x-alert` | as inline content | as inline content |
| inline void | `img`, `input`, `wbr`, `embed` | as inline content; after `br` and `hr` a run is removed | none |
| invisible | `script`, `style`, `link`, `meta`, `title`, `base`, `template`, kept comments | transparent: the run is decided by the content around them | not text |

"Inline content" means: a run between two inline parts collapses to one space. So `</a>\n<a>`
keeps one space and `<a> x </a>` keeps its spaces, where PHP removes them (D17), and
`</div>\n<div>`, `<p>\n text` and `text\n</p>` lose their whitespace as in PHP.

The text of a `title`, `iframe`, `noembed` and `noframes` element stays as it is under the safe
policy. Inside `svg` and `math` a browser reads a `title` as markup, whose attribute values must
not change, and the tokenizer can't tell that `title` from the HTML one; the text of the other three
a browser shows to none. PHP's policy collapses the whitespace there, as PHP does.

*PHP.* The rules of section 2.6, including the `/` rule for start tags and the `img` and `input`
dummy end tags. `Policy::Php` selects it. It is what the differential corpus
and the `html.json` fixtures test, and it is available to anyone who wants PHP's exact bytes.

**Comments.** With `remove_comments` (the default) a comment is transparent: the runs on its two
sides are decided as one run between its neighbours, and that never glues two inline parts (D3) in
either policy. A removed comment never makes text into markup either: a text `<` or `&` that it
separated from the text after it is written as `&lt;` or `&amp;`, which shows the same, where PHP
would turn `<<!-- c -->b>` into a `b` element and `&<!-- c -->amp;` into `&`. Conditional comments
(`<!--[if …`) and, when `remove_comments` is false, all comments
are kept. The safe policy treats them as invisible tokens decided by their neighbours and leaves
them as they are; PHP's policy gives PHP's result (D22).

**Other rules, both policies.** Whitespace runs inside a start tag collapse to one space outside
quoted values (D11); `&nbsp;&nbsp;` followed by neither whitespace nor `<` becomes `&nbsp; ` in
text under PHP's policy; the document is trimmed, never inside the content of an element it stops
in. The safe policy never applies a rule to a `<` or
`>` that is text; PHP's policy follows the expressions there too. Whitespace is what PHP's
expressions read, the six characters PCRE's `\s` matches. The vertical tab among them is not
whitespace to a browser, which reads `<p\x0bclass=x>` as an element named `p\x0bclass` and closes a
`head` at it: under the safe policy a page that contains one keeps its markup as it is, with only
the CSS and JavaScript stages' changes; PHP's policy reads it as whitespace, as PHP does.

### 3.5 Document pipeline (`document.rs`)

One tokenization finds the `script`, `style`, `pre`, `textarea` and `ignore--minify` regions; the
enabled stages run over it in a fixed order, the HTML stage last.

| Stage | What it does |
| --- | --- |
| JS | A `script` that is empty, has `ignore--minify`, or has a `type` that isn't a JavaScript MIME type (`text/javascript`, `application/javascript`, `text/ecmascript`, `application/ecmascript`, `module`) or empty is left as it is (D19), with one exception: `application/ld+json` is minified when `skip_ld_json` is false, as in PHP. A skipped `application/ld+json` script is never touched by any stage (D4). Otherwise `javascript::replace`. |
| CSS | A `style` that is empty or has `ignore--minify` is left as it is; otherwise `css::replace` with `insert_semicolon.css` (D18). |
| HTML | The rules of 3.4. `script` and `style` contents are opaque, except that whitespace runs outside literals collapse to one space and the ends are trimmed when the JS or CSS stage already ran for that element, which is what PHP's HTML expressions do to an already-minified element (D5). |

Each stage remembers which elements it changed, in the pipeline's own state. The middleware share
that state through the request (3.6), so the order rule of PHP's shared DOM holds: the HTML stage
only rewrites the contents of elements an earlier JS or CSS stage on the response path processed.
With the HTML middleware alone, or registered before the others, element contents stay as they
are; with `MinifyJavascript` alone only `javascript::replace` runs.

**One pass, and PHP's own bytes.** [`document::minify`] runs the stages in one pass over the
tokens, in response-path order, which gives what PHP's shared DOM gives. Two bytes of PHP's
output come from that DOM, and the port writes them too, for byte parity: PHP loads its DOM again
from the minified page whenever it can't return the expressions' result directly (that is, unless
both other stages handled the response before the HTML stage and no `style` has `ignore--minify`),
and libxml2 then writes a line break after the doctype; a stage that handles the response after
the HTML stage returns that serialization untrimmed, with a line break after the root element.

### 3.6 Middleware (`laravel/`)

Each middleware has the same steps:

1. Before `next.run(request)`: put the shared state (`SharedPipeline`, an `Arc<Mutex<Pipeline>>`)
   into the request extensions when it isn't there yet, keep a clone, and keep the request path.
   Rust middleware no longer own the request on the way back.
2. After `next.run`: decide whether to process (below): `response::eligible` for the status and the
   headers, then the size, the marker, the path and the body. If not, return the response as it is.
3. Read the body, run the pipeline with this stage enabled (directive replacement once per
   response, before the first stage that processes it), set the flag, rebuild the body.

Skip rules, in order:

- `enabled` is false.
- The status is bodyless or partial (1xx, 204, 206, 304), or the response has
  `Content-Disposition` (a download), `Content-Range`, `Trailer`, `Transfer-Encoding`, a
  `Content-Encoding` other than identity, or one of `ETag`, `Content-MD5`, `Content-Digest`,
  `Repr-Digest`, `Digest`, or a `Content-Security-Policy` with a `'sha256-…'`, `'sha384-…'` or
  `'sha512-…'` hash (D12).
- The content type is present and isn't `text/html`. PHP's cases are `application/json` and
  downloads, which it skips by the response's class; the port also leaves a `text/plain` or
  `application/xhtml+xml` response alone, where PHP minifies whatever `Response` carries (D12).
- The body's size hint has no upper bound equal to its lower bound, or is above
  `max_response_bytes`: a streamed body, or too large. A pending `File` response has an empty body
  and is caught by the next rule.
- The body is empty: collected only when the hint is exact and zero.
- The response carries a `SkipMinify` extension (D23). PHP reads `ignore_minify === true` from the
  view data; Laravel for Rust gives a package no way to read a response's view data.
- A `minify.ignore` pattern matches the path. The port applies PHP's contract itself to the raw
  path: percent-decoded once (a decoding failure or invalid UTF-8 never matches), slashes trimmed
  at both ends, `/` for the root, `*` as a wildcard, anchored, case-sensitive.
- The body is whitespace-only, or not a full document (`<html`, `<head`, `</head`, `<body`,
  `</body`, `</html` in that order, ASCII case-insensitive, attributes without `>`, found in one
  scan).

Bodies are consumed only at the last step, after the size hint is exact and within the limit;
collection then reads at most that many bytes. A read error becomes the framework's error
response; it cannot carry the path. Status, version, headers and extensions are kept by
rebuilding from the response parts; `Content-Length` is set to the new length when the response
had it.

Skips are authoritative in the port (PHP's can be overridden by its shared DOM) and configuration
is read per request (PHP caches `enabled` and `ignore` statically). Both are recorded here, not as
differences in output.

### 3.7 Asset route

`GET /{assets_route}/{*file}` with `routing().routes(..)` (no middleware group, as in PHP; `GET`
also answers `HEAD`). The bare prefix has no route and is a 404 (D21). `assets_route` goes into
the route URI; `assets_storage` is joined under the application's base path after its leading
slashes are trimmed, as `join_paths` does in PHP, so it can never name an absolute directory.

`assets::resolve` is shared by the asset route (`assets::serve`) and the `minify()` helper so
both perform confinement, symlink handling and file opening identically:

1. A trailing `/` or `\`, empty path, or NUL byte in the parameter: 404. The parameter is used as
   the framework decoded it; it isn't decoded again.
2. `Dir::open_ambient_dir(base_path)`, then `canonicalize(assets_storage)` + `open_dir` under
   `base_path` (preserving relative symlink traversal without pre-stripping dot segments while
   confining storage inside the application base), then `dir.canonicalize(file)`: missing,
   escaping or not decodable: 404. The extension comes from the resolved name (after its last
   dot; `.css` is `css`), ASCII-lowercased; anything but `css` and `js`: 404.
3. Walk each resolved parent segment with `open_dir_nofollow`, verify the final entry with
   `symlink_metadata(name).is_file()`, open with `FollowSymlinks::No` (and `O_NONBLOCK` on Unix),
   and re-check `handle.metadata().is_file()`: any symlink or non-regular file (such as a FIFO)
   introduced before reopen: 404.
4. In `assets::serve`, at most `max_asset_bytes + 1` bytes are read. Up to the limit the content
   is minified with `css::replace` or `javascript::replace` and the configured `insert_semicolon`;
   above it, and when the file grew meanwhile, the file is streamed from the same handle on a
   blocking thread, with `Content-Length` from the handle's metadata.
5. Both ways answer 200 with PHP's two headers. A file that can't be opened answers 404, like any
   other file the route won't serve; one that fails while it is read is the framework's error, a
   500. Neither names the path (D21).

Every `Refused::NotFound` is `laravel::abort(404)`: no path in the message, as in PHP 1.2.1 and
later. `Refused::Unreadable` is the framework's error, and names no path either.

### 3.8 Helper

`minify(file)` checks `assets_enabled`, resolves the file through the shared `assets::resolve`
path (confined storage directory, no-follow reopen, regular file, extension `css` or `js`), and
returns `Error::AssetsDisabled` or `Error::NotAnAsset` on refusal. It builds the URL with
`laravel::url::route(assets, [("file", file.trim_start_matches(['/', '\\']))])`, so it needs an
application context, panics outside one as `url::route` does, and keeps the framework's `%2E%2E`
escaping for dot segments. PHP checks existence only (D21). Blade's `minify()` wraps it.

### 3.9 Configuration

`MinifyConfig` derives `Section`; the provider's `config` hook calls `config.discover`. Keys and
defaults are PHP's. Environment names are PHP's where PHP has one.

| Field | Environment | Default |
| --- | --- | --- |
| `enabled` | `MINIFY_ENABLED` | `true` |
| `assets_enabled` | `MINIFY_ASSETS_ENABLED` | `true` |
| `assets_route` | `MINIFY_ASSETS_ROUTE` | `_minify` |
| `assets_storage` | `MINIFY_ASSETS_STORAGE` | `resources` |
| `css_insert_semicolon` | `MINIFY_CSS_SEMICOLON` | `false` |
| `js_insert_semicolon` | `MINIFY_JS_SEMICOLON` | `false` |
| `remove_comments` | `MINIFY_REMOVE_COMMENTS` | `true` |
| `obfuscate` | `MINIFY_OBFUSCATE` | `false` in the port, `true` in PHP (D20); `true` is refused at startup |
| `skip_ld_json` | `MINIFY_SKIP_LD_JSON` | `true` |
| `ignore` | `MINIFY_IGNORE`, comma-separated (addition) | `[]` |
| `enable_directive_replacement` | `MINIFY_ENABLE_DIRECTIVE_REPLACEMENT` (addition) | `false` |
| `directives` | | `[("@", "x-on:")]` |
| `keep_directives` | | `["@vite"]` |
| `max_response_bytes` | `MINIFY_MAX_RESPONSE_BYTES` | 1 MiB (addition) |
| `max_asset_bytes` | `MINIFY_MAX_ASSET_BYTES` | 2 MiB (addition) |

### 3.10 Obfuscation: not ported

`JsObfuscator` isn't this package's code: its header names another repository, which has no
licence file, so there is no grant to translate it under MIT. The port ships no packer. PHP's
default `obfuscate = true` would otherwise minify nothing visibly different, so the key stays,
defaults to `false`, and the provider's `boot` returns an error that names the setting when an
application sets it to `true`. The same check runs in the middleware and the asset handler, which
can be registered without the provider. There is no silent fallback: an application that asks for
obfuscation gets an error, never plain minified scripts.

## 4. Deliberate differences

Each is a `diverged` row in `parity.toml` and a line in the README's "Differences from PHP".

| Id | PHP (verified, section 2) | Port |
| --- | --- | --- |
| D1 | Parses and serializes with libxml2 (2.3) | Copies every byte it doesn't minify; byte parity only for documents that round-trip through that DOM unchanged |
| D2 | Collapses whitespace in `pre`, `textarea`, `xmp`, `plaintext`, `listing` | Their text is copied byte for byte |
| D3 | Comment removal glues inline parts: `Helloworld`, and turns text into markup or an entity: `<<!-- c -->b>` becomes a `b` element and `&am<!-- c -->p;` the entity `&amp;` | A removed comment is transparent: it never costs a space between inline parts and never makes text into markup. A text `<` or `&` it separated from the text after it is written as an entity; a reference a browser reads without `;` stays, with an empty comment that keeps the text after it apart |
| D4 | Collapses whitespace inside skipped LD+JSON scripts (Laravel 11+ order) | LD+JSON scripts are never touched, matched ASCII case-insensitively |
| D5 | Rewrites literals in already-minified scripts and styles: `'a  b'` becomes `'a b'` | Whitespace collapses outside literals only |
| D6 | Restores an ignored script only when an ignored style exists | `ignore--minify` scripts are kept byte for byte |
| D7 | JS whitespace: `1--1`, `b++c`, `x!y`, `x'strict'`, `x++y`, `x/re/`, `return{…}`, `x++(y)`, `1.toString()`; joins two statements (`super(x)this.y=1`), in its HTML stage too (`let a=1 let b=2`); drops the empty statement a construct needs (`if(a)}`) | A line break stays where automatic semicolon insertion needs it, in the JavaScript stage and in the HTML stage's pass over a script; the `}` of an object literal or of a function expression ends a statement there; `+` and `-` signs stay apart, a `/` stays apart from what would open a comment, a dot after a number keeps its space, and the empty statement a construct needs stays |
| D8 | Rewrites JS literals: template text, `/;}/` becomes `/}/`, `"a;}"` becomes `"a}"`, newlines inside templates with `insert_semicolon`; writes a quoted number key as a number (`{'01':42}` becomes `{01:42}`) | Template text, strings and regex literals are opaque; only `${…}` interiors are minified; a quoted number keeps its quotes unless it spells its value |
| D9 | Comment removal joins tokens: `x++y`, `bc` | Never joins two tokens |
| D10 | CSS: destroys `'a\'b'`; `url(x(y).png)`; `@charset UTF-8`; unquoted `grid-template-areas`; rewrites strings and comments (`" .5 0 #abc"`); `--origin:0`; `#fedcc`; `transform-origin:0 0` becomes `0`; `section #aabbcc` becomes `section #abc`; `font-family:'serif'` becomes `font-family:serif` | Strings and comments are opaque to the later rules, custom property values are left as they are, `url()` is unquoted only when the result is a valid URL token, quotes stay after `@charset`, in `grid-template-areas` and around a keyword, hex runs over eight digits are left as they are, a colour is shortened in the value of a declaration only, and zeros merge only in properties whose zeros are one, four of them only where four values mean the same as one |
| D11 | Collapses whitespace runs in attribute values | Attribute values are never changed |
| D12 | Minifies partial responses and responses with validators, digests or CSP hashes, a `205`, a `Last-Modified` and a policy that hashes scripts in a `<meta>` element, and any `Response` whatever its `Content-Type` | Skips them, and downloads and every type but `text/html` (3.6) |
| D13 | Reserved: revision 1 listed the `ignore` patterns here; the port now applies PHP's own contract (3.6) | |
| D14 | The HTML stage stops at the PCRE backtrack limit, at a content-dependent size | `max_response_bytes` and `max_asset_bytes`; above them the response or file is sent as it is, and a body is read frame by frame and never past the limit, whatever its size hint says |
| D15 | Directive replacement: splits on the lowercase `<body` substring; throws `Undefined array key 1` on an uppercase `<BODY>`; drops the real body when a script string holds `<body` | The first real `<body` start tag, ASCII case-insensitive; nothing is thrown or dropped |
| D16 | `vendor:publish` copies `config/minify.php` | A typed section with defaults, changed in code or through the environment |
| D17 | Removes whitespace between inline parts: `</a>\n<a>` becomes `</a><a>`, `<a> x </a>` becomes `<a>x</a>`, `<a href="foo"> x</a>` loses its space | The safe policy keeps one space there (3.4); `Policy::Php` gives PHP's bytes |
| D18 | Inline styles always get the semicolon inserter: `a:hover,;a:focus{…}`, `color:red;;` | Inline styles honour `insert_semicolon.css`, as served files do in PHP |
| D19 | Minifies and packs every script type: JSON data blocks, modules, import maps, templates | Only scripts with a JavaScript MIME type or no type are minified; any other is left as it is, whitespace-only content included |
| D20 | `obfuscate` defaults to `true` and packs every inline script and served script with `JsObfuscator` | Not ported (3.10): default `false`, `true` is refused at startup |
| D21 | Platform: Composer discovery; `minify.assets` route name; bare `/_minify` is a 500; `minify()` checks existence only; an unreadable file is a 500; `@` and `+` stay literal in generated URLs; a dot segment stays `..` in a URL | Explicit provider; URLs from the handler; bare prefix is a 404; `minify()` checks that the route would serve the file; a file that can't be opened is a 404; URLs use the framework's escaping, which writes a dot segment as `%2E%2E` |
| D22 | Whitespace around kept comments depends on what precedes them; conditional comments lose their inner runs | Safe policy: comments are invisible tokens decided by their neighbours and left as they are; PHP policy: PHP's rules |
| D23 | The view data `ignore_minify => true` makes every middleware skip the response | A `SkipMinify` response extension does. Laravel for Rust gives a package no way to read a response's view data: `RenderedView` isn't re-exported, and `laravel-rust-http` can't be a dependency because its library is named `laravel`. The marker is present or absent, where PHP's flag is a strict boolean |
| D24 | Ends a comment at `-->` only: from `<!-- a --!>` its expression runs on to the next `-->` and takes the text between with the comment | A comment ends where a browser ends it, at `-->` or at `--!>`, under both policies |

Not differences: the order dependence of the three middleware (kept), the asset route's status
codes and headers, the helper's URL shape, `insert_semicolon` for served files.

## 5. Parity approach

### 5.1 Oracle

PHP is the oracle. `conformance/php` is a Composer project pinned by `composer.lock` with
`laravel/framework` v13.45.0 and `orchestra/testbench`, so routes, views and middleware run for
real. Cases are inputs in `conformance/cases/*.json`; the generator writes
`conformance/fixtures/*.json` and a `manifest.json` (generator, PHP version, packages, seed).
Inputs and outputs that aren't valid UTF-8 are base64. The generator resets the package's static
`isEnable` and `ignore` caches through reflection before every case, so cases that change those
settings don't leak into each other.

### 5.2 Fixtures

| Fixture | Case | PHP side | Port asserts |
| --- | --- | --- | --- |
| `css.json` | `id`, `css`, `insert_semicolon` | `CSS::replace` | byte equality, except guard cases (D10) |
| `javascript.json` | `id`, `js`, `insert_semicolon` | `Javascript::replace` | byte equality, except guard cases (D7 to D9) |
| `html.json` | `id`, `html`, `remove_comments` | `MinifyHtml::replace`, through a subclass | byte equality in PHP mode, except guard cases (D2, D3, D5, D11) |
| `document.json` | `id`, `html`, `config`, `stages`, `dom_stable` | the middleware, in the given order and subset | byte equality in PHP mode when `dom_stable` is true and no guard applies; otherwise the port's output from section 4; and the safe policy's output for cases that exercise D17 |
| `http.json` | `id`, `method`, `uri`, `config`, files | a Laravel app with views, routes, the middleware and the asset route | status, `content-type`, `x-content-type-options`, body |
| `helper.json` | `id`, `file`, `config`, files | `minify($file)` | the URL, or the exception message |

`dom_stable` is metadata, not a sufficient condition for parity: a case is asserted byte for byte
only when its document is stable and no guard applies, and cases cover common document shapes on
both sides of the flag. Each guard has two fixtures, PHP's output and the port's expected output;
the Rust test asserts the latter with the case id in the failure message.

### 5.3 Differential corpus

`conformance/cases/random-*.json` holds inputs from a seeded generator (a grammar of tags with
and without `/` in their attributes, text, comments, whitespace runs of every kind, doctypes;
CSS fragments; JS fragments), committed like any case. PHP's outputs are fixtures like any
other. The corpus is regenerated with a new seed during development (not committed) until the
port shows zero differences outside the guards.

Linear work is asserted by `crates/oxblade-minify/tests/budgets.rs`, not by a step counter: every
scanner runs over 64 KiB of every shape that ever made a scan start over (strings in a row, colons
with no brace, unterminated strings and comments, a long token, many scripts, a `<` with no `>`),
and the run has to stay far below what a scan that starts over at every byte needs. For those
shapes eight times the input may take at most twenty-four times the time. The same file bounds the
output: over every fixture no stage grows its input past four times its size.

## 6. Security and budgets

`security_sensitive = true`: the asset route opens a file named by the request, and the minifiers
parse every HTML response. `design/threat-model.md` is written before the first feature. The
trust assumptions: the application's configuration and its asset tree are trusted; the request
path, the response body and the asset contents are not.

Budgets:

- Input: `max_response_bytes` (1 MiB) and `max_asset_bytes` (2 MiB), checked before a body is
  consumed or a file read past the limit.
- Output: minification never grows its input by more than a constant, measured per stage and
  asserted in tests (`background-position:0` to `0 0`, the semicolon inserter, directive
  replacement, which is bounded by `directives.len()` applications over the body). A page whose
  directive replacement would grow it past four times its size goes as it is from every stage.
- Memory: per request at most the body (input limit) and one output buffer per stage; files are
  read from one handle and streamed above the limit.
- Time: every scanner is one pass; nesting (template literals, `pre`) has a depth cap of 64,
  after which the rest of the element is left as it is.

Fuzz targets in the separate `fuzz` workspace (`fuzz/README.md`), with seed corpora committed and
written from the conformance cases: `html`, `css`, `javascript`, `document` (the pipeline, with the
settings an input's first byte picks), `middleware_frame` (`response::eligible` on a status and on
headers) and `asset_path` (`assets::serve` on a request path, over a directory tree with a file
outside the storage directory and symlinks that leave it, loop and dangle). Properties: no panic,
output at most the budget, and the asset path serves nothing but a `.css` or `.js` file inside the
storage directory.

## 7. Build order

Each step is a pull request with its tests.

1. Threat model; the oracle: Composer project, cases, generator, fixtures from the pinned image.
2. `css` and `javascript`, with their fixtures and the differential corpus.
3. `html` and `document`, both whitespace policies, with their fixtures.
4. `laravel`: configuration, middleware, provider, asset route, helper; `http.json` and
   `helper.json`; the refusal of `obfuscate`.
5. Blade function (opt-in feature), fuzz targets and corpora, docs, README.
6. Release.

## 8. Open questions

None open. The four questions of revision 1 are answered in section 9.

## 9. Review log

Codex `gpt-6.2-sol`, reasoning effort xhigh, read-only, on revision 1 (commit `0d28c4c`):
"ready after the blocking changes". Folded in:

1. PHP's actual stages: the inline CSS flag bug (now D18), directive replacement once per response,
   authoritative skips, static caches (2.1, 2.2, 3.5, 3.6).
2. The HTML collapse belongs to the HTML stage and only to elements an earlier stage processed
   (3.5); single stages, pairs and both orders are tested; non-JS script types (D19).
3. The whitespace rules: the `/` rule, kept comments, `\r`, `&nbsp;` chains (2.6); the safe
   whitespace policy (D17); subtree opt-out; RCDATA, raw text and `plaintext` to the end (3.4).
4. Body handling: which bodies are consumed, read errors, preserved parts, validators, digests,
   CSP hashes, encodings, trailers (3.6, D12).
5. Asset open, validation and fallback as one confined operation (3.7).
6. Budgets, the committed differential corpus, step-count tests (now the timing test of 5.3,
   item 17), threat model first (5.3, 6).
7. Obfuscation: not ported, for licence provenance (3.10, D20).
8. The crate name as a recorded exception (0001).
9. Corrections: ignore patterns (2.1, 3.6), `pathinfo` on `.css`, GET and HEAD, the bare
   prefix, decode once, the helper, `url::route`'s precondition, the examples of D1, D7, D8, D10
   and D14, the two new environment knobs (3.9), `blade` opt-in.
10. Matrix: new rows and core flags (parity.toml).

Revision 3, written while the plan was built:

11. `RenderedView` can't be named outside the framework's own crates (3.6, D23). The gap is a draft
    for the orchestrator, `rust-framework-view-rendered-view-export.md`; the opt-out is the
    `SkipMinify` response extension until the framework exports the type.
12. Directive replacement: PHP throws on an uppercase `<BODY>` and drops the real body after a
    `<body` inside a script string (2.2, D15). Two fixtures show it.
13. Downloads: a response with `Content-Disposition` is skipped, as PHP skips a
    `BinaryFileResponse`; so is anything but `text/html` (3.6, D12).
14. The asset route: a file that can't be opened answers 404 (3.7, D21).
15. Features: `laravel` by default, `blade` opt-in, on oxblade 0.5 and oxblade-laravel 0.5 (3.2).
16. Fixtures: 1008. `css-leading-slash` asserts the status only: PHP answers 404 there as well.
17. The timing test of 5.3 found six scans that started over and one read past the end of a
    stylesheet that ends in a digit run, none of them reachable from the fixtures: the CSS pass
    that walks back over strings, the whitespace pass at every colon, every pass at a string or a
    comment that never closes, the empty-rule pass at every byte, the lookup of a script's edit
    per script, and the tokenizer at a `<` with no `>` after it. All are linear now, and the
    shapes are in the test.
18. The safe policy also trims a block's text at its edges (3.4), as PHP does and as a browser
    shows it: `<p>\n text\n</p>` becomes `<p>text</p>`.
19. The output budget (6) is one rule: a page whose directive replacement would grow it past four
    times its size goes as it is from every stage.
20. An empty `minify.assets_route` stops the application instead of registering a route of slashes.
21. The asset route's work on a file and the skip rule's status and header checks moved out of the
    Laravel adapter (`assets::serve`, `response::eligible`), so both run without the framework:
    in the fuzz targets `asset_path` and `middleware_frame` (6).
