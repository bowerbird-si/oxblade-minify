//! The HTML fixtures: PHP's output for every case, and the port's own where a guard applies.

mod common;

use common::Case;
use oxblade_minify::html::{self, Options, Policy};

fn options(case: &Case) -> Options {
    Options {
        policy: match case.text("policy") {
            Some("safe") => Policy::Safe,
            // the parity assertions run under PHP's own rules
            _ => Policy::Php,
        },
        remove_comments: case
            .case
            .get("remove_comments")
            .is_none_or(|value| value.as_bool().unwrap_or(true)),
    }
}

fn expected(case: &Case) -> Vec<u8> {
    case.bytes(if case.text("assert") == Some("rust") {
        "rust"
    } else {
        "php"
    })
}

/// `middleware.html`: the same bytes as PHP's `MinifyHtml::replace` for every case that claims them.
#[test]
fn matches_php() {
    let mut checked = 0;

    for case in common::with_ability("html", "middleware.html")
        .iter()
        .filter(|case| case.text("assert").unwrap_or("php") == "php")
    {
        let input = case.bytes("html");
        let expected = expected(case);

        assert_eq!(
            String::from_utf8_lossy(&html::replace(&input, &options(case))),
            String::from_utf8_lossy(&expected),
            "{}\ninput:    {:?}\nexpected: {:?}",
            case.label(),
            String::from_utf8_lossy(&input),
            String::from_utf8_lossy(&expected),
        );
        checked += 1;
    }

    assert!(checked > 0);
}

/// The guards of `design/PLAN.md` section 4: the port's output where PHP's is wrong, and proof that
/// the two differ.
#[test]
fn guards_hold() {
    let guards = common::with_ability("html", "middleware.html")
        .into_iter()
        .filter(|case| case.text("assert") == Some("rust"))
        .collect::<Vec<_>>();

    assert!(!guards.is_empty());

    for case in guards {
        let expected = expected(&case);

        assert_eq!(
            html::replace(&case.bytes("html"), &options(&case)),
            expected,
            "{}\nexpected: {:?}",
            case.label(),
            String::from_utf8_lossy(&expected),
        );
        assert_ne!(
            expected,
            case.bytes("php"),
            "{}: the guard no longer differs from PHP",
            case.label()
        );
        assert!(
            case.text("guard").is_some(),
            "{}: a guard names its difference",
            case.label()
        );
    }
}

/// The port's addition: an element marked `ignore--minify` keeps its whole subtree as it is, under
/// both policies. PHP honours the attribute on `script` and `style` only.
#[test]
fn a_marked_element_keeps_its_subtree() {
    let page = b"<div>\n  <p>a   b</p>\n  <div ignore--minify>\n    <p> x   y </p>\n    <!-- kept -->\n  </div>\n  <p>c   d</p>\n</div>\n";
    let kept = b"<div><p>a b</p><div ignore--minify>\n    <p> x   y </p>\n    <!-- kept -->\n  </div><p>c d</p></div>";

    for policy in [Policy::Safe, Policy::Php] {
        assert_eq!(
            html::replace(
                page,
                &Options {
                    policy,
                    remove_comments: true
                }
            ),
            kept,
            "{policy:?}"
        );
    }

    // what surrounds a marked inline element is decided as usual
    assert_eq!(
        html::replace(b"a <span ignore--minify> x   y </span> b", &Options::default()),
        b"a <span ignore--minify> x   y </span> b"
    );

    // elements of the same name inside it, and an element that is never closed
    assert_eq!(
        html::replace(
            b"<div ignore--minify><div>  a  </div>  b  </div>  c  ",
            &Options::default()
        ),
        b"<div ignore--minify><div>  a  </div>  b  </div>c"
    );
    assert_eq!(
        html::replace(b"<p> a  b </p><div ignore--minify>  c  d  ", &Options::default()),
        b"<p>a b</p><div ignore--minify>  c  d"
    );

    // an element that never has an end tag has no content to keep
    assert_eq!(
        html::replace(b"<img ignore--minify>  x  ", &Options::default()),
        b"<img ignore--minify> x"
    );

    // a `pre` that follows a marked one is still kept, and so is its own content
    assert_eq!(
        html::replace(
            b"<pre ignore--minify>  a  </pre>  <pre>  b  </pre>  x  ",
            &Options::default()
        ),
        b"<pre ignore--minify>  a  </pre><pre>  b  </pre>x"
    );
}

/// `guard.inline-whitespace` (D17), the other side of the safe policy: whitespace at the start and
/// the end of a block's text goes, as in PHP and as a browser shows it, while a space that
/// separates inline content stays.
#[test]
fn the_safe_policy_trims_a_blocks_text_at_its_edges() {
    for (page, minified) in [
        (&b"<p>\n text\n</p>"[..], &b"<p>text</p>"[..]),
        (b"<div>\n  Hello world\n</div>", b"<div>Hello world</div>"),
        (b"<li>\nItem</li>", b"<li>Item</li>"),
        (b"<button> b </button>", b"<button>b</button>"),
        (b"<p>a <b>b</b> c\n</p>", b"<p>a <b>b</b> c</p>"),
        (
            b"<p>text <pre>  a  </pre> more</p>",
            b"<p>text<pre>  a  </pre>more</p>",
        ),
        (b"<div>x<br> y</div>", b"<div>x<br>y</div>"),
        // inline content keeps its spaces
        (b"<a>\n x \n</a>", b"<a> x </a>"),
        (b"<p><img src=\"x\"> i</p>", b"<p><img src=\"x\"> i</p>"),
        (b"<h1> <small> s </small> </h1>", b"<h1><small> s </small></h1>"),
    ] {
        assert_eq!(
            html::replace(page, &Options::default()),
            minified,
            "{:?}",
            String::from_utf8_lossy(page)
        );
    }
}

/// Inputs that stop inside a construct: a tag, an attribute value, a comment, a script. None of them
/// may panic, under either policy and through the document pipeline; what they minify to is the
/// scanner's to say, and PHP's fixtures cover the ordinary cases.
#[test]
fn inputs_that_stop_inside_a_construct_are_minified() {
    for unit in r#"<|>|</|<!|<!-|<!--|<!-- |<!-- <!--|-->|<![CDATA[|<![CDATA[x|<?|<?x|<?x?>|<a|<a |<a b|<a b=|<a b="|<a b='|<a b=" >|<a b="a>b"|<a title="a>b">|<a b="|<a b="\|<a b="\"|<a /=x>|<a b=c/>|<body|<body |<head|<html|<script|<script |<script>|<script type=|<script type="|<script>var a = '<'|<script>var a = "|<script>/*|<script>//|<script>`|<script>${|<script type="application/ld+json">{|<script type="application/ld+json">{\|</script|</script |</style|<style>a{|<style>a{"|<style>/*|<pre|<pre>|<pre></pre|<pre a="|<textarea>|<textarea></text|<textarea>&|<xmp>|<plaintext>|<title>|<title></titl|<iframe>|<noembed>|<div ignore--minify|<div ignore--minify>|<div ignore--minify></div|<i ignore--minify><i ignore--minify></i>|<template>|<template></template>|<svg|<svg>|<svg viewBox="0 0 10 10"><path/></svg>|&|&amp|&#|&#x|&#x4|<img src=x |@|@click|<b @click|%|%2"#
        .split('|')
        .chain([
            "\u{0}",
            "a\u{0}b",
            "\n",
            " \n ",
            "<p>a\u{0}",
            "<p>\u{0}",
            "<!--\u{0}-->",
            "\u{c3}\u{a9}",
        ])
    {
        for times in [1, 2, 17, 200] {
            let input = unit.repeat(times);

            for policy in [Policy::Safe, Policy::Php] {
                let _ = html::replace(input.as_bytes(), &Options { policy, remove_comments: true });
                let _ = html::replace(input.as_bytes(), &Options { policy, remove_comments: false });
            }

            let _ = oxblade_minify::document::minify(input.as_bytes(), &oxblade_minify::document::Options::default());
            let page = format!("<!DOCTYPE html><html><head></head><body>{}</body></html>", input);
            let _ = oxblade_minify::document::minify(page.as_bytes(), &oxblade_minify::document::Options::default());
        }
    }
}
/// Prints the cases whose port output differs from PHP: what the guard cases are made of.
#[test]
#[ignore = "prints, doesn't check"]
fn show_mismatches() {
    common::print_mismatches("html", "html", |case, input| html::replace(input, &options(case)));
}
