# 4. The default whitespace policy keeps a space between inline content

Date: 2026-12-05. Status: accepted.

## Context

PHP removes every whitespace run that contains a newline or has two or more characters between
two tags, and the whitespace at the inner edges of every element. For inline elements that changes
the page: two links written on separate lines end up glued, and `<a> Home </a>` between two words
loses its spaces. A regular expression can't know which elements are inline; the port's tokenizer
can, under the default stylesheet.

## Decision

The HTML stage has two whitespace policies:

- **Safe** (the default): a run is removed only where whitespace is insignificant under the
  default stylesheet's block and inline model (between block-level elements, at the inner edges of
  block-level and inline-block containers, after a `<br>`), and collapses to one space everywhere
  else. Elements the tokenizer doesn't know are treated as inline, as browsers treat unknown
  elements.
- **PHP**: PHP's own rules, including its handling of start tags with a `/`. Selected with
  `html::Options { policy: Policy::Php, .. }`.

## Consequences

- Output differs from PHP wherever PHP removes whitespace next to inline content. That is
  difference D17 of `design/PLAN.md`, tested on both policies.
- PHP's rules stay available and are tested against PHP's output, so the claim "PHP's rules, where
  PHP is right" remains checkable.
- The Laravel middleware always uses the safe policy.
