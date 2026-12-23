//! A thread-safe `log::Log` implementation writing to a size-rotated file.
//!
//! Files are `<name>.log` (current), `<name>.1.log` (newest old one) and so on up to
//! `<name>.<keep_files - 1>.log`. Each record is one line:
//! `UTC-timestamp LEVEL target message`; line breaks in the message are escaped.
//!
//! Logging never fails the caller. If the file cannot be written (folder cannot be
//! created, disk full, file locked) records go to stderr, one warning is recorded, and
//! the file is tried again after [`LogConfig::retry_after`].

pub use config::LogConfig;
use config::{Opener, Sink, open_file};
mod config;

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
mod tests;
