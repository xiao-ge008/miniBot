use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const FLAG_DIR: u8 = 1;
pub const FLAG_HIDDEN: u8 = 1 << 1;
pub const FLAG_DELETED: u8 = 1 << 2;
pub const FLAG_REPARSE: u8 = 1 << 3;

pub const NO_PARENT: u32 = u32::MAX;

/// Columnar, arena-backed file index.
///
/// All entry names are concatenated into `names`; `names_lower` is the same
/// arena with ASCII bytes lowercased (byte lengths preserved), which lets the
/// matcher run allocation-free case-insensitive substring search over one
/// contiguous buffer. Roots are entries whose `parent == NO_PARENT` and whose
/// name is an absolute path (e.g. `D:\`).
#[derive(Default, Serialize, Deserialize)]
pub struct Index {
    pub names: Vec<u8>,
    pub names_lower: Vec<u8>,
    pub offsets: Vec<u32>,
    pub lens: Vec<u16>,
    pub parents: Vec<u32>,
    pub sizes: Vec<u64>,
    pub mtimes: Vec<i64>,
    pub flags: Vec<u8>,
    pub roots: Vec<String>,
    pub built_at: i64,
    /// Hash of lowercase directory path -> entry id. Rebuilt after load; not
    /// persisted. Hashed keys keep this ~12 bytes/dir instead of a full
    /// PathBuf per dir; hits are verified against the reconstructed path.
    #[serde(skip)]
    pub dir_map: HashMap<u64, u32>,
}

fn path_hash(path: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for b in path.bytes() {
        let b = if b == b'/' { b'\\' } else { b.to_ascii_lowercase() };
        b.hash(&mut h);
    }
    h.finish()
}

impl Index {
    pub fn len(&self) -> usize {
        self.offsets.len()
    }

    pub fn is_empty(&self) -> bool {
        self.offsets.is_empty()
    }

    pub fn name_bytes(&self, id: u32) -> &[u8] {
        let off = self.offsets[id as usize] as usize;
        let len = self.lens[id as usize] as usize;
        &self.names[off..off + len]
    }

    pub fn name(&self, id: u32) -> &str {
        std::str::from_utf8(self.name_bytes(id)).unwrap_or("")
    }

    pub fn is_dir(&self, id: u32) -> bool {
        self.flags[id as usize] & FLAG_DIR != 0
    }

    pub fn is_deleted(&self, id: u32) -> bool {
        self.flags[id as usize] & FLAG_DELETED != 0
    }

    /// Reconstruct the absolute path by walking the parent chain.
    pub fn entry_path(&self, id: u32) -> String {
        let mut chain = Vec::with_capacity(16);
        let mut cur = id;
        loop {
            chain.push(cur);
            let p = self.parents[cur as usize];
            if p == NO_PARENT {
                break;
            }
            cur = p;
        }
        let mut s = String::with_capacity(chain.len() * 16);
        for &pid in chain.iter().rev() {
            if !s.is_empty() && !s.ends_with('\\') {
                s.push('\\');
            }
            s.push_str(self.name(pid));
        }
        s
    }

    pub fn push_entry(
        &mut self,
        name: &str,
        parent: u32,
        size: u64,
        mtime: i64,
        flags: u8,
    ) -> u32 {
        let id = self.offsets.len() as u32;
        let off = self.names.len() as u32;
        let bytes = name.as_bytes();
        self.names.extend_from_slice(bytes);
        self.names_lower
            .extend(bytes.iter().map(|b| b.to_ascii_lowercase()));
        self.offsets.push(off);
        self.lens.push(bytes.len().min(u16::MAX as usize) as u16);
        self.parents.push(parent);
        self.sizes.push(size);
        self.mtimes.push(mtime);
        self.flags.push(flags);
        id
    }

    /// Rebuild the directory-path lookup used by the incremental watcher.
    pub fn rebuild_dir_map(&mut self) {
        let mut map = HashMap::with_capacity(1024);
        for id in 0..self.len() as u32 {
            if self.is_dir(id) && !self.is_deleted(id) {
                map.insert(path_hash(&self.entry_path(id)), id);
            }
        }
        self.dir_map = map;
    }

    /// Look up a directory entry by absolute path (collision-checked).
    pub fn dir_lookup(&self, path: &Path) -> Option<u32> {
        let s = path.to_string_lossy();
        let id = *self.dir_map.get(&path_hash(&s))?;
        let normalized = s.replace('/', "\\");
        if self.entry_path(id).eq_ignore_ascii_case(&normalized) {
            Some(id)
        } else {
            None
        }
    }

    pub fn dir_insert(&mut self, path: &Path, id: u32) {
        self.dir_map.insert(path_hash(&path.to_string_lossy()), id);
    }

    pub fn dir_remove(&mut self, path: &Path) -> Option<u32> {
        self.dir_map.remove(&path_hash(&path.to_string_lossy()))
    }

    /// Release over-allocated capacity after a bulk build or load.
    pub fn shrink(&mut self) {
        self.names.shrink_to_fit();
        self.names_lower.shrink_to_fit();
        self.offsets.shrink_to_fit();
        self.lens.shrink_to_fit();
        self.parents.shrink_to_fit();
        self.sizes.shrink_to_fit();
        self.mtimes.shrink_to_fit();
        self.flags.shrink_to_fit();
        self.dir_map.shrink_to_fit();
    }

    /// Find a direct child of `parent` by exact name (case-insensitive).
    pub fn find_child(&self, parent: u32, name: &str) -> Option<u32> {
        let lower = name.to_ascii_lowercase();
        let needle = lower.as_bytes();
        (0..self.len() as u32).find(|&id| {
            self.parents[id as usize] == parent
                && !self.is_deleted(id)
                && self.lower_name_bytes(id) == needle
        })
    }

    pub fn lower_name_bytes(&self, id: u32) -> &[u8] {
        let off = self.offsets[id as usize] as usize;
        let len = self.lens[id as usize] as usize;
        &self.names_lower[off..off + len]
    }

    /// Approximate resident memory of the index structures, in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.names.capacity()
            + self.names_lower.capacity()
            + self.offsets.capacity() * 4
            + self.lens.capacity() * 2
            + self.parents.capacity() * 4
            + self.sizes.capacity() * 8
            + self.mtimes.capacity() * 8
            + self.flags.capacity()
            + self.dir_map.capacity() * 12
    }

    pub fn stats(&self) -> IndexStats {
        let mut files = 0u64;
        let mut dirs = 0u64;
        for id in 0..self.len() as u32 {
            if self.is_deleted(id) {
                continue;
            }
            if self.is_dir(id) {
                dirs += 1;
            } else {
                files += 1;
            }
        }
        IndexStats {
            files,
            dirs,
            built_at: self.built_at,
            roots: self.roots.clone(),
            memory_bytes: self.memory_bytes() as u64,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct IndexStats {
    pub files: u64,
    pub dirs: u64,
    pub built_at: i64,
    pub roots: Vec<String>,
    pub memory_bytes: u64,
}

pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn systime_to_unix(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Normalize a root path: absolute, backslashes, drive roots keep `\`.
pub fn normalize_root(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\");
    let mut s = s.trim_end_matches('\\').to_string();
    // `D:` alone must stay `D:\` to remain an absolute drive root.
    if s.len() == 2 && s.as_bytes()[1] == b':' {
        s.push('\\');
    }
    s
}
