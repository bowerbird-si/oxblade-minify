# 3. Hand-written linear-time scanners

Date: 2026-12-05. Status: accepted.

## Context

The PHP minifiers are chains of regular expressions with lookarounds, backreferences and possessive
quantifiers. Release 1.2.5 of the PHP package is a security release that rewrote three of them to
stop a denial of service through backtracking. This middleware runs over every response.

## Decision

Each PHP expression becomes one hand-written pass with the same leftmost-first alternative order
and the same consumption of prior matches. No regex engine is used: `regex` can't express the
lookarounds, `fancy-regex` and PCRE2 backtrack, and PCRE2 is a C dependency. A small lexer decides
where a rule applies in JavaScript and CSS (strings, templates, regex literals, comments); where
syntax is ambiguous, the input is left as it is.

## Consequences

- Every scanner makes one pass and its work is proportional to the input. A step counter, enabled
  in tests, asserts that.
- Correctness is shown by a committed differential corpus that PHP itself answers, not by reading
  the regular expressions.
- The port reproduces PHP's leftmost-first behaviour only where PHP's result is correct; where PHP
  is wrong the port differs by design (the guards in `design/PLAN.md`).
