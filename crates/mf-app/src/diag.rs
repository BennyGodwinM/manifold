//! Log file, panic hook and finding the report of an earlier crash.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use log::LevelFilter;
use mf_cmd::Settings;
use mf_diag::crash::{self, CrashConfig, CrashReport};
use mf_diag::logging::{self, LogConfig, LogHandle};

use crate::branding::PRODUCT;

/// Largest crash report that is read back.
const MAX_REPORT_BYTES: u64 = 4 * 1024 * 1024;
/// Holds the name of the newest report the user has seen.
const SEEN: &str = "seen.txt";

type Flush = Box<dyn Fn() + Send + Sync>;

/// What to run when the program panics. The document session puts the flush
/// of its journal here.
#[derive(Clone, Default)]
pub struct CrashSlot(Arc<Mutex<Option<Flush>>>);

impl CrashSlot {
    pub fn set(&self, action: impl Fn() + Send + Sync + 'static) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(action));
    }

    pub fn run(&self) {
        // The panicking thread may hold the lock; skipping beats hanging.
        if let Ok(slot) = self.0.try_lock()
            && let Some(action) = slot.as_ref()
        {
            action();
        }
    }
}

pub fn logs_dir(config: &Path) -> PathBuf {
    config.join("logs")
}

pub fn crashes_dir(config: &Path) -> PathBuf {
    config.join("crashes")
}

fn level(settings: &Settings) -> LevelFilter {
    settings
        .get_str("log.level")
        .and_then(|l| l.parse().ok())
        .unwrap_or(LevelFilter::Info)
}

fn count(settings: &Settings, key: &str) -> usize {
    usize::try_from(settings.get_int(key).unwrap_or_default()).unwrap_or_default()
}

/// Start the log file. Failure is reported on stderr and is not fatal.
pub fn start_logging(config: &Path, settings: &Settings) -> Option<LogHandle> {
    let mut log = LogConfig::new(logs_dir(config));
    log.level = level(settings);
    log.max_bytes = count(settings, "log.max_mb").max(1) as u64 * 1024 * 1024;
    log.keep_files = count(settings, "log.files").max(1);
    log.recent_lines = count(settings, "log.viewer_lines");
    match logging::init(log) {
        Ok(handle) => Some(handle),
        Err(e) => {
            let reason = e.to_string();
            let text = crate::strings::tr_args("app.error.no_log", &[("reason", &reason)]);
            eprintln!("{text}");
            None
        }
    }
}

/// Write a report on panic, then run `slot`.
pub fn install_crash_hook(config: &Path, settings: &Settings, slot: CrashSlot) {
    let mut hook = CrashConfig::new(crashes_dir(config), env!("CARGO_PKG_VERSION"));
    hook.log_lines = count(settings, "crash.log_lines");
    hook.keep_reports = count(settings, "crash.keep_reports").max(1);
    hook.on_crash = Some(Box::new(move |_| slot.run()));
    crash::install_panic_hook(hook);
    log::info!("{PRODUCT} {} started", env!("CARGO_PKG_VERSION"));
}

/// A crash report the user has not seen yet.
#[derive(Debug, Clone, PartialEq)]
pub struct CrashNotice {
    pub path: PathBuf,
    /// `None` if the file could not be read.
    pub report: Option<CrashReport>,
}

/// The newest report, unless it was already marked as seen.
pub fn new_crash(config: &Path) -> Option<CrashNotice> {
    let dir = crashes_dir(config);
    let newest = crash::list_reports(&dir)
        .map_err(|e| log::warn!("{e}"))
        .ok()?
        .pop()?;
    let seen = std::fs::read_to_string(dir.join(SEEN)).unwrap_or_default();
    let name = newest.file_name()?.to_string_lossy();
    // Report names start with their time, so they sort by age.
    if name.as_ref() <= seen.trim() {
        return None;
    }
    let report = CrashReport::load(&newest, MAX_REPORT_BYTES)
        .map_err(|e| log::warn!("{e}"))
        .ok();
    Some(CrashNotice {
        path: newest,
        report,
    })
}

/// Do not show this report, or older ones, again.
pub fn mark_seen(config: &Path, report: &Path) {
    let Some(name) = report.file_name() else {
        return;
    };
    let file = crashes_dir(config).join(SEEN);
    if let Err(e) = std::fs::write(&file, name.to_string_lossy().as_bytes()) {
        log::warn!("{}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[derive(Debug, thiserror::Error)]
    #[error("disk on fire")]
    struct Boom;

    #[test]
    fn a_new_report_is_offered_once() {
        let dir = TestDir::new();
        assert_eq!(new_crash(dir.path()), None);
        let report = CrashReport::from_error("1.0", &Boom, Vec::new());
        let path = report.write(&crashes_dir(dir.path())).unwrap();
        let notice = new_crash(dir.path()).unwrap();
        assert_eq!(notice.path, path);
        assert_eq!(notice.report.unwrap().message, "disk on fire");
        mark_seen(dir.path(), &path);
        assert_eq!(new_crash(dir.path()), None);
        let second = report.write(&crashes_dir(dir.path())).unwrap();
        assert_eq!(new_crash(dir.path()).unwrap().path, second);
    }

    #[test]
    fn a_damaged_report_is_still_announced() {
        let dir = TestDir::new();
        let crashes = crashes_dir(dir.path());
        std::fs::create_dir_all(&crashes).unwrap();
        std::fs::write(crashes.join("crash-9-1-0001.json"), "{").unwrap();
        assert_eq!(new_crash(dir.path()).unwrap().report, None);
    }

    #[test]
    fn the_crash_slot_runs_what_was_put_in_it() {
        let slot = CrashSlot::default();
        slot.run();
        let ran = Arc::new(Mutex::new(0));
        let count = Arc::clone(&ran);
        slot.set(move || *count.lock().unwrap() += 1);
        slot.clone().run();
        assert_eq!(*ran.lock().unwrap(), 1);
    }
}
