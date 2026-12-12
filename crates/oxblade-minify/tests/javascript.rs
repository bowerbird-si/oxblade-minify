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
        let actual = javascript::replace(&input, insert_semicolon);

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
            expected,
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

/// Where PHP's expressions stop a script from being one, the port keeps the script: the line
/// break a statement ends at, the empty statement a construct needs as its body, a quoted key that
/// would change its value, and the space between a division and what would read as a comment.
#[test]
fn the_script_stays_a_script() {
    for (script, minified) in [
        (&b"let a = 1\nlet b = 2"[..], &b"let a=1\nlet b=2"[..]),
        (b"a = b\nnew X()", b"a=b\nnew X()"),
        (b"a = b\nc", b"a=b\nc"),
        (b"var a = 1;\nvar b = 2;\n", b"var a=1;var b=2;"),
        (b"function f(){ return\n42 }", b"function f(){return\n42}"),
        (b"function f(){ return /* \n */ 42 }", b"function f(){return\n42}"),
        (b"a / /re/.test(b)", b"a/ /re/.test(b)"),
        (b"a / *b", b"a/ *b"),
        (b"x = {'01': 42};", b"x={'01':42};"),
        (b"x = {'1': 42};", b"x={1:42};"),
        (b"function f(){ if(false); }", b"function f(){if(false);}"),
        (b"function f(){ for(;;); }", b"function f(){for(;;);}"),
        (b"try { g(); }", b"try{g()}"),
    ] {
        assert_eq!(
            javascript::replace(script, false),
            minified,
            "{:?}",
            String::from_utf8_lossy(script)
        );
    }
}

/// The HTML stage's pass over a script the JavaScript stage minified keeps the line breaks a
/// statement ends at, where PHP's makes a space: `let a = 1\nlet b = 2` would stop being a script.
#[test]
fn the_html_stage_keeps_the_line_breaks_a_script_needs() {
    for (script, collapsed) in [
        (&b"let a = 1\nlet b = 2"[..], &b"let a = 1\nlet b = 2"[..]),
        (b"function f(){ return\n42 }", b"function f(){ return\n42 }"),
        (b"a = b\nnew X()", b"a = b\nnew X()"),
        (b"a = 1;\n return /* \n */ 2\n", b"a = 1; return /*\n*/ 2"),
        (b"var a = 1;\n  var b = 2;\n", b"var a = 1; var b = 2;"),
        (b"var a = 1;\r\n\r\n  var b = 2;\n", b"var a = 1; var b = 2;"),
        (b"x = `${ 1 +\n 2 }`\n", b"x = `${ 1 + 2}`"),
    ] {
        assert_eq!(
            javascript::collapse_whitespace(script),
            collapsed,
            "{:?}",
            String::from_utf8_lossy(script)
        );
    }

    // through the default pipeline
    let page = b"<html><head></head><body><script>let a = 1\nlet b = 2</script></body></html>";

    assert_eq!(
        oxblade_minify::document::minify(page, &oxblade_minify::document::Options::default()),
        Ok(b"<html><head></head><body><script>let a=1\nlet b=2</script></body></html>".to_vec())
    );
}

/// The neighbours the recheck of the release gate found: a comment's line break before `[`, an
/// object literal or a function expression before the next statement, a labelled empty statement,
/// `for await`, a kept comment after a division, and the `}` of a block, of a declaration or of a
/// method, which needs no line break.
#[test]
fn a_line_break_stays_where_a_statement_ends() {
    for (script, minified) in [
        (
            &b"function f(){ return /*\n*/[42] }"[..],
            &b"function f(){return\n[42]}"[..],
        ),
        (b"x = {a: 1}\nlet y = 2", b"x={a:1}\nlet y=2"),
        (
            b"const f = (a) => {\n  a();\n}\nlet y = 2",
            b"const f=(a)=>{a()}\nlet y=2",
        ),
        (
            b"var f = function () {\n  a();\n}\nlet y = 2",
            b"var f=function(){a()}\nlet y=2",
        ),
        (b"function f(){}\nvar a = 1;", b"function f(){}var a=1;"),
        (b"class A {\n  m() {}\n}\nlet y = 2", b"class A{m(){}}let y=2"),
        (b"while (x) { label: ; }", b"while(x){label:;}"),
        (b"for await (x of y) ;", b"for await(x of y);"),
        (b"a / /*! c */ b", b"a/ /*! c */ b"),
        (
            b"async function f() {\n  a()\n}\nlet y = 2",
            b"async function f(){a()}let y=2",
        ),
        (
            b"class A {\n  static async *gen() {\n    yield x\n  }\n}\nlet y = 2",
            b"class A{static async*gen(){yield x}}let y=2",
        ),
        (
            b"const o = {\n  m() {}\n}\nlet y = 2",
            b"const o={m(){}}\nlet y=2",
        ),
        (
            b"x = function () {\n  a()\n}\nlet y = 2",
            b"x=function(){a()}\nlet y=2",
        ),
    ] {
        assert_eq!(
            javascript::replace(script, false),
            minified,
            "{:?}",
            String::from_utf8_lossy(script)
        );
    }

    for (script, collapsed) in [
        (&b"x = {a: 1}\nlet y = 2"[..], &b"x = {a: 1}\nlet y = 2"[..]),
        (b"function f(){}\nvar a = 1;", b"function f(){} var a = 1;"),
    ] {
        assert_eq!(
            javascript::collapse_whitespace(script),
            collapsed,
            "{:?}",
            String::from_utf8_lossy(script)
        );
    }
}
