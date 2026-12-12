//! The CSS fixtures: PHP's output for every case, and the port's own where a guard applies.

mod common;

use common::Case;
use oxblade_minify::css;

fn assert_php_output(cases: &[Case], insert_semicolon: bool) {
    let mut checked = 0;

    for case in cases.iter().filter(|case| {
        case.text("assert").unwrap_or("php") == "php" && case.flag("insert_semicolon") == insert_semicolon
    }) {
        let input = case.bytes("css");
        let expected = case.bytes("php");
        let actual = css::replace(&input, insert_semicolon);

        assert_eq!(
            actual,
            expected,
            "{}\ninput:    {:?}\nactual:   {:?}\nexpected: {:?}",
            case.label(),
            String::from_utf8_lossy(&input),
            String::from_utf8_lossy(&actual),
            String::from_utf8_lossy(&expected),
        );
        checked += 1;
    }

    assert!(checked > 0, "no cases with insert_semicolon = {insert_semicolon}");
}

/// `css.replace`: the same bytes as PHP's `CSS::replace($css, false)`.
#[test]
fn matches_php() {
    assert_php_output(&common::with_ability("css", "css.replace"), false);
}

/// `css.insert-semicolon`: the same bytes as PHP with its semicolon inserter on.
#[test]
fn matches_php_with_the_semicolon_inserter() {
    assert_php_output(&common::with_ability("css", "css.replace"), true);
}

/// `guard.css-strings`: the port's output where PHP's is wrong, and proof that the two differ.
#[test]
fn guards_keep_the_stylesheet_intact() {
    let guards = common::with_ability("css", "css.replace")
        .into_iter()
        .filter(|case| case.text("assert") == Some("rust"))
        .collect::<Vec<_>>();

    assert!(!guards.is_empty());

    for case in guards {
        let expected = case.bytes("rust");
        let php = case.bytes("php");

        assert_eq!(
            css::replace(&case.bytes("css"), case.flag("insert_semicolon")),
            expected,
            "{}\nexpected: {:?}",
            case.label(),
            expected,
        );
        assert_ne!(
            expected,
            php,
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

/// A digit run that reaches the end of the stylesheet was once read past it. How a stylesheet ends
/// makes no difference now.
#[test]
fn a_number_at_the_end_of_the_stylesheet_is_minified() {
    for (css, minified) in [
        (&b"x 0"[..], &b"x 0"[..]),
        (b"a:0", b"a:0"),
        (b"a:00", b"a:00"),
        (b"a:-0", b"a:-0"),
        (b"a:-0.50", b"a:-.50"),
        (b"a:0.50", b"a:.50"),
        (b"a{margin:00.50", b"a{margin:.50"),
        (b"a{padding:0", b"a{padding:0"),
        (b"@media (min-width:600px)", b"@media (min-width:600px)"),
        (b"a{color:red}a 0", b"a{color:red}a 0"),
        (b"a:hover,\na:focus{color:red}", b"a:hover,a:focus{color:red}"),
    ] {
        assert_eq!(
            css::replace(css, false),
            minified,
            "{:?}",
            String::from_utf8_lossy(css)
        );
        let _ = css::replace(css, true);
    }
}

/// Inputs that stop inside a construct: a string, a comment, a URL. None of them may panic; what
/// they minify to is the scanner's to say, and PHP's fixtures cover the ordinary cases.
#[test]
fn inputs_that_stop_inside_a_construct_are_minified() {
    for unit in r#""|'|\"|"\|'\|\"|"'|"'"|/*|*/|/**|/*! |url(|url("|url('|--a:|--a:{|{|}|;|:|@|@charset|@charset "|@import|#|#a|#abc|0|0.|-0|!important|!|(|)|[|]|,|\|content:|content:"|a{b:c"#
        .split('|')
        .chain(["\u{0}"])
    {
        for times in [1, 2, 17, 200] {
            let input = unit.repeat(times);

            let _ = css::replace(input.as_bytes(), false);
            let _ = css::replace(input.as_bytes(), true);
            let _ = css::collapse_whitespace(input.as_bytes());
        }
    }
}
/// Prints the cases whose port output differs from PHP: what the guard cases are made of.
#[test]
#[ignore = "prints, doesn't check"]
fn show_mismatches() {
    common::print_mismatches("css", "css", |case, input| {
        css::replace(input, case.flag("insert_semicolon"))
    });
}

/// Where PHP's expressions change what a stylesheet selects or lays out, the port keeps the
/// stylesheet: a colour in a selector, two zeros that aren't one, and a quoted keyword.
#[test]
fn the_stylesheet_keeps_its_meaning() {
    for (sheet, minified) in [
        (
            &b"section #aabbcc{color:red}"[..],
            &b"section #aabbcc{color:red}"[..],
        ),
        (
            b"@media print{.b{color:#aabbcc}}",
            b"@media print{.b{color:#abc}}",
        ),
        (b".a{transform-origin:0 0}", b".a{transform-origin:0 0}"),
        (b".a{grid-template-columns:0 0}", b".a{grid-template-columns:0 0}"),
        (b".a{background-size:0 0}", b".a{background-size:0 0}"),
        (b".a{margin:0 0}", b".a{margin:0}"),
        (b".a{padding:0 0 0 0 !important}", b".a{padding:0!important}"),
        (b".a{font-family:'serif'}", b".a{font-family:'serif'}"),
        (b".a{font:'inherit'}", b".a{font:'inherit'}"),
        (b".a{font-family:'Figtree'}", b".a{font-family:Figtree}"),
    ] {
        assert_eq!(
            css::replace(sheet, false),
            minified,
            "{:?}",
            String::from_utf8_lossy(sheet)
        );
    }
}

/// The neighbours the recheck of the release gate found: a `;` inside a selector's string, a
/// keyword quoted as an animation name, and four zeros in a property that takes two.
#[test]
fn the_stylesheet_keeps_its_meaning_next_door() {
    for (sheet, minified) in [
        (
            &b"@media{a:is(#ff0000, #aabbcc)[title=';']{color:red}}"[..],
            &b"@media{a:is(#ff0000,#aabbcc)[title=';']{color:red}}"[..],
        ),
        (b".a{animation:1s 'reverse'}", b".a{animation:1s 'reverse'}"),
        (
            b".a{transition:margin-right 2s 'ease-in'}",
            b".a{transition:margin-right 2s 'ease-in'}",
        ),
        (
            b".a{border-spacing:8px;border-spacing:0 0 0 0}",
            b".a{border-spacing:8px;border-spacing:0 0 0 0}",
        ),
        (b".a{margin:0 0 0 0}", b".a{margin:0}"),
    ] {
        assert_eq!(
            css::replace(sheet, false),
            minified,
            "{:?}",
            String::from_utf8_lossy(sheet)
        );
    }
}
