# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

### Added

- The CSS and JavaScript minifiers, `css::replace` and `javascript::replace`: PHP's output byte for
  byte wherever that output is right, and the script or stylesheet intact where PHP's isn't.
- 856 PHP fixtures, 300 of them a seeded random corpus for the differential test of the minifiers.
- The package scaffold.
