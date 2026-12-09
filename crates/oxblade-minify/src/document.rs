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

use crate::css;
use crate::html::{self, Edit, Kind, Part, Tokens, is_javascript};

/// How the HTML stage decides whitespace between tags.
pub use crate::html::Policy;
use crate::javascript;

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
#[non_exhaustive]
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
    let mut pipeline = Pipeline::default();
    let mut body = html.to_vec();

    // the middleware registered last handles the response first
    for stage in options.stages.iter().rev() {
        body = pipeline.run(*stage, &body, options)?;
    }

    Ok(body)
}

/// Whether a body is a whole document, as PHP's `Minifier::REGEX_VALID_HTML` decides:
/// `<html[^>]*>.*<head[^>]*>.*<\/head[^>]*>.*<body[^>]*>.*<\/body[^>]*>.*<\/html[^>]*>`, each after
/// the one before. Only a whole document is minified.
pub fn is_document(document: &[u8]) -> bool {
    let mut at = 0;

    for (tag, closed) in [
        (&b"<html"[..], true),
        (&b"<head"[..], true),
        (&b"</head"[..], true),
        (&b"<body"[..], true),
        (&b"</body"[..], true),
        (&b"</html"[..], true),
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

/// Whether the page carries a content security policy in a `meta` element that hashes its inline
/// scripts or styles: minified bytes wouldn't match the hash, so the page goes as it is (D12).
fn hashes_in_meta(body: &[u8]) -> bool {
    const HASHES: [&[u8]; 3] = [b"sha256-", b"sha384-", b"sha512-"];

    let tokens = html::tokenize(body);

    tokens.parts.iter().any(|part| {
        matches!(&part.kind, Kind::Start { name, .. } if eq(&body[name.clone()], b"meta"))
            && html::attribute(body, &tokens, part, b"http-equiv")
                .is_some_and(|value| eq(value, b"content-security-policy"))
            && html::attribute(body, &tokens, part, b"content").is_some_and(|content| {
                HASHES.iter().any(|hash| {
                    content
                        .windows(hash.len())
                        .any(|window| window.eq_ignore_ascii_case(hash))
                })
            })
    })
}

/// What the stages did to one response. The middleware of a request share one, as PHP's middleware
/// share their DOM, so that each stage knows which elements an earlier stage minified.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pipeline {
    /// Whether the response went past PHP's checks and had its directives replaced.
    started: bool,
    /// Whether each stage handled the response.
    ran: [bool; 3],
    /// The `style` and the `script` elements whose stage minified them, each by its position among
    /// the start tags of its kind.
    minified: [Vec<usize>; 2],
    /// Whether the response goes as it is: its directives would grow it past the output budget.
    skipped: bool,
}

impl Pipeline {
    /// Runs one stage over the body, as its middleware does when its turn on the response comes.
    ///
    /// The first stage to run decides whether the body is minified at all (it has to be a whole
    /// document) and replaces the directives once. A stage that comes after the HTML stage writes
    /// the line break PHP's DOM ends its serialization with.
    ///
    /// ```
    /// use oxblade_minify::document::{Options, Pipeline, Stage};
    ///
    /// let mut pipeline = Pipeline::default();
    /// let options = Options::default();
    /// let page = b"<html><head><style>\n  a { color: red }\n</style></head><body>\n  <p>Text</p>\n</body></html>\n";
    /// let body = pipeline.run(Stage::Css, page, &options).unwrap();
    /// let body = pipeline.run(Stage::Html, &body, &options).unwrap();
    /// assert_eq!(body, b"<html><head><style>a{color:red}</style></head><body><p>Text</p></body></html>");
    /// ```
    pub fn run(&mut self, stage: Stage, body: &[u8], options: &Options) -> Result<Vec<u8>, Error> {
        if !options.enabled || self.skipped {
            return Ok(body.to_vec());
        }

        if options.obfuscate {
            return Err(Error::Obfuscation);
        }

        let mut html = Cow::Borrowed(body);

        if !self.started {
            if !is_document(body) || hashes_in_meta(body) {
                return Ok(body.to_vec());
            }

            // a page whose directives would grow it past the output budget goes as it is, from
            // every stage
            let Some(replaced) = replace_directives(body, &options.directives) else {
                self.skipped = true;
                return Ok(body.to_vec());
            };

            html = replaced;
            self.started = true;
        }

        // the output budget: directive replacement is the one rewrite that can grow a page, and a
        // page it would grow past four times its size goes as it is from every stage
        if html.len() > body.len().saturating_mul(OUTPUT_BUDGET) {
            self.skipped = true;
            return Ok(body.to_vec());
        }

        self.ran[match stage {
            Stage::Html => 0,
            Stage::Css => 1,
            Stage::Javascript => 2,
        }] = true;

        let out = match stage {
            Stage::Html => html_stage(&html, options, self),
            Stage::Css | Stage::Javascript => content_stage(&html, stage, options, self),
        };

        if out.len() > html.len().saturating_mul(OUTPUT_BUDGET) {
            return Ok(html.into_owned());
        }

        Ok(out)
    }
}

/// How many times its input a stage may be larger. Directive replacement is the one rewrite that
/// can grow a page: `@` becomes `x-on:`, so a page of `@` signs would be six times its size.
const OUTPUT_BUDGET: usize = 4;

/// A `style` element.
const STYLE: usize = 0;
/// A `script` element.
const SCRIPT: usize = 1;

/// The HTML stage: the whitespace of the page, and the whitespace runs of the `style` and `script`
/// elements an earlier stage minified, collapsed outside literals (D5).
fn html_stage(body: &[u8], options: &Options, pipeline: &Pipeline) -> Vec<u8> {
    let tokens = html::tokenize(body);
    let mut edits = Vec::new();
    let mut ignored_style = false;
    let mut seen = [0; 2];

    for (index, part) in tokens.parts.iter().enumerate() {
        let Some(kind) = element_kind(body, &tokens, part) else {
            continue;
        };

        let content = content(&tokens, index, part);
        let blank = content.is_none_or(|content| body[content.range.clone()].iter().all(|&byte| is_ws(byte)));
        let ignored = tokens.has_attribute(body, attributes(part), b"ignore--minify");

        ignored_style |= kind == STYLE && ignored && !blank;

        // the indices a stage minified are in document order
        if let Some(content) = content.filter(|_| pipeline.minified[kind].binary_search(&seen[kind]).is_ok())
        {
            let source = &body[content.range.clone()];
            let text = if kind == STYLE {
                css::collapse_whitespace(source)
            } else {
                javascript::collapse_whitespace(source)
            };

            edits.push(Edit {
                range: content.range.clone(),
                text,
            });
        }

        seen[kind] += 1;
    }

    let mut out = html::run(
        body,
        &html::Options {
            policy: options.policy,
            remove_comments: options.remove_comments,
        },
        &tokens,
        &edits,
    );

    // PHP loads its DOM again from the minified page unless both other stages handled the response
    // before the HTML stage and no `style` has `ignore--minify`: libxml2 then writes a line break
    // after the doctype.
    if (!(pipeline.ran[1] && pipeline.ran[2]) || ignored_style)
        && starts_with(&out, b"<!doctype")
        && let Some(end) = out.iter().position(|&byte| byte == b'>')
    {
        out.insert(end + 1, b'\n');
    }

    out
}

/// The CSS and the JavaScript stage: the content of each element the stage minifies.
fn content_stage(body: &[u8], stage: Stage, options: &Options, pipeline: &mut Pipeline) -> Vec<u8> {
    let kind = usize::from(stage == Stage::Javascript);
    let tokens = html::tokenize(body);
    // the marked subtrees by where they start: the elements come in document order, so one walk
    // over both lists tells which element is inside one
    let mut ignored = html::ignored_subtrees(body, &tokens);
    ignored.sort_by_key(|range| range.start);
    let mut next_ignored = 0;
    let mut edits = Vec::new();
    let mut seen = 0;

    for (index, part) in tokens.parts.iter().enumerate() {
        if element_kind(body, &tokens, part) != Some(kind) {
            continue;
        }

        // an element inside one marked `ignore--minify` is that element's content, and stays
        while ignored
            .get(next_ignored)
            .is_some_and(|range| range.end <= part.range.start)
        {
            next_ignored += 1;
        }

        let frozen = ignored
            .get(next_ignored)
            .is_some_and(|range| range.start <= part.range.start);

        if let Some((range, text)) = content(&tokens, index, part).and_then(|content| {
            (!frozen)
                .then(|| minified(&body[content.range.clone()], body, &tokens, part, stage, options))
                .flatten()
                .map(|text| (content.range.clone(), text))
        }) {
            edits.push(Edit { range, text });
            pipeline.minified[kind].push(seen);
        }

        seen += 1;
    }

    let mut out = html::splice(body, &edits);

    // a stage that handles the response after the HTML stage returns PHP's serialization untrimmed
    if pipeline.ran[0] && !out.ends_with(b"\n") {
        out.push(b'\n');
    }

    out
}

/// Whether a token starts a `style` or a `script` element.
fn element_kind<'a>(body: &'a [u8], tokens: &Tokens, part: &'a Part) -> Option<usize> {
    match &part.kind {
        Kind::Start { name, .. } => {
            let element = tokens.name(body, name);
            if eq(element, b"style") {
                Some(STYLE)
            } else if eq(element, b"script") {
                Some(SCRIPT)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn attributes(part: &Part) -> &Range<usize> {
    match &part.kind {
        Kind::Start { attributes, .. } => attributes,
        _ => unreachable!("only a start tag has a kind"),
    }
}

/// The token after a `script` or `style` start tag: the element's content.
fn content<'a>(tokens: &'a Tokens, index: usize, part: &Part) -> Option<&'a Part> {
    tokens
        .parts
        .get(index + 1)
        .filter(|content| content.range.start == part.range.end)
}

/// What a stage makes of an element's content; `None` when it leaves it alone.
fn minified(
    source: &[u8],
    body: &[u8],
    tokens: &Tokens,
    part: &Part,
    stage: Stage,
    options: &Options,
) -> Option<Vec<u8>> {
    // PHP's `getByTag`: whitespace-only content and `ignore--minify` elements are left alone
    if source.iter().all(|&byte| is_ws(byte))
        || tokens.has_attribute(body, attributes(part), b"ignore--minify")
    {
        return None;
    }

    let kind = tokens.attribute(body, attributes(part), b"type");

    // PHP's `isLdJsonScript`: an LD+JSON script is left alone when `skip_ld_json` is on, and
    // minified as JavaScript otherwise
    let ld_json = stage == Stage::Javascript && kind.is_some_and(|kind| eq(kind, b"application/ld+json"));

    if ld_json && options.skip_ld_json {
        return None;
    }

    // the port's guard: only a script that is JavaScript, or LD+JSON that PHP minifies, is (D19)
    if stage == Stage::Javascript && !ld_json && !kind.is_none_or(is_javascript) {
        return None;
    }

    Some(match stage {
        Stage::Css => css::replace(source, options.insert_semicolon_css),
        _ => javascript::replace(source, options.insert_semicolon_js),
    })
}

/// `Minifier::replaceDirectives`: from `<body` on, every directive is replaced and every kept one
/// stays. The port starts at the first real `<body` start tag, since the spelling inside a script's
/// text isn't one, and keeps the whole document (D15). `None` for a page whose directives would
/// grow it past the output budget: that page goes as it is, and is never built that far.
fn replace_directives<'a>(html: &'a [u8], directives: &DirectiveReplacement) -> Option<Cow<'a, [u8]>> {
    if !directives.enabled || directives.directives.is_empty() {
        return Some(Cow::Borrowed(html));
    }

    let Some(body) = html::body_start(html) else {
        return Some(Cow::Borrowed(html));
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
    let mut at = 0;

    while at < source.len() {
        // a kept directive is matched as PHP's `str_replace` does, byte for byte, and none
        // overlaps the one before it
        if let Some(key) = keys.iter().find(|key| source[at..].starts_with(key)) {
            if text < at {
                pieces.push((text..at, false));
            }

            pieces.push((at..at + key.len(), true));
            at += key.len();
            text = at;
        } else {
            at += 1;
        }
    }

    if text < source.len() {
        pieces.push((text..source.len(), false));
    }

    let limit = html.len().saturating_mul(OUTPUT_BUDGET);
    let mut out = Vec::with_capacity(html.len());
    out.extend_from_slice(&html[..body]);

    for (range, kept) in pieces {
        let piece = if kept {
            source[range].to_vec()
        } else {
            directives
                .directives
                .iter()
                .try_fold(source[range].to_vec(), |text, (from, to)| {
                    replace_all(&text, from.as_bytes(), to.as_bytes(), limit)
                })?
        };

        if out.len().saturating_add(piece.len()) > limit {
            return None;
        }

        out.extend_from_slice(&piece);
    }

    Some(Cow::Owned(out))
}

/// Replaces every `from` that doesn't overlap the one before it, as PHP's `str_replace`. `None`
/// when the result would grow past `limit`.
fn replace_all(text: &[u8], from: &[u8], to: &[u8], limit: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;

    while at < text.len() {
        if !from.is_empty() && starts_with(&text[at..], from) {
            if out.len().saturating_add(to.len()) > limit {
                return None;
            }

            out.extend_from_slice(to);
            at += from.len();
        } else {
            if out.len() >= limit {
                return None;
            }

            out.push(text[at]);
            at += 1;
        }
    }

    Some(out)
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
