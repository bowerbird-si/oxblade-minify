# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

### Added

- The CSS and JavaScript minifiers, `css::replace` and `javascript::replace`: PHP's output byte for
  byte wherever that output is right, and the script or stylesheet intact where PHP's isn't.
- The HTML stage, `html::replace`: whitespace and comments as PHP's `MinifyHtml::replace` does them,
  byte for byte under `Policy::Php`, and by what renders under the port's default `Policy::Safe`.
  `pre`, `textarea`, `xmp`, `listing` and `plaintext` content and attribute values stay as they are.
- The document pipeline, `document::minify`: the three stages of PHP's middleware over one response,
  in every registration order, with directive replacement. `minify.obfuscate` is refused: JavaScript
  obfuscation isn't ported.
- 1006 PHP fixtures, 450 of them seeded random corpora for the differential test of the minifiers and
  the HTML stage.
- The package scaffold.
