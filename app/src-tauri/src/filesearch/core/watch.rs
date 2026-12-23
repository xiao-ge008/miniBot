use crate::filesearch::core::index::*;
use notify::event::{CreateKind, EventKind, ModifyKind, RemoveKind, RenameMode};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::RwLock;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Arc;

/// Watch all index roots and apply create/modify/remove events incrementally.
/// Returns the watcher handle — drop it to stop watching.
pub fn start_watcher(index: Arc<RwLock<Index>>) -> anyhow::Result<RecommendedWatcher> {
    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            let _ = tx.send(ev);
        }
    })?;

    let roots: Vec<String> = index.read().roots.clone();
    for root in &roots {
        // Roots may disappear (e.g. unplugged drive) — ignore errors.
        let _ = watcher.watch(Path::new(root), RecursiveMode::Recursive);
    }

    std::thread::Builder::new()
        .name("pts-watcher".into())
        .spawn(move || {
            for ev in rx {
                apply_event(&index, &ev);
            }
        })?;

    Ok(watcher)
}

fn apply_event(index: &Arc<RwLock<Index>>, ev: &notify::Event) {
    match ev.kind {
        EventKind::Create(CreateKind::Any)
        | EventKind::Create(CreateKind::File)
        | EventKind::Create(CreateKind::Folder)
        | EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
            for p in &ev.paths {
                insert_or_update(index, p);
            }
        }
        EventKind::Remove(RemoveKind::Any)
        | EventKind::Remove(RemoveKind::File)
        | EventKind::Remove(RemoveKind::Folder)
        | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
            for p in &ev.paths {
                remove_path(index, p);
            }
        }
        EventKind::Modify(_) => {
            for p in &ev.paths {
                update_meta(index, p);
            }
        }
        _ => {}
    }
}

fn parent_id(idx: &Index, path: &Path) -> Option<u32> {
    idx.dir_lookup(path.parent()?)
}

fn insert_or_update(index: &Arc<RwLock<Index>>, path: &Path) {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(_) => return,
    };
    let name = match path.file_name().and_then(|n| n.to_str()) {
        Some(n) => n.to_string(),
        None => return,
    };
    let size = if meta.is_dir() { 0 } else { meta.len() };
    let mtime = systime_to_unix(meta.modified());
    let mut flags = 0u8;
    if meta.is_dir() {
        flags |= FLAG_DIR;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x2 != 0 {
            flags |= FLAG_HIDDEN;
        }
    }

    let mut idx = index.write();
    let Some(pid) = parent_id(&idx, path) else {
        return; // outside indexed tree (or parent not yet known)
    };
    if let Some(existing) = idx.find_child(pid, &name) {
        let i = existing as usize;
        idx.sizes[i] = size;
        idx.mtimes[i] = mtime;
        idx.flags[i] = (idx.flags[i] & !(FLAG_DELETED | FLAG_HIDDEN)) | (flags & FLAG_HIDDEN);
        return;
    }
    let id = idx.push_entry(&name, pid, size, mtime, flags);
    if meta.is_dir() {
        idx.dir_insert(path, id);
        // A directory moved in may already have contents — index them.
        drop(idx);
        scan_new_dir(index, path, id);
    }
}

fn scan_new_dir(index: &Arc<RwLock<Index>>, dir: &Path, dir_id: u32) {
    let entries: Vec<_> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.flatten().collect(),
        Err(_) => return,
    };
    let mut sub: Vec<(PathBuf, u32)> = Vec::new();
    {
        let mut idx = index.write();
        for e in &entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(meta) = e.metadata() else { continue };
            let is_dir = meta.is_dir();
            let flags = if is_dir { FLAG_DIR } else { 0 };
            let size = if is_dir { 0 } else { meta.len() };
            let mtime = systime_to_unix(meta.modified());
            if idx.find_child(dir_id, &name).is_some() {
                continue;
            }
            let id = idx.push_entry(&name, dir_id, size, mtime, flags);
            if is_dir {
                idx.dir_insert(&e.path(), id);
                sub.push((e.path(), id));
            }
        }
    }
    for (p, id) in sub {
        scan_new_dir(index, &p, id);
    }
}

fn remove_path(index: &Arc<RwLock<Index>>, path: &Path) {
    let mut idx = index.write();
    // Directory?
    if let Some(id) = idx.dir_lookup(path) {
        idx.flags[id as usize] |= FLAG_DELETED;
        idx.dir_remove(path);
        return;
    }
    let Some(pid) = parent_id(&idx, path) else {
        return;
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if let Some(id) = idx.find_child(pid, name) {
        idx.flags[id as usize] |= FLAG_DELETED;
    }
}

fn update_meta(index: &Arc<RwLock<Index>>, path: &Path) {
    let Ok(meta) = std::fs::metadata(path) else {
        return;
    };
    if meta.is_dir() {
        return;
    }
    let mut idx = index.write();
    let Some(pid) = parent_id(&idx, path) else {
        return;
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if let Some(id) = idx.find_child(pid, name) {
        let i = id as usize;
        idx.sizes[i] = meta.len();
        idx.mtimes[i] = systime_to_unix(meta.modified());
    } else {
        drop(idx);
        insert_or_update(index, path);
    }
}
