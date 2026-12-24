//! The string table: keys such as `cmd.file.save.label` to text with `{name}`
//! placeholders. `{{` and `}}` stand for literal braces.
//!
//! Each crate registers its English text from Rust code. Translations and overrides are
//! flat JSON objects in `<lang>.json` files. A lookup tries the current language, then
//! the registered English, and finally returns the key itself.
//!
//! The free functions use one table for the whole process; [`StringTable`] is the same
//! thing as a value.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::{DiagError, Result, read_limited};

/// Language of the registered strings.
pub const ENGLISH: &str = "en";

/// Suggested size limit for a language file.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// Text of this crate's own messages.
const BUILT_IN: &[(&str, &str)] = &[
    ("diag.error.plain", "{operation} failed: {cause}"),
    ("diag.error.node", "{operation} failed on {node}: {cause}"),
    (
        "diag.error.document",
        "{operation} failed in {document}: {cause}",
    ),
    (
        "diag.error.node_document",
        "{operation} failed on {node} in {document}: {cause}",
    ),
    ("diag.error.unknown_cause", "no cause was reported"),
    ("msg.verbatim", "{text}"),
];

struct Tables {
    english: BTreeMap<String, String>,
    loaded: HashMap<String, HashMap<String, String>>,
    current: String,
}

/// A set of strings with a current language.
pub struct StringTable {
    tables: RwLock<Tables>,
    missing: Mutex<HashSet<String>>,
}

impl Default for StringTable {
    fn default() -> Self {
        Self::new()
    }
}

/// Language codes become file names, so only plain ones are accepted.
fn check_language(lang: &str) -> Result<()> {
    let plain = !lang.is_empty()
        && lang
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if plain {
        Ok(())
    } else {
        Err(DiagError::Invalid(format!("language code {lang:?}")))
    }
}

/// Fills `{name}` placeholders in one pass, so values are never expanded again.
/// Unknown or unfinished placeholders stay as written.
fn substitute(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        if rest.starts_with("{{") || rest.starts_with("}}") {
            out.push_str(&rest[..1]);
            rest = &rest[2..];
            continue;
        }
        let value = rest
            .strip_prefix('{')
            .and_then(|r| r.find('}').map(|end| &r[..end]))
            .and_then(|name| args.iter().find(|(n, _)| *n == name));
        if let Some((name, value)) = value {
            out.push_str(value);
            rest = &rest[name.len() + 2..];
        } else {
            out.push_str(&rest[..1]);
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

impl StringTable {
    /// A table holding only this crate's messages, set to English.
    pub fn new() -> Self {
        let table = Self {
            tables: RwLock::new(Tables {
                english: BTreeMap::new(),
                loaded: HashMap::new(),
                current: ENGLISH.to_owned(),
            }),
            missing: Mutex::new(HashSet::new()),
        };
        table.register(BUILT_IN);
        for english in crate::english::ALL {
            table.register(english);
        }
        table
    }

    fn read(&self) -> RwLockReadGuard<'_, Tables> {
        self.tables.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> RwLockWriteGuard<'_, Tables> {
        self.tables.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// Adds English text. A key registered again with other text takes the new text
    /// and is reported in the log.
    pub fn register(&self, entries: &[(&str, &str)]) {
        let mut changed = Vec::new();
        {
            let mut tables = self.write();
            for (key, text) in entries {
                let old = tables.english.insert((*key).to_owned(), (*text).to_owned());
                if old.is_some_and(|old| old != *text) {
                    changed.push(*key);
                }
            }
        }
        for key in changed {
            log::warn!("string {key:?} registered twice with different text");
        }
    }

    /// Adds text for a language. Empty text counts as not translated.
    pub fn add(
        &self,
        lang: &str,
        entries: impl IntoIterator<Item = (String, String)>,
    ) -> Result<()> {
        check_language(lang)?;
        let mut tables = self.write();
        let table = tables.loaded.entry(lang.to_owned()).or_default();
        table.extend(entries.into_iter().filter(|(_, text)| !text.is_empty()));
        Ok(())
    }

    /// Loads `<dir>/<lang>.json`. Returns `false` if there is no such file.
    pub fn load(&self, dir: &Path, lang: &str, max_bytes: u64) -> Result<bool> {
        check_language(lang)?;
        let path = dir.join(format!("{lang}.json"));
        let bytes = match read_limited(&path, max_bytes) {
            Ok(bytes) => bytes,
            Err(DiagError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        let entries: HashMap<String, String> =
            serde_json::from_slice(&bytes).map_err(|source| DiagError::Json { path, source })?;
        self.add(lang, entries)?;
        Ok(true)
    }

    /// Switches the language. A language without a table shows English.
    pub fn set_language(&self, lang: &str) -> Result<()> {
        check_language(lang)?;
        self.write().current = lang.to_owned();
        Ok(())
    }

    /// The current language code.
    pub fn language(&self) -> String {
        self.read().current.clone()
    }

    fn lookup(&self, key: &str) -> Option<String> {
        let tables = self.read();
        tables
            .loaded
            .get(&tables.current)
            .and_then(|table| table.get(key))
            .or_else(|| tables.english.get(key))
            .cloned()
    }

    /// The text of `key` with placeholders filled from `args`.
    pub fn tr_args(&self, key: &str, args: &[(&str, &str)]) -> String {
        if let Some(text) = self.lookup(key) {
            return substitute(&text, args);
        }
        let first = self
            .missing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_owned());
        if first {
            log::warn!("no string for key {key:?}");
        }
        key.to_owned()
    }

    /// The text of `key`.
    pub fn tr(&self, key: &str) -> String {
        self.tr_args(key, &[])
    }

    /// Every registered key with its English text, sorted, as JSON for translators.
    pub fn export_template(&self) -> Result<String> {
        serde_json::to_string_pretty(&self.read().english).map_err(|source| DiagError::Json {
            path: "string template".into(),
            source,
        })
    }
}

static GLOBAL: LazyLock<StringTable> = LazyLock::new(StringTable::new);

/// The process-wide table.
pub fn table() -> &'static StringTable {
    &GLOBAL
}

/// [`StringTable::register`] on the process-wide table.
pub fn register(entries: &[(&str, &str)]) {
    table().register(entries);
}

/// [`StringTable::load`] on the process-wide table.
pub fn load(dir: &Path, lang: &str, max_bytes: u64) -> Result<bool> {
    table().load(dir, lang, max_bytes)
}

/// [`StringTable::set_language`] on the process-wide table.
pub fn set_language(lang: &str) -> Result<()> {
    table().set_language(lang)
}

/// [`StringTable::language`] on the process-wide table.
pub fn language() -> String {
    table().language()
}

/// [`StringTable::tr`] on the process-wide table.
pub fn tr(key: &str) -> String {
    table().tr(key)
}

/// [`StringTable::tr_args`] on the process-wide table.
pub fn tr_args(key: &str, args: &[(&str, &str)]) -> String {
    table().tr_args(key, args)
}

/// [`StringTable::export_template`] on the process-wide table.
pub fn export_template() -> Result<String> {
    table().export_template()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    const MAX: u64 = DEFAULT_MAX_FILE_BYTES;

    fn table() -> StringTable {
        let t = StringTable::new();
        t.register(&[
            ("cmd.file.save.label", "Save"),
            ("msg.saved", "Saved {name} ({count} parts)"),
        ]);
        t
    }

    #[test]
    fn placeholders_are_filled() {
        let text = table().tr_args("msg.saved", &[("name", "A"), ("count", "3")]);
        assert_eq!(text, "Saved A (3 parts)");
    }

    #[test]
    fn substitution_edge_cases() {
        let a = [("a", "{b}"), ("b", "no")];
        assert_eq!(substitute("{a}{a}", &a), "{b}{b}");
        assert_eq!(substitute("{{a}} {zz} {a", &a), "{a} {zz} {a");
        assert_eq!(substitute("é}{b}ü", &a), "é}noü");
        assert_eq!(substitute("{}{", &a), "{}{");
    }

    #[test]
    fn missing_key_returns_itself_and_is_noted_once() {
        let t = table();
        assert_eq!(t.tr("no.such.key"), "no.such.key");
        assert_eq!(t.tr("no.such.key"), "no.such.key");
        assert_eq!(t.missing.lock().unwrap().len(), 1);
    }

    #[test]
    fn language_switches_and_falls_back_to_english() {
        let dir = TempDir::new();
        std::fs::write(
            dir.path().join("de.json"),
            r#"{"cmd.file.save.label":"Speichern","msg.saved":""}"#,
        )
        .unwrap();
        let t = table();
        assert!(t.load(dir.path(), "de", MAX).unwrap());
        assert_eq!(t.tr("cmd.file.save.label"), "Save");
        t.set_language("de").unwrap();
        assert_eq!(t.language(), "de");
        assert_eq!(t.tr("cmd.file.save.label"), "Speichern");
        assert_eq!(t.tr("msg.saved"), "Saved {name} ({count} parts)");
        t.set_language(ENGLISH).unwrap();
        assert_eq!(t.tr("cmd.file.save.label"), "Save");
    }

    #[test]
    fn english_override_file_wins() {
        let dir = TempDir::new();
        std::fs::write(
            dir.path().join("en.json"),
            r#"{"cmd.file.save.label":"Store"}"#,
        )
        .unwrap();
        let t = table();
        assert!(t.load(dir.path(), ENGLISH, MAX).unwrap());
        assert_eq!(t.tr("cmd.file.save.label"), "Store");
    }

    #[test]
    fn template_round_trips() {
        let dir = TempDir::new();
        let t = table();
        let template = t.export_template().unwrap();
        let parsed: BTreeMap<String, String> = serde_json::from_str(&template).unwrap();
        assert_eq!(parsed["cmd.file.save.label"], "Save");
        let english: usize = crate::english::ALL.iter().map(|t| t.len()).sum();
        assert_eq!(parsed.len(), BUILT_IN.len() + english + 2);
        std::fs::write(dir.path().join("xx.json"), &template).unwrap();
        assert!(t.load(dir.path(), "xx", MAX).unwrap());
        t.set_language("xx").unwrap();
        for (key, text) in &parsed {
            assert_eq!(t.lookup(key).as_ref(), Some(text));
        }
    }

    #[test]
    fn bad_language_files_are_handled() {
        let dir = TempDir::new();
        let t = table();
        assert!(!t.load(dir.path(), "fr", MAX).unwrap());
        std::fs::write(dir.path().join("fr.json"), "[1,2]").unwrap();
        assert!(matches!(
            t.load(dir.path(), "fr", MAX),
            Err(DiagError::Json { .. })
        ));
        assert!(matches!(
            t.load(dir.path(), "fr", 2),
            Err(DiagError::TooLarge { .. })
        ));
    }

    #[test]
    fn language_codes_cannot_leave_the_folder() {
        let t = table();
        for code in ["", "../de", "a/b", "c:", "de.json"] {
            assert!(t.set_language(code).is_err());
            assert!(t.load(Path::new("."), code, MAX).is_err());
        }
        t.set_language("pt-BR").unwrap();
    }

    #[test]
    fn process_wide_table_works() {
        register(&[("test.global.key", "Hello {who}")]);
        assert_eq!(tr_args("test.global.key", &[("who", "you")]), "Hello you");
        assert!(export_template().unwrap().contains("test.global.key"));
        assert_eq!(language(), ENGLISH);
    }
}
