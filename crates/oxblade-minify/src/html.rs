//! The HTML stage: whitespace between tags, comments, and the whitespace-only content of `script` and
//! `style` elements.
//!
//! PHP's `MinifyHtml::replace` runs ten regular expressions over the serialized page and then removes
//! its comments. This module does the same work over tokens, in one of two ways:
//!
//! - [`Policy::Php`] follows PHP's expressions one by one, so the output is byte for byte PHP's
//!   wherever PHP's output is right;
//! - [`Policy::Safe`], the default, decides whitespace by what renders: it stays where it separates
//!   inline content and goes everywhere else.
//!
//! Both leave what PHP damages alone (`design/PLAN.md`, section 4):
//!
//! - the content of `pre`, `listing`, `textarea`, `xmp` and `plaintext`, and attribute values (D2, D11),
//!   to the end of a page that stops inside the element;
//! - the content of `script` and `style` elements: only whitespace-only content goes (D4, D5, D6, D19).
//!   [`crate::document`] hands the stage what the CSS and JavaScript stages made of it;
//! - a removed comment never glues two words or two inline elements and never turns the text next
//!   to it into markup (D3), a comment ends where a browser ends it (D24), and the whitespace
//!   around a kept one is decided as if the comment weren't there (D22).
//! - the content of an element marked `ignore--minify`, whatever the element: its whole subtree stays
//!   as it is, to the end tag that closes it or to the end of the page. PHP honours the attribute on
//!   `script` and `style` only.
//!
//! Everything works on bytes and takes linear time: no search scans a byte twice.

use std::ops::Range;

/// How the stage decides whitespace between tags.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    /// The port's rule. Whitespace stays as one space where it separates inline content: around text,
    /// around inline elements and at their inner edges. It goes everywhere else, whatever its length.
    /// The text of a `title`, `iframe`, `noembed` and `noframes` element stays as it is, and so does
    /// the markup of a page that contains a vertical tab, which isn't whitespace to a browser.
    #[default]
    Safe,
    /// PHP's ten expressions, expression by expression.
    Php,
}

/// The options of the HTML stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// How whitespace between tags is decided.
    pub policy: Policy,
    /// Whether comments go, as `minify.remove_comments` does in PHP. A conditional comment
    /// (`<!--[if …]-->`) always stays.
    pub remove_comments: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            policy: Policy::Safe,
            remove_comments: true,
        }
    }
}

/// Minify the markup of a page: whitespace, comments, and the whitespace-only content of `script` and
/// `style` elements, as PHP's `MinifyHtml::replace` does. The content of `script` and `style` elements
/// stays as it is, and so does the content of an element marked `ignore--minify`.
///
/// ```
/// use oxblade_minify::html::{Options, Policy};
///
/// let page = b"<div>\n  <p>Hello   world</p>\n  <!-- a comment -->\n  <span>a</span> <span>b</span>\n</div>\n";
/// assert_eq!(oxblade_minify::html::replace(page, &Options::default()), b"<div><p>Hello world</p><span>a</span> <span>b</span></div>");
/// assert_eq!(oxblade_minify::html::replace(page, &Options { policy: Policy::Php, remove_comments: false }),
///     b"<div><p>Hello world</p><!-- a comment --><span>a</span> <span>b</span></div>");
/// ```
///
/// An element marked `ignore--minify` keeps its content, whatever the element:
///
/// ```
/// use oxblade_minify::html::Options;
///
/// let page = b"<p>a   b</p><div ignore--minify>\n  <p> c   d </p>\n</div>\n";
/// assert_eq!(oxblade_minify::html::replace(page, &Options::default()), b"<p>a b</p><div ignore--minify>\n  <p> c   d </p>\n</div>");
/// ```
pub fn replace(html: &[u8], options: &Options) -> Vec<u8> {
    let tokens = tokenize(html);

    run(html, options, &tokens, &[])
}

/// A replacement for the content of a `script` or `style` element: what its own stage made of it.
pub(crate) struct Edit {
    pub range: Range<usize>,
    pub text: Vec<u8>,
}

/// The HTML stage over a page whose `script` and `style` contents may be replaced.
pub(crate) fn run(html: &[u8], options: &Options, tokens: &Tokens, edits: &[Edit]) -> Vec<u8> {
    // in document order, to be found by a binary search
    let mut edits = edits.iter().collect::<Vec<_>>();
    edits.sort_by_key(|edit| edit.range.start);

    // a browser doesn't read a vertical tab as whitespace, as PHP's expressions do: under the port's
    // policy a page that has one keeps its markup, and only the other stages' content changes
    if options.policy == Policy::Safe && html.contains(&0x0b) {
        return splice(html, edits);
    }

    let view = View::new(
        html,
        tokens,
        &edits,
        options.remove_comments,
        options.policy == Policy::Safe,
    );

    match options.policy {
        Policy::Safe => safe(&view),
        Policy::Php => php(&view, options.remove_comments),
    }
}

/// `html` with each range replaced by its edit's text.
pub(crate) fn splice<'a>(html: &[u8], edits: impl IntoIterator<Item = &'a Edit>) -> Vec<u8> {
    let mut out = Vec::with_capacity(html.len());
    let mut at = 0;

    for edit in edits {
        out.extend_from_slice(&html[at..edit.range.start]);
        out.extend_from_slice(&edit.text);
        at = edit.range.end;
    }

    out.extend_from_slice(&html[at..]);

    out
}

// ---------------------------------------------------------------------------------------------------------------
// Elements

const RAW_TEXT: [&[u8]; 7] = [
    b"script",
    b"style",
    b"xmp",
    b"iframe",
    b"noembed",
    b"noframes",
    b"noscript",
];
const RCDATA: [&[u8]; 2] = [b"title", b"textarea"];

/// Elements whose content is character data that stays as it is, under both policies.
const PRESERVED: [&[u8]; 4] = [b"textarea", b"xmp", b"plaintext", b"noscript"];

/// Elements whose markup content stays as it is.
const PRE_FORMATTED: [&[u8]; 2] = [b"pre", b"listing"];

/// Elements that render nothing, so whitespace next to them is decided by what surrounds them.
const INVISIBLE: [&[u8]; 8] = [
    b"head",
    b"title",
    b"script",
    b"style",
    b"template",
    b"link",
    b"meta",
    b"base",
];

/// Elements that HTML never gives content.
const VOID: [&[u8]; 14] = [
    b"area", b"base", b"br", b"col", b"embed", b"hr", b"img", b"input", b"link", b"meta", b"param",
    b"source", b"track", b"wbr",
];

/// Elements a browser lays out as a block by default; every other name is inline, custom ones included.
const BLOCK: [&[u8]; 59] = [
    b"address",
    b"article",
    b"aside",
    b"blockquote",
    b"body",
    b"caption",
    b"center",
    b"col",
    b"colgroup",
    b"dd",
    b"details",
    b"dialog",
    b"dir",
    b"div",
    b"dl",
    b"dt",
    b"fieldset",
    b"figcaption",
    b"figure",
    b"footer",
    b"form",
    b"frame",
    b"frameset",
    b"h1",
    b"h2",
    b"h3",
    b"h4",
    b"h5",
    b"h6",
    b"head",
    b"header",
    b"hgroup",
    b"hr",
    b"html",
    b"legend",
    b"li",
    b"main",
    b"menu",
    b"nav",
    b"noframes",
    b"ol",
    b"optgroup",
    b"option",
    b"p",
    b"plaintext",
    b"pre",
    b"search",
    b"section",
    b"summary",
    b"table",
    b"tbody",
    b"td",
    b"tfoot",
    b"th",
    b"thead",
    b"tr",
    b"ul",
    b"xmp",
    b"listing",
];

/// Inline elements whose content is laid out as a block: whitespace at their inner edges doesn't
/// separate inline content.
const INLINE_BLOCK: [&[u8]; 13] = [
    b"button",
    b"select",
    b"object",
    b"iframe",
    b"canvas",
    b"video",
    b"audio",
    b"embed",
    b"textarea",
    b"svg",
    b"math",
    b"meter",
    b"progress",
];

/// The bytes PCRE's `\s` matches, which are HTML's whitespace characters too.
fn is_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn eq(left: &[u8], right: &[u8]) -> bool {
    left.eq_ignore_ascii_case(right)
}

fn is_any(name: &[u8], names: &[&[u8]]) -> bool {
    names.iter().any(|candidate| eq(name, candidate))
}

/// Whether an element sits in the inline flow of its parent.
fn inline_outside(name: &[u8]) -> bool {
    !is_any(name, &BLOCK)
}

/// Whether the children of an element sit in an inline flow of their own.
fn inline_inside(name: &[u8]) -> bool {
    inline_outside(name) && !is_any(name, &INLINE_BLOCK)
}

/// Whether whitespace next to an element's outer edge separates inline content.
fn beside(name: &[u8]) -> bool {
    inline_outside(name) && !eq(name, b"br")
}

/// Whether whitespace after an element's start tag separates inline content: inside a container, and
/// after a void element.
fn inside_after(name: &[u8]) -> bool {
    if is_any(name, &VOID) {
        beside(name)
    } else {
        inline_inside(name)
    }
}

/// The length of the whitespace run that starts at `at`.
fn ws_run(text: &[u8], at: usize) -> usize {
    text[at..].iter().take_while(|&&byte| is_ws(byte)).count()
}

// ---------------------------------------------------------------------------------------------------------------
// Tokens

/// An attribute of a tag: its name and, when it has one, its value without the quotes.
pub(crate) struct Attribute {
    pub name: Range<usize>,
    pub value: Option<Range<usize>>,
}

pub(crate) enum Kind {
    /// Character data between tags, or the content of a raw text, RCDATA or `plaintext` element.
    Text,
    /// A start tag.
    Start {
        name: Range<usize>,
        attributes: Range<usize>,
    },
    /// An end tag.
    End {
        name: Range<usize>,
        attributes: Range<usize>,
    },
    /// A comment. `conditional` when it starts with `[if` and whitespace, which is what PHP keeps;
    /// `closed` is false when no `-->` follows, which makes it text to PHP and a comment to a browser.
    Comment { conditional: bool, closed: bool },
    /// A doctype, a bogus comment or a processing instruction: `<!` or `<?` up to `>`.
    Declaration,
}

pub(crate) struct Part {
    pub kind: Kind,
    pub range: Range<usize>,
}

/// A page split into tokens.
pub(crate) struct Tokens {
    pub parts: Vec<Part>,
    pub attributes: Vec<Attribute>,
}

impl Tokens {
    /// The element name of a start or end tag.
    pub(crate) fn name<'a>(&self, html: &'a [u8], name: &Range<usize>) -> &'a [u8] {
        &html[name.clone()]
    }

    /// The value of the attribute `wanted` of a tag, as it is written.
    pub(crate) fn attribute<'a>(
        &self,
        html: &'a [u8],
        attributes: &Range<usize>,
        wanted: &[u8],
    ) -> Option<&'a [u8]> {
        self.attributes[attributes.clone()]
            .iter()
            .find(|attribute| eq(&html[attribute.name.clone()], wanted))
            .and_then(|attribute| attribute.value.clone())
            .map(|value| &html[value])
    }

    /// Whether the tag has the attribute `wanted`.
    pub(crate) fn has_attribute(&self, html: &[u8], attributes: &Range<usize>, wanted: &[u8]) -> bool {
        self.attributes[attributes.clone()]
            .iter()
            .any(|attribute| eq(&html[attribute.name.clone()], wanted))
    }
}

/// Splits a page into tokens. A `<` that doesn't start a tag is text, and a tag the document ends
/// inside is text too, as in a browser.
pub(crate) fn tokenize(html: &[u8]) -> Tokens {
    let mut tokens = Tokens {
        parts: Vec::new(),
        attributes: Vec::new(),
    };
    let mut cursor = 0;
    // tags the document ends inside: each one's scan read to the end of the page
    let mut unfinished = 0;
    // past the last `>` no tag can close, so a `<` there starts text that runs to the end: the
    // page isn't scanned again for a `>` at every `<`
    let last_gt = html.iter().rposition(|&byte| byte == b'>');

    while cursor < html.len() {
        if html[cursor] == b'<' && last_gt.is_none_or(|at| at < cursor) {
            tokens.parts.push(Part {
                kind: Kind::Text,
                range: cursor..html.len(),
            });
            break;
        }

        if html[cursor] != b'<' || !token(html, cursor, &mut tokens, &mut cursor) {
            // a tag the document ends inside read to the end of the page, and a second one would
            // read to it again, and a third after it: then the rest of the page stays as it is
            let tag = html[cursor] == b'<'
                && html.get(cursor + 1).is_some_and(|byte| {
                    byte.is_ascii_alphabetic()
                        || (*byte == b'/' && html.get(cursor + 2).is_some_and(u8::is_ascii_alphabetic))
                });

            if tag {
                unfinished += 1;

                if unfinished > 1 {
                    tokens.parts.push(Part {
                        kind: Kind::Declaration,
                        range: cursor..html.len(),
                    });
                    break;
                }
            }

            let end = cursor
                + 1
                + html[cursor + 1..]
                    .iter()
                    .position(|&byte| byte == b'<')
                    .unwrap_or(html.len() - cursor - 1);

            tokens.parts.push(Part {
                kind: Kind::Text,
                range: cursor..end,
            });
            cursor = end;
        }
    }

    tokens
}

/// The most elements marked `ignore--minify` the stage keeps open at once. A page can leave the
/// attribute on element after element without closing any; past the cap the later ones don't count.
const IGNORED_LIMIT: usize = 64;

/// The content of each element marked `ignore--minify`: from its start tag to the end tag that
/// closes it, or to the end of the page when none does. It stays as it is, under both policies and
/// in every stage. PHP honours the attribute on `script` and `style` only.
pub(crate) fn ignored_subtrees(html: &[u8], tokens: &Tokens) -> Vec<Range<usize>> {
    /// A marked element that is still open: its name, where its content starts, and how many
    /// elements of the same name are open inside it.
    struct Open<'a> {
        name: &'a [u8],
        start: usize,
        inside: usize,
    }

    let mut ranges = Vec::new();
    let mut open: Vec<Open> = Vec::new();

    for part in &tokens.parts {
        let (name, attributes, starts) = match &part.kind {
            Kind::Start { name, attributes } => (tokens.name(html, name), attributes, true),
            Kind::End { name, attributes } => (tokens.name(html, name), attributes, false),
            _ => continue,
        };

        // an element that never has an end tag has no content to keep
        if is_any(name, &VOID) {
            continue;
        }

        // an end tag closes the innermost open element of its name, so that one closes when nothing
        // of that name is open inside it
        let innermost = open.iter().rposition(|element| eq(element.name, name));
        let closes = !starts && innermost.is_some_and(|index| open[index].inside == 0);

        for element in &mut open {
            if !eq(element.name, name) {
                continue;
            }

            if starts {
                element.inside += 1;
            } else {
                element.inside = element.inside.saturating_sub(1);
            }
        }

        if closes {
            let closed = open.remove(innermost.unwrap_or_default());
            ranges.push(closed.start..part.range.start);
        } else if starts
            && tokens.has_attribute(html, attributes, b"ignore--minify")
            && open.len() < IGNORED_LIMIT
        {
            open.push(Open {
                name,
                start: part.range.end,
                inside: 0,
            });
        }
    }

    ranges.extend(open.drain(..).map(|element| element.start..html.len()));
    ranges
}

/// Reads the tag, comment or declaration that starts at `at`, and moves `cursor` past it: false for a
/// `<` that is text. The content of a raw text or RCDATA element is read with its start tag.
fn token(html: &[u8], at: usize, tokens: &mut Tokens, cursor: &mut usize) -> bool {
    match html.get(at + 1) {
        Some(b'!') if html.get(at + 2) == Some(&b'-') && html.get(at + 3) == Some(&b'-') => {
            // as in a browser: `<!-->` and `<!--->` are whole comments, and any other ends at
            // `-->`, at `--!>`, or at the end of the document
            let (start, end) = match html.get(at + 4) {
                Some(b'>') => (at + 4, Some(at + 5)),
                Some(b'-') if html.get(at + 5) == Some(&b'>') => (at + 4, Some(at + 6)),
                _ => (at + 4, comment_close(html, at + 4)),
            };
            let data = &html[start..end.unwrap_or(html.len())];

            tokens.parts.push(Part {
                kind: Kind::Comment {
                    conditional: data.starts_with(b"[if") && data.get(3).is_some_and(|&byte| is_ws(byte)),
                    closed: end.is_some(),
                },
                range: at..end.unwrap_or(html.len()),
            });
            *cursor = end.unwrap_or(html.len());
        }
        Some(b'!') | Some(b'?') => {
            let end = html[at + 2..]
                .iter()
                .position(|&byte| byte == b'>')
                .map_or(html.len(), |offset| at + 2 + offset + 1);

            tokens.parts.push(Part {
                kind: Kind::Declaration,
                range: at..end,
            });
            *cursor = end;
        }
        Some(&second)
            if second.is_ascii_alphabetic()
                || (second == b'/' && html.get(at + 2).is_some_and(u8::is_ascii_alphabetic)) =>
        {
            let name = at + 1 + usize::from(second == b'/');
            let name_end = name
                + html[name..]
                    .iter()
                    .take_while(|&&byte| !is_ws(byte) && !matches!(byte, b'/' | b'>'))
                    .count();
            let first_attribute = tokens.attributes.len();

            let Some(end) = attributes(html, name_end, tokens) else {
                tokens.attributes.truncate(first_attribute);
                return false;
            };

            let name = name..name_end;
            let attributes = first_attribute..tokens.attributes.len();
            let kind = if second == b'/' {
                Kind::End {
                    name: name.clone(),
                    attributes,
                }
            } else {
                Kind::Start {
                    name: name.clone(),
                    attributes,
                }
            };

            tokens.parts.push(Part { kind, range: at..end });
            *cursor = end;

            if second != b'/' {
                let element = &html[name];
                let content = if eq(element, b"plaintext") {
                    Some(html.len())
                } else if is_any(element, &RAW_TEXT) || is_any(element, &RCDATA) {
                    Some(raw_text_end(html, end, element))
                } else {
                    None
                };

                if let Some(content) = content {
                    tokens.parts.push(Part {
                        kind: Kind::Text,
                        range: end..content,
                    });
                    *cursor = content;
                }
            }
        }
        _ => return false,
    }

    true
}

/// Where the comment whose data starts at `from` ends, past its `-->` or its `--!>`: `None` when the
/// document ends first.
fn comment_close(html: &[u8], from: usize) -> Option<usize> {
    let mut at = from;

    while let Some(offset) = html[at..].iter().position(|&byte| byte == b'-') {
        let dashes = at + offset;
        let run = dashes + html[dashes..].iter().take_while(|&&byte| byte == b'-').count();
        let bang = html.get(run) == Some(&b'!') && html.get(run + 1) == Some(&b'>');

        // two dashes at least close a comment; one is content
        if run - dashes >= 2 && (bang || html.get(run) == Some(&b'>')) {
            return Some(run + 1 + usize::from(bang));
        }

        at = run;
    }

    None
}

/// Where the attributes of the tag whose name ends at `at` end: the position after its `>`. `None`
/// when the document ends inside the tag.
fn attributes(html: &[u8], mut at: usize, tokens: &mut Tokens) -> Option<usize> {
    loop {
        while html.get(at).is_some_and(|&byte| is_ws(byte)) {
            at += 1;
        }

        match html.get(at) {
            Some(b'>') => return Some(at + 1),
            Some(b'/') => {
                at += 1;

                if html.get(at) == Some(&b'>') {
                    return Some(at + 1);
                }
            }
            None => return None,
            Some(_) => {
                let start = at;

                // an `=` where an attribute starts is the first character of its name, as in a
                // browser: a `'` after it doesn't open a value
                at += usize::from(html.get(at) == Some(&b'='));

                while html
                    .get(at)
                    .is_some_and(|&byte| !is_ws(byte) && !matches!(byte, b'=' | b'/' | b'>'))
                {
                    at += 1;
                }

                let name = start..at;

                while html.get(at).is_some_and(|&byte| is_ws(byte)) {
                    at += 1;
                }

                let value = if html.get(at) == Some(&b'=') {
                    at += 1;

                    while html.get(at).is_some_and(|&byte| is_ws(byte)) {
                        at += 1;
                    }

                    match html.get(at) {
                        Some(quote @ (b'"' | b'\'')) => {
                            at += 1;
                            let start = at;

                            while html.get(at).is_some_and(|&byte| byte != *quote) {
                                at += 1;
                            }

                            html.get(at)?;

                            at += 1;
                            Some(start..at - 1)
                        }
                        // a `>` where a value should be ends the tag, as in a browser
                        Some(b'>') => return Some(at + 1),
                        None => None,
                        Some(_) => {
                            let start = at;

                            while html.get(at).is_some_and(|&byte| !is_ws(byte) && byte != b'>') {
                                at += 1;
                            }

                            Some(start..at)
                        }
                    }
                } else {
                    None
                };

                tokens.attributes.push(Attribute { name, value });
            }
        }
    }
}

/// Where the element whose content is raw text or RCDATA ends: the `<` of its end tag, or the end of
/// the document when there is none.
fn raw_text_end(html: &[u8], from: usize, name: &[u8]) -> usize {
    if eq(name, b"script") {
        return script_end(html, from);
    }

    let mut at = from;

    while let Some(offset) = html[at..].iter().position(|&byte| byte == b'<') {
        let start = at + offset;
        let after = start + 2;
        let candidate = html.get(after..after + name.len());

        if html.get(start + 1) == Some(&b'/')
            && candidate.is_some_and(|candidate| eq(candidate, name))
            && html
                .get(after + name.len())
                .is_none_or(|&byte| is_ws(byte) || matches!(byte, b'/' | b'>'))
        {
            return start;
        }

        at = start + 1;
    }

    html.len()
}

/// Where a `script` element's content ends: the `<` of its end tag, as in a browser. A `<!--`
/// inside the script changes nothing for `</script`, unless a `<script` inside that comment opened
/// the element a second time: then `</script` only closes that, and the element runs on to the
/// next one.
fn script_end(html: &[u8], from: usize) -> usize {
    let mut at = from;
    // whether `<!--` opened a comment, and whether `<script` opened the element again inside it
    let (mut comment, mut again) = (false, false);
    let script = |at: usize| {
        html.get(at..at + 6)
            .is_some_and(|name| name.eq_ignore_ascii_case(b"script"))
            && html
                .get(at + 6)
                .is_none_or(|&byte| is_ws(byte) || matches!(byte, b'/' | b'>'))
    };

    while let Some(offset) = html[at..]
        .iter()
        .position(|&byte| byte == b'<' || (comment && byte == b'-'))
    {
        let start = at + offset;

        if html[start] == b'-' {
            // `-->` closes the comment, a second dash before `>`: `-!>`, `--!>` and `->` don't
            let closed = start > from && html[start - 1] == b'-' && html.get(start + 1) == Some(&b'>');

            if closed {
                comment = false;
                again = false;
            }

            at = if closed { start + 2 } else { start + 1 };
            continue;
        }

        match html.get(start + 1) {
            Some(b'/') if script(start + 2) => {
                if again {
                    again = false;
                } else {
                    return start;
                }
            }
            Some(byte) if byte.is_ascii_alphabetic() => {
                if comment && script(start + 1) {
                    again = true;
                }
            }
            Some(b'!') if html.get(start + 2..start + 4).is_some_and(|next| next == b"--") => {
                // `<!-->` is closed as soon as it opens
                comment = html.get(start + 4) != Some(&b'>');
                at = start + 4;
                continue;
            }
            _ => {}
        }

        at = start + 1;
    }

    html.len()
}

// ---------------------------------------------------------------------------------------------------------------
// What each token is to whitespace

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Whitespace-only character data.
    Whitespace,
    /// A token that renders nothing and stays: an invisible element's tag, a comment that stays, a
    /// declaration. Whitespace around it is decided by what surrounds it.
    Transparent,
    /// The content of a `script` or `style` element that stays, as it is or as its edit has it.
    Opaque,
    /// A comment that goes, or whitespace-only `script` or `style` content.
    Removed,
    /// Text with content, or the tag of an element that renders.
    Content,
    /// Content that stays as it is: of `pre`, `listing`, `textarea`, `xmp` or `plaintext`.
    Preserved,
    /// A token inside the content of a `pre` or `listing` element.
    Covered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Class {
    Text,
    Start(Range<usize>),
    End(Range<usize>),
}

/// A page with everything the two policies need to know about its tokens.
struct View<'a> {
    html: &'a [u8],
    tokens: &'a Tokens,
    roles: Vec<Role>,
    classes: Vec<Class>,
    /// The bytes a preserved token writes.
    verbatim: Vec<Range<usize>>,
    /// For each token, the edit that replaces it.
    edits: Vec<Option<&'a Edit>>,
    /// Whether inline content precedes each token.
    inline_before: Vec<bool>,
    /// Whether inline content starts at each token, or after it when the token renders nothing.
    inline_after: Vec<bool>,
    /// Whether inline content starts after each token: at the next token that renders, or nowhere
    /// when the page ends first.
    followed_by_inline: Vec<bool>,
    /// Whether the text of a `title`, `iframe`, `noembed` and `noframes` element stays as it is,
    /// under the port's policy. Inside `svg` and `math` a browser reads a `title` as markup, whose
    /// attribute values must not change, and the tokenizer can't tell the two apart; the text of
    /// the other three a browser shows to none. PHP's policy reads them as PHP does.
    keep_text: bool,
}

impl<'a> View<'a> {
    fn new(
        html: &'a [u8],
        tokens: &'a Tokens,
        edits: &'a [&'a Edit],
        remove_comments: bool,
        keep_text: bool,
    ) -> Self {
        let count = tokens.parts.len();
        let mut view = View {
            html,
            tokens,
            roles: vec![Role::Covered; count],
            classes: vec![Class::Text; count],
            verbatim: vec![0..0; count],
            edits: vec![None; count],
            inline_before: vec![false; count],
            inline_after: vec![false; count],
            followed_by_inline: vec![false; count],
            keep_text,
        };

        view.find_roles(edits, remove_comments);

        let mut inline = false;

        for index in 0..count {
            view.inline_before[index] = inline;
            inline = view.state_after(index).unwrap_or(inline);
        }

        let mut followed = false;

        for index in (0..count).rev() {
            view.followed_by_inline[index] = followed;
            inline = view.state_after(index).unwrap_or(inline);
            view.inline_after[index] = inline;
            followed = view
                .state_after(index)
                .map(|_| view.right_inline(index))
                .unwrap_or(followed);
        }

        view
    }

    /// What every token is: which content stays as it is, which tags render nothing, which comments go.
    fn find_roles(&mut self, edits: &'a [&'a Edit], remove_comments: bool) {
        let html = self.html;
        let tokens = self.tokens;

        // the content of `pre` and `listing` elements, and of an element marked `ignore--minify`,
        // which stays as it is
        let mut preserved: Vec<Range<usize>> = Vec::new();
        // A single range covers all nested elements of the same name. Counts match the closing
        // tags without allocating a stack, even beyond the nesting limit in ADR 0006.
        let mut preformatted = [(0usize, 0usize); PRE_FORMATTED.len()];
        for part in &tokens.parts {
            let (name, starts) = match &part.kind {
                Kind::Start { name, .. } => (name, true),
                Kind::End { name, .. } => (name, false),
                _ => continue,
            };
            let name = tokens.name(html, name);
            let Some(index) = PRE_FORMATTED.iter().position(|candidate| eq(name, candidate)) else {
                continue;
            };
            let (depth, start) = &mut preformatted[index];
            if starts {
                if *depth == 0 {
                    *start = part.range.end;
                }
                *depth += 1;
            } else if *depth > 0 {
                *depth -= 1;
                if *depth == 0 {
                    preserved.push(*start..part.range.start);
                }
            }
        }
        preserved.extend(ignored_subtrees(html, tokens));
        preserved.extend(
            preformatted
                .into_iter()
                .filter_map(|(depth, start)| (depth > 0).then_some(start..html.len())),
        );
        preserved.retain(|range: &Range<usize>| !range.is_empty());
        preserved.sort_by_key(|range| range.start);
        let preserved = preserved
            .into_iter()
            .fold(Vec::<Range<usize>>::new(), |mut ranges, range| {
                if let Some(last) = ranges.last_mut().filter(|last| range.start < last.end) {
                    last.end = last.end.max(range.end);
                } else {
                    ranges.push(range);
                }
                ranges
            });

        let mut next_preserved = 0usize;
        let mut covered_until = 0usize;
        let mut templates = 0usize;
        let mut content_of: Option<&'a [u8]> = None;

        for (index, part) in tokens.parts.iter().enumerate() {
            // one token stands for the preserved content that starts with it
            if part.range.start < covered_until {
                self.roles[index] = Role::Covered;
                continue;
            }
            // a range that started inside the one just written, or at the same token, is covered too
            while preserved
                .get(next_preserved)
                .is_some_and(|range| range.start < part.range.start)
            {
                next_preserved += 1;
            }

            if preserved
                .get(next_preserved)
                .is_some_and(|range| range.start == part.range.start)
            {
                self.verbatim[index] = preserved[next_preserved].clone();
                covered_until = preserved[next_preserved].end;
                next_preserved += 1;
                self.roles[index] = Role::Preserved;
                continue;
            }

            let role = match &part.kind {
                Kind::Text => {
                    let bytes = &html[part.range.clone()];

                    match content_of.take() {
                        // a script that isn't JavaScript is a data block, which stays as it is (D19)
                        Some(element)
                            if eq(element, b"script")
                                && !is_javascript(
                                    start_attribute(html, tokens, index, b"type").unwrap_or_default(),
                                ) =>
                        {
                            self.verbatim[index] = part.range.clone();
                            Role::Preserved
                        }
                        // `script` and `style` content: whitespace-only goes, the rest stays
                        Some(element) if eq(element, b"script") || eq(element, b"style") => {
                            self.edits[index] = edits
                                .binary_search_by(|edit| edit.range.start.cmp(&part.range.start))
                                .ok()
                                .map(|found| edits[found])
                                .filter(|edit| edit.range == part.range);

                            if self.edits[index].is_some() {
                                Role::Opaque
                            } else if bytes.iter().all(|&byte| is_ws(byte)) {
                                Role::Removed
                            } else {
                                Role::Opaque
                            }
                        }
                        Some(element)
                            if is_any(element, &PRESERVED)
                                || (self.keep_text
                                    && (eq(element, b"title") || is_any(element, &RAW_TEXT))) =>
                        {
                            self.verbatim[index] = part.range.clone();
                            Role::Preserved
                        }
                        _ if bytes.iter().all(|&byte| is_ws(byte)) => Role::Whitespace,
                        _ => Role::Content,
                    }
                }
                Kind::Start { name, .. } => {
                    let element = tokens.name(html, name);

                    if is_any(element, &RAW_TEXT) || is_any(element, &RCDATA) || eq(element, b"plaintext") {
                        content_of = Some(element);
                    }

                    if eq(element, b"template") {
                        templates += 1;
                    }

                    if templates > 0 || is_any(element, &INVISIBLE) {
                        Role::Transparent
                    } else {
                        self.classes[index] = Class::Start(name.clone());
                        Role::Content
                    }
                }
                Kind::End { name, .. } => {
                    let element = tokens.name(html, name);

                    if eq(element, b"template") && templates > 0 {
                        templates -= 1;
                    }

                    if templates > 0 || is_any(element, &INVISIBLE) {
                        Role::Transparent
                    } else {
                        self.classes[index] = Class::End(name.clone());
                        Role::Content
                    }
                }
                Kind::Comment { conditional, closed } => {
                    if remove_comments && *closed && !*conditional {
                        Role::Removed
                    } else {
                        Role::Transparent
                    }
                }
                Kind::Declaration => Role::Transparent,
            };

            self.roles[index] = role;
        }
    }

    /// Whether inline content ends with a token: then whitespace after it separates inline content.
    fn left_inline(&self, index: usize) -> bool {
        match &self.classes[index] {
            Class::Text => true,
            Class::Start(name) => inside_after(self.tokens.name(self.html, name)),
            Class::End(name) => beside(self.tokens.name(self.html, name)),
        }
    }

    /// Whether inline content starts with a token: then whitespace before it separates inline content.
    fn right_inline(&self, index: usize) -> bool {
        match &self.classes[index] {
            Class::Text => true,
            Class::Start(name) => beside(self.tokens.name(self.html, name)),
            Class::End(name) => inline_inside(self.tokens.name(self.html, name)),
        }
    }

    /// The inline state a token leaves behind: `None` for a token that renders nothing.
    fn state_after(&self, index: usize) -> Option<bool> {
        match self.roles[index] {
            Role::Content => Some(self.left_inline(index)),
            Role::Preserved => Some(false),
            _ => None,
        }
    }

    /// Whether whitespace at a token separates inline content: inline content before and after.
    fn inline_at(&self, index: usize) -> bool {
        self.inline_before[index] && self.right_inline(index)
    }

    /// Writes a tag with its whitespace runs folded, or a comment or a declaration as it is.
    fn write_token(&self, out: &mut Vec<u8>, index: usize) {
        let range = self.tokens.parts[index].range.clone();
        let values = match &self.tokens.parts[index].kind {
            Kind::Start { attributes, .. } | Kind::End { attributes, .. } => {
                Some(&self.tokens.attributes[attributes.clone()])
            }
            _ => None,
        };

        let Some(values) = values else {
            out.extend_from_slice(&self.html[range]);
            return;
        };

        // attribute values stay as they are
        let mut values = values
            .iter()
            .filter_map(|attribute| attribute.value.clone())
            .peekable();
        let mut at = range.start;

        while at < range.end {
            if values.peek().is_some_and(|value| value.start <= at) {
                let end = values.next().unwrap_or(at..at).end;
                out.extend_from_slice(&self.html[at..end.max(at)]);
                at = end.max(at);
            } else if is_ws(self.html[at]) {
                out.push(b' ');
                at += ws_run(self.html, at);
            } else {
                out.push(self.html[at]);
                at += 1;
            }
        }
    }

    /// The bytes [`Self::write_text`] writes, within the text's range: the text without the run at
    /// its start when no inline content precedes it and without the one at its end when no inline
    /// content follows. The text then starts or ends a block, where a browser shows neither.
    fn span(&self, index: usize) -> Range<usize> {
        let text = &self.html[self.tokens.parts[index].range.clone()];
        let start = usize::from(!self.inline_before[index]) * ws_run(text, 0);
        let mut end = text.len();

        if !self.followed_by_inline[index] {
            while end > start && is_ws(text[end - 1]) {
                end -= 1;
            }
        }

        start..end
    }

    /// Writes text with its whitespace runs folded, without the run it starts with when `skip_lead`.
    fn write_text(&self, out: &mut Vec<u8>, index: usize, skip_lead: bool) {
        let text = &self.html[self.tokens.parts[index].range.clone()];
        let span = self.span(index);
        let mut at = span.start + usize::from(skip_lead) * ws_run(text, span.start);

        while at < span.end {
            if is_ws(text[at]) {
                out.push(b' ');
                at += ws_run(text, at);
            } else {
                out.push(text[at]);
                at += 1;
            }
        }
    }
}

/// Whether a text `<` or `&` followed directly by `next` would read as a tag, a comment or an
/// entity.
fn joins(left: u8, next: u8) -> bool {
    match left {
        b'<' => next.is_ascii_alphanumeric() || matches!(next, b'!' | b'/' | b'?'),
        b'&' => next.is_ascii_alphanumeric() || next == b'#',
        _ => false,
    }
}

/// The entity that shows what a text `<` or `&` shows.
fn entity(byte: u8) -> &'static [u8] {
    if byte == b'<' { b"&lt;" } else { b"&amp;" }
}

/// In the text before a comment that went, the `<` or `&` that the text after it would turn into
/// markup, and whether a browser already reads it as a reference. A `<` opens a tag before a
/// letter, `!`, `/` or `?`, and a `</` before a letter; an `&` opens an entity before a letter, a
/// digit or `#`, and `&am` before `p;` makes one too.
fn markup_start(text: &[u8], next: u8) -> Option<(usize, bool)> {
    match text.last()? {
        b'<' if joins(b'<', next) => return Some((text.len() - 1, false)),
        b'/' if text.len() >= 2 && text[text.len() - 2] == b'<' && next.is_ascii_alphabetic() => {
            return Some((text.len() - 2, false));
        }
        _ => {}
    }

    let run = text
        .iter()
        .rev()
        .take_while(|&&byte| byte.is_ascii_alphanumeric() || byte == b'#')
        .count();
    let amp = text.len().checked_sub(run + 1).filter(|&amp| text[amp] == b'&')?;

    // an `&` that text would complete into a reference is written as an entity; `&copy` and the
    // other names a browser reads without `;` show the same already and stay
    if run == 0 {
        return joins(b'&', next).then_some((amp, false));
    }

    (next.is_ascii_alphanumeric() || next == b';').then_some((amp, is_any(&text[amp + 1..], &LEGACY)))
}

/// Check the actual reference across a text boundary under the safe policy. A name can be at
/// most 32 bytes including its semicolon. Keep an ambiguous prefix apart if another removed
/// comment could expose more name characters.
fn safe_markup_start(text: &[u8], right: &[u8], may_continue: bool) -> Option<(usize, bool)> {
    let (at, legacy) = markup_start(text, *right.first()?)?;
    if text[at] != b'&' {
        return Some((at, legacy));
    }

    let left = &text[at + 1..];
    if left.starts_with(b"#") || (left.is_empty() && right.starts_with(b"#")) {
        // Numeric references have no length bound. A reference already containing digits must
        // keep its delimiter if a removed comment would extend it.
        let numeric = left.strip_prefix(b"#").unwrap_or_default();
        let digit = if numeric.starts_with(b"x") || numeric.starts_with(b"X") {
            numeric.get(1)
        } else {
            numeric.first()
        };
        return Some((at, digit.is_some()));
    }

    const MAX_NAME: usize = 32;
    if left.len() >= MAX_NAME {
        return None;
    }
    let size = right.len().min(MAX_NAME - left.len());
    let mut name = [0; MAX_NAME];
    name[..left.len()].copy_from_slice(left);
    name[left.len()..left.len() + size].copy_from_slice(&right[..size]);
    let joined = &name[..left.len() + size];

    static NAMES: std::sync::LazyLock<Vec<&'static [u8]>> = std::sync::LazyLock::new(|| {
        let mut names: Vec<_> = entities::ENTITIES
            .iter()
            .map(|entity| &entity.entity.as_bytes()[1..])
            .collect();
        names.sort_unstable();
        names
    });
    let old_reference = (1..=left.len()).any(|end| NAMES.binary_search(&&left[..end]).is_ok());
    let new_reference =
        (left.len() + 1..=joined.len()).any(|end| NAMES.binary_search(&&joined[..end]).is_ok());
    let possible_prefix = may_continue
        && size == right.len()
        && NAMES
            .get(NAMES.partition_point(|name| *name < joined))
            .is_some_and(|name| name.starts_with(joined));

    (old_reference || new_reference || possible_prefix).then_some((at, old_reference))
}

/// The character references a browser reads in text without `;` after them. A text that ends
/// with one of their names shows the same whether or not text follows it.
const LEGACY: [&[u8]; 106] = [
    b"AElig", b"AMP", b"Aacute", b"Acirc", b"Agrave", b"Aring", b"Atilde", b"Auml", b"COPY", b"Ccedil",
    b"ETH", b"Eacute", b"Ecirc", b"Egrave", b"Euml", b"GT", b"Iacute", b"Icirc", b"Igrave", b"Iuml", b"LT",
    b"Ntilde", b"Oacute", b"Ocirc", b"Ograve", b"Oslash", b"Otilde", b"Ouml", b"QUOT", b"REG", b"THORN",
    b"Uacute", b"Ucirc", b"Ugrave", b"Uuml", b"Yacute", b"aacute", b"acirc", b"acute", b"aelig", b"agrave",
    b"amp", b"aring", b"atilde", b"auml", b"brvbar", b"ccedil", b"cedil", b"cent", b"copy", b"curren",
    b"deg", b"divide", b"eacute", b"ecirc", b"egrave", b"eth", b"euml", b"frac12", b"frac14", b"frac34",
    b"gt", b"iacute", b"icirc", b"iexcl", b"igrave", b"iquest", b"iuml", b"laquo", b"lt", b"macr", b"micro",
    b"middot", b"nbsp", b"not", b"ntilde", b"oacute", b"ocirc", b"ograve", b"ordf", b"ordm", b"oslash",
    b"otilde", b"ouml", b"para", b"plusmn", b"pound", b"quot", b"raquo", b"reg", b"sect", b"shy", b"sup1",
    b"sup2", b"sup3", b"szlig", b"thorn", b"times", b"uacute", b"ucirc", b"ugrave", b"uml", b"uuml",
    b"yacute", b"yen", b"yuml",
];

/// The value of the attribute named `wanted` of a tag, ASCII case-insensitive.
pub(crate) fn attribute<'a>(html: &'a [u8], tokens: &Tokens, part: &Part, wanted: &[u8]) -> Option<&'a [u8]> {
    let attributes = match &part.kind {
        Kind::Start { attributes, .. } | Kind::End { attributes, .. } => attributes,
        _ => return None,
    };

    tokens.attributes[attributes.clone()]
        .iter()
        .find(|attribute| html[attribute.name.clone()].eq_ignore_ascii_case(wanted))
        .and_then(|attribute| attribute.value.clone())
        .map(|value| &html[value])
}

/// The value of an attribute of the start tag whose content is the token at `index`.
fn start_attribute<'a>(html: &'a [u8], tokens: &'a Tokens, index: usize, wanted: &[u8]) -> Option<&'a [u8]> {
    attribute(html, tokens, tokens.parts.get(index.checked_sub(1)?)?, wanted)
}

/// Where the first `<body` start tag starts.
pub(crate) fn body_start(html: &[u8]) -> Option<usize> {
    let tokens = tokenize(html);

    tokens
        .parts
        .iter()
        .find(|part| matches!(&part.kind, Kind::Start { name, .. } if eq(&html[name.clone()], b"body")))
        .map(|part| part.range.start)
}

/// The MIME types a browser runs as JavaScript, besides `module` and the `+javascript` suffix.
const JAVASCRIPT: [&[u8]; 16] = [
    b"application/ecmascript",
    b"application/javascript",
    b"application/x-ecmascript",
    b"application/x-javascript",
    b"text/ecmascript",
    b"text/javascript",
    b"text/javascript1.0",
    b"text/javascript1.1",
    b"text/javascript1.2",
    b"text/javascript1.3",
    b"text/javascript1.4",
    b"text/javascript1.5",
    b"text/jscript",
    b"text/livescript",
    b"text/x-ecmascript",
    b"text/x-javascript",
];

/// Whether a `script` element's `type` is one a browser runs as JavaScript: none, `module`, a
/// JavaScript MIME type, or one with the `+javascript` suffix.
pub(crate) fn is_javascript(kind: &[u8]) -> bool {
    let essence = kind.split(|&byte| byte == b';').next().unwrap_or_default();
    let start = essence
        .iter()
        .position(|&byte| !is_ws(byte))
        .unwrap_or(essence.len());
    let end = essence
        .iter()
        .rposition(|&byte| !is_ws(byte))
        .map_or(start, |at| at + 1);
    let essence = &essence[start..end];
    let subtype = essence
        .iter()
        .position(|&byte| byte == b'/')
        .map_or(&[][..], |at| &essence[at + 1..]);

    essence.is_empty()
        || eq(essence, b"module")
        || JAVASCRIPT.iter().any(|known| eq(essence, known))
        || (subtype.len() >= 11 && subtype[subtype.len() - 11..].eq_ignore_ascii_case(b"+javascript"))
}

/// The bytes PHP's `trim()` strips.
fn trimmed(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b)
}

/// PHP's `trim()`, in place. The last `protected` bytes stay: they are content the page stops in,
/// such as a `pre` or a script.
fn trim(mut text: Vec<u8>, protected: usize) -> Vec<u8> {
    let start = text.iter().position(|&byte| !trimmed(byte)).unwrap_or(text.len());
    text.drain(..start);

    while protected == 0 && text.last().is_some_and(|&byte| trimmed(byte)) {
        text.pop();
    }

    text
}

// ---------------------------------------------------------------------------------------------------------------
// The port's policy

/// The port's rule: whitespace stays as one space where it separates inline content, and goes
/// everywhere else. Comments that go and invisible tokens take no room, so whitespace is decided
/// across them.
fn safe(view: &View<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(view.html.len());
    // the tokens since the last one that renders, waiting for what comes next
    let mut pending: Vec<usize> = Vec::new();
    // the bytes the last text wrote: at their end can be a `<` or `&` that text written directly
    // after them would turn into markup. Whether the last byte is the run a text ended with,
    // which is the one space between it and the text that follows.
    let mut tail: Range<usize> = 0..0;
    let mut spaced = false;

    for index in 0..view.tokens.parts.len() {
        match view.roles[index] {
            Role::Covered => {}
            Role::Content | Role::Preserved => {
                let written = out.len();
                write_gap(view, &mut out, &mut pending, view.inline_at(index), spaced);

                if written != out.len() {
                    tail = 0..0;
                    spaced = out.last() == Some(&b' ');
                }

                if view.roles[index] == Role::Preserved {
                    let preserved = view.verbatim[index].clone();
                    out.extend_from_slice(&view.html[preserved]);
                    tail = 0..0;
                    spaced = false;
                } else if view.classes[index] == Class::Text {
                    let range = view.tokens.parts[index].range.clone();
                    let span = view.span(index);

                    // a comment that went was all that separated the texts: the byte stays text
                    // and a browser shows the same
                    let right = &view.html[range.start + span.start..range.start + span.end];
                    let may_continue = view.roles.get(index + 1) == Some(&Role::Removed);
                    if let Some((at, legacy)) = safe_markup_start(&out[tail.clone()], right, may_continue) {
                        if legacy {
                            // an empty comment keeps what follows from completing a longer reference
                            out.extend_from_slice(b"<!---->");
                        } else {
                            let at = tail.start + at;
                            let byte = out[at];
                            out.splice(at..at + 1, entity(byte).iter().copied());
                        }
                    }

                    tail = out.len()..out.len();
                    view.write_text(&mut out, index, spaced && span.start < span.end);
                    tail.end = out.len();
                    spaced = out.last() == Some(&b' ');
                } else {
                    view.write_token(&mut out, index);
                    tail = 0..0;
                    spaced = false;
                }
            }
            _ => pending.push(index),
        }
    }

    // nothing follows the last tokens, so their whitespace goes; a text's own last run went with
    // `write_text`, and the content of a `pre` or of a script stays as it is to the end
    write_gap(view, &mut out, &mut pending, false, false);

    out
}

/// Writes the tokens waited for since the last one that renders, with one space where the first
/// whitespace was when `keep`, unless the text before ended with its run (`after_run`). A comment
/// that stays gets a space on each side of it.
fn write_gap(view: &View<'_>, out: &mut Vec<u8>, pending: &mut Vec<usize>, keep: bool, after_run: bool) {
    let comment = |index: usize| matches!(view.tokens.parts[index].kind, Kind::Comment { .. });
    let kept = pending
        .iter()
        .any(|&index| view.roles[index] == Role::Transparent && comment(index));
    let mut spaced = false;

    for &index in pending.iter() {
        let range = view.tokens.parts[index].range.clone();

        match view.roles[index] {
            Role::Whitespace => {
                if keep && (!spaced || kept) && !(after_run && !kept) {
                    out.push(b' ');
                    spaced = true;
                }
            }
            Role::Removed => {}
            Role::Transparent => view.write_token(out, index),
            Role::Opaque => match view.edits[index] {
                Some(edit) => out.extend_from_slice(&edit.text),
                None => out.extend_from_slice(&view.html[range]),
            },
            _ => {}
        }
    }

    pending.clear();
}

// ---------------------------------------------------------------------------------------------------------------
// PHP's policy

/// PHP's ten expressions and its comment removal, over the same protections as the port's policy.
fn php(view: &View<'_>, remove_comments: bool) -> Vec<u8> {
    let text = wrap(&source(view));
    let text = line_breaks(&text);
    let text = edges(&text, remove_comments);
    let text = pairs(&text, remove_comments);
    let text = empty_elements(&text);
    let text = unwrap(&text);
    let text = entities(&text);
    let text = spaces(&text);

    // PHP trims the page; the protected content it may end in stays
    let protected = text.live.iter().rev().take_while(|live| !*live).count();

    if remove_comments {
        trim(comments(&text, view), protected)
    } else {
        trim(text.bytes, protected)
    }
}

/// Text with its protected bytes marked: the expressions never match them, and they are copied as
/// they are.
#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    live: Vec<bool>,
}

impl Buffer {
    /// The byte at `at` as the expressions see it: zero when it is protected or beyond the end.
    fn at(&self, at: usize) -> u8 {
        match (self.bytes.get(at), self.live.get(at)) {
            (Some(&byte), Some(true)) => byte,
            _ => 0,
        }
    }

    fn is_space(&self, at: usize) -> bool {
        is_ws(self.at(at))
    }

    /// The length of the whitespace run that starts at `at`.
    fn ws_run(&self, at: usize) -> usize {
        (at..).take_while(|&index| self.is_space(index)).count()
    }

    fn starts_with(&self, at: usize, prefix: &[u8]) -> bool {
        prefix
            .iter()
            .enumerate()
            .all(|(offset, &byte)| self.at(at + offset) == byte)
    }

    fn push(&mut self, byte: u8, live: bool) {
        self.bytes.push(byte);
        self.live.push(live);
    }

    /// Copies `range` of `text`, protected unless `live`.
    fn copy(&mut self, text: &[u8], range: Range<usize>, live: bool) {
        self.bytes.extend_from_slice(&text[range.clone()]);
        self.live.resize(self.bytes.len(), live);
    }

    /// Copies an attribute value: protected, except for a `/`, which still ends `(<[^\/]*?>)` as it
    /// does for PHP. A tag with a `/` in an attribute isn't an opening tag to the expressions, so the
    /// whitespace after it stays, and it must for the port too.
    fn copy_value(&mut self, text: &[u8], range: Range<usize>) {
        for &byte in &text[range] {
            self.push(byte, byte == b'/');
        }
    }

    /// Copies `range` of `other`.
    fn take(&mut self, other: &Buffer, range: Range<usize>) {
        self.bytes.extend_from_slice(&other.bytes[range.clone()]);
        self.live.extend_from_slice(&other.live[range]);
    }
}

/// What a forward search knows about a range of the text: no stop byte before `stop`, and `found`
/// there.
#[derive(Clone, Copy)]
struct Found {
    start: usize,
    stop: usize,
    found: bool,
}

/// A forward search that never scans a byte twice: what it learned about a range, it reuses.
struct Search {
    stop: fn(&Buffer, usize) -> Option<bool>,
    /// What is known, as ranges in order.
    known: Vec<Found>,
}

impl Search {
    fn new(stop: fn(&Buffer, usize) -> Option<bool>) -> Self {
        Search {
            stop,
            known: Vec::new(),
        }
    }

    /// The first stop byte at or after `from`: `Some` when it is the one looked for.
    fn find(&mut self, text: &Buffer, from: usize) -> Option<usize> {
        let next = self.known.partition_point(|found| found.start <= from);

        if let Some(found) = next
            .checked_sub(1)
            .and_then(|previous| self.known.get(previous))
            .filter(|found| from <= found.stop)
        {
            return found.found.then_some(found.stop);
        }

        let mut at = from;

        loop {
            let reached = self.known.get(next).filter(|found| found.start <= at).copied();

            if let Some(reached) = reached {
                self.known[next] = Found {
                    start: from,
                    ..reached
                };
                return reached.found.then_some(reached.stop);
            }

            if let Some(found) = (self.stop)(text, at) {
                self.known.insert(
                    next,
                    Found {
                        start: from,
                        stop: at,
                        found,
                    },
                );
                return found.then_some(at);
            }

            at += 1;
        }
    }
}

fn stop_at_gt(text: &Buffer, at: usize) -> Option<bool> {
    match text.at(at) {
        _ if at >= text.bytes.len() => Some(false),
        b'>' => Some(true),
        _ => None,
    }
}

/// The end of `(<[^\/]*?>`: a `>` that no `/` precedes.
fn stop_at_open_end(text: &Buffer, at: usize) -> Option<bool> {
    match text.at(at) {
        _ if at >= text.bytes.len() => Some(false),
        b'/' => Some(false),
        b'>' => Some(true),
        _ => None,
    }
}

fn stop_at_comment_end(text: &Buffer, at: usize) -> Option<bool> {
    if at + 2 >= text.bytes.len() {
        Some(false)
    } else if text.starts_with(at, b"-->") {
        Some(true)
    } else {
        None
    }
}

/// Whether the comment at `at` starts with `[if` and whitespace: the kind PHP keeps.
fn conditional(text: &Buffer, at: usize) -> bool {
    text.starts_with(at + 4, b"[if") && text.is_space(at + 7)
}

/// For each position: whether it is the `<` or the `>` of a comment that goes. The expressions leave
/// the whitespace next to such a comment to the comment removal, which decides it by what is on
/// either side (D3); around a comment that stays, and when none goes, they follow PHP.
fn removed_comments(text: &Buffer, remove_comments: bool) -> Vec<bool> {
    let mut marks = vec![false; text.bytes.len()];
    let mut closes = Search::new(stop_at_comment_end);
    let mut at = 0;

    while remove_comments && at < text.bytes.len() {
        match comment_end(text, at, &mut closes) {
            Some(end) if !conditional(text, at) => {
                marks[at] = true;
                marks[end - 1] = true;
                at = end;
            }
            Some(end) => at = end,
            None => at += 1,
        }
    }

    marks
}

/// Where the comment that starts at `at` ends, exclusive. As for PHP's lazy expression, the text
/// of the comment may be empty: `<!-->` and `<!--->` are whole comments.
fn comment_end(text: &Buffer, at: usize, closes: &mut Search) -> Option<usize> {
    if !text.starts_with(at, b"<!--") {
        return None;
    }

    closes.find(text, at + 2).map(|close| close + 3)
}

/// The quoted values of a tag's attributes.
fn quoted_values<'a>(html: &'a [u8], attributes: &'a [Attribute]) -> impl Iterator<Item = Range<usize>> + 'a {
    attributes
        .iter()
        .filter_map(move |attribute| attribute.value.clone())
        .filter(move |value| value.start > 0 && matches!(html[value.start - 1], b'"' | b'\''))
}

/// Writes `range` of a token, with the given ranges protected.
fn write_part(
    out: &mut Buffer,
    html: &[u8],
    range: Range<usize>,
    protected: impl Iterator<Item = Range<usize>>,
) {
    let mut at = range.start;

    for value in protected {
        if value.start > at {
            out.copy(html, at..value.start, true);
        }

        out.copy_value(html, value.clone());
        at = value.end;
    }

    if at < range.end {
        out.copy(html, at..range.end, true);
    }
}

/// The page as PHP's expressions see it: attribute values, preserved content and `script` and `style`
/// content are protected.
fn source(view: &View<'_>) -> Buffer {
    let html = view.html;
    let tokens = view.tokens;
    let mut out = Buffer::default();

    for (index, part) in tokens.parts.iter().enumerate() {
        match (&part.kind, view.roles[index]) {
            (_, Role::Covered) => {}
            (_, Role::Preserved) => out.copy(html, view.verbatim[index].clone(), false),
            (_, Role::Opaque) => match view.edits[index] {
                Some(edit) => out.copy(&edit.text, 0..edit.text.len(), false),
                None => out.copy(html, part.range.clone(), false),
            },
            (Kind::Start { attributes, .. } | Kind::End { attributes, .. }, _) => {
                let values = quoted_values(html, &tokens.attributes[attributes.clone()]);
                write_part(&mut out, html, part.range.clone(), values);
            }
            (Kind::Comment { .. }, Role::Removed) if hidden_from_php(view, index) => {
                let range = part.range.clone();
                out.push(html[range.start], false);
                out.copy(html, range.start + 1..range.end, true);
            }
            _ => out.copy(html, part.range.clone(), true),
        }
    }

    out
}

/// Whether PHP's comment expression can't end the comment at `index`: the tokenizer ended it at
/// `--!>`, where PHP's expression runs on to the next `-->` and takes the text between. Its opener
/// is hidden from the expression, so it stays with that text (D24).
fn hidden_from_php(view: &View<'_>, index: usize) -> bool {
    let range = view.tokens.parts[index].range.clone();

    !view.html[range.end - 3..range.end].eq(b"-->")
}

/// `<(img|input)(>| .*?)`: an `img` or `input` tag gets a dummy end tag, so that the whitespace after
/// it is decided like the whitespace after an end tag.
fn wrap(text: &Buffer) -> Buffer {
    let mut out = Buffer::default();
    let mut ends = Search::new(stop_at_gt);
    let mut at = 0;

    while at < text.bytes.len() {
        let tag = [&b"img"[..], &b"input"[..]].into_iter().find_map(|name| {
            if !text.starts_with(at + 1, name) {
                return None;
            }

            let after = at + 1 + name.len();
            match text.at(after) {
                b'>' => Some((name, after)),
                b' ' => ends
                    .find(text, after)
                    .filter(|end| *end > after)
                    .map(|end| (name, end)),
                _ => None,
            }
        });

        let Some((name, end)) = tag.filter(|_| text.at(at) == b'<') else {
            out.take(text, at..at + 1);
            at += 1;
            continue;
        };

        out.take(text, at..end + 1);
        out.push(b'<', true);
        out.push(b'/', true);
        out.bytes.extend_from_slice(name);
        out.live.extend(std::iter::repeat_n(true, name.len()));
        out.push(b'>', true);
        at = end + 1;
    }

    out
}

/// `(>)(?:\n*|\s{2,})(<)|^\s*|\s+$`: line breaks, and two or more whitespace characters, between a `>`
/// and a `<` go, and so does the whitespace at both ends of the page. A comment passes.
fn line_breaks(text: &Buffer) -> Buffer {
    let mut out = Buffer::default();
    let mut closes = Search::new(stop_at_comment_end);
    let mut at = 0;

    while at < text.bytes.len() {
        if let Some(end) = comment_end(text, at, &mut closes) {
            out.take(text, at..end);
            at = end;
            continue;
        }

        if text.at(at) == b'>' {
            let from = at + 1;
            let newlines = (from..).take_while(|&index| text.at(index) == b'\n').count();
            let run = text.ws_run(from);
            let next = if text.at(from + newlines) == b'<' {
                Some(from + newlines)
            } else if run >= 2 && text.at(from + run) == b'<' {
                Some(from + run)
            } else {
                None
            };

            out.take(text, at..at + 1);

            if let Some(next) = next {
                out.take(text, next..next + 1);
                at = next + 1;
            } else {
                at += 1;
            }

            continue;
        }

        if at == 0 && text.is_space(0) {
            at = text.ws_run(0);
            continue;
        }

        if text.is_space(at) && !text.is_space(at - 1) && at + text.ws_run(at) == text.bytes.len() {
            break;
        }

        out.take(text, at..at + 1);
        at += 1;
    }

    out
}

/// Where the lazy `(<[^\/]*?>)` of an expression can end, for each position of the text. PHP's
/// expression tries every `>` up to the next `/` until what follows the tag fits, so the port works
/// out once per expression which `>` each position reaches.
struct Ends {
    /// For each position: the next `/` at or after it, or the length of the text.
    slash: Vec<usize>,
    /// For each position: the next `>` at or after it that what follows the tag accepts, or the
    /// length of the text.
    end: Vec<usize>,
}

impl Ends {
    fn new(text: &Buffer, accepts: impl Fn(&Buffer, usize) -> bool) -> Self {
        let len = text.bytes.len();
        let mut ends = Ends {
            slash: vec![len; len + 1],
            end: vec![len; len + 1],
        };

        for at in (0..len).rev() {
            ends.slash[at] = if text.at(at) == b'/' {
                at
            } else {
                ends.slash[at + 1]
            };
            ends.end[at] = if text.at(at) == b'>' && accepts(text, at) {
                at
            } else {
                ends.end[at + 1]
            };
        }

        ends
    }

    /// Where `(<[^\/]*?>)` ends from `from`: the first `>` that is accepted, when no `/` comes first.
    fn opening(&self, from: usize) -> Option<usize> {
        let end = self.end[from];
        (end < self.slash[from]).then_some(end)
    }

    /// Where `(<.*?>)` ends from `from`: the first `>` that is accepted.
    fn any(&self, from: usize) -> Option<usize> {
        let end = self.end[from];
        (end < self.end.len() - 1).then_some(end)
    }
}

/// Whether `(<[^\/]*?>)` can end somewhere after `from`: a `>` that no `/` precedes.
fn opening_exists(text: &Buffer, from: usize) -> bool {
    let mut at = from;

    loop {
        match text.at(at) {
            b'/' => return false,
            b'>' => return true,
            _ if at >= text.bytes.len() => return false,
            _ => at += 1,
        }
    }
}

/// The last `>` of the text.
fn last_gt(text: &Buffer) -> Option<usize> {
    (0..text.bytes.len()).rev().find(|&at| text.at(at) == b'>')
}

/// `(?<!\>)\s+(<\/.*?>)|(<[^\/]*?>)\s+(?!\<)`: whitespace before an end tag goes when no tag precedes
/// it, and whitespace after an opening tag goes when no `<` follows it.
fn edges(text: &Buffer, remove_comments: bool) -> Buffer {
    let mut out = Buffer::default();
    let mut closes = Search::new(stop_at_comment_end);
    let mut ends = Search::new(stop_at_gt);
    let removed = removed_comments(text, remove_comments);
    let spans = Ends::new(text, |text, at| {
        // the whitespace after a comment that goes is for the comment removal to decide (D3)
        !removed[at] && text.is_space(at + 1) && text.at(at + 1 + text.ws_run(at + 1)) != b'<'
    });
    let mut at = 0;

    while at < text.bytes.len() {
        if let Some(end) = comment_end(text, at, &mut closes) {
            out.take(text, at..end);
            at = end;
            continue;
        }

        if text.is_space(at) {
            let next = at + text.ws_run(at);

            if (at == 0 || text.at(at - 1) != b'>')
                && text.starts_with(next, b"</")
                && let Some(end) = ends.find(text, next + 2)
            {
                out.take(text, next..end + 1);
                at = end + 1;
                continue;
            }

            out.take(text, at..next);
            at = next;
            continue;
        }

        if text.at(at) == b'<'
            && let Some(tag_end) = spans.opening(at + 1)
        {
            out.take(text, at..tag_end + 1);
            at = tag_end + 1 + text.ws_run(tag_end + 1);
            continue;
        }

        out.take(text, at..at + 1);
        at += 1;
    }

    out
}

/// `(<[^\/]*?>)\s+(<[^\/]*?>)|(<\/.*?>)\s+(<\/.*?>)`: whitespace between two opening tags goes, and
/// between two end tags.
fn pairs(text: &Buffer, remove_comments: bool) -> Buffer {
    let mut out = Buffer::default();
    let mut closes = Search::new(stop_at_comment_end);
    let mut ends = Search::new(stop_at_gt);
    let mut opens = Search::new(stop_at_open_end);
    let last_gt = last_gt(text);
    let removed = removed_comments(text, remove_comments);
    // a `>` that whitespace and the second tag follow. A comment that goes is neither the first nor
    // the second tag: the whitespace next to it is for the comment removal to decide (D3).
    let openings = Ends::new(text, |text, at| {
        let next = at + 1 + text.ws_run(at + 1);
        !removed[at]
            && text.is_space(at + 1)
            && text.at(next) == b'<'
            && !removed[next]
            && opening_exists(text, next)
    });
    let end_tags = Ends::new(text, |text, at| {
        let next = at + 1 + text.ws_run(at + 1);
        !removed[at]
            && text.is_space(at + 1)
            && text.starts_with(next, b"</")
            && last_gt.is_some_and(|last| next + 2 <= last)
    });
    let mut at = 0;

    while at < text.bytes.len() {
        if let Some(end) = comment_end(text, at, &mut closes) {
            out.take(text, at..end);
            at = end;
            continue;
        }

        if text.at(at) == b'<' {
            // two opening tags
            if let Some(first) = openings.opening(at + 1) {
                let next = first + 1 + text.ws_run(first + 1);

                if let Some(last) = opens.find(text, next) {
                    out.take(text, at..first + 1);
                    out.take(text, next..last + 1);
                    at = last + 1;
                    continue;
                }
            }

            // two end tags
            if text.starts_with(at, b"</")
                && let Some(first) = end_tags.any(at + 2)
            {
                let next = first + 1 + text.ws_run(first + 1);

                if let Some(last) = ends.find(text, next + 2) {
                    out.take(text, at..first + 1);
                    out.take(text, next..last + 1);
                    at = last + 1;
                    continue;
                }
            }
        }

        out.take(text, at..at + 1);
        at += 1;
    }

    out
}

/// `(<[^\/]*?>)\s+(<\/.*?>)`: whitespace between an opening tag and an end tag goes.
fn empty_elements(text: &Buffer) -> Buffer {
    let mut out = Buffer::default();
    let mut closes = Search::new(stop_at_comment_end);
    let mut ends = Search::new(stop_at_gt);
    let last_gt = last_gt(text);
    // a `>` that whitespace and an end tag follow
    let spans = Ends::new(text, |text, at| {
        let next = at + 1 + text.ws_run(at + 1);
        text.is_space(at + 1) && text.starts_with(next, b"</") && last_gt.is_some_and(|last| next + 2 <= last)
    });
    let mut at = 0;

    while at < text.bytes.len() {
        if let Some(end) = comment_end(text, at, &mut closes) {
            out.take(text, at..end);
            at = end;
            continue;
        }

        if text.at(at) == b'<'
            && let Some(tag_end) = spans.opening(at + 1)
        {
            let next = tag_end + 1 + text.ws_run(tag_end + 1);

            if let Some(end) = ends.find(text, next + 2) {
                out.take(text, at..tag_end + 1);
                out.take(text, next..end + 1);
                at = end + 1;
                continue;
            }
        }

        out.take(text, at..at + 1);
        at += 1;
    }

    out
}

/// `<(img|input)(>| .*?)<\/\1>`: the dummy end tag goes again.
fn unwrap(text: &Buffer) -> Buffer {
    let mut out = Buffer::default();
    let mut ends = Search::new(stop_at_gt);
    let mut at = 0;

    while at < text.bytes.len() {
        let tag = [&b"img"[..], &b"input"[..]].into_iter().find_map(|name| {
            if !text.starts_with(at + 1, name) {
                return None;
            }

            let after = at + 1 + name.len();
            let end = match text.at(after) {
                b'>' => Some(after),
                b' ' => ends.find(text, after).filter(|end| *end > after),
                _ => None,
            }?;

            (text.starts_with(end + 1, b"</")
                && text.starts_with(end + 3, name)
                && text.at(end + 3 + name.len()) == b'>')
                .then_some((end, name.len()))
        });

        let Some((end, name)) = tag.filter(|_| text.at(at) == b'<') else {
            out.take(text, at..at + 1);
            at += 1;
            continue;
        };

        out.take(text, at..end + 1);
        at = end + 4 + name;
    }

    out
}

/// `(&nbsp;)&nbsp;(?![<\s])`: of two `&nbsp;` before anything but whitespace and `<`, the second
/// becomes a space.
fn entities(text: &Buffer) -> Buffer {
    let mut out = Buffer::default();
    let mut at = 0;

    while at < text.bytes.len() {
        if text.starts_with(at, b"&nbsp;&nbsp;") && !text.is_space(at + 12) && text.at(at + 12) != b'<' {
            out.take(text, at..at + 6);
            out.push(b' ', true);
            at += 12;
            continue;
        }

        out.take(text, at..at + 1);
        at += 1;
    }

    out
}

/// `/\s+/`: every whitespace run that is left becomes one space.
fn spaces(text: &Buffer) -> Buffer {
    let mut out = Buffer::default();
    let mut at = 0;

    while at < text.bytes.len() {
        if text.is_space(at) {
            out.push(b' ', true);
            at += text.ws_run(at);
        } else {
            out.take(text, at..at + 1);
            at += 1;
        }
    }

    out
}

/// `(?:\G|(?<!\s))\s*<!--(?!\[if\s).*?-->\s*`: a comment that isn't conditional goes with the
/// whitespace around it. The port keeps one space where the comment separated inline content (D3).
fn comments(text: &Buffer, view: &View<'_>) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.bytes.len());
    let mut closes = Search::new(stop_at_comment_end);
    // in document order: whether each comment that goes has inline content on both sides
    let mut inline = (0..view.tokens.parts.len())
        .filter(|&index| {
            view.roles[index] == Role::Removed
                && matches!(view.tokens.parts[index].kind, Kind::Comment { .. })
                // one hidden from the expression is never found, so it takes no flag
                && !hidden_from_php(view, index)
        })
        .map(|index| view.inline_before[index] && view.inline_after.get(index + 1).copied().unwrap_or(false));
    let mut at = 0;

    while at < text.bytes.len() {
        let Some(mut last) = comment_end(text, at, &mut closes).filter(|_| !conditional(text, at)) else {
            let byte = text.bytes[at];
            out.push(byte);
            at += 1;
            continue;
        };

        let before = at > 0 && text.is_space(at - 1);
        let inline_here = inline.next().unwrap_or(false);

        // a comment that follows with a space between goes with this one: the space between two
        // separated text too, as does the one after the last
        let mut inner = false;

        loop {
            let next = last + usize::from(text.is_space(last));
            match comment_end(text, next, &mut closes).filter(|_| !conditional(text, next)) {
                Some(end) => {
                    inline.next();
                    inner |= next != last;
                    last = end;
                }
                None => break,
            }
        }

        let after = text.is_space(last);
        let spaced = inline_here && !before && (after || inner);

        if !inline_here && before {
            out.pop();
        }

        // a text `<` or `&` that the comment separated from what follows stays text: as an entity
        // it shows the same, and a reference a browser reads without `;` stays apart from it
        let next = text.at(last + usize::from(after));

        if !spaced && let Some((at, legacy)) = markup_start(&out, next) {
            if legacy {
                out.extend_from_slice(b"<!---->");
            } else {
                let byte = out[at];
                out.splice(at..at + 1, entity(byte).iter().copied());
            }
        }

        if spaced {
            out.push(b' ');
        }

        at = last + usize::from(after);
    }

    out
}
