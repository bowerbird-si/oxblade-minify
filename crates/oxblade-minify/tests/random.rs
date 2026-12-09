//! The random corpora: seeded stylesheets, scripts and markup that PHP answered, for the differential
//! test of the minifiers. A case may differ from PHP only when `conformance/fixtures/random-differences.json`
//! lists it, with the port's expected output and the reason.

mod common;

use common::Case;
use oxblade_minify::html::{Options, Policy};
use oxblade_minify::{css, html, javascript};
use serde_json::{Value, json};

const DIFFERENCES: &str = "../../conformance/fixtures/random-differences.json";

/// How the port minifies a case of a corpus.
type Minify = fn(&Case, &[u8]) -> Vec<u8>;

/// A corpus: its fixture group, the field of a case that holds the input, and the port's minifier.
type Corpus = (&'static str, &'static str, Minify);

const CSS: Minify = |case, input| css::replace(input, case.flag("insert_semicolon"));
const JAVASCRIPT: Minify = |case, input| javascript::replace(input, case.flag("insert_semicolon"));
/// PHP's own whitespace policy, which has to give PHP's bytes: the markup corpus has nothing the port
/// protects.
const HTML: Minify = |case, input| {
    html::replace(
        input,
        &Options {
            policy: Policy::Php,
            remove_comments: case.flag("remove_comments"),
        },
    )
};

const CORPORA: [Corpus; 3] = [
    ("random-css", "css", CSS),
    ("random-javascript", "js", JAVASCRIPT),
    ("random-html", "html", HTML),
];

fn differences() -> serde_json::Map<String, Value> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(DIFFERENCES);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let listed: Vec<Value> = serde_json::from_str::<Value>(&text)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))["differences"]
        .as_array()
        .unwrap_or_else(|| panic!("{}: it lists no differences", path.display()))
        .clone();

    listed
        .into_iter()
        .map(|entry| {
            (
                format!(
                    "{}#{}",
                    entry["group"].as_str().unwrap_or_default(),
                    entry["id"].as_str().unwrap_or_default()
                ),
                entry,
            )
        })
        .collect()
}

fn bytes(value: &Value, field: &str) -> Option<Vec<u8>> {
    value[field].as_str().map(str::as_bytes).map(<[u8]>::to_vec)
}

fn check(corpus: Corpus) {
    let (group, field, minify) = corpus;
    let listed = differences();
    let (mut same, mut differs) = (0, 0);

    for case in common::cases(group) {
        let input = case.bytes(field);
        let php = case.bytes("php");
        let actual = minify(&case, &input);
        let key = format!("{group}#{}", case.id);

        if actual == php {
            assert!(
                !listed.contains_key(&key),
                "{}: matches PHP now, so it leaves random-differences.json",
                case.label()
            );
            same += 1;
            continue;
        }

        let entry = listed.get(&key).unwrap_or_else(|| {
            panic!(
                "{} differs from PHP and random-differences.json doesn't list it\ninput: {:?}\nphp:   {:?}\nport:  {:?}",
                case.label(),
                String::from_utf8_lossy(&input),
                String::from_utf8_lossy(&php),
                String::from_utf8_lossy(&actual),
            )
        });

        assert_eq!(
            bytes(entry, "rust"),
            Some(actual.clone()),
            "{}: the listed output is stale",
            case.label()
        );
        assert_eq!(
            bytes(entry, "php"),
            Some(php),
            "{}: the listed PHP output is stale",
            case.label()
        );
        assert!(
            entry["why"].as_str().is_some_and(|why| !why.trim().is_empty()),
            "{}: the reason is missing",
            case.label()
        );
        assert!(
            entry["guard"]
                .as_str()
                .is_some_and(|guard| !guard.trim().is_empty()),
            "{}: the difference is unnamed",
            case.label()
        );
        differs += 1;
    }

    eprintln!("{group}: {same} same as PHP, {differs} listed differences");
}

/// The seeded stylesheets: PHP's bytes, or a listed difference.
#[test]
fn random_stylesheets_match_php() {
    check(CORPORA[0]);
}

/// The seeded scripts: PHP's bytes, or a listed difference.
#[test]
fn random_scripts_match_php() {
    check(CORPORA[1]);
}

/// The seeded markup under PHP's policy: PHP's bytes. The corpus has nothing the port protects, so
/// nothing may be listed.
#[test]
fn random_markup_matches_php() {
    check(CORPORA[2]);
}

/// Rewrites `random-differences.json` from the minifiers' current output, keeping each listed
/// difference's `guard` and `why`. Run with `cargo test -- --ignored` after the corpora change, then
/// fill in the reasons.
#[test]
#[ignore = "rewrites the hand-maintained list of differences"]
fn record_differences() {
    let kept = differences();
    let mut entries = Vec::new();

    for (group, field, minify) in CORPORA {
        for case in common::cases(group) {
            let input = case.bytes(field);
            let php = case.bytes("php");
            let actual = minify(&case, &input);

            if actual != php {
                let key = format!("{group}#{}", case.id);
                let previous = kept.get(&key);

                entries.push(json!({
                    "group": group,
                    "id": case.id,
                    "guard": previous.map(|entry| entry["guard"].clone()).unwrap_or(json!("")),
                    "why": previous.map(|entry| entry["why"].clone()).unwrap_or(json!("")),
                    "input": String::from_utf8_lossy(&input),
                    "php": String::from_utf8_lossy(&php),
                    "rust": String::from_utf8_lossy(&actual),
                }));
            }
        }
    }

    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(DIFFERENCES);
    let mut text = String::from(
        "{\n    \"note\": \"Hand-maintained: the random-corpus cases where the port's output differs from PHP, \
with the port's output and the reason. Written by `cargo test -- --ignored`; never edit the \
outputs, only `guard` and `why`.\",\n    \"differences\": ",
    );
    text.push_str(&serde_json::to_string_pretty(&entries).unwrap_or_default());
    text.push_str("\n}\n");
    std::fs::write(&path, text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
}
