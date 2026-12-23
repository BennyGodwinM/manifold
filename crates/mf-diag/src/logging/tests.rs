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
