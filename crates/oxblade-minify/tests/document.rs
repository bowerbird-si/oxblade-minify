//! The document fixtures: the middleware over whole responses, in every documented order and subset.

mod common;

use common::Case;
use oxblade_minify::document::{self, DirectiveReplacement, Error, Options, Stage};
use oxblade_minify::html::Policy;
use serde_json::Value;

fn stage(name: &str) -> Stage {
    match name {
        "MinifyHtml" => Stage::Html,
        "MinifyCss" => Stage::Css,
        _ => Stage::Javascript,
    }
}

/// The options of a case: its `stages`, its `config` and its `policy`.
fn options(case: &Case) -> Options {
    let config = &case.case["config"];
    let flag = |key: &str, default: bool| config.get(key).and_then(Value::as_bool).unwrap_or(default);
    let stages = case.case["stages"]
        .as_array()
        .map(|stages| {
            stages
                .iter()
                .map(|name| stage(name.as_str().unwrap_or_default()))
                .collect()
        })
        .unwrap_or_default();
    let mut directives = DirectiveReplacement {
        enabled: flag("enable_directive_replacement", false),
        ..DirectiveReplacement::default()
    };

    if let Some(map) = config.get("directives").and_then(Value::as_object) {
        directives.directives = map
            .iter()
            .map(|(from, to)| (from.clone(), to.as_str().unwrap_or_default().to_owned()))
            .collect();
    }

    if let Some(keep) = config.get("keep_directives").and_then(Value::as_array) {
        directives.keep = keep.iter().filter_map(Value::as_str).map(str::to_owned).collect();
    }

    Options {
        // PHP's default for `obfuscate` is true; the cases turn it off unless they test it
        enabled: flag("enabled", true),
        stages,
        remove_comments: flag("remove_comments", true),
        insert_semicolon_css: config["insert_semicolon"]["css"].as_bool().unwrap_or(false),
        insert_semicolon_js: config["insert_semicolon"]["js"].as_bool().unwrap_or(false),
        skip_ld_json: flag("skip_ld_json", true),
        obfuscate: flag("obfuscate", false),
        directives,
        // the parity assertions run under PHP's own rules
        policy: match case.text("policy") {
            Some("safe") => Policy::Safe,
            _ => Policy::Php,
        },
    }
}

fn minify(case: &Case, input: &[u8]) -> Vec<u8> {
    document::minify(input, &options(case)).unwrap_or_default()
}

/// `middleware.pipeline-order` and the rest: the same bytes as PHP for every case that claims them.
/// A case whose document doesn't round-trip through PHP's DOM is one PHP leaves alone, and so does
/// the port.
#[test]
fn matches_php() {
    let mut checked = 0;

    for case in common::cases("document")
        .iter()
        .filter(|case| case.text("assert").unwrap_or("php") == "php")
    {
        let input = case.bytes("html");
        let php = case.bytes("php");
        let expected = if case.flag("dom_stable") { &php } else { &input };

        assert!(
            case.flag("dom_stable") || php == input,
            "{}: PHP changed a document that doesn't round-trip through its DOM; the case needs another assertion",
            case.label()
        );
        assert_eq!(
            String::from_utf8_lossy(&minify(case, &input)),
            String::from_utf8_lossy(expected),
            "{}\ninput:    {:?}\nexpected: {:?}",
            case.label(),
            String::from_utf8_lossy(&input),
            String::from_utf8_lossy(expected),
        );
        checked += 1;
    }

    assert!(checked > 0);
}

/// `middleware.skip.empty`: an empty or whitespace-only body is left alone.
#[test]
fn untouched_bodies() {
    let mut checked = 0;

    for case in common::cases("document")
        .iter()
        .filter(|case| case.text("assert") == Some("untouched"))
    {
        let input = case.bytes("html");

        assert_eq!(minify(case, &input), input, "{}", case.label());
        checked += 1;
    }

    assert!(checked > 0);
}

/// The guards of `design/PLAN.md` section 4: the port's output where PHP's is wrong, and proof that
/// the two differ.
#[test]
fn guards_hold() {
    let guards = common::cases("document")
        .into_iter()
        .filter(|case| case.text("assert") == Some("rust"))
        .collect::<Vec<_>>();

    assert!(!guards.is_empty());

    for case in guards {
        let input = case.bytes("html");
        let expected = case.bytes("rust");

        assert_eq!(
            minify(&case, &input),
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

/// `middleware.obfuscate`: JavaScript obfuscation isn't ported, so the option is refused.
#[test]
fn obfuscation_is_refused() {
    let cases = common::cases("document")
        .into_iter()
        .filter(|case| case.text("assert") == Some("unsupported"))
        .collect::<Vec<_>>();

    assert!(!cases.is_empty());

    for case in cases {
        let error = document::minify(&case.bytes("html"), &options(&case)).expect_err("");

        assert_eq!(error, Error::Obfuscation, "{}", case.label());
    }
}

/// Prints the cases whose port output differs from PHP: what the guard cases are made of.
#[test]
#[ignore = "prints, doesn't check"]
fn show_mismatches() {
    common::print_mismatches("document", "html", minify);
}

/// Prints the guard cases whose given output differs from the port's.
#[test]
#[ignore = "prints, doesn't check"]
fn show_guards() {
    common::print_guards("document", "html", minify);
}
