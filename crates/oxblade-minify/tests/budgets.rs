//! The budgets: every minifier does work proportional to its input, on pages built to make a scan
//! start over at every byte, and no stage grows its input past four times its size.
//!
//! No time is compared with the clock. Work is compared between two sizes, eight times apart: the
//! larger input may take at most thirty-two times the time, four times what linear work needs, so a
//! busy machine slows every scan alike and fails nothing.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test code fails on invalid setup"
)]

use std::time::{Duration, Instant};

use oxblade_minify::document::{self, DirectiveReplacement, Options as DocumentOptions, Stage};
use oxblade_minify::html::{self, Options as HtmlOptions, Policy};

/// The size the smaller input starts at, and how many times larger the other one is.
const SMALL: usize = 4 * 1024;
const GROWTH: usize = 8;

/// A time too short to compare another one with. A scan that takes less is timed again on an input
/// four times the size, until it takes longer or the input reaches `LARGEST`: a release build is checked
/// like a debug one.
const MEASURABLE: Duration = Duration::from_micros(100);
const LARGEST: usize = 256 * 1024;

/// Eight times the input takes at most thirty-two times the time.
const MARGIN: u32 = 32;

/// The inputs, each repeated to the size a test times it at. Every shape that ever made a scan start
/// over is here, next to the ordinary ones: long tokens, runs of whitespace, unterminated strings and
/// comments, tags that never close, many small elements.
fn units() -> Vec<(&'static str, &'static str)> {
    vec![
        ("css strings in a row", "\"a\" "),
        ("css content strings", "content:\"a\";"),
        ("css colons", "a:b "),
        ("css unterminated strings", "\"\\\""),
        ("css comment starts", "/*"),
        ("css url quotes", "url(\""),
        ("css long token", "a"),
        ("css rules", "a{color:red}"),
        ("css strings escaped", "'a\\'b' "),
        ("css urls", "url(\"x\") "),
        ("css custom properties", "--a: 0 0;"),
        ("css selectors", "a:hover,\na:focus{color:red}"),
        ("css declaration lines", "color: red\n"),
        ("css numbers", "0.5 "),
        ("css hex colours", "#aabbcc "),
        ("css background positions", "background-position:0;"),
        ("css open braces", "a{"),
        ("css close braces", "}"),
        ("css spaces", " "),
        ("css backslashes", "\\"),
        ("js statements", "var a = 1;\n"),
        ("js statements without semicolons", "var a = 1\n"),
        ("js nested templates", "`${"),
        ("js templates", "`a${b}c` "),
        ("js template signs in strings", "'${' "),
        ("js block comments", "/*x*/ "),
        ("js comment starts", "/*"),
        ("js line comments", "// c\n"),
        ("js regex literals", "/a/;"),
        ("js divisions", "a / b / c / d "),
        ("js strings", "'a\\'b' "),
        ("js unterminated strings", "'\\"),
        ("js signs", "x + +y "),
        ("js minuses", "1 - -1 "),
        ("js breaks before operators", "x\n!y "),
        ("js long token", "a"),
        ("js open parentheses", "("),
        ("js open braces", "{"),
        ("js numbers", "1.5e3 "),
        ("js member access", "1 .toString() "),
        ("html tags", "<p class=\"a b\" id=\"x\" data-y=\"z\">t</p>\n"),
        ("html comments", "<!-- c -->"),
        ("html conditional comments", "<!--[if IE]>x<![endif]-->"),
        ("html comment starts", "<!--"),
        ("html comment ends", "-->"),
        ("html scripts", "<script>\nvar a = 1;\n</script>"),
        ("html styles", "<style>\na { color: red }\n</style>"),
        ("html marked elements", "<i ignore--minify> a </i> "),
        ("html marked elements that never close", "<div ignore--minify>"),
        ("html pre", "<pre>  a  </pre>"),
        ("html textareas", "<textarea>  a  </textarea>"),
        ("html inline elements", "</a>\n<a>"),
        ("html text runs", "text   \n"),
        ("html line breaks", "<br>"),
        ("html images", "<img src=x>"),
        ("html open tags", "<p class=x>"),
        ("html end tags", "</p>"),
        ("html doctypes", "<!doctype html>"),
        ("html processing instructions", "<?pi?>"),
        ("html less-than signs", "<"),
        ("html greater-than signs", ">"),
        ("html body without a close", "<body"),
        ("html opening divs", "<div>"),
        ("html unterminated scripts", "<script>var a = '<';"),
        ("html entities", "&nbsp;"),
        ("html attribute values with a tag sign", "<a title=\"a>b\">"),
        ("html slashes", "</"),
        ("html whitespace in tags", "<a  "),
        ("html tags the document ends inside", "<a b="),
        ("html tags a quote never closes", "<p q='"),
        ("css unterminated block comments", "/* "),
        ("css blank lines", "\n"),
        ("css unterminated single-quoted strings", "'\\"),
        ("js unterminated block comments", "/* "),
        ("js unterminated regular expressions", "(/[a"),
        ("js unterminated double-quoted strings", "\"\\"),
        ("js blank lines", "\n"),
        ("js unterminated templates", "`${a "),
        ("html empty comments", "<!-->"),
        ("html comments that end at a bang", "<!-- a --!>"),
        ("html tags with a missing value", "<p a=>"),
        ("html tags with an equals before a quote", "<p a'='>"),
        ("html titles", "<title>  a  </title>"),
        ("html iframes", "<iframe>  a  </iframe>"),
        ("html vertical tabs", "<p>\x0b</p>"),
        ("html text and comments", "a<!-- c -->"),
    ]
}

/// `unit` repeated until the input is at least `size` bytes long.
fn filled(unit: &str, size: usize) -> Vec<u8> {
    let unit = unit.as_bytes();
    let mut input = unit.repeat(size.div_ceil(unit.len()).max(1));

    input.truncate(size.max(unit.len()));

    input
}

/// A whole document with `body` between its body tags.
fn page(body: &[u8]) -> Vec<u8> {
    let mut page = b"<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>t</title>\n</head>\n<body>\n".to_vec();
    page.extend_from_slice(body);
    page.extend_from_slice(b"\n</body>\n</html>\n");

    page
}

/// The input as a test's shape has it: alone, or inside a page.
fn shaped(input: &[u8], in_page: bool) -> Vec<u8> {
    if in_page { page(input) } else { input.to_vec() }
}

type Scan = fn(&[u8]) -> Vec<u8>;

/// Every scanner, with a name for the failure message.
fn scanners() -> Vec<(&'static str, Scan)> {
    vec![
        ("css::replace", |input| oxblade_minify::css::replace(input, false)),
        ("css::replace with the semicolon inserter", |input| {
            oxblade_minify::css::replace(input, true)
        }),
        (
            "css::collapse_whitespace",
            oxblade_minify::css::collapse_whitespace,
        ),
        ("javascript::replace", |input| {
            oxblade_minify::javascript::replace(input, false)
        }),
        ("javascript::replace with the semicolon inserter", |input| {
            oxblade_minify::javascript::replace(input, true)
        }),
        (
            "javascript::collapse_whitespace",
            oxblade_minify::javascript::collapse_whitespace,
        ),
        ("html::replace, safe policy", |input| {
            html::replace(input, &HtmlOptions::default())
        }),
        ("html::replace, PHP policy", |input| {
            html::replace(
                input,
                &HtmlOptions {
                    policy: Policy::Php,
                    ..HtmlOptions::default()
                },
            )
        }),
        ("document::minify", |input| {
            document::minify(input, &DocumentOptions::default()).unwrap_or_default()
        }),
        ("document::minify, HTML stage first", |input| {
            let options = DocumentOptions {
                stages: vec![Stage::Javascript, Stage::Css, Stage::Html],
                ..DocumentOptions::default()
            };
            document::minify(input, &options).unwrap_or_default()
        }),
    ]
}

/// The least time of two runs, with what the scanner made of the input.
fn fastest(input: &[u8], scan: Scan) -> (Duration, usize) {
    let mut elapsed = Duration::MAX;
    let mut out = 0;

    for _ in 0..2 {
        let start = Instant::now();
        out = scan(input).len();
        elapsed = elapsed.min(start.elapsed());
    }

    (elapsed, out)
}

/// Every scanner over every input, at two sizes eight times apart, and over the same input inside a
/// page: the larger one takes at most thirty-two times the time of the smaller. The smaller grows
/// until its scan takes long enough to compare, `MEASURABLE`; past `LARGEST` the scan is so fast
/// that nothing is compared.
#[test]
fn every_scanner_stays_linear() {
    for (scanner, scan) in scanners() {
        for (unit, text) in units() {
            for (shape, in_page) in [("as it is", false), ("in a page", true)] {
                let mut small = SMALL;

                loop {
                    let input = filled(text, small);
                    let (short, _) = fastest(&shaped(&input, in_page), scan);

                    if short >= MEASURABLE {
                        let large = filled(text, small * GROWTH);
                        let (long, _) = fastest(&shaped(&large, in_page), scan);
                        assert!(
                            long <= short * MARGIN,
                            "{scanner} on {unit}, {shape}: {} KiB took {long:?} where {} KiB took {short:?}: the work grows faster than the input",
                            large.len() / 1024,
                            input.len() / 1024
                        );
                    }

                    if short >= MEASURABLE || small * GROWTH >= LARGEST {
                        break;
                    }

                    small *= 4;
                }
            }
        }
    }
}

/// The inputs that made a scan start over, measured at two sizes, eight times apart: the larger
/// takes at most thirty-two times the time. The times are compared only where the smaller one is long
/// enough to be measured.
#[test]
fn work_grows_no_faster_than_the_input() {
    let regressions = [
        ("css::replace", "css strings in a row"),
        ("css::replace", "css content strings"),
        ("css::replace", "css unterminated strings"),
        ("css::replace", "css comment starts"),
        ("css::replace", "css long token"),
        ("javascript::replace", "js nested templates"),
        ("html::replace, safe policy", "html body without a close"),
        ("html::replace, PHP policy", "html body without a close"),
        ("html::replace, safe policy", "html scripts"),
        ("document::minify", "html scripts"),
        ("javascript::replace", "js unterminated strings"),
        ("javascript::replace", "js unterminated block comments"),
        ("css::replace with the semicolon inserter", "css blank lines"),
        ("javascript::replace", "js unterminated regular expressions"),
        (
            "javascript::replace with the semicolon inserter",
            "js blank lines",
        ),
    ];

    for (name, unit) in regressions {
        let scan = scanners()
            .into_iter()
            .find(|(scanner, _)| *scanner == name)
            .map(|(_, scan)| scan)
            .expect("a scanner of this name");
        let text = units()
            .into_iter()
            .find(|(named, _)| *named == unit)
            .map(|(_, text)| text)
            .expect("an input of this name");

        let small = filled(text, 8 * 1024);
        let large = filled(text, 64 * 1024);
        let (short, _) = fastest(&small, scan);
        let (long, _) = fastest(&large, scan);

        if short >= MEASURABLE {
            assert!(
                long <= short * MARGIN,
                "{name} on {unit}: {} KiB took {long:?} where {} KiB took {short:?}: the work grows faster than the input",
                large.len() / 1024,
                small.len() / 1024
            );
        }
    }
}

/// `guard.size-limits` and the output budget: over every fixture, a stage never grows its input
/// past four times its size, and a page of directives, the one rewrite that can grow a page, is
/// sent as it is past that.
#[test]
fn no_output_grows_past_four_times_its_input() {
    for group in [
        "css",
        "javascript",
        "html",
        "document",
        "random-css",
        "random-javascript",
        "random-html",
    ] {
        for case in common::cases(group) {
            let field = if group.starts_with("random-css") || group == "css" {
                "css"
            } else if group.starts_with("random-javascript") || group == "javascript" {
                "js"
            } else {
                "html"
            };
            let input = case.bytes(field);
            let budget = input.len().saturating_mul(4).max(64);

            let outputs = [
                oxblade_minify::css::replace(&input, false),
                oxblade_minify::css::replace(&input, true),
                oxblade_minify::javascript::replace(&input, false),
                oxblade_minify::javascript::replace(&input, true),
                html::replace(&input, &HtmlOptions::default()),
                html::replace(
                    &input,
                    &HtmlOptions {
                        policy: Policy::Php,
                        ..HtmlOptions::default()
                    },
                ),
                document::minify(&input, &DocumentOptions::default()).unwrap_or_default(),
            ];

            for out in outputs {
                assert!(
                    out.len() <= budget,
                    "{}: {} bytes in, {} out",
                    case.label(),
                    input.len(),
                    out.len()
                );
            }
        }
    }

    // a page of `@` signs would be six times its size with `@` replaced by `x-on:`
    let signs = format!(
        "<!DOCTYPE html><html><head></head><body>{}</body></html>",
        "@".repeat(1024)
    );
    let options = DocumentOptions {
        directives: DirectiveReplacement {
            enabled: true,
            ..DirectiveReplacement::default()
        },
        ..DocumentOptions::default()
    };

    assert_eq!(
        document::minify(signs.as_bytes(), &options).unwrap_or_default(),
        signs.as_bytes()
    );

    // under the budget the directives are replaced
    let page = b"<html><head></head><body><button @click=\"go()\">Go</button></body></html>";
    assert_eq!(
        document::minify(page, &options).unwrap_or_default(),
        b"<html><head></head><body><button x-on:click=\"go()\">Go</button></body></html>".to_vec()
    );
}

mod common;
