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
            html::replace(&input, &options(case)),
            expected,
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
        b"<p>a b</p><div ignore--minify>  c  d  "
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

/// `guard.comment-glue` (D3), the other side of a removed comment: PHP's removal makes text into
/// markup. It turns `<<!-- c -->b>` into a `b` element and `&<!-- c -->amp;` into the entity
/// `&amp;`, where a browser showed the text of the original. Under both policies the port writes the
/// byte as an entity, which shows the same. One space stays where the comment separated text,
/// whichever side of the comment it was on.
#[test]
fn a_removed_comment_never_makes_text_into_markup() {
    for (page, minified) in [
        (&b"<p><<!-- c -->b>x</p>"[..], &b"<p>&lt;b>x</p>"[..]),
        (b"<p><<!-- c -->/b>x</p>", b"<p>&lt;/b>x</p>"),
        (b"<p><<!-- c -->!x></p>", b"<p>&lt;!x></p>"),
        (b"<p><<!-- c -->?x></p>", b"<p>&lt;?x></p>"),
        (b"<p>&<!-- c -->amp;x</p>", b"<p>&amp;amp;x</p>"),
        (b"<p>&<!-- c -->#65;x</p>", b"<p>&amp;#65;x</p>"),
        // The text after it can't open a tag.
        (b"<p><<!-- c --><x</p>", b"<p><<x</p>"),
        // a name the text after it would complete into a reference is an entity too
        (b"<p>&am<!-- c -->p;x</p>", b"<p>&amp;amp;x</p>"),
        // one a browser reads without `;` shows the same as it is, and an empty comment keeps the
        // text after it from completing a longer one
        (b"<p>&copy<!-- c -->cat</p>", b"<p>&copy<!---->cat</p>"),
        (&b"<p>&not<!-- c -->in;</p>"[..], &b"<p>&not<!---->in;</p>"[..]),
        // a space separated them: one stays
        (b"<p>a <  <!-- c -->  b</p>", b"<p>a < b</p>"),
        (b"<p>a & <!-- c --> amp; b</p>", b"<p>a & amp; b</p>"),
        (b"<p>a <!-- c --><!-- d --> b</p>", b"<p>a b</p>"),
        (b"<p>a<!-- c --> <!-- d -->b</p>", b"<p>a b</p>"),
        (b"<p>a<!-- c -->\n<b>x</b></p>", b"<p>a <b>x</b></p>"),
        // none did, and none appears
        (b"<p>a<!-- c -->b</p>", b"<p>ab</p>"),
        (b"<p>a</p>\n<!-- c -->\n<p>b</p>", b"<p>a</p><p>b</p>"),
    ] {
        for policy in [Policy::Safe, Policy::Php] {
            assert_eq!(
                html::replace(
                    page,
                    &Options {
                        policy,
                        remove_comments: true
                    }
                ),
                minified,
                "{policy:?}: {:?}",
                String::from_utf8_lossy(page)
            );
        }
    }

    // a comment that stays separates them as before
    assert_eq!(
        html::replace(
            b"<p><<!-- c -->b>x</p>",
            &Options {
                remove_comments: false,
                ..Options::default()
            }
        ),
        b"<p><<!-- c -->b>x</p>"
    );
}

/// `guard.comment-end` (D24): PHP's expression ends a comment at `-->` only, so from a comment a
/// browser ends at `--!>` it runs on to the next `-->` and takes the text between with the comment.
/// The port ends a comment as a browser does, under both policies: the text stays.
#[test]
fn a_comment_ends_where_a_browser_ends_it() {
    for policy in [Policy::Safe, Policy::Php] {
        let options = Options {
            policy,
            remove_comments: true,
        };

        // PHP: the two comments and ` kept ` go
        assert_eq!(
            html::replace(b"<p><!-- a --!> kept <!-- b --></p>", &options),
            if policy == Policy::Safe {
                &b"<p>kept</p>"[..]
            } else {
                &b"<p><!-- a --!>kept</p>"[..]
            },
            "{policy:?}"
        );
        // under PHP's policy the comment stays, as PHP leaves it
        assert_eq!(
            html::replace(b"<p><!-- a --!>x</p>", &options),
            if policy == Policy::Safe {
                &b"<p>x</p>"[..]
            } else {
                &b"<p><!-- a --!>x</p>"[..]
            },
            "{policy:?}"
        );
        // `<!-->` and `<!--->` are whole comments, for PHP as for a browser
        assert_eq!(
            html::replace(b"<p><!-->a<!----->b</p>", &options),
            b"<p>ab</p>",
            "{policy:?}"
        );
    }
}

/// The content a page stops in is content to the end: the page isn't trimmed inside a `pre`, a
/// `textarea` or a script. PHP trims it (D2).
#[test]
fn the_content_a_page_stops_in_is_trimmed_nowhere() {
    for policy in [Policy::Safe, Policy::Php] {
        let options = Options {
            policy,
            remove_comments: true,
        };

        for (page, minified) in [
            (&b"<pre>  a  "[..], &b"<pre>  a  "[..]),
            (b"<textarea>  a  ", b"<textarea>  a  "),
            (b"<script>var a;  ", b"<script>var a;  "),
            // a page that ends as pages do is trimmed
            (b"<p>  a  </p>  \n", b"<p>a</p>"),
        ] {
            assert_eq!(
                html::replace(page, &options),
                minified,
                "{policy:?}: {:?}",
                String::from_utf8_lossy(page)
            );
        }
    }
}

/// A vertical tab is whitespace to PHP's expressions and not to a browser, which reads
/// `<p\x0bclass=x>` as an element named `p\x0bclass`. The safe policy decides whitespace by what a
/// browser shows, so a page that has one keeps its markup; PHP's policy reads it as PHP does.
#[test]
fn a_vertical_tab_leaves_the_markup_as_it_is() {
    let page = b"<p>a\x0bb</p>\n<p\x0bclass=x>c</p>\n";

    assert_eq!(html::replace(page, &Options::default()), page);
    assert_eq!(
        html::replace(
            page,
            &Options {
                policy: Policy::Php,
                ..Options::default()
            }
        ),
        &b"<p>a b</p><p class=x>c</p>"[..]
    );

    // the other stages still run
    let document = b"<!DOCTYPE html><html><head><style>a {\n  color: red\n}</style></head><body><p>a\x0bb</p><script>var  a  =  1;</script></body></html>";

    assert_eq!(
        oxblade_minify::document::minify(document, &oxblade_minify::document::Options::default()),
        Ok(b"<!DOCTYPE html><html><head><style>a{color:red}</style></head><body><p>a\x0bb</p><script>var a=1;</script></body></html>".to_vec())
    );
}

/// Under the default policy the text of a `title`, an `iframe`, a `noembed` and a `noframes` element
/// stays as it is: inside `svg` and `math` a browser reads a `title` as markup, whose attribute
/// values must not change, and it shows the text of the other three to none. PHP's policy collapses
/// the whitespace there, as PHP does.
#[test]
fn the_text_of_a_title_and_of_a_frame_stays_as_it_is() {
    for page in [
        &b"<title>  a  b  </title>"[..],
        b"<iframe>  a  b  </iframe>",
        b"<noembed>  a  b  </noembed>",
        b"<noframes>  a  b  </noframes>",
        b"<svg><title>  a  <b href=\"x  y\">  </b>  </title></svg>",
        b"<math><title>a &amp; b</titlex>",
    ] {
        assert_eq!(
            html::replace(page, &Options::default()),
            page,
            "{:?}",
            String::from_utf8_lossy(page)
        );
    }

    for (page, minified) in [
        (&b"<title>  a  b  </title>"[..], &b"<title>a b</title>"[..]),
        (b"<iframe>  a  b  </iframe>", b"<iframe>a b</iframe>"),
        (b"<noembed>  a  b  </noembed>", b"<noembed>a b</noembed>"),
        (b"<noframes>  a  b  </noframes>", b"<noframes>a b</noframes>"),
    ] {
        assert_eq!(
            html::replace(
                page,
                &Options {
                    policy: Policy::Php,
                    ..Options::default()
                }
            ),
            minified,
            "{:?}",
            String::from_utf8_lossy(page)
        );
    }
}

/// Boundaries the first release gate found to differ from a browser's: an entity a removed
/// comment would close, a `pre` an end tag of another name would close, a script a `<script` inside
/// its own comment would end, and a data block the stage would touch.
#[test]
fn the_page_keeps_its_boundaries() {
    for (page, minified) in [
        (&b"<p>&am<!-- c -->p;</p>"[..], &b"<p>&amp;amp;</p>"[..]),
        (b"<p></<!-- c -->b>x</p>", b"<p>&lt;/b>x</p>"),
        (
            b"<pre>one</listing>    two</pre>",
            b"<pre>one</listing>    two</pre>",
        ),
        (
            b"<script><!--<script>\n  x\n</script>\n  y\n</script>  z  ",
            b"<script><!--<script>\n  x\n</script>\n  y\n</script>z",
        ),
        (
            b"<script type=text/plain>   </script>",
            b"<script type=text/plain>   </script>",
        ),
        (
            b"<script type=text/plain>  a  b  </script>  ",
            b"<script type=text/plain>  a  b  </script>",
        ),
        (
            b"<script type=application/ld+json>  {\"a\": 1}  </script>",
            b"<script type=application/ld+json>  {\"a\": 1}  </script>",
        ),
    ] {
        assert_eq!(
            html::replace(page, &Options::default()),
            minified,
            "{:?}",
            String::from_utf8_lossy(page)
        );
    }
}

/// The neighbours the recheck of the release gate found: a `<` that is text isn't a tag the
/// document ends inside, `-!>` inside a script's comment closes nothing, and a page whose inline
/// text starts with a letter loses no line break after it.
#[test]
fn the_page_keeps_its_boundaries_next_door() {
    for (page, minified) in [
        (&b"<p>x < y < z</p>"[..], &b"<p>x < y < z</p>"[..]),
        (
            &b"<h1>Title</h1>\n<p>First</p>\n<p>Second</p>\n</div>"[..],
            &b"<h1>Title</h1><p>First</p><p>Second</p></div>"[..],
        ),
        (
            &b"<script type=text/plain><!--<script>x-!>y   z</script>"[..],
            &b"<script type=text/plain><!--<script>x-!>y   z</script>"[..],
        ),
    ] {
        assert_eq!(
            html::replace(page, &Options::default()),
            minified,
            "{:?}",
            String::from_utf8_lossy(page)
        );
    }
}

/// Named references are recognized across a removed comment only when they can form.
#[test]
fn comment_boundaries_protect_only_possible_references() {
    for (input, expected) in [
        ("&<!-- c -->x", "&x"),
        ("&x<!-- c -->ylophone", "&xylophone"),
        ("&am<!-- c -->p;", "&amp;amp;"),
        ("&copy<!-- c -->cat", "&copy<!---->cat"),
    ] {
        assert_eq!(
            html::replace(input.as_bytes(), &Options::default()),
            expected.as_bytes()
        );
    }
}

#[test]
fn deep_pre_content_stays_intact() {
    let source = format!(
        "{} a   b {}<p> c   d </p>",
        "<pre>".repeat(90),
        "</pre>".repeat(90)
    );
    let expected = format!("{} a   b {}<p>c d</p>", "<pre>".repeat(90), "</pre>".repeat(90));
    assert_eq!(
        html::replace(source.as_bytes(), &Options::default()),
        expected.as_bytes()
    );
}
