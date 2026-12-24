//! Whole containers, containers read on demand and atomic writes.

use super::*;

/// A whole container in memory.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Container {
    /// Sections in file order.
    pub sections: Vec<Section>,
}

impl Container {
    /// Reads every section and verifies its checksum.
    ///
    /// # Errors
    /// Any container error of [`DocError`].
    pub fn from_reader(mut r: impl Read + Seek) -> Result<Self> {
        let table = read_table(&mut r)?;
        let sections = table
            .iter()
            .map(|e| read_section(&mut r, e))
            .collect::<Result<_>>()?;
        Ok(Self { sections })
    }

    /// Parses a container from memory.
    ///
    /// # Errors
    /// As [`Container::from_reader`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        Self::from_reader(io::Cursor::new(bytes))
    }

    /// Reads a container file.
    ///
    /// # Errors
    /// As [`Container::from_reader`].
    pub fn open(path: &Path) -> Result<Self> {
        Self::from_reader(io::BufReader::new(File::open(path)?))
    }

    /// The serialized container.
    ///
    /// # Errors
    /// More than [`MAX_SECTIONS`] sections.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        write_sections(&mut out, &self.sections.iter().collect::<Vec<_>>())?;
        Ok(out)
    }

    /// Writes the container atomically.
    ///
    /// # Errors
    /// I/O failures; an existing file is then left as it was.
    pub fn save(&self, path: &Path) -> Result<()> {
        let refs: Vec<&Section> = self.sections.iter().collect();
        atomic_write(path, |w| write_sections(w, &refs))?;
        Ok(())
    }

    /// The section with this tag.
    pub fn section(&self, tag: [u8; 4]) -> Option<&Section> {
        self.sections.iter().find(|s| s.tag == tag)
    }
}

/// A container opened for lazy reading: only the table is read up front.
#[derive(Debug)]
pub struct ContainerFile {
    file: File,
    table: Vec<Entry>,
}

impl ContainerFile {
    /// Opens a file and reads its section table.
    ///
    /// # Errors
    /// I/O and header errors.
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let table = read_table(&mut file)?;
        Ok(Self { file, table })
    }

    /// Tags present, in file order.
    pub fn tags(&self) -> impl Iterator<Item = [u8; 4]> + '_ {
        self.table.iter().map(|e| e.tag)
    }

    /// Reads and verifies one section; `None` if absent.
    ///
    /// # Errors
    /// I/O, truncation or checksum errors.
    pub fn section(&mut self, tag: [u8; 4]) -> Result<Option<Section>> {
        match self.table.iter().find(|e| e.tag == tag) {
            Some(e) => read_section(&mut self.file, e).map(Some),
            None => Ok(None),
        }
    }
}

fn temp_path(path: &Path) -> io::Result<PathBuf> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = path.file_name().ok_or_else(|| {
        let message = mf_diag::msg!("doc.file.no_name");
        io::Error::new(io::ErrorKind::InvalidInput, message)
    })?;
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    Ok(path.with_file_name(temp))
}

fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && attempt < RENAME_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(RENAME_PAUSE);
            }
            other => return other,
        }
    }
}

/// Writes a file so that readers see either the old or the new content:
/// temporary file in the same folder, flush, sync, rename.
///
/// # Errors
/// Errors of `write` or the file system; the target is then untouched and the
/// temporary file removed.
pub fn atomic_write(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
) -> io::Result<()> {
    let temp = temp_path(path)?;
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| {
        let mut w = BufWriter::new(file);
        write(&mut w)?;
        let file = w.into_inner().map_err(io::IntoInnerError::into_error)?;
        file.sync_all()?;
        drop(file);
        replace(&temp, path)
    })();
    if result.is_err()
        && let Err(e) = fs::remove_file(&temp)
    {
        log::warn!("could not remove {}: {e}", temp.display());
    }
    result
}
