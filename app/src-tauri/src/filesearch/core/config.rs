use crate::filesearch::core::persist::data_dir;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    /// Root directories to index. Empty = all fixed drives.
    pub roots: Vec<String>,
    /// File/dir names (case-insensitive) that are never indexed.
    pub exclude_names: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            roots: vec![],
            exclude_names: vec![
                // Windows 系统与临时垃圾目录
                "$recycle.bin".into(),
                "system volume information".into(),
                "$windows.~bt".into(),
                "$patchcache$".into(),
                "windows.old".into(),
                "winsxs".into(),
                "softwaredistribution".into(),
                "installer".into(),
                "package cache".into(),
                "pagefile.sys".into(),
                "hiberfil.sys".into(),
                "swapfile.sys".into(),
                // 开发者构建产物与高频缓存（大幅减少索引体积，提升启动与检索速度）
                "node_modules".into(),
                ".git".into(),
                ".svn".into(),
                ".hg".into(),
                ".cargo".into(),
                ".rustup".into(),
                ".venv".into(),
                "__pycache__".into(),
                "cache".into(),
                "caches".into(),
                "code cache".into(),
                "gpucache".into(),
                "shadercache".into(),
                "dawncache".into(),
                "temp".into(),
                "tmp".into(),
            ],
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        data_dir().join("config.json")
    }

    pub fn load() -> Config {
        fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> anyhow::Result<()> {
        fs::create_dir_all(data_dir())?;
        fs::write(Self::path(), serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Effective roots: configured ones, or all fixed drives when empty.
    pub fn effective_roots(&self) -> Vec<PathBuf> {
        if self.roots.is_empty() {
            crate::filesearch::core::builder::fixed_drives()
        } else {
            self.roots.iter().map(PathBuf::from).collect()
        }
    }
}
