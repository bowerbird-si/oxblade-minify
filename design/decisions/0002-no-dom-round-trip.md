# 2. No DOM round trip

Date: 2026-12-05. Status: accepted.

## Context

The PHP package parses every response with `DOMDocument::loadHTML` (libxml2, an HTML 4 parser) and
serializes it again after each middleware. Its output is therefore libxml2's serialization of the
page: non-ASCII text becomes entities, attribute names are lowercased, XHTML-style slashes are
dropped, HTML 5 elements such as `<source>` nest, and attributes such as Alpine's `@click`
disappear. The regexes that do the minification run over that serialization.

## Decision

The port tokenizes the document and copies every byte it doesn't minify. It claims byte parity
with PHP only for documents that round-trip through PHP's DOM unchanged and contain none of the
constructions listed as deliberate differences in `design/PLAN.md`. The generator records the
round-trip flag for every document fixture.

## Consequences

- Pages with accented text, self-closing SVG tags or HTML 5 void elements differ from PHP's bytes
  and keep what their author wrote.
- Parity is proven per case, not claimed in general: a fixture is asserted byte for byte only when
  its document round-trips unchanged.
- The port never depends on a C library for parsing.
