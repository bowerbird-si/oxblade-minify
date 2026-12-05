# 5. JavaScript obfuscation is not ported

Date: 2026-12-05. Status: accepted.

## Context

`Fahlisaputra\Minify\Helpers\JsObfuscator` wraps a script in a decoder and an `eval`. The file's
first line names another repository as its source, and that repository has no licence file. The
PHP package is MIT, but its author isn't the author of that code, so there is no grant to
translate it into this crate. The packer also breaks under a content security policy, and it
corrupts module scripts and data blocks.

## Decision

The port ships no packer. The configuration key `obfuscate` stays so that a migrated configuration
isn't rejected for an unknown key, with the default `false`. An application that sets it to `true`
gets an error at startup that names the setting; the middleware and the asset handler make the
same check, because they can be registered without the service provider.

## Consequences

- Scripts are minified, never packed. This is difference D20 of `design/PLAN.md`.
- The refusal is tested: `obfuscate = true` is an error, never a silent fallback.
- If the upstream establishes the provenance of that code, a later release can add obfuscation
  without a breaking change.
