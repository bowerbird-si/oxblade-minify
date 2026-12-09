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

/// Prints the cases whose port output differs from PHP: what the guard cases are made of.
#[test]
#[ignore = "prints, doesn't check"]
fn show_mismatches() {
    common::print_mismatches("html", "html", |case, input| html::replace(input, &options(case)));
}
