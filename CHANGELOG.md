# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.5.0] - 2026-12-27

Requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Migration from 0.4
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
oxblade-minify = "0.4"
```

After:

```toml
[dependencies]
oxblade = "0.9"
laravel-rust = "0.7"
oxblade-minify = "0.5"
```

## [0.4.0] - 2026-12-23

Requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.3

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
oxblade-minify = "0.3"
```

After:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
oxblade-minify = "0.4"
```

## [0.3.0] - 2026-12-17

Requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.6"
laravel-rust = "0.3"
oxblade-minify = "0.2"
```

After:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
oxblade-minify = "0.3"
```


## [0.2.1] - 2026-12-12

### Fixed

- Make `minify()` and the asset route share one confined lookup while preserving existing URL spelling. Validate storage and route configuration, and refuse FIFOs and symlink replacements during open.
- Preserve `noscript` fallback bytes and keep preformatted HTML nesting in constant stack space.
- Keep literal ampersands when removing a comment cannot form a character reference.

### Added

- Exercise request path decoding and directive replacement in fuzz targets, replay body frames in middleware tests, and compare PHP fixture outputs byte for byte.

## [0.2.0] - 2026-12-11

Requires `laravel-rust` 0.3 (for the default `laravel` feature) and `oxblade` 0.6 / `oxblade-laravel` 0.6 (for the `blade` feature).

### Changed

- **Breaking:** requires `laravel-rust` 0.3 (was 0.2), `oxblade` 0.6 (was 0.5) and `oxblade-laravel` 0.6 (was 0.5). Standalone minifiers without default features still have no framework dependency.

### Migration from 0.1

Update `laravel-rust` (and `oxblade` / `oxblade-laravel` when using the `blade` feature) together with `oxblade-minify`. No changes are needed to middleware registration, configuration or templates.

Before:

```toml
[dependencies]
laravel-rust = "0.2"
oxblade-minify = "0.1"
```

After:

```toml
[dependencies]
laravel-rust = "0.3"
oxblade-minify = "0.2"
```

If you enable the `blade` feature, update `oxblade` and `oxblade-laravel` to `"0.6"` as well.

## [0.1.0] - 2026-12-09

### Added

- The CSS and JavaScript minifiers, `css::replace` and `javascript::replace`: PHP's output byte for
  byte wherever that output is right, and the script or stylesheet intact where PHP's isn't.
- The HTML stage, `html::replace`: whitespace and comments as PHP's `MinifyHtml::replace` does them,
  byte for byte under `Policy::Php`, and by what renders under the port's default `Policy::Safe`.
  `pre`, `textarea`, `xmp`, `listing` and `plaintext` content and attribute values stay as they are,
  a comment ends where a browser ends it, and a removed comment never turns text into markup.
- The document pipeline, `document::minify`: the three stages of PHP's middleware over one response,
  in every registration order, with directive replacement. `minify.obfuscate` is refused: JavaScript
  obfuscation isn't ported.
- An element marked `ignore--minify` keeps its whole content, whatever the element; PHP honours the
  attribute on `script` and `style` only.
- The Laravel adapter, behind the default `laravel` feature: the `MinifyHtml`, `MinifyCss` and
  `MinifyJavascript` middleware with PHP's skip rules, `MinifyServiceProvider`, the asset route that
  serves `.css` and `.js` files from one directory without being able to leave it, the `minify()`
  helper with `MinifyError`, the `SkipMinify` response extension and the typed `MinifyConfig` section
  with PHP's keys, environment variables and defaults, plus `MINIFY_MAX_RESPONSE_BYTES` (1 MiB) and
  `MINIFY_MAX_ASSET_BYTES` (2 MiB).
- The `blade` feature: `minify()` as a function of oxblade templates.
- Fuzz targets for the minifiers, the pipeline, the skip rule and the asset route's file logic,
  under `fuzz/`, with seed inputs written from the conformance cases.
- 1008 PHP fixtures, 450 of them seeded random corpora for the differential test of the minifiers and
  the HTML stage.
- Bounds on the work: a response is minified up to `MINIFY_MAX_RESPONSE_BYTES`, an asset up to
  `MINIFY_MAX_ASSET_BYTES`, a body is read frame by frame and never past the limit, no stage grows
  its input past four times its size, and a test that compares the time two sizes take keeps every
  scanner linear on the inputs that once made it start over.
