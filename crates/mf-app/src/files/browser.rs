//! The logic of the built-in file browser; drawing is in `browser_ui`.

use std::path::{Path, PathBuf};

use super::{DialogKind, EXTENSION};
use crate::strings::{tr, tr_args};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
}

/// What pressing Open or Save did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The dialog stays; `error` may say why.
    Stay,
    /// The file exists and saving would replace it.
    Confirm(PathBuf),
    Chosen(PathBuf),
}

#[derive(Debug)]
pub struct Browser {
    pub kind: DialogKind,
    pub folder: PathBuf,
    pub entries: Vec<Entry>,
    /// Text of the path field.
    pub path_text: String,
    pub file_name: String,
    pub error: Option<String>,
}

fn has_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Folders, then documents, each sorted by name without regard to case.
pub fn list(folder: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = std::fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            // `metadata` of the path follows links to folders.
            let folder = e.path().is_dir();
            (folder || has_extension(&e.path())).then_some(Entry { name, folder })
        })
        .collect();
    entries.sort_by_key(|e| (!e.folder, e.name.to_lowercase()));
    Ok(entries)
}

impl Browser {
    pub fn new(kind: DialogKind, folder: &Path) -> Self {
        let mut browser = Self {
            kind,
            folder: PathBuf::new(),
            entries: Vec::new(),
            path_text: String::new(),
            file_name: String::new(),
            error: None,
        };
        browser.enter(folder);
        browser
    }

    /// Show `folder`; on failure stay where we are and say why.
    pub fn enter(&mut self, folder: &Path) {
        match list(folder) {
            Ok(entries) => {
                self.folder = folder.to_path_buf();
                self.entries = entries;
                self.path_text = folder.display().to_string();
                self.error = None;
            }
            Err(e) => {
                self.error = Some(tr_args("ui.files.unreadable", &[("error", &e.to_string())]));
            }
        }
    }

    pub fn up(&mut self) {
        if let Some(parent) = self.folder.parent().map(Path::to_path_buf) {
            self.enter(&parent);
        }
    }

    /// Follow the typed path: into a folder, or select a file and its folder.
    pub fn go(&mut self) {
        let typed = self.folder.join(self.path_text.trim());
        if typed.is_dir() {
            self.enter(&typed);
            return;
        }
        match (typed.parent(), typed.file_name()) {
            (Some(parent), Some(name)) if parent.is_dir() => {
                let name = name.to_string_lossy().into_owned();
                self.enter(parent);
                self.file_name = name;
            }
            _ => {
                let path = typed.display().to_string();
                self.error = Some(tr_args("ui.files.missing", &[("path", &path)]));
            }
        }
    }

    /// Open a folder or select a file from the list.
    pub fn choose(&mut self, entry: &Entry) {
        if entry.folder {
            let next = self.folder.join(&entry.name);
            self.enter(&next);
        } else {
            self.file_name.clone_from(&entry.name);
            self.error = None;
        }
    }

    /// The Open or Save button.
    pub fn accept(&mut self) -> Outcome {
        let name = self.file_name.trim();
        if name.is_empty() {
            self.error = Some(tr("ui.files.no_name"));
            return Outcome::Stay;
        }
        let mut path = self.folder.join(name);
        if path.is_dir() {
            self.file_name.clear();
            self.enter(&path);
            return Outcome::Stay;
        }
        match self.kind {
            DialogKind::Open if path.is_file() => Outcome::Chosen(path),
            DialogKind::Open => {
                let path = path.display().to_string();
                self.error = Some(tr_args("ui.files.missing", &[("path", &path)]));
                Outcome::Stay
            }
            DialogKind::Save => {
                if !has_extension(&path) {
                    let mut text = path.into_os_string();
                    text.push(".");
                    text.push(EXTENSION);
                    path = text.into();
                }
                if path.exists() {
                    Outcome::Confirm(path)
                } else {
                    Outcome::Chosen(path)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    fn tree() -> TestDir {
        let dir = TestDir::new();
        std::fs::create_dir(dir.path().join("Sub")).unwrap();
        for name in ["b.mfd", "A.MFD", "notes.txt"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        std::fs::write(dir.path().join("Sub").join("c.mfd"), "").unwrap();
        dir
    }

    fn names(b: &Browser) -> Vec<&str> {
        b.entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn lists_folders_first_and_only_documents() {
        let dir = tree();
        let b = Browser::new(DialogKind::Open, dir.path());
        assert_eq!(names(&b), ["Sub", "A.MFD", "b.mfd"]);
    }

    #[test]
    fn navigates_and_reports_bad_paths() {
        let dir = tree();
        let mut b = Browser::new(DialogKind::Open, dir.path());
        let sub = b.entries[0].clone();
        b.choose(&sub);
        assert_eq!(names(&b), ["c.mfd"]);
        b.up();
        assert_eq!(b.folder, dir.path());
        b.path_text = "Sub/c.mfd".into();
        b.go();
        assert_eq!(b.file_name, "c.mfd");
        assert!(matches!(b.accept(), Outcome::Chosen(p) if p.ends_with("c.mfd")));
        b.path_text = "no/such/place".into();
        b.go();
        assert!(b.error.is_some());
        assert!(b.folder.ends_with("Sub"), "stays where it was");
    }

    #[test]
    fn open_requires_an_existing_file() {
        let dir = tree();
        let mut b = Browser::new(DialogKind::Open, dir.path());
        assert_eq!(b.accept(), Outcome::Stay);
        b.file_name = "gone.mfd".into();
        assert_eq!(b.accept(), Outcome::Stay);
        assert!(b.error.is_some());
    }

    #[test]
    fn save_adds_the_extension_and_asks_before_replacing() {
        let dir = tree();
        let mut b = Browser::new(DialogKind::Save, dir.path());
        b.file_name = "new part".into();
        assert_eq!(b.accept(), Outcome::Chosen(dir.path().join("new part.mfd")));
        b.file_name = "b".into();
        assert_eq!(b.accept(), Outcome::Confirm(dir.path().join("b.mfd")));
        b.file_name = "v1.2".into();
        assert_eq!(b.accept(), Outcome::Chosen(dir.path().join("v1.2.mfd")));
    }
}
