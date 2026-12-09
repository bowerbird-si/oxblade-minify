//! The conformance fixtures: PHP's output for every case, written by the pinned PHP image.
#![allow(dead_code)]

use std::path::PathBuf;

use base64::Engine as _;

pub struct Case {
    pub id: String,
    pub case: serde_json::Value,
}

/// Every case of a fixture group, in file order.
pub fn cases(group: &str) -> Vec<Case> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/fixtures")
        .join(format!("{group}.json"));
    let fixtures: serde_json::Value = serde_json::from_slice(
        &std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
    .unwrap_or_else(|error| panic!("{}: {error}", path.display()));

    fixtures["cases"]
        .as_array()
        .unwrap_or_else(|| panic!("{}: the fixture file lists no cases", path.display()))
        .iter()
        .map(|case| Case {
            id: case["id"]
                .as_str()
                .unwrap_or_else(|| panic!("{}: a case has no id", path.display()))
                .to_owned(),
            case: case.clone(),
        })
        .collect()
}

/// The cases of a group that name the given ability.
pub fn with_ability(group: &str, ability: &str) -> Vec<Case> {
    cases(group)
        .into_iter()
        .filter(|case| case.text("ability") == Some(ability))
        .collect()
}

impl Case {
    /// A byte string of the case: itself when it is UTF-8, base64 otherwise.
    pub fn bytes(&self, field: &str) -> Vec<u8> {
        match &self.case[field] {
            serde_json::Value::String(text) => text.as_bytes().to_vec(),
            serde_json::Value::Object(encoded) => base64::engine::general_purpose::STANDARD
                .decode(
                    encoded["base64"]
                        .as_str()
                        .unwrap_or_else(|| panic!("{}: bad base64", self.label())),
                )
                .unwrap_or_else(|error| panic!("{}: {error}", self.label())),
            _ => panic!("{} has no {field}", self.label()),
        }
    }

    pub fn flag(&self, field: &str) -> bool {
        self.case[field].as_bool().unwrap_or(false)
    }

    pub fn text(&self, field: &str) -> Option<&str> {
        self.case[field].as_str()
    }

    /// What a failure message names the case by.
    pub fn label(&self) -> String {
        format!("conformance/fixtures case {}", self.id)
    }
}

/// A byte string with `\n`, `\r`, `\t` and `\\` escaped, for one line of output.
pub fn escaped(text: &[u8]) -> String {
    let mut escaped = String::new();

    for &byte in text {
        match byte {
            b'\\' => escaped.push_str("\\\\"),
            b'\n' => escaped.push_str("\\n"),
            b'\t' => escaped.push_str("\\t"),
            b'\r' => escaped.push_str("\\r"),
            _ => escaped.push(byte as char),
        }
    }

    escaped
}

/// Prints, for the cases of a group that assert PHP's output, those where the port's output differs:
/// one `MISMATCH` line each with the id, `insert_semicolon`, the input, PHP's output and the port's,
/// escaped. A guard case is made of each.
pub fn print_mismatches(group: &str, field: &str, minify: impl Fn(&Case, &[u8]) -> Vec<u8>) {
    for case in cases(group)
        .iter()
        .filter(|case| case.text("assert").unwrap_or("php") == "php")
    {
        let input = case.bytes(field);
        let php = case.bytes("php");
        let actual = minify(case, &input);

        if actual != php {
            println!(
                "MISMATCH\t{}\t{}\t{}\t{}\t{}",
                case.id,
                u8::from(case.flag("insert_semicolon")),
                escaped(&input),
                escaped(&php),
                escaped(&actual)
            );
        }
    }
}

/// Prints the guard cases of a group whose port's output differs from the output the case gives:
/// one `GUARD` line each with the id and the port's output, escaped.
pub fn print_guards(group: &str, field: &str, minify: impl Fn(&Case, &[u8]) -> Vec<u8>) {
    for case in cases(group)
        .iter()
        .filter(|case| case.text("assert") == Some("rust"))
    {
        let actual = minify(case, &case.bytes(field));

        if actual != case.bytes("rust") {
            println!("GUARD\t{}\t{}", case.id, escaped(&actual));
        }
    }
}
