# 6. Input limits and output budgets

Date: 2026-12-05. Status: accepted.

## Context

The middleware runs over every response. PHP's HTML stage silently stops at the PCRE backtrack
limit, somewhere between 0.7 MB and 1.4 MB depending on the content, and then sends the page with
that stage skipped. The port's scanners are linear, but a linear pass over an unbounded body is
still unbounded work, and obfuscation (now dropped) would have multiplied its input.

## Decision

- A response is minified only when its body's size is known exactly and is at most
  `max_response_bytes` (default 1 MiB). A larger or streamed body is sent as it is.
- An asset is minified only when its size is at most `max_asset_bytes` (default 2 MiB). A larger
  file is streamed unchanged from the handle that was validated.
- A stage never grows its output past four times its input; past that it returns the input.
- Template-literal nesting has a depth cap of 64; preformatted HTML elements (`pre`, `listing`)
  track nesting with fixed-size O(1) counters rather than a heap stack, keeping memory constant at
  any depth.

## Consequences

- Work and memory per request are bounded by configuration, not by what a client or a template
  produces.
- Pages and assets above the limits differ from PHP only in that PHP would have minified them (or
  silently skipped its HTML stage). This is difference D14 of `design/PLAN.md`.
- The defaults are starting points: they can be raised in a patch release, and lowered only in a
  breaking one, because they are documented defaults.
