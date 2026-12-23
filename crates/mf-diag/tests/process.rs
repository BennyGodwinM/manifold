//! Behaviour that needs the process-wide logger and panic hook. One test, so that the
//! global state has a single owner.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex};

use mf_diag::DiagError;
use mf_diag::crash::{CrashConfig, CrashReport, ReportKind, install_panic_hook, list_reports};
use mf_diag::logging::{LogConfig, init};

#[test]
fn global_logger_and_panic_hook() {
    let root = std::env::temp_dir().join(format!("mf-diag-process-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let handle = init(LogConfig::new(root.join("logs"))).unwrap();
    assert!(matches!(
        init(LogConfig::new(root.join("logs"))),
        Err(DiagError::AlreadyInitialised)
    ));

    log::info!("opening bracket");
    log::debug!("too detailed");
    handle.set_level(log::LevelFilter::Debug);
    log::debug!("now visible");
    assert_eq!(mf_diag::i18n::tr("absent.key"), "absent.key");
    assert_eq!(mf_diag::i18n::tr("absent.key"), "absent.key");
    let lines = handle.recent(100);
    assert_eq!(lines.iter().filter(|l| l.contains("absent.key")).count(), 1);
    assert!(!lines.iter().any(|l| l.contains("too detailed")));
    assert!(lines.iter().any(|l| l.contains("now visible")));

    let seen: Arc<Mutex<Vec<CrashReport>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let dir = root.join("crashes");
    let mut config = CrashConfig::new(&dir, "9.8.7");
    config.on_crash = Some(Box::new(move |report| {
        sink.lock().unwrap().push(report.clone());
        // A faulty callback must not abort the process.
        panic!("callback failed too");
    }));
    install_panic_hook(config);

    let worker = std::thread::Builder::new()
        .name("rebuild".to_owned())
        .spawn(|| panic!("face {} has no loop", 7))
        .unwrap();
    assert!(worker.join().is_err());

    let reports = list_reports(&dir).unwrap();
    assert_eq!(reports.len(), 1);
    let report = CrashReport::load(&reports[0], 1 << 20).unwrap();
    assert_eq!(report.kind, ReportKind::Panic);
    assert_eq!(report.message, "face 7 has no loop");
    assert!(report.location.as_deref().unwrap().contains("process.rs"));
    assert_eq!(report.thread, "rebuild");
    assert_eq!(report.app_version, "9.8.7");
    assert!(
        report
            .log_lines
            .iter()
            .any(|l| l.contains("opening bracket"))
    );
    assert_eq!(seen.lock().unwrap().as_slice(), [report]);

    let _ = std::fs::remove_dir_all(&root);
}
