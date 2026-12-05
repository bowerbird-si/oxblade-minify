# Plan: oxblade-minify

A Rust port of [`fahlisaputra/laravel-minify`](https://github.com/fahlisaputra/laravel-minify)
v1.2.5 (commit `5b7e810a1f51334a4343404ee387608b719fdd7a`, MIT) for Laravel for Rust 0.2.
Linear issue: GIN-4788.

Status: draft for review. Everything under "What PHP 1.2.5 does" was produced by running the
pinned PHP package locally with PHP 8.5.12, libxml2 2.9.14 and PCRE2 10.45; the committed fixtures
come from the image pinned in `parity.toml`.

## 1. Goal

- Response middleware that minifies HTML, inline CSS and inline JS, the routes and paths it skips,
  its configuration, the asset route for CSS and JS files, the `minify()` URL helper, and the
  optional JS obfuscation.
- Byte-identical to PHP's output where PHP's output is correct. Where PHP is lossy or buggy, the
  port keeps correct output and records a deliberate difference (section 4).
- Linear-time work, bounded on large responses: this code touches every response.

## 2. What PHP 1.2.5 does

Three middleware share a per-request state object: `MinifyHtml`, `MinifyCss`, `MinifyJavascript`.

1. **Skipping** (`Minifier::shouldProcessMinify`), in this order: `minify.enabled` is false; the
   response is a `JsonResponse`, `BinaryFileResponse` or `StreamedResponse`; the response's
   original view data has `ignore_minify === true`; the decoded request path matches a pattern in
   `minify.ignore` (`$request->is()`: `Str::is` over the path without its leading slash, `*` is a
   wildcard, anchored, case-sensitive); the content is empty or whitespace-only; the content
   doesn't match
   `/<html[^>]*>.*<head[^>]*>.*<\/head[^>]*>.*<body[^>]*>.*<\/body[^>]*>.*<\/html[^>]*>/is`.
2. **Directive replacement** when `enable_directive_replacement` is true: only the part after the
   first `<body`. Keep directives (`keep_directives`) are masked, the `directives` map is applied
   with plain string replacement, the masks are removed.
3. **DOM**: the HTML is parsed with `DOMDocument::loadHTML` (libxml2, an HTML 4 parser) and
   serialized again with `saveHtml()` after each middleware.
4. **Stages** on the response path (the reverse of the registration order):
   - `MinifyJavascript`: every non-empty `<script>` without `ignore--minify`; skipped for
     `type="application/ld+json"` when `skip_ld_json`; `Javascript::replace($value,
     insert_semicolon.js)`, then `Javascript::obfuscate` when `obfuscate` is true.
   - `MinifyCss`: every non-empty `<style>` without `ignore--minify`;
     `CSS::replace($value, insert_semicolon.css)`.
   - `MinifyHtml`: comments removed unless `remove_comments` is false, then ten regular
     expressions over the serialized document, with `<script>` and `<style>` contents backed up
     and restored only when the other middleware did not already run for them.
5. **Order dependence.** With the README's Laravel 11+ order (`MinifyHtml, MinifyCss,
   MinifyJavascript` appended to `web`) the response path is JS, CSS, HTML, and the HTML
   expressions also run over the already-minified script and style contents: remaining whitespace
   runs collapse to one space, including inside string literals (`'a  b'` becomes `'a b'`). With
   the README's Laravel 10 order the response path is HTML first, and script and style contents
   are restored byte for byte before the JS or CSS stage runs over them.
6. **Size.** The HTML expressions hit PHP's `pcre.backtrack_limit` at about 1.4 MB for ordinary
   markup; `preg_replace` then returns `null` and PHP sends the page with the HTML stage skipped.
   The CSS and JS expressions stay linear up to several megabytes.
7. **Asset route** `GET /{assets_route}/{file?}` with `where('file', '(.*)')`, named
   `minify.assets`, registered without middleware when `assets_enabled` is true. The controller
   rejects a NUL byte, resolves the storage directory and the file with `realpath`, serves only a
   regular file whose resolved path is inside the resolved storage directory and whose lowercase
   extension is `css` or `js`, and answers 404 otherwise. Content type `text/css; charset=UTF-8`
   or `application/javascript; charset=UTF-8`, plus `X-Content-Type-Options: nosniff`. With
   `assets_enabled` false the file is sent as it is; the route isn't registered then, so this is
   only reachable when the configuration changes after boot.
8. **Helper** `minify($file)`: throws when assets are disabled or the file doesn't exist under
   the storage directory, otherwise returns `route('minify.assets', ['file' => $file])` with
   leading slashes and backslashes removed from `$file`.
9. **Obfuscator** `JsObfuscator` (from nicxlau/hunter-php-javascript-obfuscator, as shipped in the
   PHP package): an `eval` packer. Its randomness comes from `mt_rand`, so `mt_srand($seed)`
   makes it deterministic.
10. **Provider**: merges `config/minify.php` and registers the route.

## 3. Design

### 3.1 Principles

1. **No DOM round trip.** PHP's output is libxml2's serialization of the page: `é` becomes
   `&eacute;`, `viewBox` becomes `viewbox`, `<br/>` loses its slash, `<path/>` becomes
   `<path></path>`, `<source>` swallows its siblings, text in `<head>` is wrapped in `<p>`, and
   attributes called `@click` are dropped. The port tokenizes the document and copies every byte
   it doesn't minify. **Byte parity holds for every document that round-trips through PHP's DOM
   unchanged** (`saveHtml(loadHtml($x)) === $x`); the generator records that flag for each
   document fixture.
2. **PHP's rules, implemented as hand-written linear-time scanners.** No regex engine: `regex`
   can't express the lookarounds, `fancy-regex` and PCRE2 backtrack (the 1.2.5 release is a ReDoS
   security release of these very expressions), and a C dependency doesn't belong in a middleware.
   Each PHP expression becomes one pass with the same leftmost-first alternative order. A local
   differential harness feeds random inputs to PHP and to the port and must report zero
   differences outside the guards.
3. **Guards only where PHP's output is wrong.** Each guard is one deliberate difference with a
   fixture that shows PHP's output and a test that shows the port's.
4. **Bytes in, bytes out.** PHP minifies bytes, so the engine works on `&[u8]` and treats
   whitespace as the six ASCII characters PCRE's `\s` matches. `&str` wrappers return `String`.
5. **Bounded work.** One pass per stage, one output buffer of at most the input's length (plus
   the obfuscator's constant factor), no recursion without a depth cap, and a size limit after
   which a response or asset is sent as it is.

### 3.2 Crate

One crate, `oxblade-minify`, as oxblade-icons does it. The minifiers have no dependencies; the
Laravel adapter is a Cargo feature.

| Feature | Adds | Default |
| --- | --- | --- |
| `laravel` | `laravel-rust = { version = "0.2", default-features = false }`, `http-body-util = "0.1"`: the three middleware, the service provider, the asset route handler, the `minify` URL helper, `MinifyConfig` | yes |
| `blade` | `oxblade-laravel = "0.2"`: the `minify()` function for oxblade templates, registered by the provider through `register_blade_extensions` | yes |

```text
crates/oxblade-minify/src/
  lib.rs          re-exports, Error
  css.rs          CSS::replace           (11 passes and insert_semicolon)
  javascript/     Javascript::replace    (lexer, token rewrite, insert_semicolon)
  obfuscate.rs    JsObfuscator, and PHP's generator (mt19937.rs)
  html.rs         tokenizer and the whitespace and comment rules of MinifyHtml
  document.rs     the whole-document pipeline the middleware share
  laravel/        MinifyHtml, MinifyCss, MinifyJavascript, MinifyServiceProvider,
                  MinifyConfig, the assets handler, minify(), blade.rs
fuzz/             libFuzzer targets with committed corpora
```

### 3.3 Public API (names go to the Opus pass)

| PHP | Rust |
| --- | --- |
| `CSS::replace($css, $allowInsertSemicolon)` | `oxblade_minify::css::replace(&[u8], insert_semicolon) -> Vec<u8>` |
| `Javascript::replace($js, $allowInsertSemicolon)` | `javascript::replace(&[u8], insert_semicolon) -> Vec<u8>` |
| `Javascript::obfuscate($js)` | `javascript::obfuscate(&[u8], seed: u32) -> Vec<u8>` |
| `new JsObfuscator($code, $html)` | `JsObfuscator::new(&[u8]).html(bool)` |
| `JsObfuscator::Obfuscate()` | `.seed(u32).obfuscate() -> Vec<u8>` |
| `setExpiration`, `addDomainName` | `.expiration(u64)`, `.domain(&str)` |
| `MinifyHtml`, `MinifyCss`, `MinifyJavascript` | `oxblade_minify::laravel::{MinifyHtml, MinifyCss, MinifyJavascript}` |
| `MinifyServiceProvider` | `laravel::MinifyServiceProvider` |
| `HttpConnectionHandler` | `laravel::assets(Params(file): Params<String>, Section<MinifyConfig>)` |
| `minify($file)` | `laravel::minify(file) -> Result<String>`; in Blade `{{ minify("css/app.css") }}` |
| `config('minify.*')` | `MinifyConfig`, a typed section with PHP's `MINIFY_*` variables |

The obfuscator takes a seed because its output must be reproducible in tests; the middleware
derive one per script from the clock, an atomic counter and the address of a stack value. The
seed is not a secret: the packer isn't protection, as in PHP.

### 3.4 HTML stage (`html.rs`)

Tokenizer: text, start tag (attribute values may contain `>`), end tag, comment (`<!--` to
`-->`), doctype and other `<!…>` and `<?…>` constructs, raw text (`script`, `style` until the
matching end tag), protected text (`textarea`, `pre`, `xmp`, `plaintext`, `listing` until the
matching end tag, with a depth counter for `pre`). Anything the tokenizer can't end (no `>` before
the end of the input) is copied unchanged.

Whitespace rules, derived from PHP's ten expressions and checked by the differential harness:

| Between | Whitespace | Result |
| --- | --- | --- |
| two tags, or a tag and a doctype or `<!…>` | contains a newline, or two or more characters | removed |
| an end tag and a start tag | one space or tab | kept as one space |
| any other pair of tags | one space or tab | removed |
| a start tag and text | any | removed (leading whitespace in an element) |
| text and an end tag | any | removed |
| text and a start tag, an end tag and text, inside text | any run | one space |

- `<!DOCTYPE …>` and `<!…>` behave as start tags. `img` and `input` behave as start tags on
  their left and as end tags on their right: PHP wraps them in a dummy end tag.
- Comments, when `remove_comments` is true: a comment goes with the whitespace next to it, except
  for guard D3. Conditional comments (`<!--[if …`) stay, with whitespace runs inside them
  collapsed to one space and the tag rules applied around them.
- When `remove_comments` is false, a comment is an opaque token with the tag rules around it.
- Whitespace runs inside a start tag collapse to one space, outside quoted values (D11).
- `&nbsp;&nbsp;` followed by neither whitespace nor `<` becomes `&nbsp; `, PHP's own rule, kept
  in text.
- The document is trimmed.
- The port applies the rules at token boundaries only; PHP's `(<[^\/]*?>)` spans text, so on the
  expression level `5 > 3` becomes `5 >3`.

### 3.5 Document pipeline (`document.rs`)

One tokenization finds the `script` and `style` elements with their attributes and computes their
new contents; the HTML stage runs over the same tokens.

| Stage | Content of a `script` or `style` element |
| --- | --- |
| JS | empty or `ignore--minify`: unchanged. `type` is `application/ld+json` and `skip_ld_json`: unchanged (D4). Otherwise `javascript::replace`, then `obfuscate` when enabled, then, when the HTML stage has not run yet, whitespace runs outside literals collapse to one space and the ends are trimmed |
| CSS | empty or `ignore--minify`: unchanged; otherwise `css::replace`, then the same collapse outside strings and comments when the HTML stage has not run yet |
| HTML | the rules of 3.4; `script` and `style` contents are opaque |

The collapse step reproduces what PHP's HTML expressions do to an already-minified script or
style in the README's Laravel 11+ order; the literal awareness is guard D5.

### 3.6 Middleware state machine (`laravel/`)

Each middleware has the same three steps as PHP:

1. Before `next.run(request)`: insert a shared `Arc<AtomicU8>` into the request extensions when
   it isn't there yet, keep a clone, and keep the request path. PHP keeps its state in the request
   attributes; Rust middleware no longer own the request on the way back.
2. After `next.run`: decide whether to process (below). If not, return the response as it is.
   Otherwise read the body, run the pipeline with the stage enabled, set the stage's flag, and
   return a new body.
3. The flags carry PHP's order dependence: JS and CSS collapse whitespace in their elements only
   when the HTML flag isn't set yet, and the HTML stage never touches element contents. Both
   documented registration orders give PHP's bytes.

Skip rules, in order: `enabled`; status 206 or a `Content-Range`, `Content-MD5` or `Digest`
header (D12); content type `application/json`; `Content-Disposition` (a download); body size
unknown or above `max_response_bytes` (streamed; a pending `File` response has an empty body here
and is skipped by the empty-body rule); view data with `ignore_minify == true` (the framework puts
`laravel::view::RenderedView` in the response extensions); a path matching `minify.ignore` with
`request.resembles` (D13); empty or whitespace-only body; not a full document (`<html`, `<head`,
`</head`, `<body`, `</body`, `</html` in that order, ASCII case-insensitive, attributes without
`>`, found in one scan); then directive replacement and the pipeline.

After the body changes, `Content-Length` is set to the new length when the response had it.

### 3.7 Asset route

`GET /{assets_route}/{*file}`, registered with `routing().routes(..)` (no middleware group, as in
PHP), handler `assets`. The handler:

1. NUL byte in the parameter: 404.
2. Remove leading `/` and `\`, join under `base_path/assets_storage` (without trailing `/`).
3. `canonicalize` the storage directory and the file (follows symlinks, as `realpath` does).
   Either missing, the file not under the directory (component-wise), or not a regular file: 404.
4. Extension: the part after the last `.` of the resolved file name when that `.`` isn't the first
   character (PHP's `pathinfo`), ASCII-lowercased. `css` or `js`; anything else: 404.
5. Above `max_asset_bytes`: the file is sent as it is (D14). Otherwise it is read, minified (CSS
   or JS, `insert_semicolon.*`, `obfuscate` for JS) and sent with PHP's two headers.

404 comes from `laravel::abort(404)`: no path in the message, as in PHP 1.2.1 and later.

`minify(file)` checks `assets_enabled`, trims leading slashes and backslashes, checks that
`base_path/assets_storage/file` exists and returns `laravel::url::route(assets, [("file", file)])`.

### 3.8 Configuration

`MinifyConfig` derives `Section`; the provider's `config` hook calls `config.discover`. Keys and
defaults are PHP's; environment names are PHP's.

| Field | Environment | Default |
| --- | --- | --- |
| `enabled` | `MINIFY_ENABLED` | `true` |
| `assets_enabled` | `MINIFY_ASSETS_ENABLED` | `true` |
| `assets_route` | `MINIFY_ASSETS_ROUTE` | `_minify` |
| `assets_storage` | `MINIFY_ASSETS_STORAGE` | `resources` |
| `css_insert_semicolon` | `MINIFY_CSS_SEMICOLON` | `false` |
| `js_insert_semicolon` | `MINIFY_JS_SEMICOLON` | `false` |
| `remove_comments` | `MINIFY_REMOVE_COMMENTS` | `true` |
| `obfuscate` | `MINIFY_OBFUSCATE` | `true` |
| `skip_ld_json` | `MINIFY_SKIP_LD_JSON` | `true` |
| `ignore` | `MINIFY_IGNORE`, comma-separated | `[]` |
| `enable_directive_replacement` | `MINIFY_ENABLE_DIRECTIVE_REPLACEMENT` | `false` |
| `directives` | | `[("@", "x-on:")]` |
| `keep_directives` | | `["@vite"]` |
| `max_response_bytes` | `MINIFY_MAX_RESPONSE_BYTES` | 4 MiB (addition) |
| `max_asset_bytes` | `MINIFY_MAX_ASSET_BYTES` | 8 MiB (addition) |

### 3.9 Obfuscator

Ported as it is: mask from `str_shuffle` of the 52 letters (first nine), interval `rand(1, 50)`,
base `rand(2, 8)`, the two names from `rand(0, 99)`, the two unused arguments `rand(1, 100)` and
`rand(1, 60)`, digits replaced by mask letters, joined with `mask[base]`, and the decoder preamble
with its `\x..` escapes. MT19937 with PHP's `mt_srand`, `mt_rand()` and range rule
(`(r * (max - min + 1)) >> 32`), Fisher–Yates as `str_shuffle` runs it. The `html` mode
(`cleanHtml` and `html2Js`, a `document.write` wrapper) is ported too. The `cleanJS` comment
expression gets the lexer guard D8.

## 4. Deliberate differences

Each one is a `diverged` row in `parity.toml` and a line in the README's "Differences from PHP".

| Id | PHP (verified) | Port |
| --- | --- | --- |
| D1 | Parses and re-serializes with libxml2: `é` → `&eacute;`, `viewBox` → `viewbox`, `<br/>` → `<br>`, `<path/>` → `<path></path>`, two `<source>` elements nest, stray text in `<head>` gets a `<p>`, `@click` attributes are dropped | Tokenizes and copies every byte it doesn't minify. Byte parity for documents that round-trip through PHP's DOM unchanged |
| D2 | Collapses whitespace in `<pre>`, `<textarea>`: `<pre>  a\n b</pre>` → `<pre>a b</pre>` | Their text is copied byte for byte, as is `<xmp>`, `<plaintext>` and `<listing>` |
| D3 | Comment removal takes the whitespace around it: `Hello <!-- c --> world` → `Helloworld`, `</span> <!-- c --> <span>` → `</span><span>` | One space stays when a single space would have stayed without the comment |
| D4 | In the Laravel 11+ order, the HTML expressions collapse whitespace inside skipped LD+JSON scripts | LD+JSON scripts are never touched |
| D5 | The HTML expressions run over minified scripts and styles: `'a  b'` → `'a b'`, newlines in template literals are removed, `"<div>  <span>"` → `"<div><span>"`, the same inside CSS strings | Whitespace collapses outside literals only |
| D6 | A `<script ignore--minify>` is collapsed when no `<style ignore--minify>` is on the page (`empty($ignoredCss) \|\| empty($ignoredCss)`) | Kept byte for byte |
| D7 | JS whitespace: `1 - -1` → `1--1`, `b + +c` → `b++c`, `b + ++f` → `b+++f`, `a\n(function(){})()` → `a(function(){})()`, `return\n{a:1}` → `return{a:1}`, `x\n!y` → `x!y`, `1 .toString()` → `1.toString()` | A line break stays where automatic semicolon insertion needs it, `+` and `-` signs stay apart, a dot after a number keeps its space |
| D8 | JS literals: `` `a\n  b` `` → `` `a b` ``, `` `hi ${ x } there` `` → `` `hi ${x}there` ``, `'a//b'` loses its end with `insert_semicolon`, `/* it's */`-style input misfires | Template text, strings and regex literals are opaque; only `${…}` interiors are minified |
| D9 | Comment removal glues tokens: `a = b\n/* note */c = d` → `a=bc=d` | Comment removal never joins two identifiers |
| D10 | CSS: `'a\'b'` is destroyed (`.y{content:'a\b}`), `@charset "UTF-8"` → `@charset UTF-8`, `grid-template-areas: "a"` → `a`, `content: "0.5 0px #aabbcc"` → `"​.5 0 #abc"`, `#ffeeddcc` → `#fedcc` | Strings and comments are opaque. Quotes stay after `@charset` and in `grid-template-areas` |
| D11 | Collapses whitespace runs in attribute values: `title="a  b"` → `title="a b"` | Attribute values are never changed |
| D12 | Minifies partial responses and responses with `ETag`-style body headers | Skips status 206 and responses with `Content-Range`, `Content-MD5` or `Digest` |
| D13 | `ignore` patterns are compared with the path without its leading slash, so `'/admin'` never matches; a pattern that is a valid regex is used as a regex | `request.resembles`: slashes at either end don't matter; no regex patterns |
| D14 | The HTML stage silently stops at about 1.4 MB (PCRE backtrack limit) | `max_response_bytes` and `max_asset_bytes`; above them the response or file is sent as it is |
| D15 | Directive replacement drops everything after a second `<body` in the content (`explode`) | Only the part after the first `<body` is changed, and nothing is dropped |
| D16 | `vendor:publish` copies `config/minify.php` | A typed section with defaults, changed in code or through the environment |

Not differences: the order dependence of the three middleware (kept), the obfuscator's output
(byte-identical for a seeded run), the asset route's status codes and headers, the helper's URLs.

## 5. Parity approach

PHP is the oracle. `conformance/php` is a Composer project pinned by `composer.lock` with
`laravel/framework` v13.45.0 and `orchestra/testbench`, so routes, views and middleware run for
real. Cases are inputs in `conformance/cases/*.json`; the generator writes
`conformance/fixtures/*.json` and a `manifest.json` (generator, PHP version, packages).

| Fixture | Case | PHP side | Port asserts |
| --- | --- | --- | --- |
| `css.json` | `id`, `css`, `insert_semicolon` | `CSS::replace` | byte equality, except guard cases |
| `javascript.json` | `id`, `js`, `insert_semicolon` | `Javascript::replace` | byte equality, except guard cases |
| `obfuscate.json` | `id`, `js`, `seed`, `html`, `expiration`, `domains` | `mt_srand(seed)`, then `JsObfuscator` | byte equality |
| `html.json` | `id`, `html`, `remove_comments` | `MinifyHtml::replace`, through a subclass | byte equality on the whitespace rules, except guard cases |
| `document.json` | `id`, `html`, `config`, `stages` | the middleware, in the given order | byte equality when `dom_stable` is true and no guard applies; otherwise the port's output from section 4 |
| `http.json` | `id`, `method`, `uri`, `config` | a Laravel app with views, routes and the middleware | status, `content-type`, `x-content-type-options`, body |
| `helper.json` | `id`, `file`, `config` | `minify($file)` | the URL, or the exception message |

`document.json` records `dom_stable` per case: the generator round-trips the input through
`DOMDocument`. Each guard has two fixtures, PHP's output and the port's expected output; the Rust
test asserts the latter with the case id in the failure message.

Differential harness (local, not committed): a PHP script and a Rust example feed the same random
inputs (a grammar of tags, text, comments and whitespace runs; CSS and JS fragments) to both. It
must report zero differences outside the guards before the fixtures are generated.

## 6. Security

`security_sensitive = true`: the asset route opens a file named by the request, and the minifiers
parse every HTML response. `design/threat-model.md` comes before the first feature. Fuzz targets
with committed corpora: `html_minify`, `css_minify`, `js_minify`, `obfuscate`, `asset_path`.
Properties: no panic; output at most a constant times the input; the asset path never resolves
outside the root.

## 7. Build order

Each step is a pull request with its tests.

1. The oracle: Composer project, cases, generator, fixtures from the pinned image.
2. `css`, `javascript`, `obfuscate`, with their conformance tests.
3. `html` and `document`, with the conformance tests.
4. `laravel`: configuration, middleware, provider, asset route, helper; `http.json` and `helper.json`.
5. Blade function, docs, README, threat model, fuzz targets.
6. Release.

## 8. Open questions for the review

1. Is "no DOM round trip" the right line for byte parity, or should the port also reproduce the
   common libxml2 normalisations (`/>` dropped on void elements, named entities for Latin-1 text)?
2. The two size limits and their defaults.
3. Should `laravel` and `blade` be default features?
4. Is section 4 the right set of guards: something PHP gets wrong that isn't listed, or a guard
   that goes too far?
