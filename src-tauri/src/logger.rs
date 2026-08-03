use std::fs::OpenOptions;
use std::io::Write;

use chrono::Local;
use tauri::AppHandle;

use crate::storage::data_dir;

pub fn log_line(app: &AppHandle, level: &str, message: &str) {
    let line = format!(
        "{} [{}] {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        message
    );
    let Ok(dir) = data_dir(app) else {
        eprintln!("{line}");
        return;
    };
    let path = dir.join("logs").join("app.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub fn info(app: &AppHandle, message: impl AsRef<str>) {
    log_line(app, "INFO", message.as_ref());
}

pub fn error(app: &AppHandle, message: impl AsRef<str>) {
    log_line(app, "ERROR", message.as_ref());
}
