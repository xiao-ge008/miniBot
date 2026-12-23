use crate::filesearch::core::index::*;
use memchr::memmem;
use rayon::prelude::*;
use serde::Serialize;
use std::fs::File;
use std::io::Read;

/// Files larger than this are skipped by content search.
pub const MAX_CONTENT_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Serialize, Clone)]
pub struct ContentMatch {
    pub line: u32,
    pub text: String,
}

/// Keep only entries whose file content contains `needle` (ASCII
/// case-insensitive). Binary files (NUL in the first 8 KiB) are skipped.
pub fn filter_by_content(idx: &Index, candidates: Vec<(u32, u32)>, needle: &str) -> Vec<(u32, u32)> {
    let needle_lower = needle.to_ascii_lowercase();
    let finder = memmem::Finder::new(needle_lower.as_bytes());
    candidates
        .into_par_iter()
        .filter(|&(_, id)| {
            if idx.is_dir(id) || idx.sizes[id as usize] > MAX_CONTENT_BYTES {
                return false;
            }
            file_contains(&idx.entry_path(id), &finder)
        })
        .collect()
}

fn file_contains(path: &str, finder: &memmem::Finder) -> bool {
    let f = match File::open(path) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let mut buf = Vec::with_capacity(64 * 1024);
    if f.take(MAX_CONTENT_BYTES).read_to_end(&mut buf).is_err() {
        return false;
    }
    let sniff = &buf[..buf.len().min(8192)];
    if sniff.contains(&0) {
        return false;
    }
    buf.make_ascii_lowercase();
    finder.find(&buf).is_some()
}

/// Return matching lines (with line numbers) for a single file — used by the
/// CLI `grep` output and the UI preview.
pub fn matching_lines(path: &str, needle: &str, max_matches: usize) -> Vec<ContentMatch> {
    let needle_lower = needle.to_ascii_lowercase();
    let finder = memmem::Finder::new(needle_lower.as_bytes());
    let f = match File::open(path) {
        Ok(f) => f,
        Err(_) => return vec![],
    };
    let mut buf = Vec::new();
    if f.take(MAX_CONTENT_BYTES).read_to_end(&mut buf).is_err() {
        return vec![];
    }
    if buf[..buf.len().min(8192)].contains(&0) {
        return vec![];
    }
    let mut out = Vec::new();
    for (i, line) in buf.split(|&b| b == b'\n').enumerate() {
        let lower: Vec<u8> = line.to_ascii_lowercase();
        if finder.find(&lower).is_some() {
            let text = String::from_utf8_lossy(line)
                .trim_end_matches('\r')
                .chars()
                .take(400)
                .collect();
            out.push(ContentMatch {
                line: i as u32 + 1,
                text,
            });
            if out.len() >= max_matches {
                break;
            }
        }
    }
    out
}
