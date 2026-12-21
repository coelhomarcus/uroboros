//! What goes wrong, written to a file a day in `logs\`, the last [`KEPT`] of them. The app has no
//! console on Windows, so without this a warning of a sync or a backup that failed leaves no trace.

use std::sync::OnceLock;

use tracing::Level;
use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};
use tracing_subscriber::{
    filter::Targets, fmt, layer::SubscriberExt as _, util::SubscriberInitExt as _,
};

use crate::config;

/// Days of it, a file each.
pub const KEPT: usize = 7;

/// Writes the buffered lines when dropped. GPUI may end the process without returning from
/// `run`, so it is kept for as long as the process lives.
static GUARD: OnceLock<WorkerGuard> = OnceLock::new();

/// Starts writing. Without a folder to write to, the app runs as before, without a log.
pub fn init() {
    let file = config::log_dir().ok().and_then(|dir| {
        std::fs::create_dir_all(&dir).ok()?;
        let appender = RollingFileAppender::builder()
            .rotation(Rotation::DAILY)
            .filename_prefix("uroboros")
            .filename_suffix("log")
            .max_log_files(KEPT)
            .build(&dir)
            .ok()?;
        // The file is written on a thread of its own, never on the one that draws the window.
        let (writer, guard) = tracing_appender::non_blocking(appender);
        GUARD.set(guard).ok();
        Some(fmt::layer().with_writer(writer).with_ansi(false))
    });
    // Only the app's own lines, and the warnings of the crates under it.
    let filter = Targets::new()
        .with_target("uroboros_backend", Level::INFO)
        .with_target("uroboros_desktop", Level::INFO)
        .with_default(Level::WARN);
    let console = cfg!(debug_assertions).then(|| fmt::layer().with_writer(std::io::stderr));
    let started = tracing_subscriber::registry()
        .with(filter)
        .with(file)
        .with(console)
        .try_init();
    if started.is_ok() {
        log_panics();
        tracing::info!(version = crate::update::VERSION, "started");
    }
}

/// A panic is written down before the app goes, which on Windows it does without a word.
fn log_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let backtrace = std::backtrace::Backtrace::force_capture();
        tracing::error!("panic: {info}\n{backtrace}");
        previous(info);
    }));
}
