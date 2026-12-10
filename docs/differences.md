# Differences from PHP

Where oxblade-minify intentionally differs from `fahlisaputra/laravel-minify`, why, and what to adjust.

Each difference has a test, a `diverged` row in [`parity.toml`](https://github.com/bowerbird-si/oxblade-minify/blob/main/parity.toml), and an entry from D1 to D24 in `design/PLAN.md`.

PHP is the oracle: the tests compare the port with fixtures that the PHP package itself generates in a pinned environment. The port matches PHP byte for byte wherever PHP's output is right. It differs on purpose where PHP damages a page, and where Laravel for Rust can't match Composer.

Most differences need nothing from you: the page comes out intact where PHP's came out broken. The ones that change what you write are marked **action needed**.

## The page is copied, not parsed and written again

`guard.dom-round-trip` (D1). PHP loads every page into libxml2 and writes it back. That rewrites `é` as `&eacute;`, lowercases `viewBox`, drops attributes such as `@click`, removes the slash of `<br/>` and moves stray text from `<head>` into a new paragraph. The port copies every byte it doesn't minify.

If a page relied on one of those rewrites, make it explicitly: write `&eacute;` or `<br>` yourself. A view written for a JavaScript framework keeps its `@click` and `:href` attributes now.

## Whitespace

- `guard.pre-textarea` (D2): PHP collapses whitespace inside `pre`, `textarea`, `xmp`, `listing` and `plaintext`, where it is content. The port copies it.
- `guard.attribute-values` (D11): PHP collapses whitespace runs inside attribute values. The port never changes one.
- `guard.comment-glue` (D3): PHP removes the whitespace around a comment with the comment, so `Hello <!-- note --> world` becomes `Helloworld`, and turns text into markup: `<<!-- c -->b>` becomes a `b` element and `&<!-- c -->amp;` the entity `&amp;`. The port decides that whitespace by what is on either side of the comment, and writes a text `<` or `&` that a removed comment separated from the text after it as `&lt;` or `&amp;`, which shows the same. A reference a browser reads without `;`, such as `&copy`, stays, and an empty comment keeps the text after it from completing a longer one: `&copy<!-- c -->cat` becomes `&copy<!---->cat`.
- `guard.comment-end` (D24): PHP ends a comment at `-->` only. From a comment that ends at `--!>` its expression runs on to the next `-->` and takes the text between with the comment. The port ends a comment as a browser does.
- `guard.kept-comments` (D22): PHP's whitespace around a kept comment depends on what precedes it, and a conditional comment loses its inner runs. The port leaves a kept comment as it is.

**Action needed.** `guard.inline-whitespace` (D17): PHP removes whitespace between inline elements and at their inner edges. Two links written on separate lines end up glued, and `<a> Home </a>` between two words loses its spaces. The port keeps one space wherever inline content is separated. If a stylesheet relied on the glued result, put the elements on one line in the template, or wrap them in a flex container. For PHP's bytes from a direct call, use `html::Options { policy: Policy::Php, .. }`. A page with a vertical tab, which isn't whitespace to a browser, keeps its markup under the default policy, as does the text of a `title`, `iframe`, `noembed` and `noframes` element.

## Scripts and stylesheets

Each of these is a place where PHP's minified code did something else than the original:

- `guard.js-whitespace` (D7): PHP's JavaScript pass joins tokens. `1 - -1` becomes `1--1`, `return\n{…}` becomes `return{…}`, `x\n'strict'` becomes `x'strict'`, two statements become one (`super(x)this.y=1`), the empty statement a construct needs goes (`if (a);` becomes `if (a)`), and a line break that automatic semicolon insertion needs goes. The port keeps signs apart, a `/` apart from what would open a comment, the empty statement a construct needs, and every line break the grammar needs, in both stages: `let a = 1\nlet b = 2` keeps its line break where PHP wrote `let a=1 let b=2`, and so does the line break after the `}` of an object literal or of a function expression: `x = {a: 1}\nlet y = 2` stays two statements.
- `guard.js-literals` (D8): PHP rewrites template text, strings and regular expressions: `/;}/` becomes `/}/` and `"a;}"` becomes `"a}"`. It also writes a quoted number key as a number: `{'01':42}` becomes `{01:42}`. The port treats literals as opaque, minifies only the code inside `${…}`, and unquotes a quoted number only when it spells its value.
- `guard.js-comment-glue` (D9): PHP removes a block comment with the whitespace around it, so `x + /* note */ + y` becomes `x++y`. The port never joins two tokens.
- `guard.css-strings` (D10): PHP's CSS pass rewrites strings, comments and custom property values, breaks on `'a\'b'`, writes `url(x(y).png)`, drops the quotes from `@charset`, `grid-template-areas` and `'serif'` (a generic family), drops the second zero of `transform-origin:0 0`, and shortens `#aabbcc` in a selector. The port leaves strings, comments and custom property values as they are, unquotes `url()` only when the result is a valid URL token, keeps the quotes of a keyword such as the animation name `'reverse'`, merges zeros only where the shorter value means the same (so `transform-origin:0 0` stays, and the invalid `border-spacing:0 0 0 0` stays invalid), and shortens a colour only in the value of a declaration.
- `guard.inline-literals` (D5): PHP's HTML expressions run again over the scripts and styles it already minified, inside literals: `'a  b'` becomes `'a b'`. The port collapses whitespace outside literals only.
- `guard.ignored-script` (D6): PHP restores a script marked `ignore--minify` only when the page also has an ignored style. The port keeps it byte for byte.
- `guard.ld-json` (D4): PHP collapses whitespace inside an `application/ld+json` script that `skip_ld_json` told it to leave. The port never touches such a script.
- `guard.script-types` (D19): PHP minifies and packs every script element, JSON data blocks, modules and import maps included. The port minifies only a script with a JavaScript MIME type or no type, and leaves any other as it is, whitespace-only content included.

**Action needed.** `guard.inline-css-semicolon` (D18): PHP always inserts semicolons into inline `<style>` elements, whatever `insert_semicolon.css` says, and turns `a:hover,\na:focus {…}` into `a:hover,;a:focus{…}`. The port follows the setting, as PHP does for served files. If you relied on the inserter for inline styles, set `MINIFY_CSS_SEMICOLON=true`.

## Directives are replaced in the whole body

`guard.directive-truncation` (D15). With `enable_directive_replacement` on, PHP splits the page on the lowercase text `<body`. An uppercase `<BODY>` makes it throw `Undefined array key 1`, and a `<body>` inside a script string makes it drop the real body. The port replaces directives from the first `<body>` start tag on, in any letter case, and drops nothing.

## Some responses are left alone

- `guard.integrity-headers` (D12): PHP goes by the response's class. It skips a JSON, file or streamed response and minifies every other response, whatever it carries: a `206` with a `Content-Range`, an `ETag`, a `Last-Modified`, a digest, a `205`, a `Content-Security-Policy` that hashes its scripts, a policy that hashes them in a `<meta>` element, a `Content-Disposition`, or a content type that isn't exactly `text/html`. The port goes by what the response says and sends all of those as they are: minified bytes would no longer match what a validator or a hash was computed over. [Responses](responses.md#what-is-left-alone) lists the rules.
- `guard.size-limits` (D14): PHP's HTML stage gives up at the PCRE backtrack limit, somewhere between 0.7 MB and 1.4 MB depending on the content, and sends the page without it. The port minifies a body of at most `minify.max_response_bytes` (1 MiB) and a file of at most `minify.max_asset_bytes` (2 MiB), and sends anything larger as it is. A body is read frame by frame and never past the limit, whatever its size hint says; a body with trailers goes back as it was. Raise the limits in [Configuration](configuration.md#limits) for bigger pages.

**Action needed.** `middleware.skip.view-data` (D23): PHP skips a response whose view data has `ignore_minify => true`. Laravel for Rust gives a package no way to read a response's view data, so the opt-out is a `SkipMinify` response extension that the handler adds. [Leave one response as it is](cookbook.md#leave-one-response-as-it-is) has the code.

## Laravel for Rust has no Composer

- **Action needed.** `provider.install` (D21): Composer registers PHP's provider and helper. Add `MinifyServiceProvider` to the application's providers, and the middleware to a group or to routes, as [Getting started](getting-started.md) shows.
- `provider.publish` (D16): there is no `vendor:publish`. The configuration is the typed `MinifyConfig` section, changed in code or through the environment; [Configuration](configuration.md) maps each PHP key.
- `route.bare-prefix` (D21): Laravel 13 answers 500 on `/_minify` without a file. The port registers no route there and answers 404.
- `route.read-error` (D21): PHP answers 500 for a file it can't read. The port answers 404 for a file it can't open and 500 for one that fails while it is read, and neither names the path.
- `helper.eligibility` (D21): PHP's `minify()` builds a URL for anything that exists under the storage directory: a directory, a text file, a path that leaves it. Its route then answers 404. The port's `minify()` refuses what its route would refuse, with `MinifyError::NotAnAsset`.

## JavaScript obfuscation isn't ported

**Action needed.** `middleware.obfuscate`, `javascript.obfuscate`, `config.obfuscate`, `obfuscator.obfuscate`, `obfuscator.set-expiration`, `obfuscator.add-domain-name` (D20). PHP's `obfuscate` is on by default and wraps every inline and served script in a decoder and an `eval`. The obfuscator's code comes from a repository that has no licence file, so the port ships no packer.

`minify.obfuscate` defaults to `false`. Setting it to `true` stops the application at startup instead of being ignored. Leave it off: minified scripts are smaller, and they work under a content security policy that forbids `eval`. If you need obfuscation, run a dedicated tool in your build step.
