//! "Nothing hard-wired": outside the kernel, no user-visible text is written
//! where it is used and no tolerance or limit is a bare number.
//!
//! The sources of the crates below are read as text. A string literal with words
//! in it must be in a string table (or be one of the few kinds of text that no
//! user reads), and a tolerance or limit must be a named constant with a comment
//! saying why no user or document could want another value.
//!
//! `MF_SCAN_ROOT=<dir holding the crates>` scans another tree;
//! `MF_SCAN_LIST=1` prints every finding with the counts per crate.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Crates whose text and numbers are checked; the kernel has its own test below
/// (`mf-math`, under the kernel, is inventoried separately).
const CRATES: &[&str] = &[
    "mf-expr",
    "mf-sketch",
    "mf-feat",
    "mf-doc",
    "mf-session",
    "mf-cmd",
    "mf-app",
    "mf-tess",
    "mf-render",
];

/// The kernel: its words are the reason tables below, and no factor of a
/// tolerance is a bare number either.
const KERNEL: &[&str] = &["mf-geom", "mf-topo", "mf-ops"];

/// The one place each kernel crate writes words: the reasons it gives.
const REASONS: &[&str] = &[
    "mf-geom/src/reason.rs",
    "mf-geom/src/reasons.rs",
    "mf-topo/src/reason.rs",
    "mf-ops/src/reason.rs",
];

/// Literal text of the kernel outside the reason tables: `(file, how the literal
/// starts, why)`.
const KERNEL_TEXT_ALLOWED: &[(&str, &str, &str)] = &[
    (
        "mf-ops/src/boolean/local",
        "",
        "why the local way was not taken: read by tests through `route`, never an error",
    ),
    (
        "mf-ops/src/blend/build.rs",
        "the body cannot be spliced",
        "the same, for blends",
    ),
    ("mf-ops/src/boolean/", "bool ", "names of timing scopes"),
    ("mf-topo/src/builder.rs", "topo ", "names of timing scopes"),
    ("mf-topo/src/check.rs", "topo ", "names of timing scopes"),
    (
        "mf-topo/src/ids.rs",
        "",
        "how an entity is written in logs; a message words it from its own key",
    ),
    ("mf-topo/src/builder.rs", "build ", "names of timing scopes"),
    ("mf-topo/src/check.rs", "check ", "names of timing scopes"),
];

/// Calls and attributes of the kernel whose text no user reads: the `Display`
/// of an error type (for logs; the program words the code), timing scopes and
/// generated documentation.
const KERNEL_UNSEEN: &[&str] = &["#[error(", "#[serde(", "scope(", "#[doc", "concat!("];

/// Files that are string tables: the one place words are written.
const TABLES: &[&str] = &[
    "mf-app/src/strings.rs",
    "mf-app/src/strings_part.rs",
    "mf-app/src/sketcher/strings.rs",
];

/// Files that only tests compile.
fn test_only(path: &str) -> bool {
    path.contains("/tests/")
        || path.ends_with("/tests.rs")
        || path.ends_with("/tests_rank.rs")
        || path.ends_with("/testing.rs")
        || path.ends_with("/test_dir.rs")
}

/// Calls whose text goes to the log, to a developer or to a graphics debugger,
/// and the undo history, which keeps English names that the app shows through
/// the `undo.*` keys (checked below).
const UNSEEN: &[&str] = &[
    "log::error!(",
    "log::warn!(",
    "log::info!(",
    "log::debug!(",
    "log::trace!(",
    ".expect(",
    "unreachable!(",
    "debug_assert!(",
    "debug_assert_eq!(",
    "assert!(",
    "label: Some(",
    "debug_struct(",
    ".field(",
    "#[deprecated",
    "#[must_use",
    "transact(",
    "commit_preview_as_one_step(",
    ".apply(",
];

/// Files that define settings, commands and feature kinds. Their words are
/// registered as table text under the id of what they name (`setting.<id>.label`,
/// `cmd.<id>.label`, `feat.<kind>.label`), so they are translated like any
/// other. A literal in an error or a notice there still counts.
const DEFINITIONS: &[&str] = &[
    "mf-app/src/commands/",
    "mf-app/src/defaults",
    "mf-feat/src/register.rs",
    "mf-feat/src/pattern/kinds.rs",
    "mf-session/src/commands/table.rs",
    "mf-session/src/knowledge/commands.rs",
    "mf-session/src/options.rs",
];

/// What a message to a user goes through.
const REPORTS: &[&str] = &["Err(", "ok_or", "failed(", "bad(", "notify", "verbatim("];

/// Literal text allowed outside a table: `(file, how the literal starts, why)`.
const TEXT_ALLOWED: &[(&str, &str, &str)] = &[
    (
        "mf-app/src/app/setup.rs",
        "manifold: {text}",
        "program name before table text",
    ),
    ("mf-app/src/branding.rs", "Manifold", "the product's name"),
    (
        "mf-app/src/cli.rs",
        "\\",
        "the usage text, registered as `cli.help`",
    ),
    (
        "mf-app/src/main.rs",
        "manifold: {err}",
        "program name before table text",
    ),
    (
        "mf-app/src/panel/mod.rs",
        "set parameter",
        "a step of the undo history",
    ),
    ("mf-app/src/platform.rs", "C:\\Windows", "a path"),
    ("mf-app/src/platform.rs", "Fonts", "a folder"),
    (
        "mf-app/src/prefs.rs",
        "Key bindings",
        "a page id, shown through `category.*`",
    ),
    ("mf-cmd/src/keys.rs", "Plus", "the name of a key in a chord"),
    (
        "mf-doc/src/container/persist.rs",
        "unknown field `",
        "what serde writes, matched",
    ),
    (
        "mf-doc/src/migrations.rs",
        "schema ",
        "the migration log stored in the file",
    ),
    (
        "mf-feat/src/dress.rs",
        "Edge Fillet",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/dress.rs",
        "Chamfer",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/dress_faces.rs",
        "Shell",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/dress_faces.rs",
        "Thickness",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/dress_faces.rs",
        "Draft Angle",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/hole.rs",
        "Hole",
        "kind name, registered as its label",
    ),
    ("mf-feat/src/hole.rs", "sketch based", "a category id"),
    (
        "mf-feat/src/kinds.rs",
        "Plane",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Axis System",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Body",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Block",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Cylinder",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Cone",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Sphere",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Torus",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Prism",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Assembly",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Definitions",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/kinds.rs",
        "Instance",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/register.rs",
        "Parameters",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/sketch.rs",
        "Sketch",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/sketch.rs",
        "manifold sketch mesh",
        "a cache key",
    ),
    ("mf-feat/src/split.rs", "manifold split mesh", "a cache key"),
    ("mf-feat/src/sweeps.rs", "sketch based", "a category id"),
    (
        "mf-feat/src/sweeps.rs",
        "Pad",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/sweeps.rs",
        "Pocket",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/sweeps.rs",
        "Shaft",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/sweeps.rs",
        "Groove",
        "kind name, registered as its label",
    ),
    (
        "mf-feat/src/template.rs",
        "xy plane",
        "a node's name, stored in the file",
    ),
    (
        "mf-feat/src/template.rs",
        "yz plane",
        "a node's name, stored in the file",
    ),
    (
        "mf-feat/src/template.rs",
        "zx plane",
        "a node's name, stored in the file",
    ),
    (
        "mf-feat/src/template.rs",
        "Definitions",
        "a node's name, stored in the file",
    ),
    (
        "mf-session/src/files.rs",
        "Part",
        "the name of a new document",
    ),
    (
        "mf-session/src/files.rs",
        "Product",
        "the name of a new document",
    ),
    (
        "mf-session/src/hole.rs",
        "Hole",
        "command label, registered by the app",
    ),
    (
        "mf-session/src/hole.rs",
        "Drill a hole",
        "command tooltip, registered by the app",
    ),
    (
        "mf-session/src/knowledge.rs",
        "Parameters",
        "a node's name, stored in the file",
    ),
    (
        "mf-session/src/sketch.rs",
        "free {free}",
        "a status code in command reports",
    ),
    (
        "mf-session/src/sketch_annotate.rs",
        "Edit Sketch Dimensions",
        "command label",
    ),
    (
        "mf-session/src/sketch_annotate.rs",
        "Change a sketch and",
        "command tooltip",
    ),
    (
        "mf-session/src/sketch_annotate.rs",
        "Check Formula",
        "command label",
    ),
    (
        "mf-session/src/sketch_annotate.rs",
        "Whether a formula can",
        "command tooltip",
    ),
    (
        "mf-session/src/stress.rs",
        "Stress",
        "a node's name in the generated test model",
    ),
    (
        "mf-session/src/stress.rs",
        "Definitions",
        "a node's name in the generated test model",
    ),
];

/// Numbers allowed outside a named constant: `(file, the number, why)`.
const NUMBER_ALLOWED: &[(&str, &str, &str)] = &[];

#[derive(Debug)]
struct Finding {
    file: String,
    line: usize,
    text: String,
}

/// A source file with comments and string contents blanked, and its strings.
struct Source {
    /// The code; every byte of a comment or string body is a space.
    code: Vec<u8>,
    /// `(offset of the opening quote, contents)`.
    strings: Vec<(usize, String)>,
}

fn lex(text: &str) -> Source {
    let bytes = text.as_bytes();
    let mut code = bytes.to_vec();
    let mut strings = Vec::new();
    let blank = |code: &mut Vec<u8>, from: usize, to: usize| {
        for b in &mut code[from..to] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    };
    let ident = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        if rest.starts_with(b"//") {
            let end = rest
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |n| i + n);
            blank(&mut code, i, end);
            i = end;
        } else if rest.starts_with(b"/*") {
            let end = text[i + 2..].find("*/").map_or(bytes.len(), |n| i + n + 4);
            blank(&mut code, i, end);
            i = end;
        } else if rest[0] == b'r'
            && (i == 0 || !ident(bytes[i - 1]) || bytes[i - 1] == b'b')
            && rest[1..].iter().find(|&&b| b != b'#') == Some(&b'"')
        {
            let hashes = rest[1..].iter().take_while(|&&b| b == b'#').count();
            let start = i + 2 + hashes;
            let close = format!("\"{}", "#".repeat(hashes));
            let end = text[start..]
                .find(&close)
                .map_or(bytes.len(), |n| start + n);
            strings.push((i, text[start..end].to_owned()));
            blank(&mut code, start, end);
            i = (end + close.len()).min(bytes.len());
        } else if rest[0] == b'"' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j] != b'"' {
                j += if bytes[j] == b'\\' { 2 } else { 1 };
            }
            let end = j.min(bytes.len());
            strings.push((i, text[i + 1..end].to_owned()));
            blank(&mut code, i + 1, end);
            i = end + 1;
        } else if rest[0] == b'\'' {
            // A character literal, or else a lifetime.
            let end = if rest.get(1) == Some(&b'\\') {
                rest.iter().skip(3).position(|&b| b == b'\'').map(|n| n + 3)
            } else {
                text[i + 1..]
                    .chars()
                    .next()
                    .map(char::len_utf8)
                    .filter(|&n| rest.get(1 + n) == Some(&b'\''))
                    .map(|n| n + 1)
            };
            match end {
                Some(n) => {
                    blank(&mut code, i + 1, i + n);
                    i += n + 1;
                }
                None => i += 1,
            }
        } else {
            i += 1;
        }
    }
    Source { code, strings }
}

/// Byte ranges of the items behind `#[cfg(test)]`.
fn test_ranges(code: &[u8]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let text = String::from_utf8_lossy(code).into_owned();
    for (at, _) in text.match_indices("#[cfg(test)]") {
        let mut depth = 0i32;
        let mut end = text.len();
        for (n, b) in code.iter().enumerate().skip(at + 12) {
            match b {
                b'{' | b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = n + 1;
                        break;
                    }
                }
                b';' | b',' if depth == 0 => {
                    end = n + 1;
                    break;
                }
                _ => {}
            }
        }
        ranges.push((at, end));
    }
    ranges
}

/// A key of a string table: lower case words joined by dots.
fn is_key(literal: &str) -> bool {
    literal.contains('.')
        && literal.split('.').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
}

/// A name or a placeholder: nothing with a letter outside braces but lower
/// case ids.
fn is_id(literal: &str) -> bool {
    let mut depth = 0;
    let mut outside = String::new();
    for c in literal.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ if depth == 0 => outside.push(c),
            _ => {}
        }
    }
    !outside.chars().any(char::is_alphabetic)
        || outside
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_.".contains(c))
}

/// Whether the literal holds language: two words, or a capitalised word.
fn has_words(literal: &str) -> bool {
    // Placeholders and escapes are not words.
    let mut plain = String::new();
    let mut depth = 0;
    let mut escaped = false;
    for c in literal.chars() {
        match c {
            _ if escaped => {
                escaped = false;
                plain.push(' ');
            }
            '\\' => escaped = true,
            '{' => depth += 1,
            '}' if depth > 0 => {
                depth -= 1;
                plain.push('_');
            }
            _ if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let tokens: Vec<&str> = plain.split_whitespace().collect();
    let word = |t: &str| {
        let t = t.trim_matches(|c: char| !c.is_alphanumeric());
        t.chars().count() >= 2
            && t.chars()
                .all(|c| c.is_alphabetic() || c == '\'' || c == '-')
    };
    let words = tokens.iter().filter(|t| word(t)).count();
    let titled = tokens.len() == 1
        && tokens[0].chars().next().is_some_and(char::is_uppercase)
        && tokens[0].chars().skip(1).all(char::is_lowercase)
        && tokens[0].chars().count() > 2;
    (words >= 1 && tokens.len() >= 2) || titled
}

/// Widgets and constructors whose literal argument a user reads, however short.
const SHOWN: &[&str] = &[
    "ui.label(",
    "ui.button(",
    "ui.heading(",
    "ui.small_button(",
    "ui.monospace(",
    "ui.strong(",
    "ui.weak(",
    "Button::new(",
    "RichText::new(",
    "Label::new(",
    "on_hover_text(",
    "notify(",
    "notify_error(",
    "failed(",
    "bad(",
    "Invalid(",
    "Operation(",
];

/// The code from the start of the statement holding `at` up to `at`.
fn before(code: &[u8], at: usize) -> String {
    let mut depth = 0i32;
    let mut start = 0;
    for n in (0..at).rev() {
        match code[n] {
            b')' | b']' => depth += 1,
            b'(' | b'[' => depth -= 1,
            b';' | b'{' | b'}' if depth <= 0 => {
                start = n + 1;
                break;
            }
            _ => {}
        }
    }
    String::from_utf8_lossy(&code[start..at]).into_owned()
}

fn line_of(code: &[u8], at: usize) -> usize {
    code[..at].iter().filter(|&&b| b == b'\n').count() + 1
}

fn scan_text(file: &str, source: &Source, skip: &[(usize, usize)], out: &mut Vec<Finding>) {
    for (at, literal) in &source.strings {
        if skip.iter().any(|&(a, b)| *at >= a && *at < b) {
            continue;
        }
        let context = before(&source.code, *at);
        if UNSEEN.iter().any(|call| context.contains(call)) {
            continue;
        }
        let direct = context.trim_end().trim_end_matches("format!(").trim_end();
        let shown = SHOWN.iter().any(|call| direct.ends_with(call)) && !is_id(literal);
        // Keys and GPU debug labels are not words anyone reads.
        if is_key(literal) || literal.starts_with("mf-render ") || !(shown || has_words(literal)) {
            continue;
        }
        if DEFINITIONS.iter().any(|f| file.starts_with(f))
            && !REPORTS.iter().any(|call| context.contains(call))
        {
            continue;
        }
        let allowed = TEXT_ALLOWED
            .iter()
            .any(|(f, l, _)| *f == file && literal.starts_with(l));
        if !allowed {
            out.push(Finding {
                file: file.to_owned(),
                line: line_of(&source.code, *at),
                text: literal.clone(),
            });
        }
    }
}

/// Numbers that can only be a tolerance or a limit: those with an exponent, and
/// fractions below a hundredth.
fn tolerance_like(token: &str) -> bool {
    let plain: String = token.chars().filter(|&c| c != '_').collect();
    let plain = plain.trim_end_matches("f64").trim_end_matches("f32");
    if plain.starts_with("0x") || plain.starts_with("0b") {
        return false;
    }
    match plain.parse::<f64>() {
        Ok(v) => plain.contains(['e', 'E']) || (v != 0.0 && v.abs() < 0.01),
        Err(_) => false,
    }
}

/// Whether the line at `line` (from 1) belongs to a `const` that has a comment.
fn named_with_reason(lines: &[&str], line: usize) -> bool {
    let mut at = line - 1;
    // Up to the declaration the number is part of.
    loop {
        let text = lines[at].trim_start();
        let text = text
            .strip_prefix("pub(crate) ")
            .or_else(|| text.strip_prefix("pub(super) "))
            .or_else(|| text.strip_prefix("pub "))
            .unwrap_or(text);
        if text.starts_with("const ") || text.starts_with("static ") {
            break;
        }
        if at == 0 || text.ends_with(';') && at != line - 1 || text.starts_with("fn ") {
            return false;
        }
        at -= 1;
    }
    // A comment above, possibly shared by a run of constants.
    while at > 0 {
        at -= 1;
        let above = lines[at].trim_start();
        if above.starts_with("//") {
            return true;
        }
        if !(above.contains("const ") || above.starts_with("#[")) {
            break;
        }
    }
    false
}

fn scan_numbers(
    file: &str,
    text: &str,
    source: &Source,
    skip: &[(usize, usize)],
    out: &mut Vec<Finding>,
) {
    let code = &source.code;
    let lines: Vec<&str> = text.lines().collect();
    let part = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < code.len() {
        if !code[i].is_ascii_digit() || (i > 0 && part(code[i - 1])) {
            i += 1;
            continue;
        }
        let start = i;
        while i < code.len()
            && (part(code[i])
                || (code[i] == b'.' && code.get(i + 1).is_some_and(u8::is_ascii_digit))
                || (matches!(code[i], b'-' | b'+')
                    && matches!(code[i - 1], b'e' | b'E')
                    && !code[start..i].starts_with(b"0x")))
        {
            i += 1;
        }
        let token = String::from_utf8_lossy(&code[start..i]).into_owned();
        if !tolerance_like(&token) || skip.iter().any(|&(a, b)| start >= a && start < b) {
            continue;
        }
        let line = line_of(code, start);
        if named_with_reason(&lines, line)
            || NUMBER_ALLOWED
                .iter()
                .any(|(f, n, _)| *f == file && *n == token)
        {
            continue;
        }
        out.push(Finding {
            file: file.to_owned(),
            line,
            text: format!("{token}: {}", lines[line - 1].trim()),
        });
    }
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn scan() -> (Vec<Finding>, Vec<Finding>) {
    let root = std::env::var_os("MF_SCAN_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
        PathBuf::from,
    );
    let (mut text_found, mut numbers) = (Vec::new(), Vec::new());
    for name in CRATES {
        let mut files = Vec::new();
        sources(&root.join(name).join("src"), &mut files);
        files.sort();
        assert!(!files.is_empty(), "no sources for {name}");
        for path in files {
            let relative = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if test_only(&relative) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let source = lex(&text);
            let skip = test_ranges(&source.code);
            if !TABLES.contains(&relative.as_str()) {
                scan_text(&relative, &source, &skip, &mut text_found);
            }
            scan_numbers(&relative, &text, &source, &skip, &mut numbers);
        }
    }
    (text_found, numbers)
}

fn report(what: &str, found: &[Finding]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for f in found {
        *counts
            .entry(f.file.split('/').next().unwrap_or_default())
            .or_default() += 1;
    }
    let lines: Vec<String> = found
        .iter()
        .map(|f| format!("{}:{}: {}", f.file, f.line, f.text))
        .collect();
    format!("{} {what} {counts:?}\n{}", found.len(), lines.join("\n"))
}

#[test]
fn no_text_or_tolerance_is_written_where_it_is_used() {
    let (text, numbers) = scan();
    if std::env::var_os("MF_SCAN_LIST").is_some() {
        println!("{}", report("literal messages", &text));
        println!("{}", report("literal numbers", &numbers));
    }
    assert!(
        text.is_empty(),
        "{}",
        report("literal messages: put them in a string table", &text)
    );
    assert!(
        numbers.is_empty(),
        "{}",
        report(
            "literal tolerances or limits: use the tolerance, a setting or a commented constant",
            &numbers
        )
    );
}

#[test]
fn the_scan_sees_what_it_should() {
    let text = r##"
        fn f() {
            // "a comment here" 1e-9
            let c = '"';
            ui.label("f(x)");
            return Err(failed("no such thing"));
            log::warn!("not for users");
            let x = 1e-9;
        }
        /// Why.
        const OK: f64 = 1e-9;
        #[cfg(test)]
        mod tests { const A: &str = "test words here"; }
    "##;
    let source = lex(text);
    let skip = test_ranges(&source.code);
    let (mut words, mut numbers) = (Vec::new(), Vec::new());
    scan_text("x/src/a.rs", &source, &skip, &mut words);
    scan_numbers("x/src/a.rs", text, &source, &skip, &mut numbers);
    let words: Vec<&str> = words.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(words, ["f(x)", "no such thing"]);
    assert_eq!(numbers.len(), 1, "{numbers:?}");
}

/// The undo history keeps English step names; each has a key the app shows it
/// through.
#[test]
fn every_undo_step_has_a_key() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let table =
        std::fs::read_to_string(root.join("mf-diag/src/english/session.rs")).unwrap_or_default();
    let mut missing = Vec::new();
    for name in CRATES {
        let mut files = Vec::new();
        sources(&root.join(name).join("src"), &mut files);
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let source = lex(&text);
            let skip = test_ranges(&source.code);
            for (at, literal) in &source.strings {
                let context = before(&source.code, *at);
                let direct = context.trim_end();
                let step = ["transact(", "commit_preview_as_one_step(", ".apply("]
                    .iter()
                    .any(|call| direct.ends_with(call));
                let tested = test_only(&path.to_string_lossy().replace('\\', "/"))
                    || skip.iter().any(|&(a, b)| *at >= a && *at < b);
                let key = format!("\"undo.{}\"", literal.replace(' ', "_"));
                // Templates and generated models are not steps a user takes.
                let made = ["template", "stress product", "Pad"].contains(&literal.as_str());
                if step && !tested && !made && !table.contains(&key) {
                    missing.push(literal.clone());
                }
            }
        }
    }
    assert!(missing.is_empty(), "no `undo.*` key for {missing:?}");
}

/// Whether the number at `start..end` multiplies a tolerance.
fn scales_tolerance(code: &[u8], start: usize, end: usize) -> bool {
    const TOLERANCES: [&str; 3] = ["tol.linear", "tol.angular", "cx.angle()"];
    let text = String::from_utf8_lossy(code).into_owned();
    let path = |c: char| c.is_alphanumeric() || "_.()".contains(c);
    let after = text[end..].trim_start();
    let forward = after.strip_prefix('*').is_some_and(|rest| {
        let rest = rest.trim_start();
        let term = &rest[..rest.find(|c| !path(c)).unwrap_or(rest.len())];
        TOLERANCES.iter().any(|t| term.contains(t))
    });
    let before = text[..start].trim_end();
    let backward = before.strip_suffix('*').is_some_and(|rest| {
        let rest = rest.trim_end();
        let at = rest.rfind(|c| !path(c)).map_or(0, |n| n + 1);
        TOLERANCES.iter().any(|t| rest[at..].contains(t))
    });
    forward || backward
}

/// Numbers that scale a tolerance, other than one.
fn scan_factors(file: &str, text: &str, source: &Source, skip: &[(usize, usize)]) -> Vec<Finding> {
    let code = &source.code;
    let part = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.';
    let mut out = Vec::new();
    let mut i = 0;
    while i < code.len() {
        if !code[i].is_ascii_digit() || (i > 0 && part(code[i - 1])) {
            i += 1;
            continue;
        }
        let start = i;
        while i < code.len() && part(code[i]) {
            i += 1;
        }
        let token = String::from_utf8_lossy(&code[start..i]).into_owned();
        let one = token.replace('_', "").parse::<f64>() == Ok(1.0);
        if !one
            && !skip.iter().any(|&(a, b)| start >= a && start < b)
            && scales_tolerance(code, start, i)
        {
            let line = line_of(code, start);
            out.push(Finding {
                file: file.to_owned(),
                line,
                text: format!(
                    "{token}: {}",
                    text.lines().nth(line - 1).unwrap_or("").trim()
                ),
            });
        }
    }
    out
}

#[test]
fn the_kernel_gives_reasons_as_data_and_names_its_numbers() {
    let root = std::env::var_os("MF_SCAN_ROOT").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join(".."),
        PathBuf::from,
    );
    let (mut words, mut numbers) = (Vec::new(), Vec::new());
    for name in KERNEL {
        let mut files = Vec::new();
        sources(&root.join(name).join("src"), &mut files);
        files.sort();
        assert!(!files.is_empty(), "no sources for {name}");
        for path in files {
            let relative = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if test_only(&relative) {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let source = lex(&text);
            let skip = test_ranges(&source.code);
            if !REASONS.contains(&relative.as_str()) {
                let mut found = Vec::new();
                scan_text(&relative, &source, &skip, &mut found);
                let unseen = |f: &Finding| {
                    KERNEL_TEXT_ALLOWED.iter().any(|(file, start, _)| {
                        f.file.starts_with(file) && f.text.starts_with(start)
                    }) || text.lines().nth(f.line - 1).is_some_and(|line| {
                        // The literal may stand on the line after the call.
                        let above = text.lines().nth(f.line.saturating_sub(2)).unwrap_or("");
                        KERNEL_UNSEEN
                            .iter()
                            .any(|call| line.contains(call) || above.contains(call))
                    })
                };
                words.extend(found.into_iter().filter(|f| !unseen(f)));
            }
            scan_numbers(&relative, &text, &source, &skip, &mut numbers);
            numbers.extend(scan_factors(&relative, &text, &source, &skip));
        }
    }
    assert!(
        words.is_empty(),
        "{}",
        report("sentences outside the reason tables", &words)
    );
    assert!(
        numbers.is_empty(),
        "{}",
        report(
            "bare tolerances or factors: use a commented constant or an option",
            &numbers
        )
    );
}
