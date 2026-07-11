use crate::app;
use std::fs;
use tracing_subscriber::{fmt, layer::SubscriberExt, util::SubscriberInitExt, EnvFilter, Layer};

/// Default operational filter used when no `RUST_LOG` override is present, and
/// always used for the file log so `orbit.log` stays a reliable diagnostics source.
const DEFAULT_FILTER: &str = "info,orbit=debug,orbit_app_lib=debug";

pub fn setup() {
    // The console layer respects RUST_LOG if set, falling back to the default.
    // This preserves the existing terminal logging behavior.
    let console_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let stdout_layer = fmt::layer().with_ansi(true).with_filter(console_filter);

    if let Some(log_path) = app::get_log_path() {
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
            if let Some(file_name) = log_path.file_name() {
                // Keep orbit.log bounded: rotate to orbit.log.old at startup if oversized.
                const LOG_MAX_BYTES: u64 = 5_000_000;
                let backup = log_path.with_extension("log.old");
                app::rotate_if_too_large(&log_path, LOG_MAX_BYTES, &backup);

                let file_appender = tracing_appender::rolling::never(parent, file_name);
                // The file layer uses a fixed operational filter, independent of
                // RUST_LOG, so orbit.log always captures startup/runtime events even
                // when the environment sets RUST_LOG to a more restrictive level.
                let file_layer = fmt::layer()
                    .with_ansi(false)
                    .with_writer(file_appender)
                    .with_filter(EnvFilter::new(DEFAULT_FILTER));

                tracing_subscriber::registry()
                    .with(stdout_layer)
                    .with(file_layer)
                    .init();
                return;
            }
        }
    }

    tracing_subscriber::registry().with(stdout_layer).init();
}
