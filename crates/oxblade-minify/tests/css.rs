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

        assert_eq!(
            String::from_utf8_lossy(&css::replace(&input, insert_semicolon)),
            String::from_utf8_lossy(&expected),
            "{}\ninput:    {:?}\nexpected: {:?}",
            case.label(),
            String::from_utf8_lossy(&input),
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
            String::from_utf8_lossy(&expected),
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

/// Prints the cases whose port output differs from PHP: what the guard cases are made of.
#[test]
#[ignore = "prints, doesn't check"]
fn show_mismatches() {
    common::print_mismatches("css", "css", |case, input| {
        css::replace(input, case.flag("insert_semicolon"))
    });
}
