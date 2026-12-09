//! The JavaScript fixtures: PHP's output for every case, and the port's own where a guard applies.

mod common;

use common::Case;
use oxblade_minify::javascript;

fn assert_php_output(cases: &[Case], insert_semicolon: bool) {
    let mut checked = 0;

    for case in cases.iter().filter(|case| {
        case.text("assert").unwrap_or("php") == "php" && case.flag("insert_semicolon") == insert_semicolon
    }) {
        let input = case.bytes("js");
        let expected = case.bytes("php");

        assert_eq!(
            String::from_utf8_lossy(&javascript::replace(&input, insert_semicolon)),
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

/// `javascript.replace`: the same bytes as PHP's `Javascript::replace($js, false)`.
#[test]
fn matches_php() {
    assert_php_output(&common::with_ability("javascript", "javascript.replace"), false);
}

/// `javascript.insert-semicolon` and `config.insert-semicolon-js`: the same bytes as PHP with its
/// semicolon inserter on.
#[test]
fn matches_php_with_the_semicolon_inserter() {
    assert_php_output(&common::with_ability("javascript", "javascript.replace"), true);
}

fn guards(difference: &str) -> Vec<Case> {
    common::with_ability("javascript", "javascript.replace")
        .into_iter()
        .filter(|case| case.text("assert") == Some("rust") && case.text("guard") == Some(difference))
        .collect()
}

fn assert_guards(cases: &[Case]) {
    assert!(!cases.is_empty());

    for case in cases {
        let expected = case.bytes("rust");
        let php = case.bytes("php");

        assert_eq!(
            javascript::replace(&case.bytes("js"), case.flag("insert_semicolon")),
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
    }
}

/// `guard.js-whitespace` (D7): line breaks, signs and a number's dot stay as the script needs them.
#[test]
fn guards_keep_the_script_running() {
    assert_guards(&guards("D7"));
}

/// `guard.js-literals` (D8): a template, a string and a regular expression keep their content.
#[test]
fn guards_keep_literals_intact() {
    assert_guards(&guards("D8"));
}

/// `guard.js-comment-glue` (D9): removing a comment never joins two tokens.
#[test]
fn guards_never_join_tokens() {
    assert_guards(&guards("D9"));
}

/// Inputs that stop inside a construct: a string, a template, a regular expression, a comment.
/// None of them may panic; what they minify to is the scanner's to say, and PHP's fixtures cover
/// the ordinary cases.
#[test]
fn inputs_that_stop_inside_a_construct_are_minified() {
    for unit in r#"'|"|`|${|${`|${`${}`|/|/*|/**|*/|\|'\|"\|+|-|++|--|1.|1e|1e+|.|a.|(|[|{|})|]|)|a/n|/[|/(|/\|/a/i|x/|`a${b|\u|'\x|"\u|</|<!--|@|#|let a = |return|yield|async|=>|**|?.|....|0x|0b|1_"#
        .split('|')
        .chain(["// x\n", "\u{0}"])
    {
        for times in [1, 2, 17, 200] {
            let input = unit.repeat(times);

            let _ = javascript::replace(input.as_bytes(), false);
            let _ = javascript::replace(input.as_bytes(), true);
            let _ = javascript::collapse_whitespace(input.as_bytes());
        }
    }
}
/// Prints the cases whose port output differs from PHP: what the guard cases are made of.
#[test]
#[ignore = "prints, doesn't check"]
fn show_mismatches() {
    common::print_mismatches("javascript", "js", |case, input| {
        javascript::replace(input, case.flag("insert_semicolon"))
    });
}
