//! File for the logging setup

use tracing::Level;
use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};

/// Creates the logging setup, returns `WorkerGuard` -> keep it alive till the end of main
pub(crate) fn init_log() -> Result<WorkerGuard, Box<dyn std::error::Error + Sync + Send>> {
    let log_dir = match std::env::var("FENESTRA_LOG_DIR") {
        Ok(path) => std::path::PathBuf::from(path),
        Err(_) => std::path::PathBuf::from(std::env::var("LOCALAPPDATA")?)
            .join("fenestra")
            .join("logs"),
    };

    let logfile = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("fenestra")
        .filename_suffix("log")
        .max_log_files(7)
        .build(log_dir)?;

    let (non_blocking_appender, guard) = tracing_appender::non_blocking(logfile);

    tracing_subscriber::fmt()
        .with_file(true)
        .with_writer(non_blocking_appender)
        .with_line_number(true)
        .with_thread_ids(true)
        .with_thread_names(true)
        .with_target(false)
        .with_ansi(false)
        .with_max_level(Level::TRACE)
        .try_init()?;

    Ok(guard)
}
