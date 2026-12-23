//! What the logger is told, and the file it writes to.

use super::*;

/// Settings of the log file.
#[derive(Debug, Clone)]
pub struct LogConfig {
    /// Folder of the log files; created if missing.
    pub dir: PathBuf,
    /// File name without extension. Default `manifold`.
    pub file_name: String,
    /// Size at which the current file is rotated. Only a single record longer than this
    /// can make a file exceed it. Default 5 MiB.
    pub max_bytes: u64,
    /// Number of files kept, the current one included. Default 5.
    pub keep_files: usize,
    /// Initial level. Default `Info`.
    pub level: LevelFilter,
    /// Number of lines kept in memory for [`LogHandle::recent`]. Default 500.
    pub recent_lines: usize,
    /// Size of the write buffer; 0 writes every record at once. Error records and
    /// [`LogHandle::flush`] always flush. Default 8 KiB.
    pub buffer_bytes: usize,
    /// Pause before trying the file again after a failure. Default 5 s.
    pub retry_after: Duration,
}

impl LogConfig {
    /// The default settings, writing into `dir`.
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            file_name: "manifold".to_owned(),
            max_bytes: 5 * 1024 * 1024,
            keep_files: 5,
            level: LevelFilter::Info,
            recent_lines: 500,
            buffer_bytes: 8 * 1024,
            retry_after: Duration::from_secs(5),
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        let bad = |what: &str| Err(DiagError::Invalid(what.to_owned()));
        if self.max_bytes == 0 {
            return bad("max_bytes must be at least 1");
        }
        if self.keep_files == 0 {
            return bad("keep_files must be at least 1");
        }
        if self.file_name.is_empty() || self.file_name.contains(['/', '\\', ':']) {
            return bad("file_name must be a plain file name");
        }
        Ok(())
    }

    pub(super) fn file(&self, index: usize) -> PathBuf {
        let name = &self.file_name;
        self.dir.join(if index == 0 {
            format!("{name}.log")
        } else {
            format!("{name}.{index}.log")
        })
    }
}

/// Where the current file's bytes go.
pub(super) trait Sink: Write + Send {
    /// Asks the operating system to put written data on disk.
    fn sync(&mut self) -> io::Result<()>;
}

impl Sink for File {
    fn sync(&mut self) -> io::Result<()> {
        self.sync_data()
    }
}

impl Sink for BufWriter<Box<dyn Sink>> {
    fn sync(&mut self) -> io::Result<()> {
        self.get_mut().sync()
    }
}

/// Opens the file for appending and returns it with its present length.
pub(super) type Opener = fn(&Path) -> io::Result<(Box<dyn Sink>, u64)>;

pub(super) fn open_file(path: &Path) -> io::Result<(Box<dyn Sink>, u64)> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let len = file.metadata()?.len();
    Ok((Box::new(file), len))
}
