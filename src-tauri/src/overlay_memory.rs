//! Keeps the hidden wheel cheap. Hiding a Tauri window leaves its WebView2 in the
//! visible state, so it would keep rendering resources and running timers.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::WebviewWindow;
use tracing::warn;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Controller, ICoreWebView2_19, ICoreWebView2_3,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use webview2_com::TrySuspendCompletedHandler;
use windows_core::Interface;

/// Long enough for the page to paint its reset state (otherwise the next show
/// flashes the old one) and for quick reopening to skip the wake-up.
pub const SLEEP_DELAY: Duration = Duration::from_secs(2);
/// The page has to load before it can be suspended.
pub const STARTUP_SLEEP_DELAY: Duration = Duration::from_secs(10);

/// Counts wake-ups; a pending sleep is dropped when one happened since.
static WAKE_COUNT: AtomicU64 = AtomicU64::new(0);

/// Call before showing the window.
pub fn wake(window: &WebviewWindow) {
    WAKE_COUNT.fetch_add(1, Ordering::SeqCst);
    on_webview(window, |controller| unsafe {
        // Becoming visible also resumes a suspended WebView2.
        controller.SetIsVisible(true)?;
        controller
            .CoreWebView2()?
            .cast::<ICoreWebView2_19>()?
            .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL)
    });
}

/// Suspend the page and release memory unless the wheel is shown again first.
pub fn sleep_after(window: &WebviewWindow, delay: Duration) {
    let window = window.clone();
    let wakes = WAKE_COUNT.load(Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        on_webview(&window, move |controller| {
            // Checked here, on the main thread, where shows are carried out too.
            if WAKE_COUNT.load(Ordering::SeqCst) != wakes {
                return Ok(());
            }
            unsafe {
                controller.SetIsVisible(false)?;
                let webview = controller.CoreWebView2()?;
                webview
                    .cast::<ICoreWebView2_19>()?
                    .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)?;
                webview
                    .cast::<ICoreWebView2_3>()?
                    .TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))))
            }
        });
    });
}

/// Failures only cost memory (an old WebView2 runtime lacks these interfaces).
fn on_webview(
    window: &WebviewWindow,
    action: impl FnOnce(&ICoreWebView2Controller) -> windows_core::Result<()> + Send + 'static,
) {
    let result = window.with_webview(move |webview| {
        if let Err(e) = action(&webview.controller()) {
            warn!("overlay memory: {e}");
        }
    });
    if let Err(e) = result {
        warn!("overlay memory: {e}");
    }
}
