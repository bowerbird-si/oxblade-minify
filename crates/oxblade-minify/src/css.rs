//! The CSS minifier, a port of `Fahlisaputra\Minify\Helpers\CSS::replace`.
//!
//! The PHP method runs eleven regular expressions over the stylesheet, after an optional semicolon
//! inserter. Each of them is one pass here, with the same leftmost-first order of alternatives, so the
//! output is byte for byte PHP's wherever PHP's output is right. Where PHP's output is wrong the port
//! keeps the stylesheet intact; `design/PLAN.md` lists those cases as its deliberate difference D10:
//!
//! - a string is one unit to the port, so an escaped quote can't destroy the rest of the rule and the
//!   later passes never rewrite the inside of a string or of a comment;
//! - quotes stay on `@charset` and `grid-template-areas` values, and on a `url()` that isn't a valid
//!   URL token without them;
//! - the value of a custom property is left as it is, apart from whitespace;
//! - a hex run of eight digits or more is left as it is.
//!
//! Everything works on bytes, as PHP does: whitespace is the six ASCII characters PCRE's `\s` matches.

/// Minify a stylesheet, as PHP's `CSS::replace($css, $allowInsertSemicolon)`.
///
/// With `insert_semicolon` the experimental semicolon inserter of PHP runs first: a line that looks
/// like a declaration without its semicolon gets one.
///
/// ```
/// assert_eq!(oxblade_minify::css::replace(b".a { color: #aabbcc; margin: 0 0 0 0; }", false), b".a{color:#abc;margin:0}");
/// ```
pub fn replace(css: &[u8], insert_semicolon: bool) -> Vec<u8> {
    let source = if insert_semicolon {
        insert_semicolons(css)
    } else {
        Vec::from(css)
    };
    let out = pass_remove_comments(&source);
    let out = pass_whitespace(&out);
    let out = pass_zero_units(&out);
    let out = pass_zero_shorthand(&out);
    let out = pass_background_position(&out);
    let out = pass_leading_zeros(&out);
    let out = pass_unquote_strings(&out);
    let out = pass_unquote_urls(&out);
    let out = pass_hex_colours(&out);
    let out = pass_border_none(&out);
    let out = pass_empty_rules(&out);

    trim(&out)
}

/// What PHP's HTML stage does to a stylesheet that the CSS stage already minified: every whitespace
/// run outside a string and a comment becomes one space. PHP does the same inside them, which changes
/// them (D5).
pub fn collapse_whitespace(css: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(css.len());
    let mut open = Open::default();
    let mut cursor = 0;

    while cursor < css.len() {
        if let Some(end) = open.unit_end(css, cursor) {
            out.extend_from_slice(&css[cursor..end]);
            cursor = end;
        } else if is_ws(css[cursor]) {
            out.push(b' ');
            cursor = skip_ws(css, cursor);
        } else {
            out.push(css[cursor]);
            cursor += 1;
        }
    }

    trim(&out)
}

// ---------------------------------------------------------------------------------------------------------------
// Characters and units

fn is_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')
}

fn is_quote(byte: u8) -> bool {
    byte == b'"' || byte == b'\''
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// A byte of a property name: a letter, a digit, `-`, `_`, or anything outside ASCII.
fn is_ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || byte >= 0x80
}

fn lower(byte: u8) -> u8 {
    byte.to_ascii_lowercase()
}

fn starts_with_ci(text: &[u8], at: usize, prefix: &[u8]) -> bool {
    text.len() >= at + prefix.len() && text[at..].iter().zip(prefix).all(|(a, b)| lower(*a) == lower(*b))
}

fn skip_ws(text: &[u8], mut at: usize) -> usize {
    while text.get(at).is_some_and(|&byte| is_ws(byte)) {
        at += 1;
    }
    at
}

/// The byte before `at`, when there is one.
fn before(text: &[u8], at: usize) -> Option<u8> {
    at.checked_sub(1).and_then(|index| text.get(index).copied())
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

/// Where the comment that starts at `at` ends, exclusive. `None` when no `*/` follows.
fn comment_end(text: &[u8], at: usize) -> Option<usize> {
    text[at + 2..]
        .windows(2)
        .position(|window| window == b"*/")
        .map(|offset| at + 2 + offset + 2)
}

/// What the scans over one stylesheet found, so that none of them scans the same bytes twice: where
/// the first string that never closes starts, for each kind of quote, and where the first comment that
/// never closes starts. An unterminated string or comment isn't a unit: PHP's expressions read its text
/// as stylesheet. A quote of the same kind, or a `/*`, that follows the first one never closes either.
#[derive(Default)]
struct Open {
    double: Option<usize>,
    single: Option<usize>,
    comment: Option<usize>,
}

impl Open {
    /// Where the string that starts at `at` ends; `None` when no closing quote follows.
    fn string_end(&mut self, text: &[u8], at: usize) -> Option<usize> {
        let never_closes = match text[at] {
            b'"' => &mut self.double,
            _ => &mut self.single,
        };

        if never_closes.is_some_and(|start| start < at) {
            return None;
        }

        let end = string_end(text, at);

        if end.is_none() {
            *never_closes = Some(at);
        }

        end
    }

    /// Where the string or the closed comment that starts at `at` ends; `None` when neither starts
    /// there.
    fn unit_end(&mut self, text: &[u8], at: usize) -> Option<usize> {
        if is_quote(text[at]) {
            self.string_end(text, at)
        } else if text[at] == b'/' && text.get(at + 1) == Some(&b'*') {
            if self.comment.is_some_and(|start| start < at) {
                return None;
            }

            let end = comment_end(text, at);

            if end.is_none() {
                self.comment = Some(at);
            }

            end
        } else {
            None
        }
    }
}

/// PHP's `trim()`: spaces, tabs, line breaks, NUL and vertical tab at both ends.
fn trim(text: &[u8]) -> Vec<u8> {
    fn trimmed(byte: u8) -> bool {
        matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0 | b'\x0b')
    }

    let start = text.iter().position(|&byte| !trimmed(byte)).unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|&byte| !trimmed(byte))
        .map_or(start, |at| at + 1);

    text[start..end].to_vec()
}

/// Runs `edit` over the bytes that are stylesheet text: outside strings and closed comments, which are
/// copied whole, and, when `values` is given, outside custom property values. `edit` returns how many
/// bytes it consumed; `None` copies one byte.
fn edit_text(
    text: &[u8],
    values: Option<&[bool]>,
    open: &mut Open,
    mut edit: impl FnMut(&[u8], usize, &mut Vec<u8>) -> Option<usize>,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut cursor = 0;

    while cursor < text.len() {
        if let Some(end) = open.unit_end(text, cursor) {
            out.extend_from_slice(&text[cursor..end]);
            cursor = end;
        } else if values.is_some_and(|values| values[cursor]) {
            out.push(text[cursor]);
            cursor += 1;
        } else {
            match edit(text, cursor, &mut out) {
                Some(consumed) => cursor += consumed.max(1),
                None => {
                    out.push(text[cursor]);
                    cursor += 1;
                }
            }
        }
    }

    out
}

/// The end of the line that starts at `start`, exclusive: before its line break or at the end.
fn line_end(text: &[u8], start: usize) -> usize {
    text[start..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(text.len(), |offset| start + offset)
}

/// The colon of a line that starts with letters or whitespace up to a colon; `None` for any other line.
fn declaration_line(line: &[u8]) -> Option<usize> {
    let colon = line.iter().position(|&byte| byte == b':')?;

    line[..colon]
        .iter()
        .all(|&byte| byte.is_ascii_alphabetic() || is_ws(byte) || byte == b'-')
        .then_some(colon)
}

// ---------------------------------------------------------------------------------------------------------------
// The semicolon inserter (CSS::insertSemicolon): two expressions over lines

fn insert_semicolons(css: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(css.len() + 16);
    let mut start = 0;

    // `^[A-Za-z\s\-]+:.+(?<!({|}|;))$`: a line that starts with letters or whitespace up to a colon, has
    // something after the colon and doesn't end in `{`, `}` or `;` gets a semicolon.
    while start < css.len() {
        let end = line_end(css, start);
        let line = &css[start..end];
        out.extend_from_slice(line);

        if declaration_line(line).is_some_and(|colon| {
            colon + 1 < line.len() && !matches!(line.last(), Some(b'{') | Some(b'}') | Some(b';'))
        }) {
            out.push(b';');
        }

        if end < css.len() {
            out.push(b'\n');
        }
        start = end + 1;
    }

    // `^([A-Za-z\s\-]+):(.+)[;]$(\n+|\s+){`: the semicolon goes again when the line ends with it and
    // whitespace and `{` follow.
    let mut kept = Vec::with_capacity(out.len());
    // for each position, the first byte at or after it that isn't whitespace: the whitespace that
    // follows a line isn't skipped again for every line
    let mut text_at = vec![out.len(); out.len() + 1];

    for at in (0..out.len()).rev() {
        text_at[at] = if is_ws(out[at]) { text_at[at + 1] } else { at };
    }

    start = 0;

    while start < out.len() {
        let end = line_end(&out, start);
        let line = &out[start..end];
        let opens_block = end < out.len() && out.get(text_at[end]) == Some(&b'{');
        let closes_declaration = line.last() == Some(&b';')
            && declaration_line(&line[..line.len() - 1]).is_some_and(|colon| colon + 1 < line.len() - 1);

        if opens_block && closes_declaration {
            kept.extend_from_slice(&line[..line.len() - 1]);
        } else {
            kept.extend_from_slice(line);
        }

        if end < out.len() {
            kept.push(b'\n');
        }
        start = end + 1;
    }

    kept
}

// ---------------------------------------------------------------------------------------------------------------
// Pass 1: comments and the ends of the stylesheet

/// `("(…)"|'(…)')|/\*(?!\!)(?>.*?\*\/)|^\s*|\s*$`: comments that don't start with `!` go, so do the
/// whitespace at both ends of the stylesheet. Strings and kept comments are copied whole.
fn pass_remove_comments(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut open = Open::default();
    let mut cursor = skip_ws(text, 0);

    while cursor < text.len() {
        let quote = is_quote(text[cursor]);

        match open.unit_end(text, cursor) {
            // a string is copied whole
            Some(end) if quote => {
                out.extend_from_slice(&text[cursor..end]);
                cursor = end;
            }
            // a comment that doesn't start with `!` goes
            Some(end) if text.get(cursor + 2) != Some(&b'!') => cursor = end,
            _ => {
                out.push(text[cursor]);
                cursor += 1;
            }
        }
    }

    while out.last().is_some_and(|&byte| is_ws(byte)) {
        out.pop();
    }

    out
}

// ---------------------------------------------------------------------------------------------------------------
// Pass 2: whitespace

/// The one expression that removes whitespace. Its alternatives, in order: a string or a comment is
/// copied; whitespace, a semicolon, whitespace and `}` become `}`; whitespace around an attribute
/// operator, `{};,>~` or `!important` goes; whitespace after `(`, `[` and `:` goes; whitespace before
/// `)` and `]` goes; whitespace around a `:` goes unless a `{` follows before any `}` or quote that
/// doesn't open a closed string; whitespace at the start and at the end goes; any other run keeps its
/// first character.
fn pass_whitespace(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut open = Open::default();
    // what `block_ahead` found for each position, so that each byte is scanned once
    let mut ahead = Ahead {
        known: vec![None; text.len() + 1],
        steps: Vec::new(),
    };
    let mut cursor = 0;

    while cursor < text.len() {
        if let Some(end) = open.unit_end(text, cursor) {
            out.extend_from_slice(&text[cursor..end]);
            cursor = end;
            continue;
        }

        let byte = text[cursor];
        let whitespace = is_ws(byte);

        // The alternatives below start with `\s*+`, which takes the whole run and never gives it back.
        let token_at = if whitespace { skip_ws(text, cursor) } else { cursor };

        // `\s*+;\s*+(})\s*+`
        let empty_declaration = (whitespace || byte == b';')
            && text.get(token_at) == Some(&b';')
            && text.get(skip_ws(text, token_at + 1)) == Some(&b'}');

        if empty_declaration {
            out.push(b'}');
            cursor = skip_ws(text, skip_ws(text, token_at + 1) + 1);
        } else if let Some(length) = token_length(text, token_at).filter(|_| whitespace || byte == b';') {
            // `\s*+(…token…)\s*+`
            out.extend_from_slice(&text[token_at..token_at + length]);
            cursor = skip_ws(text, token_at + length);
        } else if whitespace {
            let value = skip_ws(text, token_at + 1);

            // the run's first character is what the last alternative keeps
            match text.get(token_at) {
                // `\s++([]])`
                Some(closing @ (b')' | b']')) => {
                    out.push(*closing);
                    cursor = token_at + 1;
                }
                // `\s++(:)\s*+(?!…{)`: `block_ahead` failing is the negative lookahead holding
                Some(b':') if !block_ahead(text, value, &mut open, &mut ahead) => {
                    out.push(b':');
                    cursor = value;
                }
                // `^\s++` and `\s++\z`
                _ if cursor == 0 || token_at == text.len() => cursor = token_at,
                // `(\s)\s+`: a run keeps its first character; a single character is copied
                _ => {
                    out.push(byte);
                    cursor = if token_at - cursor >= 2 {
                        token_at
                    } else {
                        cursor + 1
                    };
                }
            }
        } else if let Some(length) = token_length(text, cursor) {
            out.extend_from_slice(&text[cursor..cursor + length]);
            cursor = skip_ws(text, cursor + length);
        } else if matches!(byte, b'(' | b'[' | b':') {
            // `([[(:])\s++`: the class holds `[`, `(` and `:`
            out.push(byte);
            cursor = skip_ws(text, cursor + 1);
        } else {
            out.push(byte);
            cursor += 1;
        }
    }

    out
}

/// The length of the token at `at`: `[*$~^|]?=`, one of `{};,>~`, or `!important` at a word boundary.
fn token_length(text: &[u8], at: usize) -> Option<usize> {
    match text.get(at)? {
        b'{' | b'}' | b';' | b',' | b'>' | b'~' | b'=' => Some(1),
        b'*' | b'$' | b'^' | b'|' => (text.get(at + 1) == Some(&b'=')).then_some(2),
        b'!' => (starts_with_ci(text, at, b"!important")
            && !text.get(at + 10).is_some_and(|&byte| is_word(byte)))
        .then_some(10),
        _ => None,
    }
}

/// The negative lookahead of the `:` alternative: does a `{` follow before a `}`, a quote that doesn't
/// open a closed string, or the end?
fn block_ahead(text: &[u8], mut at: usize, open: &mut Open, ahead: &mut Ahead) -> bool {
    // the answer is the same for every position this scan steps on
    ahead.steps.clear();

    let answer = loop {
        match text.get(at) {
            None => break false,
            Some(b'{') => break true,
            Some(b'}') => break false,
            Some(byte) if is_quote(*byte) => match open.string_end(text, at) {
                Some(end) => at = end,
                None => break false,
            },
            Some(_) if ahead.known[at].is_some() => break ahead.known[at].unwrap_or_default(),
            Some(_) => {
                ahead.steps.push(at);
                at += 1;
            }
        }
    };

    for position in ahead.steps.drain(..) {
        ahead.known[position] = Some(answer);
    }

    answer
}

/// What `block_ahead` has found so far: its answer per position, and the positions of the scan in
/// progress.
struct Ahead {
    known: Vec<Option<bool>>,
    steps: Vec<usize>,
}

// ---------------------------------------------------------------------------------------------------------------
// Custom properties

/// Which bytes of a stylesheet are the value of a custom property (`--name: value`).
fn custom_property_values(text: &[u8], open: &mut Open) -> Vec<bool> {
    let mut values = vec![false; text.len()];
    let mut cursor = 0;
    let mut depth = 0usize;
    let mut at_declaration = true;
    let mut custom_name = false;
    let mut in_value = false;
    let mut value_depth = 0usize;

    while cursor < text.len() {
        if let Some(end) = open.unit_end(text, cursor) {
            if in_value {
                values[cursor..end].fill(true);
            }
            cursor = end;
            continue;
        }

        let byte = text[cursor];

        if in_value {
            values[cursor] = true;

            match byte {
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth < value_depth {
                        in_value = false;
                        at_declaration = true;
                    }
                }
                b';' if depth == value_depth => {
                    in_value = false;
                    at_declaration = true;
                }
                _ => {}
            }
        } else {
            match byte {
                b'{' | b'}' | b';' => {
                    depth = if byte == b'{' {
                        depth + 1
                    } else {
                        depth.saturating_sub(1)
                    };
                    at_declaration = true;
                }
                // the first token of a declaration decides whether it is a custom property
                _ if at_declaration && !is_ws(byte) => {
                    custom_name = byte == b'-' && text.get(cursor + 1) == Some(&b'-');
                    at_declaration = false;
                }
                b':' if custom_name => {
                    // the colon that starts the value counts as part of it
                    values[cursor] = true;
                    in_value = true;
                    value_depth = depth;
                }
                _ => {}
            }
        }

        cursor += 1;
    }

    values
}

/// Which bytes of a stylesheet are the value of a declaration: what follows the colon of a
/// property inside a block, up to `;` or `}`. The colon of a selector is followed by a block, and
/// isn't one.
fn declaration_values(text: &[u8], open: &mut Open) -> Vec<bool> {
    let mut values = vec![false; text.len()];
    let mut cursor = 0;
    let mut depth = 0usize;
    // whether what came since the last `;`, `{` or `}` can still be a property's name
    let mut name = true;
    let mut in_value = false;
    // whether whitespace came after the first character of what could still be a name
    let mut spaced = false;

    while cursor < text.len() {
        if let Some(end) = open.unit_end(text, cursor) {
            if in_value {
                values[cursor..end].fill(true);
            }

            name = false;
            cursor = end;
            continue;
        }

        let byte = text[cursor];

        if in_value {
            values[cursor] = true;

            match byte {
                b';' => in_value = false,
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    in_value = false;
                }
                _ => {}
            }
        } else {
            match byte {
                b'{' => {
                    depth += 1;
                    name = true;
                    spaced = false;
                }
                b'}' | b';' => {
                    depth = depth.saturating_sub(usize::from(byte == b'}'));
                    name = true;
                    spaced = false;
                }
                // a property's name is one word: `a b:` is a selector's
                b':' if depth >= 1 && name && !spaced && declaration_ends(text, cursor) => in_value = true,
                _ if is_ws(byte) => spaced |= name,
                _ if !is_ident(byte) => name = false,
                _ => {}
            }
        }

        cursor += 1;
    }

    values
}

/// Whether the declaration whose colon is at `colon` ends before the next block opens. A string
/// and a comment are passed over: a `;` or a `{` inside either isn't a delimiter.
fn declaration_ends(text: &[u8], colon: usize) -> bool {
    let mut at = colon + 1;

    while at < text.len() {
        match text[at] {
            quote if is_quote(quote) => {
                at += 1;

                while at < text.len() && text[at] != quote {
                    at += if text[at] == b'\\' { 2 } else { 1 };
                }

                at += 1;
            }
            b'/' if text.get(at + 1) == Some(&b'*') => {
                at += 2;

                while at < text.len() && !text[at..].starts_with(b"*/") {
                    at += 1;
                }

                at += 2;
            }
            b';' | b'}' => return true,
            b'{' => return false,
            _ => at += 1,
        }
    }

    true
}

// ---------------------------------------------------------------------------------------------------------------
// Passes 3 to 6: numbers

/// Runs `pass` over the bytes that aren't a custom property's value: its bytes are left as they are.
fn outside_values(text: &[u8], pass: impl FnMut(&[u8], usize, &mut Vec<u8>) -> Option<usize>) -> Vec<u8> {
    let mut open = Open::default();
    let values = custom_property_values(text, &mut open);

    edit_text(text, Some(&values), &mut open, pass)
}

/// `(?<=[\s:])(0)(cm|em|ex|in|mm|pc|pt|px|vh|vw|%)`: a zero before a unit becomes `0`.
fn pass_zero_units(text: &[u8]) -> Vec<u8> {
    const UNITS: [&[u8]; 11] = [
        b"cm", b"em", b"ex", b"in", b"mm", b"pc", b"pt", b"px", b"vh", b"vw", b"%",
    ];
    outside_values(text, |text, at, out| {
        if text[at] != b'0' || !before(text, at).is_some_and(|byte| is_ws(byte) || byte == b':') {
            return None;
        }

        UNITS
            .iter()
            .find(|unit| starts_with_ci(text, at + 1, unit))
            .map(|unit| {
                out.push(b'0');
                1 + unit.len()
            })
    })
}

/// The properties whose two zeros are one: each takes the same value for both sides or both axes.
/// In `transform-origin:0 0` and `grid-template-columns:0 0` the second zero is a value of its
/// own, which PHP drops (D10).
const ZERO_SHORTHANDS: [&[u8]; 19] = [
    b"margin",
    b"padding",
    b"border-width",
    b"border-spacing",
    b"inset",
    b"scroll-margin",
    b"scroll-padding",
    b"margin-inline",
    b"margin-block",
    b"padding-inline",
    b"padding-block",
    b"inset-inline",
    b"inset-block",
    b"scroll-margin-inline",
    b"scroll-margin-block",
    b"scroll-padding-inline",
    b"scroll-padding-block",
    b"border-inline-width",
    b"border-block-width",
];

/// `:(0\s+0|0\s+0\s+0\s+0)(?=[;\}]|\!important)`: `:0 0` and `:0 0 0 0` become `:0` in a property
/// whose zeros are one.
fn pass_zero_shorthand(text: &[u8]) -> Vec<u8> {
    let mut open = Open::default();
    let values = custom_property_values(text, &mut open);
    let declarations = declaration_values(text, &mut open);

    edit_text(text, Some(&values), &mut open, move |text, at, out| {
        if text[at] != b':' || !zero_shorthand(text, at, &declarations, false) {
            return None;
        }

        let two = zero_then_zero(text, at + 1)?;
        let four = zero_then_zero(text, skip_ws(text, two));
        let end = match four {
            // four zeros are one only in a property that takes four values
            Some(four) if shorthand_ends(text, four) && zero_shorthand(text, at, &declarations, true) => four,
            _ if shorthand_ends(text, two) => two,
            _ => return None,
        };

        out.extend_from_slice(b":0");
        Some(end - at)
    })
}

/// Whether the colon at `colon` starts the value of a property whose zeros are one: two of them
/// always, four of them when `four` and the property takes four values, as `margin` does and
/// `border-spacing` doesn't.
fn zero_shorthand(text: &[u8], colon: usize, declarations: &[bool], four: bool) -> bool {
    if !declarations.get(colon + 1).is_some_and(|&inside| inside) {
        return false;
    }

    let mut end = colon;

    while end > 0 && is_ws(text[end - 1]) {
        end -= 1;
    }

    let mut start = end;

    while start > 0 && is_ident(text[start - 1]) {
        start -= 1;
    }

    ZERO_SHORTHANDS
        .iter()
        .filter(|property| !four || FOUR_VALUES.iter().any(|takes_four| eq_ci(property, takes_four)))
        .any(|property| eq_ci(&text[start..end], property))
}

/// Where `0`, whitespace, `0` ends when it starts at `at`.
fn zero_then_zero(text: &[u8], at: usize) -> Option<usize> {
    if text.get(at) != Some(&b'0') {
        return None;
    }

    let second = skip_ws(text, at + 1);
    (second > at + 1 && text.get(second) == Some(&b'0')).then_some(second + 1)
}

/// The lookahead of the zero shorthand: `;`, `}` or `!important` follows.
fn shorthand_ends(text: &[u8], at: usize) -> bool {
    matches!(text.get(at), Some(b';') | Some(b'}'))
        || (starts_with_ci(text, at, b"!important") && !text.get(at + 10).is_some_and(|&byte| is_word(byte)))
}

/// `(background-position):0(?=[;\}])`: a zero position becomes `0 0`.
fn pass_background_position(text: &[u8]) -> Vec<u8> {
    const NAME: &[u8] = b"background-position";
    outside_values(text, |text, at, out| {
        let colon = at + NAME.len();

        (starts_with_ci(text, at, NAME)
            && text.get(colon) == Some(&b':')
            && text.get(colon + 1) == Some(&b'0')
            && matches!(text.get(colon + 2), Some(b';') | Some(b'}')))
        .then(|| {
            out.extend_from_slice(&text[at..colon]);
            out.extend_from_slice(b":0 0");
            NAME.len() + 2
        })
    })
}

/// `(?<=[\s:,\-])0+\.(\d+)`: `0.6` becomes `.6`, and so does `00.6`.
fn pass_leading_zeros(text: &[u8]) -> Vec<u8> {
    outside_values(text, |text, at, out| {
        if text[at] != b'0'
            || !before(text, at).is_some_and(|byte| is_ws(byte) || matches!(byte, b':' | b',' | b'-'))
        {
            return None;
        }

        let dot = at + text[at..].iter().take_while(|&&byte| byte == b'0').count();

        if text.get(dot) != Some(&b'.') {
            return None;
        }

        let end = dot
            + 1
            + text[dot + 1..]
                .iter()
                .take_while(|&&byte| byte.is_ascii_digit())
                .count();

        (end > dot + 1).then(|| {
            out.push(b'.');
            out.extend_from_slice(&text[dot + 1..end]);
            end - at
        })
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Passes 7 and 8: quoted values

/// The quoted words that mean something else without their quotes: the keywords every property
/// takes and the generic font families. `'serif'` is a family called serif; `serif` is the browser's.
const QUOTED_WORDS: [&[u8]; 19] = [
    b"inherit",
    b"initial",
    b"unset",
    b"revert",
    b"revert-layer",
    b"default",
    b"none",
    b"serif",
    b"sans-serif",
    b"monospace",
    b"cursive",
    b"fantasy",
    b"system-ui",
    b"ui-serif",
    b"ui-sans-serif",
    b"ui-monospace",
    b"ui-rounded",
    b"math",
    b"emoji",
];

fn is_quoted_word(word: &[u8]) -> bool {
    QUOTED_WORDS.iter().any(|known| eq_ci(word, known))
}

/// The properties of `ZERO_SHORTHANDS` that take four values.
const FOUR_VALUES: [&[u8]; 6] = [
    b"margin",
    b"padding",
    b"border-width",
    b"inset",
    b"scroll-margin",
    b"scroll-padding",
];

/// The properties whose quoted names can read as keywords without the quotes: an animation name
/// that reads as a direction or a timing function, a transition property that reads as a keyword.
const QUOTED_PROPERTIES: [&[u8]; 4] = [
    b"animation",
    b"animation-name",
    b"transition",
    b"transition-property",
];

/// The keywords those quotes protect a name from.
const SHORTHAND_KEYWORDS: [&[u8]; 20] = [
    b"normal",
    b"reverse",
    b"alternate",
    b"alternate-reverse",
    b"none",
    b"forwards",
    b"backwards",
    b"both",
    b"linear",
    b"ease",
    b"ease-in",
    b"ease-out",
    b"ease-in-out",
    b"step-start",
    b"step-end",
    b"running",
    b"paused",
    b"infinite",
    b"all",
    b"left",
];

/// The name of the property whose value the string at `start` is in, when its colon is among the
/// 256 bytes before it.
fn property_of(text: &[u8], start: usize) -> Option<&[u8]> {
    let mut at = start;

    while at > start.saturating_sub(256) && !matches!(text[at - 1], b':' | b';' | b'{' | b'}') {
        at -= 1;
    }

    (at > 0 && text[at - 1] == b':').then(|| {
        let end = at - 1;
        let mut from = end;

        while from > 0 && is_ident(text[from - 1]) {
            from -= 1;
        }

        &text[from..end]
    })
}

/// `(?<!content\:)(['"])([a-z_][a-z0-9\-_]*?)\2(?=[\s\{\}\];,])`: an identifier in quotes loses them,
/// except after `content:` and, in the port, after `@charset`, in `grid-template-areas`, in the
/// value of a property whose keywords mean something else unquoted, and inside a custom property.
fn pass_unquote_strings(text: &[u8]) -> Vec<u8> {
    let mut open = Open::default();
    let values = custom_property_values(text, &mut open);
    // what the walk of `keeps_quotes` ends on for each string it starts from
    let mut kept = vec![None::<bool>; text.len()];
    let mut out = Vec::with_capacity(text.len());
    let mut cursor = 0;

    while cursor < text.len() {
        let Some(end) = open.unit_end(text, cursor) else {
            out.push(text[cursor]);
            cursor += 1;
            continue;
        };

        let content = &text[cursor + 1..end - 1];
        let identifier = content
            .first()
            .is_some_and(|&byte| byte.is_ascii_alphabetic() || byte == b'_')
            && content[1..]
                .iter()
                .all(|&byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
        let followed = text
            .get(end)
            .is_some_and(|&byte| is_ws(byte) || matches!(byte, b'{' | b'}' | b']' | b';' | b','));

        // the port's guard: a quoted keyword keeps its quotes (D10)
        if is_quote(text[cursor])
            && identifier
            && followed
            && !values[cursor]
            && !is_quoted_word(content)
            && !keeps_quotes(text, cursor, &mut kept)
        {
            out.extend_from_slice(content);
        } else {
            out.extend_from_slice(&text[cursor..end]);
        }

        cursor = end;
    }

    out
}

/// Whether the string that starts at `start` is a value of `content:`, `grid-template-areas:` or
/// `@charset`; those keep their quotes. PHP keeps only a `content:` string that follows the colon
/// directly.
///
/// The walk steps back over an earlier string of the same value and goes on from where that string
/// starts, so two walks that meet give the same answer: `kept` remembers it per string start, and
/// a page of many strings takes one walk in all instead of one per string.
fn keeps_quotes(text: &[u8], start: usize, kept: &mut [Option<bool>]) -> bool {
    // every string start whose answer is the one this walk gives
    let mut starts = vec![start];
    let mut at = start;
    // a name quoted in the value of a property where it would read as a keyword
    let end = text[start + 1..]
        .iter()
        .position(|&byte| byte == text[start])
        .map_or(text.len(), |offset| start + 1 + offset);

    if property_of(text, start).is_some_and(|name| QUOTED_PROPERTIES.iter().any(|known| eq_ci(name, known)))
        && SHORTHAND_KEYWORDS
            .iter()
            .any(|keyword| eq_ci(&text[start + 1..end], keyword))
    {
        return true;
    }

    let answer = loop {
        if let Some(known) = kept[at] {
            break known;
        }

        while at > 0 && is_ws(text[at - 1]) {
            at -= 1;
        }

        let Some(previous) = before(text, at) else {
            break false;
        };

        if is_quote(previous) {
            // an earlier string of the same value: step back over it
            let Some(open) = (0..at - 1)
                .rev()
                .find(|&index| text[index] == previous && !escaped(text, index))
            else {
                break false;
            };

            at = open;
            starts.push(at);
        } else if previous == b':' {
            // the port's guard: PHP unquotes the second string of a multi-line grid and of a `content`
            let name_end = at - 1;
            let start = name_end
                - text[..name_end]
                    .iter()
                    .rev()
                    .take_while(|&&byte| is_ident(byte))
                    .count();
            let name = &text[start..name_end];

            break eq_ci(name, b"content") || eq_ci(name, b"grid-template-areas");
        } else {
            break at >= 8
                && starts_with_ci(text, at - 8, b"@charset")
                && !before(text, at - 8).is_some_and(is_ident);
        }
    };

    for position in starts {
        kept[position] = Some(answer);
    }

    answer
}

fn eq_ci(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len() && left.iter().zip(right).all(|(a, b)| lower(*a) == lower(*b))
}

/// Whether the byte at `at` follows an odd number of backslashes.
fn escaped(text: &[u8], at: usize) -> bool {
    text[..at].iter().rev().take_while(|&&byte| byte == b'\\').count() % 2 == 1
}

/// `(\burl\()(['"])([^\s]+?)\3(\))`: the URL in `url("…")` loses its quotes when the result is a valid
/// URL token; PHP also unquotes `url("x(y).png")`, which stops being a URL.
fn pass_unquote_urls(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut open = Open::default();
    let mut cursor = 0;

    while cursor < text.len() {
        let quoted_url = open
            .unit_end(text, cursor)
            .is_none()
            .then(|| quoted_url_at(text, cursor, &mut open))
            .flatten();

        match quoted_url {
            // the text is `url(` (four bytes), the quote, the URL, the quote and `)`
            Some(end) => {
                out.extend_from_slice(&text[cursor..cursor + 4]);
                out.extend_from_slice(&text[cursor + 5..end - 2]);
                out.push(b')');
                cursor = end;
            }
            None => match open.unit_end(text, cursor) {
                Some(end) => {
                    out.extend_from_slice(&text[cursor..end]);
                    cursor = end;
                }
                None => {
                    out.push(text[cursor]);
                    cursor += 1;
                }
            },
        }
    }

    out
}

/// Where the quoted URL that starts at `at` ends, when the port unquotes it: the text is `url("…")`,
/// the quotes are the same, and the URL has no whitespace, quote, parenthesis or backslash.
fn quoted_url_at(text: &[u8], at: usize, open: &mut Open) -> Option<usize> {
    if !starts_with_ci(text, at, b"url(")
        || before(text, at).is_some_and(is_word)
        || !is_quote(*text.get(at + 4)?)
    {
        return None;
    }

    let end = open.string_end(text, at + 4)?;
    let url = &text[at + 5..end - 1];

    (text.get(end) == Some(&b')')
        && !url.is_empty()
        && url
            .iter()
            .all(|&byte| !is_ws(byte) && !matches!(byte, b'(' | b')' | b'"' | b'\'' | b'\\')))
    .then_some(end + 1)
}

// ---------------------------------------------------------------------------------------------------------------
// Passes 9 to 11

/// `(?<=[\s:,\-]\#)([a-f0-6]+)\1([a-f0-6]+)\2([a-f0-9]+)\3`: `#aabbcc` becomes `#abc`. PHP also rewrites
/// longer runs, into colours that don't exist; the port leaves a run of eight digits or more as it is,
/// and shortens a colour in the value of a declaration only: in a selector `#aabbcc` names an
/// element (D10).
fn pass_hex_colours(text: &[u8]) -> Vec<u8> {
    let mut open = Open::default();
    let values = custom_property_values(text, &mut open);
    let declarations = declaration_values(text, &mut open);

    edit_text(text, Some(&values), &mut open, move |text, at, out| {
        // the two-byte lookbehind: whitespace, `:`, `,` or `-`, then `#`
        let hash = at.checked_sub(1)?;
        let lead = before(text, hash)?;

        if text[hash] != b'#'
            || !(is_ws(lead) || matches!(lead, b':' | b',' | b'-'))
            || !text[at].is_ascii_hexdigit()
            || !declarations[hash]
        {
            return None;
        }

        let run = text[at..]
            .iter()
            .take_while(|&&byte| byte.is_ascii_hexdigit())
            .count();

        // three doubled groups take six digits; a seventh stays; the port's guard leaves eight or more
        // alone, where PHP makes a colour that doesn't exist
        if !(6..8).contains(&run) {
            return None;
        }

        let pair = |at: usize| lower(text[at]) == lower(text[at + 1]);
        let low = |at: usize| matches!(lower(text[at]), b'0'..=b'6' | b'a'..=b'f');

        (low(at) && pair(at) && low(at + 2) && pair(at + 2) && low(at + 4) && pair(at + 4)).then(|| {
            for digit in (at..at + 6).step_by(2) {
                out.push(text[digit]);
            }
            6
        })
    })
}

/// `(?<=[\{;])(border|outline):none(?=[;\}\!])`: `none` becomes `0`, case-sensitively.
fn pass_border_none(text: &[u8]) -> Vec<u8> {
    const NAMES: [&[u8]; 2] = [b"border", b"outline"];
    outside_values(text, |text, at, out| {
        if !before(text, at).is_some_and(|byte| matches!(byte, b'{' | b';')) {
            return None;
        }

        NAMES
            .iter()
            .find(|name| text[at..].starts_with(name))
            .and_then(|name| {
                let colon = at + name.len();

                (text.get(colon) == Some(&b':')
                    && text[colon + 1..].starts_with(b"none")
                    && matches!(text.get(colon + 5), Some(b';') | Some(b'}') | Some(b'!')))
                .then(|| {
                    out.extend_from_slice(name);
                    out.extend_from_slice(b":0");
                    name.len() + 5
                })
            })
    })
}

/// `(^|[\{\}])(?:[^\s\{\}]+)\{\}`: a rule with nothing in it goes, together with its selector.
fn pass_empty_rules(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut open = Open::default();
    let mut cursor = 0;

    while cursor < text.len() {
        if let Some(end) = open.unit_end(text, cursor) {
            out.extend_from_slice(&text[cursor..end]);
            cursor = end;
            continue;
        }

        // a selector starts at the beginning of the stylesheet or after a brace; it's measured only
        // there, so that a long selector isn't measured again at every byte
        let brace = matches!(text[cursor], b'{' | b'}');
        let selector = cursor + usize::from(brace);
        let is_selector_byte = |&&byte: &&u8| !is_ws(byte) && !matches!(byte, b'{' | b'}');
        let length = if cursor == 0 || brace {
            text[selector..].iter().take_while(is_selector_byte).count()
        } else {
            0
        };

        if length > 0 && text[selector + length..].starts_with(b"{}") {
            out.extend_from_slice(&text[cursor..selector]);
            cursor = selector + length + 2;
        } else {
            out.push(text[cursor]);
            cursor += 1;
        }
    }

    out
}
