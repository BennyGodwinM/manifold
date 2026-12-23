//! Crash reports: written by a panic hook, or built from an error without panicking.
//!
//! Each report is one JSON file, `crash-<time>-<process>-<number>.json`.

use std::backtrace::Backtrace;
use std::cell::Cell;
use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::logging::{self, LogHandle};
use crate::{DiagError, Result, context, read_limited, time};

/// What produced a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportKind {
    /// A panic.
    Panic,
    /// An error the program handled but wants on record.
    Error,
}

/// The contents of a crash report file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrashReport {
    /// What produced the report.
    pub kind: ReportKind,
    /// UTC time.
    pub timestamp: String,
    /// Version of the program.
    pub app_version: String,
    /// Operating system and processor architecture.
    pub os: String,
    /// Name of the reporting thread.
    pub thread: String,
    /// Panic message, or the error and its causes.
    pub message: String,
    /// `file:line:column` of the panic.
    pub location: Option<String>,
    /// Call stack; symbol names depend on the build.
    pub backtrace: String,
    /// The last log lines, oldest first.
    pub log_lines: Vec<String>,
}

impl CrashReport {
    fn new(
        kind: ReportKind,
        app_version: &str,
        message: String,
        location: Option<String>,
        log_lines: Vec<String>,
    ) -> Self {
        Self {
            kind,
            timestamp: time::timestamp(SystemTime::now()),
            app_version: app_version.to_owned(),
            os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            thread: std::thread::current()
                .name()
                .unwrap_or("<unnamed>")
                .to_owned(),
            message,
            location,
            backtrace: Backtrace::force_capture().to_string(),
            log_lines,
        }
    }

    /// A report of `error` and everything that caused it.
    pub fn from_error(app_version: &str, error: &dyn Error, log_lines: Vec<String>) -> Self {
        let message = context::chain(error).join(": ");
        Self::new(ReportKind::Error, app_version, message, None, log_lines)
    }

    /// Writes the report into `dir` (created if missing) and returns the file's path.
    /// The file appears complete or not at all.
    pub fn write(&self, dir: &Path) -> Result<PathBuf> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let io = |action, path: &Path| {
            let path = path.to_path_buf();
            move |source| DiagError::Io {
                action,
                path,
                source,
            }
        };
        fs::create_dir_all(dir).map_err(io("create", dir))?;
        let name = format!(
            "crash-{}-{}-{:04}",
            time::file_stamp(SystemTime::now()),
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = dir.join(format!("{name}.json"));
        let temporary = dir.join(format!("{name}.tmp"));
        let json = serde_json::to_vec_pretty(self).map_err(|source| DiagError::Json {
            path: path.clone(),
            source,
        })?;
        let written = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .and_then(|mut file| {
                file.write_all(&json)?;
                file.sync_all()
            })
            .and_then(|()| fs::rename(&temporary, &path));
        if let Err(source) = written {
            let _ = fs::remove_file(&temporary);
            return Err(io("write", &path)(source));
        }
        Ok(path)
    }

    /// Reads a report back, refusing files larger than `max_bytes`.
    pub fn load(path: &Path, max_bytes: u64) -> Result<Self> {
        let bytes = read_limited(path, max_bytes)?;
        serde_json::from_slice(&bytes).map_err(|source| DiagError::Json {
            path: path.to_path_buf(),
            source,
        })
    }
}

/// The report files in `dir`, oldest first. A missing folder holds none.
pub fn list_reports(dir: &Path) -> Result<Vec<PathBuf>> {
    let io = |source| DiagError::Io {
        action: "list",
        path: dir.to_path_buf(),
        source,
    };
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(e)),
    };
    let mut reports = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io)?;
        let is_report = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".json"));
        if is_report {
            reports.push(entry.path());
        }
    }
    reports.sort();
    Ok(reports)
}

/// Called after a panic's report is written.
pub type CrashCallback = Box<dyn Fn(&CrashReport) + Send + Sync>;

/// Settings of the panic hook.
pub struct CrashConfig {
    /// Folder of the report files.
    pub dir: PathBuf,
    /// Version put into reports.
    pub app_version: String,
    /// Lets the program save its work, for instance by flushing the autosave journal.
    /// It runs on its own thread while the panicking thread waits, so it must not
    /// need a lock that thread may hold.
    pub on_crash: Option<CrashCallback>,
    /// Logger to take lines from; `None` means the one installed by [`logging::init`].
    pub log: Option<LogHandle>,
    /// Number of log lines in a report. Default 100.
    pub log_lines: usize,
    /// Number of report files kept; 0 keeps all. Default 20.
    pub keep_reports: usize,
}

impl CrashConfig {
    /// The default settings.
    pub fn new(dir: impl Into<PathBuf>, app_version: impl Into<String>) -> Self {
        Self {
            dir: dir.into(),
            app_version: app_version.into(),
            on_crash: None,
            log: None,
            log_lines: 100,
            keep_reports: 20,
        }
    }
}

thread_local! {
    /// Set on the callback thread, so a panic there is not reported again.
    static IN_CALLBACK: Cell<bool> = const { Cell::new(false) };
}

/// Installs a panic hook that writes a report, runs `on_crash` and then calls the hook
/// that was installed before. Call it once, early in `main`.
pub fn install_panic_hook(config: CrashConfig) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !IN_CALLBACK.get() {
            handle_panic(&config, info);
        }
        previous(info);
    }));
}

fn handle_panic(config: &CrashConfig, info: &PanicHookInfo<'_>) {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "<panic message is not text>".to_owned());
    let location = info.location().map(ToString::to_string);
    let log: Option<&LogHandle> = match &config.log {
        Some(log) => Some(log),
        None => logging::global(),
    };
    let lines = log.map(|l| l.recent(config.log_lines)).unwrap_or_default();
    if let Some(log) = log {
        log.flush();
    }
    let report = CrashReport::new(
        ReportKind::Panic,
        &config.app_version,
        message,
        location,
        lines,
    );
    match report.write(&config.dir) {
        Ok(_) => prune(&config.dir, config.keep_reports),
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "no crash report: {error}");
        }
    }
    if let Some(callback) = &config.on_crash {
        run_callback(callback, &report);
    }
}

/// A panic inside a panic hook aborts the process, so the callback gets its own thread.
fn run_callback(callback: &CrashCallback, report: &CrashReport) {
    let failed = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("mf-crash-callback".to_owned())
            .spawn_scoped(scope, || {
                IN_CALLBACK.set(true);
                callback(report);
            })
            .map(|thread| thread.join().is_err())
            .unwrap_or(true)
    });
    if failed {
        let _ = writeln!(std::io::stderr(), "the crash callback did not finish");
    }
}

fn prune(dir: &Path, keep: usize) {
    if keep == 0 {
        return;
    }
    if let Ok(reports) = list_reports(dir) {
        for old in reports.iter().take(reports.len().saturating_sub(keep)) {
            let _ = fs::remove_file(old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TempDir;

    #[derive(Debug, thiserror::Error)]
    #[error("rebuild failed")]
    struct Outer(#[source] std::io::Error);

    fn sample() -> CrashReport {
        let error = Outer(std::io::Error::other("edge is degenerate"));
        CrashReport::from_error("1.2.3", &error, vec!["a line".to_owned()])
    }

    #[test]
    fn report_from_error_holds_the_chain() {
        let report = sample();
        assert_eq!(report.kind, ReportKind::Error);
        assert_eq!(report.message, "rebuild failed: edge is degenerate");
        assert_eq!(report.app_version, "1.2.3");
        assert!(report.os.contains(std::env::consts::OS));
        assert!(!report.backtrace.is_empty());
    }

    #[test]
    fn report_round_trips_through_a_file() {
        let dir = TempDir::new();
        let report = sample();
        let path = report.write(&dir.path().join("crashes")).unwrap();
        assert_eq!(CrashReport::load(&path, 1 << 20).unwrap(), report);
    }

    #[test]
    fn reports_are_listed_oldest_first_and_pruned() {
        let dir = TempDir::new();
        let written: Vec<PathBuf> = (0..4)
            .map(|_| sample().write(dir.path()).unwrap())
            .collect();
        fs::write(dir.path().join("notes.txt"), "").unwrap();
        assert_eq!(list_reports(dir.path()).unwrap(), written);
        prune(dir.path(), 2);
        assert_eq!(list_reports(dir.path()).unwrap(), written[2..]);
    }

    #[test]
    fn missing_folder_lists_nothing() {
        let dir = TempDir::new();
        assert!(list_reports(&dir.path().join("no")).unwrap().is_empty());
    }

    #[test]
    fn oversized_or_damaged_reports_are_errors() {
        let dir = TempDir::new();
        let path = sample().write(dir.path()).unwrap();
        assert!(matches!(
            CrashReport::load(&path, 10),
            Err(DiagError::TooLarge { .. })
        ));
        fs::write(&path, "{\"kind\":").unwrap();
        assert!(matches!(
            CrashReport::load(&path, 1000),
            Err(DiagError::Json { .. })
        ));
    }

    #[test]
    fn unwritable_report_folder_is_an_error() {
        let dir = TempDir::new();
        let blocker = dir.path().join("file");
        fs::write(&blocker, "").unwrap();
        assert!(matches!(
            sample().write(&blocker.join("x")),
            Err(DiagError::Io { .. })
        ));
    }
}
