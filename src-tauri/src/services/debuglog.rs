//! 调试日志：写文件（%APPDATA%\VoiceNote\debug.log），
//! 便于无控制台环境下诊断事件送达情况。

use std::fs::OpenOptions;
use std::sync::OnceLock;

static LOG_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();

fn log_path() -> &'static std::path::PathBuf {
    LOG_PATH.get_or_init(|| {
        let dir = crate::services::config::Config::config_dir();
        std::fs::create_dir_all(&dir).ok();
        dir.join("debug.log")
    })
}

/// 追加一行调试日志
pub fn log(line: &str) {
    use std::io::Write;
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{ts}] {line}");
    }
}
