# Conformance

PHP is the oracle. The pinned PHP project in `php/` runs every case in `cases/` through
fahlisaputra/laravel-minify v1.2.5 and writes the results to `fixtures/`. The Rust tests compare the
package's output with those fixtures and name the case in every failure message.

```text
conformance/
├── cases/       inputs, exported from php/cases/*.php: one case with a stable id each
├── php/         the Composer project that pins fahlisaputra/laravel-minify v1.2.5 and Laravel 13.45
│   ├── cases/   the case definitions, written in PHP so multi-line input stays readable
│   ├── export.php  writes ../cases/<group>.json
│   ├── generate.php runs the cases and writes ../fixtures
│   └── src/     boots a Laravel application per case (Boot), the canned routes, the runners
├── fixtures/    PHP's output, generated and committed, with provenance
└── generate.sh  the regeneration command named in parity.toml
```

## Groups

| Group | What PHP does | What a case fixes |
| --- | --- | --- |
| `css` | `CSS::replace($css, $insert_semicolon)` | `css`, `insert_semicolon` |
| `javascript` | `Javascript::replace($js, $insert_semicolon)` | `js`, `insert_semicolon` |
| `html` | `MinifyHtml::replace`, the ten expressions on markup without a script or style stage | `html`, `remove_comments` |
| `document` | the middleware over a whole response, in the given registration order | `html`, `config`, `stages` |
| `http` | the middleware and the asset route inside a Laravel application | `kind`, `middleware`, `uri`, `config`, `headers`, `status`, `view_data` |
| `assets` | the asset route over a directory tree | `tree`, `uri`, `config`, `runtime_config`, `method` |
| `helper` | `minify($file)` | `tree`, `file`, `config` |
| `random-css` | 150 seeded stylesheets through `CSS::replace($css, $insert_semicolon)` | `css`, `insert_semicolon` |
| `random-javascript` | 150 seeded scripts through `Javascript::replace($js, $insert_semicolon)` | `js`, `insert_semicolon` |
| `random-html` | 150 seeded documents through `MinifyHtml::replace` | `html`, `remove_comments` |

## Assertions

A case's `assert` says what the port must produce:

- `php` (the default): the same bytes as PHP.
- `rust`: the bytes in `rust`, which the case gives. These are the guard cases: `guard` names the
  deliberate difference of `design/PLAN.md` section 4, and PHP's output sits next to the port's as
  the evidence.
- `untouched`: the body is left alone, so the port returns the input. (`http` cases record `changed`,
  whether the middleware changed PHP's body, next to the body.)
- `status`: status and headers only (error pages differ between frameworks).
- `changed`: the middleware changed the body (redirects, whose body is the framework's).
- `unsupported`: the port refuses the case (`obfuscate = true`).

`policy` selects the port's whitespace policy for a document case: `php` for PHP's own rules, which
is what the parity assertions run under, or `safe` for the port's default. `dom_stable` on a
document case records whether the input round-trips through PHP's `DOMDocument` unchanged; only
such documents can match PHP byte for byte.

`seed` seeds PHP's random generator for the obfuscation cases, so their output is reproducible.

## Fixture count

`[fixtures] count` in `parity.toml` is the number of cases across the ten fixture files, equal to
`case_count` in `fixtures/manifest.json`.

## The random corpora

The three `random-*` groups are a differential test: `php/cases/_random.php` gives a seeded sequence
that every PHP version reproduces, and each corpus is built from the pieces the PHP expressions act
on, so cases combine them in ways the hand-written cases don't. A port may differ from PHP on a
random case only when `fixtures/random-differences.json` lists it, with the port's output, the
guard it comes under and the reason. That file is the one hand-maintained file in `fixtures/`:
the generator never writes it, and only its `guard` and `why` fields are written by hand.

`random-html` has none of what the port protects (no `pre`, no whitespace in an attribute value, no
removable comment between inline parts), so under PHP's whitespace policy nothing in it may be listed:
every case has to give PHP's bytes.

## Regenerate and check

```sh
scripts/kit parity regenerate
scripts/kit parity check
```

Never edit a fixture by hand, apart from the `guard` and `why` fields of `random-differences.json`,
and never edit `cases/*.json` by hand: change `php/cases/*.php` and regenerate. Every case gets a
fresh application directory under `php/.work` (ignored by Git), which the generator removes when it
ends. No case contacts the network.
