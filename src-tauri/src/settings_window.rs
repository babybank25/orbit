//! The settings window exists only while it is open: closing it destroys its
//! WebView2 renderer, which would otherwise hold memory for the whole session.

use std::sync::Mutex;

use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Runtime, WebviewWindowBuilder};
use tracing::error;

const LABEL: &str = "main";

/// Serialises opening, so that a double click on the tray builds one window.
static OPENING: Mutex<()> = Mutex::new(());

/// Show the settings window, creating it first when it is closed. Runs on its own
/// thread because building a window inside an event handler deadlocks on Windows.
pub fn open<R: Runtime>(app: &AppHandle<R>) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _guard = OPENING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(window) = app.get_webview_window(LABEL) {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        } else if let Err(e) = create(&app) {
            error!("Failed to create the settings window: {e}");
        }
    });
}

fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == LABEL)
        .expect("tauri.conf.json defines the settings window");
    // The window is configured hidden; showing it once loaded avoids a blank flash.
    WebviewWindowBuilder::from_config(app, config)?
        .on_page_load(|window, payload| {
            if payload.event() == PageLoadEvent::Finished {
                let _ = window.show();
                let _ = window.set_focus();
            }
        })
        .build()?;
    Ok(())
}
