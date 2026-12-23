//! The one GPU device of a test process, shared by the `mf-render` and `mf-app`
//! tests (`mf-app` includes this file by path).
//!
//! Tests run on parallel threads. Creating several instances and devices at once
//! crashes the process inside the Vulkan loader or driver on some Linux machines
//! (seen with Mesa's software drivers on CI), so there is one device per test
//! process, created once, and only one test at a time may use it. It lives until
//! the process exits, so the drivers are never unloaded while tests still run.
//!
//! `MF_GPU_TESTS` selects what happens to GPU tests:
//! - `off`: they are skipped.
//! - `require`: they fail where they would skip (CI, so they cannot silently
//!   stop running).
//! - unset or anything else: they are skipped only if there is no adapter.

use std::io::Write;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use mf_render::RenderError;

/// The shared device, held by one test until this is dropped.
pub struct TestGpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    _turn: MutexGuard<'static, ()>,
}

impl Drop for TestGpu {
    fn drop(&mut self) {
        // Leave nothing running for the next test or for process exit. A
        // failure here shows up in that test's own GPU calls.
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
    }
}

type Shared = Result<(wgpu::Device, wgpu::Queue), String>;

/// Waits for this test's turn. `None` means the test is to be skipped; the
/// reason has been printed. A test must not call this while it holds a
/// [`TestGpu`].
pub fn test_gpu() -> Option<TestGpu> {
    static TURN: Mutex<()> = Mutex::new(());
    static DEVICE: OnceLock<Shared> = OnceLock::new();

    let mode = std::env::var("MF_GPU_TESTS").unwrap_or_default();
    if mode.eq_ignore_ascii_case("off") {
        report("SKIPPED GPU test: MF_GPU_TESTS=off");
        return None;
    }
    // A test that failed while holding the lock does not spoil the others.
    let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let shared = DEVICE.get_or_init(|| match mf_render::headless_device_with_info() {
        Ok((device, queue, info)) => {
            report(&format!(
                "GPU test adapter: {} ({:?}, {:?})",
                info.name, info.device_type, info.backend
            ));
            Ok((device, queue))
        }
        Err(e @ RenderError::NoAdapter(_)) => Err(e.to_string()),
        Err(e) => panic!("device creation failed: {e}"),
    });
    match shared {
        Ok((device, queue)) => Some(TestGpu {
            device: device.clone(),
            queue: queue.clone(),
            _turn: turn,
        }),
        Err(reason) => {
            assert!(
                !mode.eq_ignore_ascii_case("require"),
                "MF_GPU_TESTS=require, but {reason}"
            );
            report(&format!("SKIPPED GPU test: {reason}"));
            None
        }
    }
}

/// Written straight to stderr, which the test harness does not capture.
fn report(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}
