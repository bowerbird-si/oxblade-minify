//! The three middleware over one response, in the order they are registered.
//!
//! PHP's `MinifyCss`, `MinifyJavascript` and `MinifyHtml` share one DOM per request. The last one
//! registered handles the response first: it minifies the `style` or `script` elements it is for, or
//! the whitespace of the page, and the next one carries on from there. [`minify`] does the same in
//! one pass:
//!
//! - the CSS and the JavaScript stage minify the content of their elements, when those stages are
//!   registered;
//! - the HTML stage decides the whitespace of the page and leaves the content of `script` and `style`
//!   elements alone, with two exceptions: whitespace-only content goes, and content that its own
//!   stage already minified, because that stage handled the response first, has its whitespace runs
//!   collapsed outside literals (D5).
//!
//! Where PHP's result is wrong the port keeps the page intact (`design/PLAN.md`, section 4): an
//! element with `ignore--minify` is never touched (D6), neither is an LD+JSON script (D4), nor a
//! script that isn't JavaScript (D19); a directive replacement starts at the first real `<body` tag
//! and keeps the whole document (D15); JavaScript obfuscation isn't ported (D20).

use std::borrow::Cow;
use std::ops::Range;

use crate::html::{self, Edit, Kind, Policy, Tokens};

/// One of the three middleware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// `MinifyHtml`: whitespace and comments.
    Html,
    /// `MinifyCss`: the content of `style` elements.
    Css,
    /// `MinifyJavascript`: the content of `script` elements.
    Javascript,
}

/// `minify.enable_directive_replacement` with `directives` and `keep_directives`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectiveReplacement {
    /// `minify.enable_directive_replacement`.
    pub enabled: bool,
    /// `minify.directives`: what is replaced with what, in the order PHP applies it.
    pub directives: Vec<(String, String)>,
    /// `minify.keep_directives`: what stays as it is.
    pub keep: Vec<String>,
}

impl Default for DirectiveReplacement {
    fn default() -> Self {
        Self {
            enabled: false,
            directives: vec![("@".to_owned(), "x-on:".to_owned())],
            keep: vec!["@vite".to_owned()],
        }
    }
}

/// What the middleware do with a response: the `minify` configuration of PHP's package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// `minify.enabled`.
    pub enabled: bool,
    /// The registered middleware, in registration order: the last one handles the response first.
    pub stages: Vec<Stage>,
    /// `minify.remove_comments`.
    pub remove_comments: bool,
    /// `minify.insert_semicolon.css`. PHP always inserts into inline styles (D18); the port follows
    /// the setting, as PHP does for served files.
    pub insert_semicolon_css: bool,
    /// `minify.insert_semicolon.js`.
    pub insert_semicolon_js: bool,
    /// `minify.skip_ld_json`.
    pub skip_ld_json: bool,
    /// `minify.obfuscate`. Not ported (D20): [`minify`] refuses it.
    pub obfuscate: bool,
    /// `minify.enable_directive_replacement`, `directives` and `keep_directives`.
    pub directives: DirectiveReplacement,
    /// How the HTML stage decides whitespace.
    pub policy: Policy,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            enabled: true,
            stages: vec![Stage::Html, Stage::Css, Stage::Javascript],
            remove_comments: true,
            insert_semicolon_css: false,
            insert_semicolon_js: false,
            skip_ld_json: true,
            obfuscate: false,
            directives: DirectiveReplacement::default(),
            policy: Policy::Safe,
        }
    }
}

/// Why a response isn't minified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// `minify.obfuscate` is on. PHP would pack every script with `eval`; the port doesn't obfuscate
    /// (D20), so the option is refused rather than ignored.
    Obfuscation,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Obfuscation => write!(f, "minify.obfuscate is on: JavaScript obfuscation isn't ported"),
        }
    }
}

impl core::error::Error for Error {}

/// Minify a response as the registered middleware do.
///
/// A response that isn't a whole document (`<html>`, `<head>`, `<body>` with their end tags, in that
/// order) is returned as it is, as PHP's middleware skip it.
///
/// ```
/// use oxblade_minify::document::{Options, Stage};
///
/// let page = b"<html><head><style>\n  body { color: #336699; }\n</style></head><body>\n  <p>Hello   world</p>\n</body></html>\n";
/// assert_eq!(oxblade_minify::document::minify(page, &Options::default()).unwrap(), b"<html><head><style>body{color:#336699}</style></head><body><p>Hello world</p></body></html>");
/// assert_eq!(oxblade_minify::document::minify(b"<div>a fragment</div>", &Options::default()).unwrap(), b"<div>a fragment</div>");
/// ```
pub fn minify(html: &[u8], options: &Options) -> Result<Vec<u8>, Error> {
    if !options.enabled {
        return Ok(html.to_vec());
    }

    if options.obfuscate {
        return Err(Error::Obfuscation);
    }

    // `Minifier::REGEX_VALID_HTML`: only a whole document is minified
    if !is_document(html) {
        return Ok(html.to_vec());
    }

    let html = replace_directives(html, &options.directives);
    let tokens = html::tokenize(&html);
    let (edits, ignored_style) = contents(&html, &tokens, options);

    let Some(html_stage) = options.stages.iter().position(|stage| *stage == Stage::Html) else {
        return Ok(splice(&html, &edits));
    };

    let mut out = html::run(
        &html,
        &html::Options {
            policy: options.policy,
            remove_comments: options.remove_comments,
        },
        &tokens,
        &edits,
    );

    // PHP loads its DOM again from the minified page unless both other stages handled the response
    // before the HTML stage and no `style` has `ignore--minify`: libxml2 then writes a line break
    // after the doctype. A stage that handles the response after the HTML stage returns that
    // serialization untrimmed, with a line break after the root element.
    let before = &options.stages[html_stage..];
    let both = before.contains(&Stage::Css) && before.contains(&Stage::Javascript);

    if (!both || ignored_style)
        && starts_with(&out, b"<!doctype")
        && let Some(end) = out.iter().position(|&byte| byte == b'>')
    {
        out.insert(end + 1, b'\n');
    }

    if html_stage > 0 {
        out.push(b'\n');
    }

    Ok(out)
}

/// `Minifier::REGEX_VALID_HTML`: `<html[^>]*>.*<head[^>]*>.*<\/head[^>]*>.*<body[^>]*>.*<\/body[^>]*>.*<\/html[^>]*>`,
/// each after the one before.
fn is_document(document: &[u8]) -> bool {
    let mut at = 0;

    for (tag, closed) in [
        (&b"<html"[..], true),
        (&b"<head"[..], true),
        (&b"</head"[..], true),
        (&b"<body"[..], true),
        (&b"</body"[..], true),
        (&b"</html"[..], false),
    ] {
        let Some(start) = (at..document.len()).find(|&at| starts_with(&document[at..], tag)) else {
            return false;
        };

        at = start + tag.len();

        if closed {
            let Some(end) = document[at..].iter().position(|&byte| byte == b'>') else {
                return false;
            };

            at += end + 1;
        }
    }

    true
}

/// The content of each `style` and `script` element after the stage that is registered for it ran,
/// and whether a `style` with `ignore--minify` has content.
fn contents(html: &[u8], tokens: &Tokens, options: &Options) -> (Vec<Edit>, bool) {
    let mut edits = Vec::new();
    let mut ignored_style = false;
    let html_stage = options.stages.iter().position(|stage| *stage == Stage::Html);

    for (index, part) in tokens.parts.iter().enumerate() {
        let Kind::Start { name, attributes } = &part.kind else {
            continue;
        };

        let element = tokens.name(html, name);
        let stage = if eq(element, b"style") {
            Stage::Css
        } else if eq(element, b"script") {
            Stage::Javascript
        } else {
            continue;
        };

        // the token after the start tag is the element's content
        let Some(range) = tokens
            .parts
            .get(index + 1)
            .filter(|content| content.range.start == part.range.end)
            .map(|content| content.range.clone())
        else {
            continue;
        };

        // PHP's `getByTag`: whitespace-only content and `ignore--minify` elements are left alone
        let source = &html[range.clone()];
        let blank = source.iter().all(|&byte| is_ws(byte));
        let ignored = tokens.has_attribute(html, attributes, b"ignore--minify");

        if blank || ignored || !options.stages.contains(&stage) {
            ignored_style |= stage == Stage::Css && ignored && !blank;
            continue;
        }

        let kind = tokens.attribute(html, attributes, b"type");

        // PHP's `isLdJsonScript`: an LD+JSON script is left alone when `skip_ld_json` is on, and
        // minified as JavaScript otherwise
        let ld_json = stage == Stage::Javascript && kind.is_some_and(|kind| eq(kind, b"application/ld+json"));

        if ld_json && options.skip_ld_json {
            continue;
        }

        // the port's guard: only a script that is JavaScript, or LD+JSON that PHP minifies, is (D19)
        if stage == Stage::Javascript && !ld_json && !kind.is_none_or(is_javascript) {
            continue;
        }

        let text = match stage {
            Stage::Css => crate::css::replace(source, options.insert_semicolon_css),
            _ => crate::javascript::replace(source, options.insert_semicolon_js),
        };

        // the HTML stage collapses what a stage that handled the response before it minified
        let text = match (
            stage,
            html_stage.is_some_and(|at| options.stages[at..].contains(&stage)),
        ) {
            (Stage::Css, true) => crate::css::collapse_whitespace(&text),
            (_, true) => crate::javascript::collapse_whitespace(&text),
            _ => text,
        };

        edits.push(Edit { range, text });
    }

    (edits, ignored_style)
}

/// The MIME types HTML runs as JavaScript.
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

/// Whether a `type` is a JavaScript MIME type, the way HTML decides whether to run a script: no
/// type, `module`, one of the registered types, or a subtype that ends in `+javascript`.
fn is_javascript(kind: &[u8]) -> bool {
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

/// `html` with each range replaced by its edit's text.
fn splice(html: &[u8], edits: &[Edit]) -> Vec<u8> {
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

/// `Minifier::replaceDirectives`: from `<body` on, every directive is replaced and every kept one
/// stays. The port starts at a real start tag and keeps the whole document (D15).
fn replace_directives<'a>(html: &'a [u8], directives: &DirectiveReplacement) -> Cow<'a, [u8]> {
    if !directives.enabled || directives.directives.is_empty() {
        return Cow::Borrowed(html);
    }

    // the first `<body` start tag, ASCII case-insensitive
    let body = (0..html.len()).find(|&at| {
        starts_with(&html[at..], b"<body")
            && html
                .get(at + 5)
                .is_none_or(|&byte| is_ws(byte) || matches!(byte, b'/' | b'>'))
    });

    let Some(body) = body else {
        return Cow::Borrowed(html);
    };

    // the body in pieces: the directives that stay, and the text between them
    let keys: Vec<&[u8]> = directives
        .keep
        .iter()
        .map(String::as_bytes)
        .filter(|key| !key.is_empty())
        .collect();
    let source = &html[body..];
    let mut pieces: Vec<(Range<usize>, bool)> = Vec::new();
    let mut text = 0;

    for at in 0..source.len() {
        if let Some(key) = keys.iter().find(|key| starts_with(&source[at..], key)) {
            if text < at {
                pieces.push((text..at, false));
            }

            pieces.push((at..at + key.len(), true));
            text = at + key.len();
        }
    }

    if text < source.len() {
        pieces.push((text..source.len(), false));
    }

    let mut out = Vec::with_capacity(html.len());
    out.extend_from_slice(&html[..body]);

    for (range, kept) in pieces {
        let piece = if kept {
            source[range].to_vec()
        } else {
            directives
                .directives
                .iter()
                .fold(source[range].to_vec(), |text, (from, to)| {
                    replace_all(&text, from.as_bytes(), to.as_bytes())
                })
        };

        out.extend_from_slice(&piece);
    }

    Cow::Owned(out)
}

/// Replaces every `from` that doesn't overlap the one before it, as PHP's `str_replace`.
fn replace_all(text: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;

    while at < text.len() {
        if !from.is_empty() && starts_with(&text[at..], from) {
            out.extend_from_slice(to);
            at += from.len();
        } else {
            out.push(text[at]);
            at += 1;
        }
    }

    out
}

fn is_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn eq(left: &[u8], right: &[u8]) -> bool {
    left.eq_ignore_ascii_case(right)
}

fn starts_with(text: &[u8], prefix: &[u8]) -> bool {
    text.len() >= prefix.len() && eq(&text[..prefix.len()], prefix)
}
