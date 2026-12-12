# Fuzz targets

`cargo fuzz` runs the code that takes bytes from outside on random input, and fails on a panic, a
hang or a sanitizer report. The targets are in `fuzz_targets/`, in a workspace of their own so that
the package itself doesn't build with sanitizers:

| Target | Runs | Fails when |
| --- | --- | --- |
| `css` | `css::replace`, with and without the semicolon inserter, and `css::collapse_whitespace` | a panic, or an output past four times its input |
| `javascript` | `javascript::replace`, with and without the semicolon inserter, and `javascript::collapse_whitespace` | a panic, or an output past four times its input |
| `html` | `html::replace` under both whitespace policies, with and without comment removal | a panic, or an output past four times its input |
| `document` | `document::minify`, with the stages and the settings its first byte picks | a panic, or an output past four times its input |
| `middleware_frame` | `response::eligible` on a status and on headers | a bodyless or partial status, or a response with a validator, a digest, a range, a trailer, a transfer encoding or a download is minified, or an ordinary page isn't |
| `asset_path` | `assets::serve` on a request path, over an application directory with a stylesheet outside the storage directory, symlinks that leave it, loop and dangle, a directory named like a stylesheet, and files of other kinds | something other than a `.css` or `.js` file inside the storage directory is served, or a script's content type doesn't follow the file |
| `request_path` | `laravel::ignored` on percent-encoded paths and wildcard patterns | panic while decoding or matching |

The first four targets read up to 64 KiB; `middleware_frame` and `asset_path` read any length. `request_path` reads up to 8 KiB.

## Seeds

`fuzz/corpus/<target>/` holds the seed inputs, one file each, and is committed.
`python3 fuzz/seeds.py` writes them again from the conformance cases: the minifiers' seeds are the
cases' inputs, by case id; `document` gets each document case with three settings bytes; the other
two get frames and paths written in the script.

## Running

```sh
cargo +nightly fuzz run <target> fuzz/corpus/<target> -- -max_total_time=120
```

libFuzzer adds the inputs it finds to the corpus directory it is given. To keep the committed seeds
as they are, give it a second directory: the first is written, the second only read.

```sh
mkdir -p fuzz/findings/<target>
cargo +nightly fuzz run <target> fuzz/findings/<target> fuzz/corpus/<target> -- -max_total_time=120
```

`fuzz/findings/` isn't committed. A failing input is written to `fuzz/artifacts/<target>/`, which
isn't committed either; run the target on that file to see the failure:

```sh
cargo +nightly fuzz run <target> fuzz/artifacts/<target>/crash-…
```

libFuzzer needs `clang`. When it isn't on the path, point `CC`, `CXX` and the linker at it:

```sh
export CC=/path/to/clang CXX=/path/to/clang++
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=/path/to/clang
```

## Without libFuzzer

Built by `cargo` instead of `cargo fuzz`, a target is a program that runs its check on the files
it is given, so the committed seeds can be replayed anywhere:

```sh
cd fuzz
cargo run --release --bin asset_path -- corpus/asset_path/*
```
