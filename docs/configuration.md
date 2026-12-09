# Configuration

`MinifyConfig` is the `minify` section: the keys of the PHP package, their environment variables and their defaults, and two limits the port adds.

`MinifyServiceProvider` reads the section from the environment when the application starts. A variable that is unset, or empty, takes its default. An application with no provider gets PHP's defaults when it adds the middleware by hand.

## Environment variables

| Variable | PHP key | Default | Setting |
| --- | --- | --- | --- |
| `MINIFY_ENABLED` | `enabled` | `true` | Whether responses are minified at all |
| `MINIFY_ASSETS_ENABLED` | `assets_enabled` | `true` | Whether the asset route is registered, and may minify |
| `MINIFY_ASSETS_ROUTE` | `assets_route` | `_minify` | The path prefix of the asset route |
| `MINIFY_ASSETS_STORAGE` | `assets_storage` | `resources` | The directory the asset route serves, under the application's base directory |
| `MINIFY_CSS_SEMICOLON` | `insert_semicolon.css` | `false` | Whether semicolons are inserted into stylesheets |
| `MINIFY_JS_SEMICOLON` | `insert_semicolon.js` | `false` | Whether semicolons are inserted into scripts |
| `MINIFY_REMOVE_COMMENTS` | `remove_comments` | `true` | Whether HTML comments go |
| `MINIFY_OBFUSCATE` | `obfuscate` | `false` | Must stay off: JavaScript obfuscation isn't ported |
| `MINIFY_SKIP_LD_JSON` | `skip_ld_json` | `true` | Whether `application/ld+json` scripts are left alone |
| `MINIFY_IGNORE` | `ignore` | none | Path patterns that aren't minified, comma-separated |
| `MINIFY_ENABLE_DIRECTIVE_REPLACEMENT` | `enable_directive_replacement` | `false` | Whether directives are replaced from `<body>` on |
| `MINIFY_MAX_RESPONSE_BYTES` | | `1048576` | The largest response body that is minified, in bytes |
| `MINIFY_MAX_ASSET_BYTES` | | `2097152` | The largest served file that is minified, in bytes |

Two differences from PHP's `config/minify.php`:

- `obfuscate` is `false` where PHP's default is `true`. `true` isn't ignored: it stops the application at startup with "minify.obfuscate is on: JavaScript obfuscation isn't ported, so turn it off". [JavaScript obfuscation isn't ported](differences.md#javascript-obfuscation-isnt-ported) says why.
- `insert_semicolon.css` also applies to inline `<style>` elements. PHP ignores it there and always inserts, which breaks selectors such as `a:hover,\na:focus`.

Booleans are read as the framework reads them: `true`, `1`, `on` and `yes` turn a setting on; `false`, `0`, `off` and `no` turn it off. `MINIFY_IGNORE` splits on commas and trims each pattern.

## Keys without an environment variable

These two keep PHP's defaults and are changed in code:

| Key | Default | Setting |
| --- | --- | --- |
| `directives` | `[("@", "x-on:")]` | What is replaced with what, in order, from `<body>` on |
| `keep_directives` | `["@vite"]` | The directives that stay as they are |

## Change a setting in code

The `with_config` callback runs after the providers have read the environment, so it wins:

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

`/assets/css/app.css` then serves `public/assets/css/app.css`, and `minify("css/app.css")` returns `http://localhost/assets/css/app.css`. The configuration is fixed once the application has started; every request reads it.

An empty `assets_route` isn't accepted: the application doesn't boot, with "minify.assets_route is empty". An empty environment variable counts as unset, so that can only come from code.

## Invalid values

A value a setting can't hold stops the application before it boots, and the message names the variable:

```text
the environment is invalid:
  - `MINIFY_MAX_RESPONSE_BYTES` is set to `abc`, which is invalid: invalid digit found in string
```

```text
the environment is invalid:
  - `MINIFY_ENABLED` is set to `maybe`, which is invalid: provided string was not `true` or `false`
```

## Limits

The middleware run over every response, so two settings bound the work:

- `MINIFY_MAX_RESPONSE_BYTES`: a body whose size is known exactly and is at most this is minified. A body above it, and any body without an exact size, such as a streamed one, is sent as it is. The default is 1 MiB.
- `MINIFY_MAX_ASSET_BYTES`: a served file up to this size is minified; a larger one is streamed as it is. The default is 2 MiB.

Raise them for pages or assets above the defaults. PHP's limit is different in kind: its HTML stage silently stops at the PCRE backtrack limit, between 0.7 MB and 1.4 MB depending on the content, and sends the page without it.
