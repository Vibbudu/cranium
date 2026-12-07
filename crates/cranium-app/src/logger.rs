use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use cranium_core::now_ms;

static LOG_FILE: OnceLock<Mutex<PathBuf>> = OnceLock::new();

pub fn init(data_dir: &Path) -> PathBuf {
    let logs_dir = data_dir.join("logs");
    let _ = fs::create_dir_all(&logs_dir);
    let path = logs_dir.join("cranium.log");

    // Rotate if log exceeds 2 MB
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 2 * 1024 * 1024 {
            let backup = logs_dir.join("cranium.prev.log");
            let _ = fs::remove_file(&backup);
            let _ = fs::rename(&path, &backup);
        }
    }

    let _ = LOG_FILE.set(Mutex::new(path.clone()));

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_line("PANIC", &format!("{info}"));
        prev_hook(info);
    }));

    log_line(
        "INFO",
        &format!(
            "=== Cranium Browser started (v{}, log={}) ===",
            env!("CARGO_PKG_VERSION"),
            path.display()
        ),
    );
    path
}

pub fn log_path() -> Option<PathBuf> {
    LOG_FILE.get().and_then(|m| m.lock().ok().map(|p| p.clone()))
}

pub fn log_line(level: &str, msg: &str) {
    let Some(lock) = LOG_FILE.get() else {
        return;
    };
    let Ok(path) = lock.lock() else {
        return;
    };
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&*path) {
        let ts = now_ms();
        let _ = writeln!(f, "[{ts}] [{level}] {msg}");
    }
}

pub fn info(msg: &str) {
    log_line("INFO", msg);
}

#[allow(dead_code)]
pub fn warn(msg: &str) {
    log_line("WARN", msg);
}

pub fn error(msg: &str) {
    log_line("ERROR", msg);
}
