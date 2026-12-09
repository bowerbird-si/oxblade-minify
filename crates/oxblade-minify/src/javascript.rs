//! The JavaScript minifier, a port of `Fahlisaputra\Minify\Helpers\Javascript::replace`.
//!
//! PHP runs five regular expressions over the script, after an optional semicolon inserter. This is the
//! same work over a token list, so the output is byte for byte PHP's wherever PHP's output is right:
//! whitespace goes around strings, around operators and punctuation, and around removed comments;
//! comments go, except `/*!` and `/*@cc_on`; semicolons before `}` go; quoted object keys and
//! `foo['bar']` lose their brackets.
//!
//! Where PHP's expressions change what the script does, the port keeps the script intact
//! (`design/PLAN.md`, differences D7 to D9):
//!
//! - a line break stays where automatic semicolon insertion needs it: PHP makes `x\n!y` into `x!y`,
//!   `return\n{…}` into `return{…}` and `x++\n(y)` into `x++(y)`;
//! - `+` and `-` signs stay apart (`1 - -1` is not `1--1`), and so do a number and the `.` after it;
//! - removing a comment never joins two tokens (`b\n/* note */var` is not `bvar`);
//! - a string, a template literal and a regular expression are single tokens to the port: their
//!   content is never rewritten, and only the `${…}` parts of a template are minified.
//!
//! Everything works on bytes, as PHP does. The semicolon inserter is PHP's own line heuristic and is as
//! experimental here as it is there.

use std::ops::Range;

/// The deepest nesting of template literals the minifier looks into; deeper ones are left as they are.
const MAX_DEPTH: u8 = 64;

const PUNCT: &[u8] = b"!%&*()-=+[]{}|;:,.<>?/";

/// Keywords after which a `/` starts a regular expression, and after which a line break is
/// insignificant.
const CONTINUATION_KEYWORDS: [&[u8]; 14] = [
    b"return",
    b"typeof",
    b"instanceof",
    b"in",
    b"of",
    b"new",
    b"delete",
    b"void",
    b"case",
    b"do",
    b"else",
    b"throw",
    b"yield",
    b"await",
];

/// Minify a script, as PHP's `Javascript::replace($js, $allowInsertSemicolon)`.
///
/// With `insert_semicolon` PHP's experimental semicolon inserter runs first: a line that doesn't end
/// in a character that continues the statement gets a semicolon.
///
/// ```
/// assert_eq!(oxblade_minify::javascript::replace(b"var a = 1;\nvar b = 2;\n", false), b"var a=1;var b=2;");
/// ```
pub fn replace(js: &[u8], insert_semicolon: bool) -> Vec<u8> {
    let source = if insert_semicolon {
        insert_semicolons(js)
    } else {
        Vec::from(js)
    };

    trim(&rewrite(&lex(&source, 0), 0))
}

/// What PHP's HTML stage does to a script that the JavaScript stage already minified: every
/// whitespace run outside a string, a template and a regular expression becomes one space, and the ends
/// are trimmed. PHP does the same inside literals, which changes them.
pub fn collapse_whitespace(js: &[u8]) -> Vec<u8> {
    trim(&collapse(&lex(js, 0), 0))
}

// ---------------------------------------------------------------------------------------------------------------
// Tokens

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// ASCII whitespace.
    Whitespace,
    /// A comment: kept when it starts with `/*!` or `/*@cc_on`; a line comment when it starts with `//`.
    Comment { kept: bool, line: bool },
    /// A quoted string.
    Str,
    /// A template literal, from backtick to backtick.
    Template,
    /// A regular expression literal.
    Regex,
    /// One character of `PUNCT`.
    Punct,
    /// An identifier, a keyword or a number.
    Word,
    /// Any other character.
    Other,
}

#[derive(Debug, Clone, Copy)]
struct Tok<'a> {
    kind: Kind,
    text: &'a [u8],
}

fn is_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')
}

fn is_quote(byte: u8) -> bool {
    byte == b'"' || byte == b'\''
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

fn is_line_terminator(byte: u8) -> bool {
    byte == b'\n' || byte == b'\r'
}

fn same(text: &[u8], literal: &[u8]) -> bool {
    text == literal
}

fn is_any(text: &[u8], literals: &[&[u8]]) -> bool {
    literals.iter().any(|literal| same(text, literal))
}

fn is_numeric(token: Tok<'_>) -> bool {
    token.kind == Kind::Word && token.text.first().is_some_and(u8::is_ascii_digit)
}

/// PHP's `trim()`: the bytes without the whitespace at both ends.
fn trim(text: &[u8]) -> Vec<u8> {
    let (start, end) = trim_range(text);

    text[start..end].to_vec()
}

/// Where `trim()` starts and ends in `text`.
fn trim_range(text: &[u8]) -> (usize, usize) {
    fn trimmed(byte: u8) -> bool {
        matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0 | b'\x0b')
    }

    let start = text.iter().position(|&byte| !trimmed(byte)).unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|&byte| !trimmed(byte))
        .map_or(start, |at| at + 1);

    (start, end)
}

/// The first line break of a whitespace run: `\r\n`, `\r` or `\n`.
fn first_line_terminator(run: &[u8]) -> Option<&'static [u8]> {
    let at = run.iter().position(|&byte| is_line_terminator(byte))?;

    Some(match (run[at], run.get(at + 1)) {
        (b'\r', Some(b'\n')) => b"\r\n",
        (b'\r', _) => b"\r",
        _ => b"\n",
    })
}

/// Where the string that starts at `at` ends, exclusive. `None` when no closing quote follows.
fn string_end(text: &[u8], at: usize) -> Option<usize> {
    let quote = text[at];
    let mut cursor = at + 1;

    while cursor < text.len() {
        match text[cursor] {
            b'\\' => cursor += 2,
            byte if byte == quote => return Some(cursor + 1),
            _ => cursor += 1,
        }
    }

    None
}

/// Where the block comment that starts at `at` ends, exclusive. `None` when no `*/` follows.
fn block_comment_end(text: &[u8], at: usize) -> Option<usize> {
    text[at + 2..]
        .windows(2)
        .position(|window| window == b"*/")
        .map(|offset| at + 2 + offset + 2)
}

/// Where the regular expression that starts at `at` ends, exclusive, flags included. `None` when no
/// closing slash follows on the same line, or when a word character follows the flags, which makes it
/// a division.
fn regex_end(text: &[u8], at: usize) -> Option<usize> {
    let mut cursor = at + 1;
    let mut class = false;

    while cursor < text.len() {
        match text[cursor] {
            b'\\' => cursor += 2,
            byte if is_line_terminator(byte) => return None,
            b'[' => {
                class = true;
                cursor += 1;
            }
            b']' => {
                class = false;
                cursor += 1;
            }
            b'/' if !class => {
                let end = cursor + 1;
                let flags = end
                    + text[end..]
                        .iter()
                        .take_while(|byte| byte.is_ascii_alphabetic())
                        .count();

                return (!text.get(flags).is_some_and(|&byte| is_word(byte))).then_some(flags);
            }
            _ => cursor += 1,
        }
    }

    None
}

/// Where the template literal that starts at `at` ends, exclusive. `None` when it isn't closed.
fn template_end(text: &[u8], at: usize, depth: u8) -> Option<usize> {
    if depth >= MAX_DEPTH {
        return None;
    }

    let mut cursor = at + 1;

    while cursor < text.len() {
        match text[cursor] {
            b'\\' => cursor += 2,
            b'`' => return Some(cursor + 1),
            b'$' if text.get(cursor + 1) == Some(&b'{') => cursor = expression_end(text, cursor + 2, depth)?,
            _ => cursor += 1,
        }
    }

    None
}

/// Where the `${` expression that starts at `at` ends, exclusive: after its closing brace.
fn expression_end(text: &[u8], at: usize, depth: u8) -> Option<usize> {
    let mut cursor = at;
    let mut braces = 1usize;
    let mut previous: Option<u8> = None;

    while cursor < text.len() {
        let byte = text[cursor];

        match byte {
            b'{' => braces += 1,
            b'}' => {
                braces -= 1;

                if braces == 0 {
                    return Some(cursor + 1);
                }
            }
            b'`' => cursor = template_end(text, cursor, depth + 1)? - 1,
            _ if is_quote(byte) => cursor = string_end(text, cursor)? - 1,
            b'/' if text.get(cursor + 1) == Some(&b'*') => cursor = block_comment_end(text, cursor)? - 1,
            b'/' if text.get(cursor + 1) == Some(&b'/') => {
                cursor += text[cursor..]
                    .iter()
                    .position(|&byte| is_line_terminator(byte))
                    .unwrap_or(text.len() - cursor)
                    - 1;
            }
            b'/' if starts_expression(previous) => cursor = regex_end(text, cursor)? - 1,
            _ => {}
        }

        if !is_ws(byte) {
            previous = Some(byte);
        }
        cursor += 1;
    }

    None
}

/// Whether a `/` after `previous` starts a regular expression rather than a division.
fn starts_expression(previous: Option<u8>) -> bool {
    !previous.is_some_and(|byte| is_word(byte) || matches!(byte, b')' | b']'))
}

/// Where a scan that starts at a position of a script ends: the next closing quote of each kind,
/// the next `*/`, and the next `/` outside a character class, for a scan that starts inside a class
/// and for one that doesn't. With these a scan that fails doesn't start again at every byte: a
/// script made of unterminated strings, comments or regular expressions takes linear time.
struct Next {
    quote: [Vec<usize>; 2],
    block: Vec<usize>,
    class: [Vec<usize>; 2],
}

/// No end from this position on.
const NONE: usize = usize::MAX;

fn next(text: &[u8]) -> Next {
    let len = text.len();
    let mut next = Next {
        quote: [vec![NONE; len + 1], vec![NONE; len + 1]],
        block: vec![NONE; len + 1],
        class: [vec![NONE; len + 1], vec![NONE; len + 1]],
    };
    // whether a backslash skips each character: a skipped one is neither a quote, a class sign nor
    // a line break
    let mut escaped = vec![false; len];
    // the backslashes that end right before each character
    let mut backslashes = 0;

    for (at, &byte) in text.iter().enumerate() {
        escaped[at] = backslashes % 2 == 1;
        backslashes = if byte == b'\\' { backslashes + 1 } else { 0 };
    }

    for at in (0..len).rev() {
        let Next { quote, block, class } = &mut next;
        quote[0][at] = quote[0][at + 1];
        quote[1][at] = quote[1][at + 1];
        block[at] = block[at + 1];
        class[0][at] = class[0][at + 1];
        class[1][at] = class[1][at + 1];

        if text[at] == b'*' && text.get(at + 1) == Some(&b'/') {
            block[at] = at + 2;
        }

        if escaped[at] {
            continue;
        }

        match text[at] {
            b'\'' => quote[0][at] = at + 1,
            b'"' => quote[1][at] = at + 1,
            b'[' => class[0][at] = class[1][at + 1],
            b']' => class[1][at] = class[0][at + 1],
            b'/' => class[0][at] = at,
            byte if is_line_terminator(byte) => {
                class[0][at] = NONE;
                class[1][at] = NONE;
            }
            _ => {}
        }
    }

    next
}

/// Splits a script into tokens.
fn lex(source: &[u8], depth: u8) -> Vec<Tok<'_>> {
    let next = next(source);
    let mut tokens = Vec::new();
    let mut cursor = 0;
    // for each open parenthesis whether `if`, `while`, `for` or `with` precedes it, and the same for
    // the parenthesis that closed last: `if (a) /re/.test(a)`
    let mut parens: Vec<bool> = Vec::new();
    let mut closed = false;

    while cursor < source.len() {
        let byte = source[cursor];
        let comment = |kept, line| Kind::Comment { kept, line };
        let (kind, end) = match byte {
            _ if is_ws(byte) => (Kind::Whitespace, cursor + run(source, cursor, is_ws)),
            b'/' if source.get(cursor + 1) == Some(&b'/') => (
                comment(false, true),
                cursor
                    + source[cursor..]
                        .iter()
                        .take_while(|&&next| !is_line_terminator(next))
                        .count(),
            ),
            // a construct that never closes is read as code, as PHP's expressions read it
            b'/' if source.get(cursor + 1) == Some(&b'*') => match next.block[cursor + 2] {
                NONE => (Kind::Punct, cursor + 1),
                end => (
                    comment(
                        source[cursor + 2] == b'!' || source[cursor + 2..].starts_with(b"@cc_on"),
                        false,
                    ),
                    end,
                ),
            },
            _ if is_quote(byte) => match next.quote[usize::from(byte == b'"')][cursor + 1] {
                NONE => (Kind::Other, cursor + 1),
                end => (Kind::Str, end),
            },
            b'`' => match template_end(source, cursor, depth) {
                Some(end) => (Kind::Template, end),
                None => (Kind::Other, cursor + 1),
            },
            b'/' if regex_allowed(&tokens, closed) => match next.class[0][cursor + 1] {
                NONE => (Kind::Punct, cursor + 1),
                at => {
                    // the regular expression's flags, and whether a word follows them: a division
                    let flags = at + 1 + run(source, at + 1, |byte| byte.is_ascii_alphabetic());

                    if source.get(flags).is_some_and(|&byte| is_word(byte)) {
                        (Kind::Punct, cursor + 1)
                    } else {
                        (Kind::Regex, flags)
                    }
                }
            },
            _ if is_word(byte) => (Kind::Word, cursor + run(source, cursor, is_word)),
            _ if PUNCT.contains(&byte) => {
                match byte {
                    b'(' => parens.push(
                        previous_word(&tokens)
                            .is_some_and(|word| is_any(word, &[b"if", b"while", b"for", b"with"])),
                    ),
                    b')' => closed = parens.pop().unwrap_or(false),
                    _ => {}
                }
                (Kind::Punct, cursor + 1)
            }
            _ => (Kind::Other, cursor + 1),
        };

        tokens.push(Tok {
            kind,
            text: &source[cursor..end],
        });
        cursor = end;
    }

    tokens
}

fn run(text: &[u8], at: usize, member: fn(u8) -> bool) -> usize {
    text[at..].iter().take_while(|&&byte| member(byte)).count()
}

/// The last token that isn't whitespace or a comment.
fn significant<'a>(tokens: &'a [Tok<'a>]) -> Option<Tok<'a>> {
    tokens.iter().rev().find(|token| !is_gap(token)).copied()
}

fn is_gap(token: &Tok<'_>) -> bool {
    matches!(token.kind, Kind::Whitespace | Kind::Comment { kept: false, .. })
}

/// The first token from `at` that isn't whitespace or a comment.
fn next_significant<'a>(tokens: &'a [Tok<'a>], at: usize) -> Option<Tok<'a>> {
    tokens
        .get(at..)
        .and_then(|rest| rest.iter().find(|token| !is_gap(token)).copied())
}

fn next_significant_at<'a>(tokens: &'a [Tok<'a>], at: usize) -> Option<(usize, Tok<'a>)> {
    tokens[at..]
        .iter()
        .enumerate()
        .find(|(_, token)| !is_gap(token))
        .map(|(offset, token)| (at + offset, *token))
}

fn previous_word<'a>(tokens: &'a [Tok<'a>]) -> Option<&'a [u8]> {
    match significant(tokens)?.kind {
        Kind::Word => Some(significant(tokens)?.text),
        _ => None,
    }
}

fn is_punct(token: &Tok<'_>, literals: &[&[u8]]) -> bool {
    token.kind == Kind::Punct && is_any(token.text, literals)
}

/// Whether a `/` at this point starts a regular expression: at the start of the script, after an
/// operator, after a keyword that takes an expression, or after the parenthesis of `if`, `while`,
/// `for` and `with`.
fn regex_allowed(tokens: &[Tok<'_>], closed: bool) -> bool {
    match significant(tokens) {
        None => true,
        Some(previous) => match previous.kind {
            Kind::Str | Kind::Template | Kind::Regex | Kind::Other => false,
            Kind::Word => is_any(previous.text, &CONTINUATION_KEYWORDS),
            Kind::Punct if same(previous.text, b")") => closed,
            Kind::Punct if same(previous.text, b"]") => false,
            Kind::Punct => true,
            _ => true,
        },
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The rewrite

/// Rewrites a token list as PHP's five expressions do, with the port's guards. `depth` is the template
/// nesting the list sits in.
fn rewrite(tokens: &[Tok<'_>], depth: u8) -> Vec<u8> {
    let headers = header_ends(tokens);
    let braces = value_braces(tokens);
    let mut out = Vec::new();
    let mut cursor = 0;
    let mut last: Option<Tok<'_>> = None;
    let mut before_last: Option<Tok<'_>> = None;
    // where `last` and `before_last` are in `tokens`
    let mut last_at = 0;
    let mut before_last_at = 0;

    while cursor < tokens.len() {
        let gap_start = cursor;

        while tokens.get(cursor).is_some_and(is_gap) {
            cursor += 1;
        }

        let Some(token) = tokens.get(cursor).copied() else {
            break;
        };

        // `;+\}`: a semicolon before a closing brace goes, unless it is the empty statement a
        // construct needs as its body: `if (a);` can't become `if (a)}`
        if is_punct(&token, &[b";"])
            && next_significant(tokens, cursor + 1).is_some_and(|next| is_punct(&next, &[b"}"]))
            && !empty_statement(tokens, cursor, &headers)
        {
            cursor += 1;
            continue;
        }

        // a kept comment is transparent to the guards, which look at the token before it
        let before_at = if matches!(last, Some(last) if matches!(last.kind, Kind::Comment { .. })) {
            before_last_at
        } else {
            last_at
        };

        separator(
            &mut out,
            last,
            before_last,
            token,
            &tokens[gap_start..cursor],
            value_brace_at(tokens, &braces, before_at),
        );

        match token.kind {
            // `([\{,])(')(\d+|[a-z_][a-z0-9_]*)\2(?=\:)`: a quoted key after `{` or `,` loses its quotes
            Kind::Str
                if last.is_some_and(|last| is_punct(&last, &[b"{", b","]))
                    && next_significant(tokens, cursor + 1).is_some_and(|next| is_punct(&next, &[b":"])) =>
            {
                match unquoted_key(token.text) {
                    Some(key) => out.extend_from_slice(key),
                    None => out.extend_from_slice(token.text),
                }
            }
            // `([a-z0-9_\)\]])\[(['"])([a-z_][a-z0-9_]*)\2\]`: `foo['bar']` becomes `foo.bar`
            Kind::Punct
                if same(token.text, b"[")
                    && last.is_some_and(ends_member_access)
                    && next_significant_at(tokens, cursor + 1).is_some_and(|(at, string)| {
                        string.kind == Kind::Str
                            && unquoted_member(string.text).is_some()
                            && next_significant_at(tokens, at + 1)
                                .is_some_and(|(_, after)| is_punct(&after, &[b"]"]))
                    }) =>
            {
                let (string_at, string) = next_significant_at(tokens, cursor + 1).unwrap_or((cursor, token));
                let (after_at, after) = next_significant_at(tokens, string_at + 1).unwrap_or((cursor, token));

                out.push(b'.');
                out.extend_from_slice(unquoted_member(string.text).unwrap_or_default());
                before_last = Some(string);
                before_last_at = string_at;
                last = Some(after);
                last_at = after_at;
                cursor = after_at + 1;
                continue;
            }
            Kind::Template => rewrite_template(token.text, depth, &mut out),
            _ => out.extend_from_slice(token.text),
        }

        before_last = last;
        before_last_at = last_at;
        last = Some(token);
        last_at = cursor;
        cursor += 1;
    }

    out
}

/// Whether a token ends an identifier, a call or an index: what can have `['key']` written after it.
/// A number can't: `0['x']` isn't `0.x`.
fn ends_member_access(token: Tok<'_>) -> bool {
    match token.kind {
        Kind::Word => !is_numeric(token),
        Kind::Punct => is_any(token.text, &[b")", b"]"]),
        _ => false,
    }
}

/// The content of a single-quoted string that PHP writes without quotes: an identifier, or a number
/// that spells its value the same way. `'01'` and a number too long to be exact name other keys
/// once the quotes are gone.
fn unquoted_key(string: &[u8]) -> Option<&[u8]> {
    let content = quoted(string, b'\'')?;
    let identifier = content
        .first()
        .is_some_and(|&byte| byte.is_ascii_alphabetic() || byte == b'_')
        && content[1..]
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_');
    let number = !content.is_empty()
        && content.len() <= 15
        && content.iter().all(|byte| byte.is_ascii_digit())
        && (content.len() == 1 || content[0] != b'0');

    (identifier || number).then_some(content)
}

/// The content of a quoted identifier, the key of `foo['bar']`.
fn unquoted_member(string: &[u8]) -> Option<&[u8]> {
    let content = quoted(string, *string.first()?)?;
    let identifier = content
        .first()
        .is_some_and(|&byte| byte.is_ascii_alphabetic() || byte == b'_')
        && content[1..]
            .iter()
            .all(|&byte| byte.is_ascii_alphanumeric() || byte == b'_');

    identifier.then_some(content)
}

fn quoted(string: &[u8], quote: u8) -> Option<&[u8]> {
    (string.len() >= 2 && string[0] == quote && string[string.len() - 1] == quote)
        .then_some(&string[1..string.len() - 1])
}

/// Writes a template literal: its text as it is, with every `${…}` minified like code.
fn rewrite_template(text: &[u8], depth: u8, out: &mut Vec<u8>) {
    if depth >= MAX_DEPTH {
        out.extend_from_slice(text);
        return;
    }

    out.push(b'`');
    let mut cursor = 1;

    while cursor < text.len() {
        match text[cursor] {
            b'\\' => {
                out.extend_from_slice(&text[cursor..cursor + 2]);
                cursor += 2;
            }
            b'$' if text.get(cursor + 1) == Some(&b'{') => {
                // the template was closed, so the expression ends before the closing backtick
                let end = expression_end(text, cursor + 2, depth).unwrap_or(text.len() - 1);
                out.extend_from_slice(b"${");
                out.extend(rewrite(&lex(&text[cursor + 2..end - 1], depth + 1), depth + 1));
                out.push(b'}');
                cursor = end;
            }
            _ => {
                out.push(text[cursor]);
                cursor += 1;
            }
        }
    }
}

/// What goes between the last significant token and the next one, given the whitespace and the removed
/// comments between them.
fn separator(
    out: &mut Vec<u8>,
    last: Option<Tok<'_>>,
    before_last: Option<Tok<'_>>,
    token: Tok<'_>,
    gap: &[Tok<'_>],
    brace: bool,
) {
    // `^\s*`: nothing before the first token
    let Some(last) = last else {
        return;
    };

    // PHP's first expression: a removed block comment takes the whitespace on both sides with it, a
    // removed line comment the whitespace before it.
    let mut whitespace: Option<&[u8]> = None;
    let mut drop_next = false;
    let mut line_break: Option<&'static [u8]> = None;
    let mut removed = false;
    // the line break after a removed line comment stays in PHP's text, so what follows it decides
    let mut after_line_comment = false;

    for in_gap in gap {
        match in_gap.kind {
            Kind::Whitespace => {
                if drop_next {
                    drop_next = false;
                } else {
                    whitespace = Some(in_gap.text);
                }

                line_break = line_break.or_else(|| first_line_terminator(in_gap.text));
            }
            Kind::Comment { kept: false, line } => {
                whitespace = None;
                removed = true;
                drop_next = !line;
                after_line_comment = line;
                // a line break inside a block comment ends a statement too
                line_break = line_break.or_else(|| first_line_terminator(in_gap.text));
            }
            _ => {}
        }
    }

    // PHP's second expression: whitespace next to a string or to punctuation goes. A regular
    // expression and a kept comment start with `/`, which is punctuation. After a removed line
    // comment a string before the run doesn't count: the first expression had already passed the
    // string when it took the comment.
    let string_before_comment = after_line_comment && last.kind == Kind::Str;
    let php_removes = matches!(
        token.kind,
        Kind::Str | Kind::Punct | Kind::Regex | Kind::Comment { .. }
    ) || (matches!(last.kind, Kind::Str | Kind::Punct) && !string_before_comment);

    // a kept comment is transparent to the guards, which look at the tokens around it
    let before = match last.kind {
        Kind::Comment { .. } => before_last,
        _ => Some(last),
    };

    // a line break that only a removed comment held is the one a statement ends at
    let kept_break = line_break.is_some()
        && whitespace.is_some_and(|run| first_line_terminator(run).is_none())
        && asi_hazard(before, token, true, brace);

    if kept_break {
        out.extend_from_slice(line_break.unwrap_or(b" "));
    } else if !php_removes {
        out.extend_from_slice(whitespace.unwrap_or_default());
    } else if let Some(run) = whitespace {
        let glue = needs_separator(before, token) || number_dot_glue(before, token);
        let line_break = line_break.or_else(|| first_line_terminator(run));

        if glue || asi_hazard(before, token, line_break.is_some(), brace) {
            if let Some(line_break) = line_break {
                out.extend_from_slice(line_break);
            } else if glue {
                out.push(b' ');
            }
        }
    }

    // the port's guard: a removed comment never joins two tokens, nor hides the line break a
    // statement ends at
    if whitespace.is_none()
        && removed
        && (needs_separator(before, token)
            || (line_break.is_some() && asi_hazard(before, token, true, brace)))
    {
        out.extend_from_slice(line_break.unwrap_or(b" "));
    }
}

/// Whether whitespace between two tokens has to stay because PHP's expressions would change the
/// script: automatic semicolon insertion needs the line break.
fn asi_hazard(before: Option<Tok<'_>>, token: Tok<'_>, line_break: bool, brace: bool) -> bool {
    let Some(before) = before else {
        return false;
    };

    // `return`, `throw`, `yield`, `break` and `continue` end their statement at a line break
    if line_break
        && before.kind == Kind::Word
        && is_any(
            before.text,
            &[b"return", b"throw", b"yield", b"break", b"continue"],
        )
    {
        return !is_punct(&token, &[b";", b"}"]);
    }

    // a statement that ends at the line break before another one starts: made a space of,
    // `let a = 1\nlet b = 2` stops being a script
    if line_break && ends_statement(before, brace) && starts_statement(token) {
        return true;
    }

    let starts_expression = match token.kind {
        Kind::Str | Kind::Template | Kind::Regex => true,
        Kind::Punct => is_any(token.text, &[b"(", b"[", b"+", b"-", b"/", b"!", b"~"]),
        _ => false,
    };

    starts_expression
        && match before.kind {
            Kind::Word => !is_any(before.text, &CONTINUATION_KEYWORDS),
            Kind::Str | Kind::Template | Kind::Regex => true,
            Kind::Punct => is_any(before.text, &[b")", b"]", b"}", b"+", b"-"]),
            _ => false,
        }
}

/// Whether a token can end a statement that a line break ends: a literal, an identifier or a
/// keyword that isn't waiting for an operand, the end of a call or an index, or the `}` of an
/// expression (`brace`), which is that of an object literal or of a function expression.
fn ends_statement(token: Tok<'_>, brace: bool) -> bool {
    match token.kind {
        Kind::Str | Kind::Template | Kind::Regex => true,
        Kind::Word => !is_any(token.text, &CONTINUATION_KEYWORDS),
        Kind::Punct => is_any(token.text, &[b")", b"]"]) || (same(token.text, b"}") && brace),
        _ => false,
    }
}

/// Whether a token can start a statement of its own after a line break: anything but a keyword
/// or an operator that continues the statement before.
fn starts_statement(token: Tok<'_>) -> bool {
    match token.kind {
        Kind::Punct => is_any(token.text, &[b"(", b"[", b"{", b"+", b"-", b"/", b"!", b"~"]),
        Kind::Word => !is_any(token.text, &[b"else", b"in", b"instanceof", b"of"]),
        _ => true,
    }
}

/// Whether two `+` or `-` signs would read as one token without the space.
fn signs_glue(before: Option<Tok<'_>>, token: Tok<'_>) -> bool {
    before.is_some_and(|before| is_punct(&before, &[b"+", b"-"])) && is_punct(&token, &[b"+", b"-"])
}

/// Whether a number and the `.` after it would read as one number without the space.
fn number_dot_glue(before: Option<Tok<'_>>, token: Tok<'_>) -> bool {
    before.is_some_and(is_numeric) && is_punct(&token, &[b"."])
}

/// Whether a removed comment left two tokens that can't be written next to each other.
fn needs_separator(before: Option<Tok<'_>>, token: Tok<'_>) -> bool {
    let Some(before) = before else {
        return false;
    };

    let words = before.kind == Kind::Word && token.kind == Kind::Word;
    let number_and_dot = is_numeric(before) && is_punct(&token, &[b"."]);
    let puncts = before.kind == Kind::Punct
        && token.kind == Kind::Punct
        && (signs_glue(Some(before), token)
            || [(b"/", b"/"), (b"/", b"*"), (b"*", b"/"), (b"?", b".")]
                .iter()
                .any(|(left, right)| same(before.text, &left[..]) && same(token.text, &right[..])));
    // a `/` before a regular expression, a `/` or a `*` would open a comment
    let comment = is_punct(&before, &[b"/"])
        && (token.kind == Kind::Regex
            || matches!(token.kind, Kind::Comment { .. })
            || is_punct(&token, &[b"/", b"*"]));

    words || number_and_dot || puncts || comment
}

/// The words whose parenthesised condition a `)` can close, and those whose body an empty
/// statement can be.
const HEADS: [&[u8]; 6] = [b"if", b"for", b"while", b"with", b"switch", b"catch"];
const BODIES: [&[u8]; 4] = [b"else", b"do", b"try", b"finally"];

/// For each token: whether a `)` there closes the condition of a construct of `HEADS`.
fn header_ends(tokens: &[Tok<'_>]) -> Vec<bool> {
    let mut ends = vec![false; tokens.len()];
    let mut conditions: Vec<bool> = Vec::new();

    for (at, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Punct {
            continue;
        }

        if same(token.text, b"(") {
            conditions.push(statement_head(&tokens[..at]));
        } else if same(token.text, b")") {
            ends[at] = conditions.pop().unwrap_or(false);
        }
    }

    ends
}

/// Whether the semicolon at `at` is the empty statement a construct needs as its body: it follows
/// a word of `BODIES`, or a `)` that closed a condition. `if (a);` can't become `if (a)}`; the last
/// semicolon of `try { g(); }` can go.
fn empty_statement(tokens: &[Tok<'_>], at: usize, headers: &[bool]) -> bool {
    let Some(index) = (0..at)
        .rev()
        .find(|&index| !is_gap(&tokens[index]) && !matches!(tokens[index].kind, Kind::Comment { .. }))
    else {
        return false;
    };

    let before = tokens[index];

    (before.kind == Kind::Word && is_any(before.text, &BODIES))
        || (headers[index] && is_punct(&before, &[b")"]))
        // `label: ;` is the labelled statement itself
        || is_punct(&before, &[b":"])
}

/// Whether the token before the end of `tokens` ends the head of `if`, `for`, `while`, `with`,
/// `switch`, `catch` or `for await`. The walk back stops after 256 tokens, so that a page of
/// tokens that are neither words nor gaps costs no more than a page.
fn statement_head(tokens: &[Tok<'_>]) -> bool {
    let mut words = tokens[tokens.len().saturating_sub(256)..]
        .iter()
        .rev()
        .filter(|token| !is_gap(token) && !matches!(token.kind, Kind::Comment { .. }))
        .filter_map(|token| (token.kind == Kind::Word).then_some(token.text));
    let first = words.next();
    let second = words.next();

    first.is_some_and(|word| is_any(word, &HEADS))
        || (first.is_some_and(|word| same(word, b"await")) && second.is_some_and(|word| same(word, b"for")))
}

/// The last token before `at` that is neither whitespace nor a comment.
fn significant_index(tokens: &[Tok<'_>], at: usize) -> Option<usize> {
    (0..at)
        .rev()
        .find(|&index| !is_gap(&tokens[index]) && !matches!(tokens[index].kind, Kind::Comment { .. }))
}

/// The `(` that the `)` at `close` closes, when it is among the 256 tokens before it.
fn paren_open(tokens: &[Tok<'_>], close: usize) -> Option<usize> {
    let mut depth = 0;

    for at in (close.saturating_sub(256)..close).rev() {
        if tokens[at].kind != Kind::Punct {
        } else if same(tokens[at].text, b")") {
            depth += 1;
        } else if same(tokens[at].text, b"(") {
            if depth == 0 {
                return Some(at);
            }

            depth -= 1;
        }
    }

    None
}

/// Whether nothing, a `;`, a brace, or `else`, `do`, `try` or `finally` comes before the token at
/// `at`: a statement starts there.
fn starts_before(tokens: &[Tok<'_>], at: usize) -> bool {
    match significant_index(tokens, at).map(|index| tokens[index]) {
        None => true,
        Some(token) => {
            (token.kind == Kind::Punct && is_any(token.text, &[b";", b"{", b"}"]))
                || (token.kind == Kind::Word && is_any(token.text, &[b"else", b"do", b"try", b"finally"]))
        }
    }
}

/// Whether a statement starts before the `function` or `class` keyword at `keyword`, or before
/// the `async` before it.
fn declares(tokens: &[Tok<'_>], keyword: usize) -> bool {
    match significant_index(tokens, keyword) {
        Some(index) if tokens[index].kind == Kind::Word && same(tokens[index].text, b"async") => {
            starts_before(tokens, index)
        }
        Some(_) => starts_before(tokens, keyword),
        None => true,
    }
}

/// Whether the function or class whose keyword is the token at `at`, or the one just before it
/// (its name), is declared at the start of a statement rather than used as a value.
fn declared(tokens: &[Tok<'_>], at: usize) -> bool {
    let is_keyword = |index: usize| {
        tokens
            .get(index)
            .is_some_and(|token| token.kind == Kind::Word && is_any(token.text, &[b"function", b"class"]))
    };
    // the keyword itself, or the keyword just before the name
    let Some(keyword) = is_keyword(at)
        .then_some(at)
        .or_else(|| significant_index(tokens, at).filter(|&index| is_keyword(index)))
    else {
        return false;
    };

    declares(tokens, keyword)
}

/// Whether the `(` at `open` is the parameter list of a function, a class or a method that
/// starts a statement or a class member, where a value can't: `function f()`, `m()`, `get x()`,
/// `static async *gen()`. `x = function() {` and `async (a) => {` are values.
fn starts_member(tokens: &[Tok<'_>], open: usize) -> bool {
    let Some(mut at) = significant_index(tokens, open) else {
        return true;
    };

    // the words and the star that can come before the name: `get`, `set`, `static`, `async`, `*`
    while let Some(before) = significant_index(tokens, at) {
        let token = tokens[before];

        if (token.kind == Kind::Word && is_any(token.text, &[b"get", b"set", b"static", b"async"]))
            || is_punct(&token, &[b"*"])
        {
            at = before;
        } else {
            break;
        }
    }

    // the keyword itself, or the keyword before the name
    let keyword = if tokens[at].kind == Kind::Word && is_any(tokens[at].text, &[b"function", b"class"]) {
        at
    } else {
        match significant_index(tokens, at) {
            Some(before)
                if tokens[before].kind == Kind::Word
                    && is_any(tokens[before].text, &[b"function", b"class"]) =>
            {
                before
            }
            _ => return starts_before(tokens, at),
        }
    };

    declares(tokens, keyword)
}

/// For each token: whether a `}` there closes an expression, an object literal or the body of a
/// function expression or of an arrow function, so that a statement can end at a line break after
/// it. The `}` of a block, of a control construct or of a declaration can be followed by anything.
fn value_braces(tokens: &[Tok<'_>]) -> Vec<bool> {
    let mut values = vec![false; tokens.len()];
    // the `{` of each brace that is open, in order
    let mut opens: Vec<usize> = Vec::new();

    for (at, token) in tokens.iter().enumerate() {
        if token.kind != Kind::Punct {
            continue;
        }

        if same(token.text, b"{") {
            opens.push(at);
        } else if same(token.text, b"}")
            && let Some(open) = opens.pop()
        {
            values[at] = value_brace(tokens, open);
        }
    }

    values
}

/// Whether the token at `at` is a `}` that closes an expression.
fn value_brace_at(tokens: &[Tok<'_>], braces: &[bool], at: usize) -> bool {
    tokens.get(at).is_some_and(|token| is_punct(token, &[b"}"])) && braces.get(at).is_some_and(|&value| value)
}

/// Whether the block that starts at the `{` at `at` is the value of an expression: `x = {`,
/// `return {`, `=> {`, `( {` and `, {` open one, where `else {`, `; {` and `if (a) {` open a block.
fn value_brace(tokens: &[Tok<'_>], at: usize) -> bool {
    let Some(before) = significant_index(tokens, at) else {
        return false;
    };
    let token = tokens[before];

    match token.kind {
        Kind::Word => !is_any(token.text, &[b"else", b"do", b"try", b"finally"]) && !declared(tokens, before),
        Kind::Punct => match token.text {
            b")" => match paren_open(tokens, before) {
                // `if (a) {` and `for (;;) {` open a block
                Some(open) if statement_head(&tokens[..open]) => false,
                // and so does the body of a function or class declared at the start of a
                // statement, and of a method
                Some(open) => !starts_member(tokens, open),
                None => false,
            },
            b";" | b"{" | b"}" => false,
            _ => true,
        },
        _ => true,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The HTML stage's effect on a script

/// A whitespace run as the HTML stage writes it: one space, or one line break when it has one.
fn collapsed(run: &[u8]) -> &'static [u8] {
    first_line_terminator(run).unwrap_or(b" ")
}

fn collapse(tokens: &[Tok<'_>], depth: u8) -> Vec<u8> {
    let braces = value_braces(tokens);
    let mut out = Vec::new();
    // the last token that isn't whitespace, and the one before it
    let mut last: Option<usize> = None;
    let mut before_last: Option<usize> = None;
    // the whitespace run that waits for the token after it
    let mut run: Option<&[u8]> = None;

    for (at, token) in tokens.iter().enumerate() {
        if token.kind == Kind::Whitespace {
            run.get_or_insert(token.text);
            continue;
        }

        // a comment is transparent to the guards
        let before = match last {
            Some(last) if matches!(tokens[last].kind, Kind::Comment { .. }) => before_last,
            other => other,
        };

        if let Some(run) = run.take() {
            // a line break stays where automatic semicolon insertion needs it (D7): made a space
            // of, `let a = 1\nlet b = 2` stops being a script
            let hazard = before.is_some_and(|before| {
                asi_hazard(
                    Some(tokens[before]),
                    *token,
                    true,
                    value_brace_at(tokens, &braces, before),
                )
            });

            match first_line_terminator(run).filter(|_| hazard) {
                Some(line_break) => out.extend_from_slice(line_break),
                None => out.push(b' '),
            }
        }

        match token.kind {
            Kind::Comment { .. } => out.extend(collapse_runs(token.text)),
            Kind::Template => collapse_template(token.text, depth, &mut out),
            _ => out.extend_from_slice(token.text),
        }

        before_last = last;
        last = Some(at);
    }

    out
}

fn collapse_runs(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;

    while at < text.len() {
        if is_ws(text[at]) {
            let start = at;
            at += text[at..].iter().take_while(|&&byte| is_ws(byte)).count();
            out.extend_from_slice(collapsed(&text[start..at]));
        } else {
            out.push(text[at]);
            at += 1;
        }
    }

    out
}

fn collapse_template(text: &[u8], depth: u8, out: &mut Vec<u8>) {
    if depth >= MAX_DEPTH {
        out.extend_from_slice(text);
        return;
    }

    out.push(b'`');
    let mut cursor = 1;

    while cursor < text.len() {
        match text[cursor] {
            b'\\' => {
                out.extend_from_slice(&text[cursor..cursor + 2]);
                cursor += 2;
            }
            b'$' if text.get(cursor + 1) == Some(&b'{') => {
                let end = expression_end(text, cursor + 2, depth).unwrap_or(text.len() - 1);
                out.extend_from_slice(b"${");
                out.extend(collapse(&lex(&text[cursor + 2..end - 1], depth + 1), depth + 1));
                out.push(b'}');
                cursor = end;
            }
            _ => {
                out.push(text[cursor]);
                cursor += 1;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The semicolon inserter (Javascript::insertSemicolon)

/// PHP's line heuristic, on the script without its comments: a line that doesn't end in a character
/// that continues the statement gets a semicolon, unless the next non-blank line starts with one that
/// continues it. PHP also strips the line breaks inside template literals; the port keeps them.
fn insert_semicolons(js: &[u8]) -> Vec<u8> {
    let mut text = Vec::with_capacity(js.len());
    // the same bytes with the line breaks inside a string, a template and a regular expression
    // marked, so that only the line breaks of the code split the lines
    let mut code = Vec::with_capacity(js.len());

    for token in lex(js, 0) {
        if matches!(token.kind, Kind::Comment { .. }) {
            continue;
        }

        text.extend_from_slice(token.text);

        let literal = matches!(token.kind, Kind::Str | Kind::Template | Kind::Regex);
        code.extend(
            token
                .text
                .iter()
                .map(|&byte| if literal && byte == b'\n' { b'\x01' } else { byte }),
        );
    }

    let (start, end) = trim_range(&code);
    let mut lines = Vec::new();
    let mut from = start;

    for (at, &byte) in code.iter().enumerate().take(end).skip(start) {
        if byte == b'\n' {
            lines.push(from..at);
            from = at + 1;
        }
    }

    lines.push(from..end);

    // a line without the whitespace at its ends, as PHP's `trim($line)`
    let statement = |line: &Range<usize>| {
        let (from, to) = trim_range(&code[line.clone()]);
        &code[line.start + from..line.start + to]
    };
    let continues = |statement: &[u8]| {
        statement
            .last()
            .is_some_and(|&byte| matches!(byte, b'{' | b'[' | b'(' | b',' | b';' | b':' | b'?' | b'.'))
            || statement.ends_with(b"=>")
    };
    let mut out = Vec::with_capacity(text.len() + lines.len());
    // the first statement after each line that isn't blank, found once: a script of blank lines
    // must not look for it again from every line
    let mut following: Vec<Option<&[u8]>> = vec![None; lines.len() + 1];

    for index in (0..lines.len()).rev() {
        let current = statement(&lines[index]);

        following[index] = if current.is_empty() {
            following[index + 1]
        } else {
            Some(current)
        };
    }

    for (index, line) in lines.iter().enumerate() {
        let current = statement(line);
        let mut insert = !(continues(current) || current.is_empty() || is_any(current, &[b"do", b"else"]));

        if insert && let Some(next) = following[index + 1] {
            let continues_next = next
                .first()
                .is_some_and(|&byte| matches!(byte, b'?' | b':' | b',' | b'.' | b'{' | b'}' | b')' | b']'));
            let after_block =
                current.ends_with(b"}") && (next.starts_with(b"else") || next.starts_with(b"catch"));

            if continues_next || after_block {
                insert = false;
            }
        }

        out.extend_from_slice(&text[line.clone()]);

        if insert {
            out.push(b';');
        }

        if index + 1 < lines.len() {
            out.push(b'\n');
        }
    }

    out
}
