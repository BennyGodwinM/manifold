//! A thread-safe `log::Log` implementation writing to a size-rotated file.
//!
//! Files are `<name>.log` (current), `<name>.1.log` (newest old one) and so on up to
//! `<name>.<keep_files - 1>.log`. Each record is one line:
//! `UTC-timestamp LEVEL target message`; line breaks in the message are escaped.
//!
//! Logging never fails the caller. If the file cannot be written (folder cannot be
//! created, disk full, file locked) records go to stderr, one warning is recorded, and
//! the file is tried again after [`LogConfig::retry_after`].

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};
use std::time::{Duration, Instant, SystemTime};

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::{DiagError, Result, time};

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

    fn validate(&self) -> Result<()> {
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

    fn file(&self, index: usize) -> PathBuf {
        let name = &self.file_name;
        self.dir.join(if index == 0 {
            format!("{name}.log")
        } else {
            format!("{name}.{index}.log")
        })
    }
}

/// Where the current file's bytes go.
trait Sink: Write + Send {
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
type Opener = fn(&Path) -> io::Result<(Box<dyn Sink>, u64)>;

fn open_file(path: &Path) -> io::Result<(Box<dyn Sink>, u64)> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let file = OpenOptions::new().create(true).append(true).open(path)?;
    let len = file.metadata()?.len();
    Ok((Box::new(file), len))
}

struct FileState {
    file: Option<BufWriter<Box<dyn Sink>>>,
    size: u64,
    retry_at: Option<Instant>,
    warned: bool,
}

struct Shared {
    config: LogConfig,
    level: AtomicUsize,
    opener: Opener,
    file: Mutex<FileState>,
    ring: Mutex<VecDeque<String>>,
}

/// A poisoned lock only means another thread panicked; the data is still usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Locks without ever blocking for good, for use while panicking.
fn lock_briefly<T>(mutex: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    for _ in 0..100 {
        match mutex.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(p)) => return Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(1)),
        }
    }
    None
}

/// `eprintln!` panics when stderr is unusable, as in a windowed program.
fn to_stderr(line: &str) {
    let _ = writeln!(io::stderr(), "{line}");
}

fn format_line(level: Level, target: &str, args: std::fmt::Arguments<'_>) -> String {
    let mut message = String::new();
    // A failing `Display` leaves a partial message rather than a panic.
    let _ = message.write_fmt(args);
    let target: String = target
        .chars()
        .map(|c| if c.is_whitespace() { '_' } else { c })
        .collect();
    let message = message.replace('\r', "\\r").replace('\n', "\\n");
    format!(
        "{} {level} {target} {message}",
        time::timestamp(SystemTime::now())
    )
}

impl Shared {
    fn level(&self) -> LevelFilter {
        let stored = self.level.load(Ordering::Relaxed);
        LevelFilter::iter()
            .find(|l| *l as usize == stored)
            .unwrap_or(LevelFilter::Info)
    }

    fn remember(&self, line: String) {
        if self.config.recent_lines == 0 {
            return;
        }
        let mut ring = lock(&self.ring);
        while ring.len() >= self.config.recent_lines {
            ring.pop_front();
        }
        ring.push_back(line);
    }

    fn open(&self, state: &mut FileState) -> io::Result<()> {
        let (sink, size) = (self.opener)(&self.config.file(0))?;
        state.file = Some(BufWriter::with_capacity(self.config.buffer_bytes, sink));
        state.size = size;
        Ok(())
    }

    fn rotate(&self, state: &mut FileState) -> io::Result<()> {
        if let Some(mut file) = state.file.take() {
            file.flush()?;
        }
        let keep = self.config.keep_files;
        let absent_is_fine = |r: io::Result<()>| match r {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
        absent_is_fine(fs::remove_file(self.config.file(keep - 1)))?;
        for index in (0..keep - 1).rev() {
            absent_is_fine(fs::rename(
                self.config.file(index),
                self.config.file(index + 1),
            ))?;
        }
        self.open(state)
    }

    /// Removes old files left over from a run that kept more of them.
    fn prune(&self) {
        let Ok(entries) = fs::read_dir(&self.config.dir) else {
            return;
        };
        let prefix = format!("{}.", self.config.file_name);
        for entry in entries.flatten() {
            let name = entry.file_name();
            let index = name
                .to_str()
                .and_then(|n| n.strip_prefix(&prefix))
                .and_then(|n| n.strip_suffix(".log"))
                .and_then(|n| n.parse::<usize>().ok());
            if index.is_some_and(|i| i >= self.config.keep_files) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn try_write(&self, state: &mut FileState, line: &str, level: Level) -> io::Result<()> {
        if state.file.is_none() {
            self.open(state)?;
        }
        let length = line.len() as u64 + 1;
        if state.size > 0 && state.size.saturating_add(length) > self.config.max_bytes {
            self.rotate(state)?;
        }
        if let Some(file) = state.file.as_mut() {
            // One call per record, so an unbuffered write is not split.
            file.write_all(format!("{line}\n").as_bytes())?;
            state.size += length;
            if level == Level::Error {
                file.flush()?;
                file.sync()?;
            }
        }
        Ok(())
    }

    fn fail(&self, state: &mut FileState, error: &io::Error) {
        // Taking the parts apart avoids a second write attempt when dropping the buffer.
        if let Some(file) = state.file.take() {
            drop(file.into_parts());
        }
        state.retry_at = Instant::now().checked_add(self.config.retry_after);
        if !state.warned {
            state.warned = true;
            let warning = format_line(
                Level::Warn,
                "mf_diag",
                format_args!(
                    "cannot write log file {}: {error}; logging to stderr",
                    self.config.file(0).display()
                ),
            );
            to_stderr(&warning);
            self.remember(warning);
        }
    }

    fn write(&self, line: String, level: Level) {
        let mut state = lock(&self.file);
        let waiting = state.file.is_none() && state.retry_at.is_some_and(|t| Instant::now() < t);
        if waiting {
            to_stderr(&line);
        } else if let Err(error) = self.try_write(&mut state, &line, level) {
            self.fail(&mut state, &error);
            to_stderr(&line);
        }
        // Still under the file lock, so memory and file agree on the order.
        self.remember(line);
    }

    fn flush_state(&self, state: &mut FileState) {
        if let Some(Err(error)) = state.file.as_mut().map(Write::flush) {
            self.fail(state, &error);
        }
    }
}

/// The `log::Log` implementation. [`init`] installs one for the whole process.
pub struct Logger {
    shared: Arc<Shared>,
}

impl Logger {
    /// A logger that is not installed globally, with its handle.
    ///
    /// Fails only on invalid settings; an unusable folder is handled at run time.
    pub fn new(config: LogConfig) -> Result<(Self, LogHandle)> {
        Self::with_opener(config, open_file)
    }

    fn with_opener(config: LogConfig, opener: Opener) -> Result<(Self, LogHandle)> {
        config.validate()?;
        let shared = Arc::new(Shared {
            level: AtomicUsize::new(config.level as usize),
            opener,
            file: Mutex::new(FileState {
                file: None,
                size: 0,
                retry_at: None,
                warned: false,
            }),
            ring: Mutex::new(VecDeque::new()),
            config,
        });
        shared.prune();
        {
            let mut state = lock(&shared.file);
            if let Err(error) = shared.open(&mut state) {
                shared.fail(&mut state, &error);
            }
        }
        let handle = LogHandle {
            shared: Arc::clone(&shared),
        };
        Ok((Self { shared }, handle))
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= self.shared.level()
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            // Formatted before locking: a `Display` impl may itself log.
            let line = format_line(record.level(), record.target(), *record.args());
            self.shared.write(line, record.level());
        }
    }

    fn flush(&self) {
        let mut state = lock(&self.shared.file);
        self.shared.flush_state(&mut state);
    }
}

/// Controls a [`Logger`]. Dropping any clone flushes the file.
#[derive(Clone)]
pub struct LogHandle {
    shared: Arc<Shared>,
}

static GLOBAL: OnceLock<LogHandle> = OnceLock::new();

/// Installs a file logger for the whole process.
pub fn init(config: LogConfig) -> Result<LogHandle> {
    let level = config.level;
    let (logger, handle) = Logger::new(config)?;
    log::set_boxed_logger(Box::new(logger)).map_err(|_| DiagError::AlreadyInitialised)?;
    log::set_max_level(level);
    let _ = GLOBAL.set(handle.clone());
    Ok(handle)
}

/// The handle of the logger installed by [`init`], if any.
pub fn global() -> Option<&'static LogHandle> {
    GLOBAL.get()
}

impl LogHandle {
    /// Changes the level while running.
    pub fn set_level(&self, level: LevelFilter) {
        self.shared.level.store(level as usize, Ordering::Relaxed);
        if GLOBAL
            .get()
            .is_some_and(|g| Arc::ptr_eq(&g.shared, &self.shared))
        {
            log::set_max_level(level);
        }
    }

    /// The current level.
    pub fn level(&self) -> LevelFilter {
        self.shared.level()
    }

    /// Path of the current log file.
    pub fn path(&self) -> PathBuf {
        self.shared.config.file(0)
    }

    /// The last `n` lines, oldest first. Returns nothing rather than block if the
    /// buffer stays locked, so that it is safe to call from a panic hook.
    pub fn recent(&self, n: usize) -> Vec<String> {
        let Some(ring) = lock_briefly(&self.shared.ring) else {
            return Vec::new();
        };
        ring.iter()
            .skip(ring.len().saturating_sub(n))
            .cloned()
            .collect()
    }

    /// Writes buffered records to the file. Safe to call from a panic hook.
    pub fn flush(&self) {
        if let Some(mut state) = lock_briefly(&self.shared.file) {
            self.shared.flush_state(&mut state);
        }
    }
}

impl Drop for LogHandle {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    fn emit(logger: &Logger, level: Level, text: &str) {
        logger.log(
            &Record::builder()
                .level(level)
                .target("test")
                .args(format_args!("{text}"))
                .build(),
        );
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn read(handle: &LogHandle) -> String {
        handle.flush();
        fs::read_to_string(handle.path()).unwrap()
    }

    #[test]
    fn line_has_timestamp_level_target_message() {
        let dir = TempDir::new();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path())).unwrap();
        emit(&logger, Level::Info, "hello world");
        let text = read(&handle);
        let mut parts = text.trim_end().splitn(4, ' ');
        let stamp = parts.next().unwrap();
        assert_eq!(stamp.len(), 24);
        assert!(stamp.ends_with('Z'));
        assert_eq!(parts.next(), Some("INFO"));
        assert_eq!(parts.next(), Some("test"));
        assert_eq!(parts.next(), Some("hello world"));
    }

    #[test]
    fn line_breaks_are_escaped() {
        let dir = TempDir::new();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path())).unwrap();
        emit(&logger, Level::Info, "a\r\nb");
        let text = read(&handle);
        assert_eq!(text.lines().count(), 1);
        assert!(text.contains("a\\r\\nb"));
    }

    #[test]
    fn level_is_settable_at_run_time() {
        let dir = TempDir::new();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path())).unwrap();
        emit(&logger, Level::Debug, "hidden");
        handle.set_level(LevelFilter::Debug);
        assert_eq!(handle.level(), LevelFilter::Debug);
        emit(&logger, Level::Debug, "shown");
        handle.set_level(LevelFilter::Off);
        emit(&logger, Level::Error, "off");
        let text = read(&handle);
        assert!(text.contains("shown"));
        assert!(!text.contains("hidden") && !text.contains(" off"));
    }

    #[test]
    fn rotation_keeps_exactly_keep_files_within_size() {
        let dir = TempDir::new();
        let mut config = LogConfig::new(dir.path());
        config.max_bytes = 300;
        config.keep_files = 3;
        let (logger, handle) = Logger::new(config).unwrap();
        for i in 0..100 {
            emit(&logger, Level::Info, &format!("record {i:03}"));
        }
        handle.flush();
        assert_eq!(
            files(dir.path()),
            ["manifold.1.log", "manifold.2.log", "manifold.log"]
        );
        for name in files(dir.path()) {
            assert!(fs::metadata(dir.path().join(name)).unwrap().len() <= 300);
        }
        assert!(read(&handle).contains("record 099"));
    }

    #[test]
    fn oversized_record_is_written_alone() {
        let dir = TempDir::new();
        let mut config = LogConfig::new(dir.path());
        config.max_bytes = 100;
        config.keep_files = 2;
        let (logger, handle) = Logger::new(config).unwrap();
        emit(&logger, Level::Info, "small");
        emit(&logger, Level::Info, &"x".repeat(500));
        let text = read(&handle);
        assert_eq!(text.lines().count(), 1);
        assert!(text.len() > 500);
    }

    #[test]
    fn single_file_is_replaced_on_rotation() {
        let dir = TempDir::new();
        let mut config = LogConfig::new(dir.path());
        config.max_bytes = 100;
        config.keep_files = 1;
        let (logger, handle) = Logger::new(config).unwrap();
        for i in 0..20 {
            emit(&logger, Level::Info, &format!("record {i}"));
        }
        handle.flush();
        assert_eq!(files(dir.path()), ["manifold.log"]);
        assert!(read(&handle).len() <= 100);
    }

    #[test]
    fn restart_appends_and_prunes_extra_files() {
        let dir = TempDir::new();
        fs::write(dir.path().join("manifold.log"), "old\n").unwrap();
        fs::write(dir.path().join("manifold.7.log"), "stale\n").unwrap();
        fs::write(dir.path().join("other.7.log"), "keep\n").unwrap();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path())).unwrap();
        emit(&logger, Level::Info, "new");
        assert!(read(&handle).starts_with("old\n"));
        assert_eq!(files(dir.path()), ["manifold.log", "other.7.log"]);
    }

    #[test]
    fn missing_folder_is_created() {
        let dir = TempDir::new();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path().join("a/b"))).unwrap();
        emit(&logger, Level::Info, "made it");
        assert!(read(&handle).contains("made it"));
    }

    #[test]
    fn unwritable_folder_does_not_panic_and_warns_once() {
        let dir = TempDir::new();
        let blocker = dir.path().join("file");
        fs::write(&blocker, "").unwrap();
        let mut config = LogConfig::new(blocker.join("logs"));
        config.retry_after = Duration::ZERO;
        let (logger, handle) = Logger::new(config).unwrap();
        for _ in 0..5 {
            emit(&logger, Level::Error, "lost?");
        }
        logger.flush();
        let lines = handle.recent(100);
        assert_eq!(
            lines.iter().filter(|l| l.contains("WARN mf_diag")).count(),
            1
        );
        assert_eq!(lines.iter().filter(|l| l.contains("lost?")).count(), 5);
    }

    #[test]
    fn full_disk_does_not_panic_and_warns_once() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl Sink for Full {
            fn sync(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let dir = TempDir::new();
        let mut config = LogConfig::new(dir.path());
        config.retry_after = Duration::ZERO;
        let (logger, handle) = Logger::with_opener(config, |_| Ok((Box::new(Full), 0))).unwrap();
        for _ in 0..3 {
            emit(&logger, Level::Error, "no room");
        }
        let lines = handle.recent(100);
        assert_eq!(
            lines.iter().filter(|l| l.contains("WARN mf_diag")).count(),
            1
        );
        assert_eq!(lines.iter().filter(|l| l.contains("no room")).count(), 3);
    }

    #[test]
    fn failed_rotation_stays_bounded_and_recovers() {
        let dir = TempDir::new();
        // A folder where the old file should go makes rotation fail.
        let blocker = dir.path().join("manifold.1.log");
        fs::create_dir(&blocker).unwrap();
        let mut config = LogConfig::new(dir.path());
        config.max_bytes = 120;
        config.keep_files = 2;
        config.retry_after = Duration::ZERO;
        let (logger, handle) = Logger::new(config).unwrap();
        for i in 0..20 {
            emit(&logger, Level::Info, &format!("record {i}"));
        }
        assert!(read(&handle).len() <= 120);
        fs::remove_dir(&blocker).unwrap();
        emit(&logger, Level::Info, "after");
        assert!(read(&handle).contains("after"));
    }

    #[test]
    fn errors_are_flushed_at_once() {
        let dir = TempDir::new();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path())).unwrap();
        emit(&logger, Level::Info, "first");
        assert_eq!(fs::read_to_string(handle.path()).unwrap(), "");
        emit(&logger, Level::Error, "second");
        let text = fs::read_to_string(handle.path()).unwrap();
        assert!(text.contains("first") && text.contains("second"));
    }

    #[test]
    fn dropping_the_handle_flushes() {
        let dir = TempDir::new();
        let (logger, handle) = Logger::new(LogConfig::new(dir.path())).unwrap();
        emit(&logger, Level::Info, "buffered");
        let path = handle.path();
        drop(handle);
        assert!(fs::read_to_string(path).unwrap().contains("buffered"));
    }

    #[test]
    fn recent_returns_the_last_lines_in_order() {
        let dir = TempDir::new();
        let mut config = LogConfig::new(dir.path());
        config.recent_lines = 3;
        let (logger, handle) = Logger::new(config).unwrap();
        for i in 0..10 {
            emit(&logger, Level::Info, &format!("n{i}"));
        }
        let lines = handle.recent(100);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].ends_with("n7") && lines[2].ends_with("n9"));
        assert_eq!(handle.recent(1).len(), 1);
    }

    #[test]
    fn eight_threads_lose_no_lines() {
        let dir = TempDir::new();
        let mut config = LogConfig::new(dir.path());
        config.max_bytes = 4096;
        config.keep_files = 200;
        let (logger, handle) = Logger::new(config).unwrap();
        std::thread::scope(|scope| {
            for t in 0..8 {
                let logger = &logger;
                scope.spawn(move || {
                    for i in 0..250 {
                        emit(logger, Level::Info, &format!("t{t}-{i}."));
                    }
                });
            }
        });
        handle.flush();
        let mut seen = std::collections::HashSet::new();
        for name in files(dir.path()) {
            for line in fs::read_to_string(dir.path().join(name)).unwrap().lines() {
                assert!(line.ends_with('.'), "torn line: {line}");
                assert!(seen.insert(line.rsplit(' ').next().unwrap().to_owned()));
            }
        }
        assert_eq!(seen.len(), 2000);
    }

    #[test]
    fn invalid_settings_are_refused() {
        let dir = TempDir::new();
        let cases: [fn(&mut LogConfig); 3] = [
            |c| c.max_bytes = 0,
            |c| c.keep_files = 0,
            |c| c.file_name = "../x".to_owned(),
        ];
        for change in cases {
            let mut config = LogConfig::new(dir.path());
            change(&mut config);
            assert!(matches!(Logger::new(config), Err(DiagError::Invalid(_))));
        }
    }
}
