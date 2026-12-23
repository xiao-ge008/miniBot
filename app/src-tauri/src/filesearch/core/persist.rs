use crate::filesearch::core::index::Index;
use anyhow::{Context, Result};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PTSIDX01";

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("com.minibot.app").join("filesearch")
}

pub fn index_path() -> PathBuf {
    data_dir().join("index.bin")
}

pub fn save(idx: &Index, path: &Path) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("bin.tmp");
    {
        let mut w = BufWriter::with_capacity(1 << 20, File::create(&tmp)?);
        use std::io::Write;
        w.write_all(MAGIC)?;
        bincode::serialize_into(&mut w, idx).context("serialize index")?;
        w.flush()?;
    }
    fs::rename(&tmp, path).context("atomic rename of index file")?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Index> {
    let mut r = BufReader::with_capacity(1 << 20, File::open(path)?);
    use std::io::Read;
    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)?;
    anyhow::ensure!(&magic == MAGIC, "not a pts index file (bad magic)");
    let mut idx: Index = bincode::deserialize_from(&mut r).context("deserialize index")?;
    idx.rebuild_dir_map();
    idx.shrink();
    Ok(idx)
}
