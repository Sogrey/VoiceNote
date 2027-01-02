//! 暂存列表：模式B 的输出目标
//!
//! JSONL 持久化（最近 100 条），托盘菜单「暂存列表」打开窗口：
//! 每条可复制到剪贴板 / 删除 / 粘贴到当前窗口。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;

use crate::services::config::Config;

/// 一条暂存记录
#[derive(Clone, Debug, serde::Serialize)]
pub struct StashEntry {
    pub id: u64,
    pub text: String,
    pub created_at: u64,
}

impl StashEntry {
    fn new(text: String) -> Self {
        let id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        Self {
            id,
            text,
            created_at: id,
        }
    }
}

/// 暂存服务（内存列表 + JSONL 持久化）
pub struct StashService {
    inner: Mutex<Vec<StashEntry>>,
    path: PathBuf,
}

impl StashService {
    pub fn new(_config: &Config) -> Self {
        Self {
            inner: Mutex::new(Vec::new()),
            path: Config::config_dir().join("stash.jsonl"),
        }
    }

    /// 新增一条（超过 100 条淘汰最旧）
    pub fn add(&self, text: String) {
        let mut list = self.inner.lock();
        list.push(StashEntry::new(text));
        if list.len() > 100 {
            let drop_n = list.len() - 100;
            list.drain(0..drop_n);
        }
        let _ = self.persist(&list);
    }

    /// 读取全部
    pub fn entries(&self) -> Vec<StashEntry> {
        self.inner.lock().clone()
    }

    #[allow(dead_code)]
    /// 删除指定条目
    pub fn remove(&self, id: u64) {
        let mut list = self.inner.lock();
        list.retain(|e| e.id != id);
        let _ = self.persist(&list);
    }

    #[allow(dead_code)]
    /// 复制到剪贴板（arboard，阶段二接入）
    pub fn copy_to_clipboard(&self, id: u64) {
        if let Some(e) = self.inner.lock().iter().find(|e| e.id == id) {
            tracing::info!("暂存条目 {id} 复制到剪贴板（骨架占位，阶段二接 arboard）");
            let _ = e;
        }
    }

    fn persist(&self, list: &[StashEntry]) -> std::io::Result<()> {
        let mut out = String::new();
        for e in list {
            out.push_str(
                &serde_json::json!({
                    "id": e.id,
                    "text": e.text,
                    "created_at": e.created_at,
                })
                .to_string(),
            );
            out.push('\n');
        }
        std::fs::write(&self.path, out)?;
        Ok(())
    }
}
