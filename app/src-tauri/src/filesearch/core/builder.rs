use crate::filesearch::core::index::*;
use parking_lot::Mutex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[cfg(windows)]
const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;

#[derive(Clone)]
pub struct BuildOptions {
    pub roots: Vec<PathBuf>,
    /// Lower-case file/dir names that are never descended into or indexed.
    pub exclude_names: Vec<String>,
}

#[derive(Default)]
pub struct BuildProgress {
    pub scanned: AtomicU64,
    pub done: AtomicU64,
}

struct Builder {
    index: Mutex<Index>,
    progress: Arc<BuildProgress>,
}

/// Scan all roots in parallel and produce a fresh index.
pub fn build_index(opts: &BuildOptions, progress: Arc<BuildProgress>) -> Index {
    let builder = Builder {
        index: Mutex::new(Index::default()),
        progress,
    };

    let excludes: Vec<&str> = opts.exclude_names.iter().map(|s| s.as_str()).collect();

    rayon::scope(|scope| {
        for root in &opts.roots {
            let root_name = normalize_root(root);
            let root_path = PathBuf::from(&root_name);
            if !root_path.exists() {
                continue;
            }
            let root_id = {
                let mut idx = builder.index.lock();
                idx.roots.push(root_name.clone());
                idx.push_entry(&root_name, NO_PARENT, 0, 0, FLAG_DIR)
            };
            let b = &builder;
            let ex = &excludes;
            scope.spawn(move |s| walk_dir(b, &root_path, root_id, ex, s));
        }
    });

    let mut idx = builder.index.into_inner();
    idx.built_at = unix_now();
    idx.rebuild_dir_map();
    idx.shrink();
    builder.progress.done.store(1, Ordering::Relaxed);
    idx
}

fn walk_dir<'s>(
    builder: &'s Builder,
    dir: &Path,
    dir_id: u32,
    excludes: &'s [&'s str],
    scope: &rayon::Scope<'s>,
) {
    let read = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return, // access denied etc. — skip silently
    };

    // (name, size, mtime, flags) plus subdirs to descend into.
    let mut metas: Vec<(String, u64, i64, u8)> = Vec::new();
    let mut subdirs: Vec<(usize, PathBuf)> = Vec::new(); // meta index -> path

    for entry in read.flatten() {
        let name_os = entry.file_name();
        let name = match name_os.to_str() {
            Some(s) => s.to_string(),
            None => name_os.to_string_lossy().into_owned(),
        };
        if !excludes.is_empty() {
            let lower = name.to_ascii_lowercase();
            if excludes.iter().any(|e| *e == lower) {
                continue;
            }
        }
        // On Windows DirEntry::metadata is served from the FindNextFile data —
        // no extra syscall per file.
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let mut flags = 0u8;
        let is_dir = meta.is_dir();
        if is_dir {
            flags |= FLAG_DIR;
        }
        let mut is_reparse = false;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            let attrs = meta.file_attributes();
            if attrs & FILE_ATTRIBUTE_HIDDEN != 0 {
                flags |= FLAG_HIDDEN;
            }
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                flags |= FLAG_REPARSE;
                is_reparse = true;
            }
        }
        let size = if is_dir { 0 } else { meta.len() };
        let mtime = systime_to_unix(meta.modified());

        let mi = metas.len();
        metas.push((name, size, mtime, flags));
        // Never descend through reparse points (junctions/symlinks) — cycles.
        if is_dir && !is_reparse {
            subdirs.push((mi, entry.path()));
        }
    }

    if metas.is_empty() {
        return;
    }

    // One lock per directory, not per file.
    let ids: Vec<u32> = {
        let mut idx = builder.index.lock();
        metas
            .iter()
            .map(|(name, size, mtime, flags)| idx.push_entry(name, dir_id, *size, *mtime, *flags))
            .collect()
    };
    builder
        .progress
        .scanned
        .fetch_add(metas.len() as u64, Ordering::Relaxed);

    for (mi, path) in subdirs {
        let id = ids[mi];
        scope.spawn(move |s| walk_dir(builder, &path, id, excludes, s));
    }
}

/// Enumerate fixed local drives (`C:\`, `D:\`, ...).
pub fn fixed_drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        const DRIVE_FIXED: u32 = 3;
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = (b'A' + i as u8) as char;
            let path: Vec<u16> = format!("{letter}:\\").encode_utf16().chain([0]).collect();
            let ty = unsafe { GetDriveTypeW(PCWSTR(path.as_ptr())) };
            if ty == DRIVE_FIXED {
                out.push(PathBuf::from(format!("{letter}:\\")));
            }
        }
        out
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}
