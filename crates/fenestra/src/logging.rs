//! Handles logging setup, you can set the env vars `FENESTRA_LOG_LVL` `FENESTRA_LOG_DIR` to customize logging,
//! default loglvl is info

use tracing::Level;
use tracing_appender::{
    non_blocking::WorkerGuard,
    rolling::{RollingFileAppender, Rotation},
};

/// Creates the logging setup, returns `WorkerGuard` -> keep it alive till the end of main
pub(crate) fn init_log() -> Result<WorkerGuard, Box<dyn std::error::Error + Sync + Send>> {
    let mut invalid_log_lvl = false;
    let log_dir = match std::env::var("FENESTRA_LOG_DIR") {
        Ok(path) => std::path::PathBuf::from(path),
        Err(_) => std::path::PathBuf::from(
            std::env::var("LOCALAPPDATA")
                .map_err(|e| format!("failed to read LOCALAPPDATA for the log directory: {e}"))?,
        )
        .join("fenestra")
        .join("logs"),
    };
    // TODO(#26) Gets its own config option later on
    let raw_log_lvl = std::env::var("FENESTRA_LOG_LVL").unwrap_or(String::from("info"));
    let log_lvl = raw_log_lvl.parse::<Level>().unwrap_or_else(|_| {
        invalid_log_lvl = true;
        Level::INFO
    });

    let logfile = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("fenestra")
        .filename_suffix("log")
        .max_log_files(7)
        .build(&log_dir)
        .map_err(|e| format!("failed to build the logfile: {}: {e}", log_dir.display()))?;

    let (non_blocking_appender, guard) = tracing_appender::non_blocking(logfile);

    tracing_subscriber::fmt()
        .with_file(true)
        .with_writer(non_blocking_appender)
        .with_line_number(true)
        .with_thread_ids(true)
        .with_thread_names(true)
        .with_target(false)
        .with_ansi(false)
        .with_max_level(log_lvl)
        .try_init()?;

    if invalid_log_lvl {
        tracing::warn!(FENESTRA_LOG_LVL=%raw_log_lvl,"invalid log lvl (valid: trace, debug, info, warn or error)");
    }
    Ok(guard)
}
