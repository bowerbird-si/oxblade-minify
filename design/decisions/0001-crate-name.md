# 1. The crate is named oxblade-minify

Date: 2026-12-05. Status: accepted.

## Context

The package standards name Rust crates `laravel-rust-<thing>` (`STANDARDS.md` section 1). This
package is a port of `fahlisaputra/laravel-minify`, so the rule gives `laravel-rust-minify`. It is
one of the Blade ecosystem packages that followed the oxblade 0.1 release, for which the
maintainers approved the `oxblade-<thing>` names and confirmed `oxblade-minify` before the work
started. The generator of the kit only produces the prefixed name for a Laravel package, so this
repository was generated with `--no-laravel` and `laravel = true` was set in `kit.toml` by hand.

## Decision

Keep `oxblade-minify`. This is a recorded exception to the naming rule, not a new rule: the
standards still prescribe `laravel-rust-<thing>` until they say otherwise.

## Consequences

- The README, the crate description and the docs index say "Community package, not affiliated
  with Laravel.", as every Laravel package does.
- The docs site's slug is `oxblade-minify`.
- A later change of the standards that covers Blade ecosystem ports makes this decision moot.
