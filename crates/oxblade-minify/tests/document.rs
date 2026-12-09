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
        // PHP's own answer: its output, or the error it throws for the case
        if case.text("error").is_some() {
            assert!(
                case.flag("throws"),
                "{}: PHP throws where the case says so",
                case.label()
            );
        } else {
            assert_ne!(
                expected,
                case.bytes("php"),
                "{}: the guard no longer differs from PHP",
                case.label()
            );
        }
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

/// The port's addition: an element marked `ignore--minify` keeps its subtree out of every stage,
/// where PHP would minify the scripts and styles inside it.
#[test]
fn a_marked_element_keeps_its_subtree_out_of_every_stage() {
    let page = b"<html><head></head><body>\n  <div ignore--minify>\n    <script>\n  var a = 1;\n</script>\n    <style>\n  a { color: red }\n</style>\n  </div>\n  <script>\n  var b = 2;\n</script>\n</body></html>\n";
    let kept = b"<html><head></head><body><div ignore--minify>\n    <script>\n  var a = 1;\n</script>\n    <style>\n  a { color: red }\n</style>\n  </div><script>var b=2;</script></body></html>";

    assert_eq!(
        document::minify(page, &Options::default()).unwrap_or_default(),
        kept
    );

    // the HTML stage first: the stages after it still leave the subtree alone, and write PHP's line break
    let html_first = Options {
        stages: vec![Stage::Javascript, Stage::Css, Stage::Html],
        ..Options::default()
    };
    let mut expected = kept.to_vec();
    expected.push(b'\n');
    assert_eq!(document::minify(page, &html_first).unwrap_or_default(), expected);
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

/// The neighbours the recheck of the release gate found: a page whose directives would grow it
/// past the budget goes as it is from every stage, a kept directive doesn't duplicate the text
/// before it, a policy in a `meta` element is found with encoded quotes, and the same attributes
/// on another element change nothing.
#[test]
fn directives_and_a_meta_policy() {
    let over = Options {
        directives: DirectiveReplacement {
            enabled: true,
            directives: vec![("@".to_owned(), "x".repeat(5000))],
            keep: Vec::new(),
        },
        ..Options::default()
    };
    let page = b"<html><head></head><body><p>   @   </p></body></html>";

    assert_eq!(
        document::minify(page, &over),
        Ok(page.to_vec()),
        "over the budget: as it is"
    );

    let keep = Options {
        directives: DirectiveReplacement {
            enabled: true,
            directives: vec![("@".to_owned(), "Z".to_owned())],
            keep: vec!["aa".to_owned()],
        },
        ..Options::default()
    };

    assert_eq!(
        document::minify(b"<html><head></head><body>aaa @</body></html>", &keep),
        Ok(b"<html><head></head><body>aaa Z</body></html>".to_vec())
    );

    let policy = b"<html><head><meta http-equiv=\"Content-Security-Policy\" content=\"script-src &#39;sha256-abc&#39;\"></head><body><script>let answer = 42;</script></body></html>";

    assert_eq!(document::minify(policy, &Options::default()), Ok(policy.to_vec()));

    let other = b"<html><head></head><body><div http-equiv=\"Content-Security-Policy\" content=\"script-src &#39;sha256-abc&#39;\"><p>   a   </p></div></body></html>";

    assert_eq!(
        document::minify(other, &Options::default()),
        Ok(b"<html><head></head><body><div http-equiv=\"Content-Security-Policy\" content=\"script-src &#39;sha256-abc&#39;\"><p>a</p></div></body></html>".to_vec())
    );
}
