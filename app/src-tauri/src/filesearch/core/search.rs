use crate::filesearch::core::index::*;
use crate::filesearch::core::query::{Query, Term};
use memchr::memmem;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SortMode {
    #[default]
    Relevance,
    Name,
    SizeDesc,
    MtimeDesc,
    Path,
}

impl SortMode {
    pub fn parse(s: &str) -> SortMode {
        match s {
            "name" => SortMode::Name,
            "size" | "size_desc" => SortMode::SizeDesc,
            "mtime" | "date" | "mtime_desc" => SortMode::MtimeDesc,
            "path" => SortMode::Path,
            _ => SortMode::Relevance,
        }
    }
}

#[derive(Serialize, Clone)]
pub struct Hit {
    pub id: u32,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub mtime: i64,
    pub is_dir: bool,
    pub ext: String,
}

#[derive(Serialize)]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    pub total: u64,
    pub elapsed_ms: f64,
    pub truncated: bool,
}

pub struct SearchOptions {
    pub limit: usize,
    pub offset: usize,
    pub sort: SortMode,
}

impl Default for SearchOptions {
    fn default() -> Self {
        SearchOptions {
            limit: 100,
            offset: 0,
            sort: SortMode::Relevance,
        }
    }
}

/// Match score: lower is better. exact=0, prefix=1, word-boundary=2, substring=3.
fn substr_score(name_lower: &[u8], needle: &[u8], pos: usize) -> u32 {
    if pos == 0 {
        if name_lower.len() == needle.len() {
            return 0;
        }
        // exact match ignoring extension
        if name_lower.get(needle.len()) == Some(&b'.') {
            return 0;
        }
        return 1;
    }
    let prev = name_lower[pos - 1];
    if !prev.is_ascii_alphanumeric() {
        return 2;
    }
    3
}

fn entry_matches(idx: &Index, id: u32, q: &Query, finders: &[Option<memmem::Finder>]) -> Option<u32> {
    let i = id as usize;
    let flags = idx.flags[i];
    if flags & FLAG_DELETED != 0 {
        return None;
    }
    if !q.include_hidden && flags & FLAG_HIDDEN != 0 {
        return None;
    }
    let is_dir = flags & FLAG_DIR != 0;
    if let Some(dirs_only) = q.dirs_only {
        if dirs_only != is_dir {
            return None;
        }
    }
    if is_dir && (q.size_min.is_some() || !q.exts.is_empty() || q.content.is_some()) {
        return None;
    }
    if let Some(min) = q.size_min {
        if idx.sizes[i] < min {
            return None;
        }
    }
    if let Some(max) = q.size_max {
        if idx.sizes[i] > max {
            return None;
        }
    }
    if let Some(min) = q.mtime_min {
        if idx.mtimes[i] < min {
            return None;
        }
    }
    if let Some(max) = q.mtime_max {
        if idx.mtimes[i] > max {
            return None;
        }
    }

    let name_lower = idx.lower_name_bytes(id);

    if !q.exts.is_empty() {
        let ext = match name_lower.iter().rposition(|&b| b == b'.') {
            Some(p) if p + 1 < name_lower.len() => &name_lower[p + 1..],
            _ => &[][..],
        };
        if !q.exts.iter().any(|e| e.as_bytes() == ext) {
            return None;
        }
    }

    let mut score = 0u32;
    for (ti, nt) in q.terms.iter().enumerate() {
        let matched: Option<u32> = match &nt.term {
            Term::Substr(needle) => finders[ti]
                .as_ref()
                .and_then(|f| f.find(name_lower))
                .map(|pos| substr_score(name_lower, needle, pos)),
            Term::Glob(re) | Term::Regex(re) => {
                if re.is_match(name_lower) {
                    Some(2)
                } else {
                    None
                }
            }
        };
        match (matched, nt.negated) {
            (Some(_), true) => return None,
            (None, false) => return None,
            (Some(s), false) => score += s,
            (None, true) => {}
        }
    }

    if q.needs_path() {
        let path = idx.entry_path(id).to_ascii_lowercase();
        for inc in &q.path_incl {
            if !path.contains(inc.as_str()) {
                return None;
            }
        }
        for exc in &q.path_excl {
            if path.contains(exc.as_str()) {
                return None;
            }
        }
    }

    Some(score)
}

pub fn search(idx: &Index, q: &Query, opts: &SearchOptions) -> SearchResult {
    let start = std::time::Instant::now();
    if q.is_empty() {
        return SearchResult {
            hits: vec![],
            total: 0,
            elapsed_ms: 0.0,
            truncated: false,
        };
    }

    // Pre-build substring finders once (SIMD-accelerated two-way search).
    let finders: Vec<Option<memmem::Finder>> = q
        .terms
        .iter()
        .map(|nt| match &nt.term {
            Term::Substr(needle) => Some(memmem::Finder::new(needle.as_slice())),
            _ => None,
        })
        .collect();

    let n = idx.len() as u32;
    const CHUNK: u32 = 65_536;
    let chunks: Vec<u32> = (0..n).step_by(CHUNK as usize).collect();

    let mut matches: Vec<(u32, u32)> = chunks
        .par_iter()
        .flat_map_iter(|&lo| {
            let hi = (lo + CHUNK).min(n);
            let mut local: Vec<(u32, u32)> = Vec::new();
            for id in lo..hi {
                if let Some(score) = entry_matches(idx, id, q, &finders) {
                    local.push((score, id));
                }
            }
            local
        })
        .collect();

    // Content search is a post-filter over name-matched candidates.
    let mut truncated = false;
    if let Some(needle) = &q.content {
        const CONTENT_CAP: usize = 50_000;
        if matches.len() > CONTENT_CAP {
            matches.truncate(CONTENT_CAP);
            truncated = true;
        }
        let ids: Vec<(u32, u32)> = std::mem::take(&mut matches);
        matches = crate::filesearch::core::content::filter_by_content(idx, ids, needle);
    }

    let total = matches.len() as u64;

    match opts.sort {
        SortMode::Relevance => {
            matches.sort_unstable_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| idx.lens[a.1 as usize].cmp(&idx.lens[b.1 as usize]))
                    .then_with(|| idx.mtimes[b.1 as usize].cmp(&idx.mtimes[a.1 as usize]))
            });
        }
        SortMode::Name => {
            matches.sort_unstable_by(|a, b| {
                idx.lower_name_bytes(a.1).cmp(idx.lower_name_bytes(b.1))
            });
        }
        SortMode::SizeDesc => {
            matches
                .sort_unstable_by(|a, b| idx.sizes[b.1 as usize].cmp(&idx.sizes[a.1 as usize]));
        }
        SortMode::MtimeDesc => {
            matches
                .sort_unstable_by(|a, b| idx.mtimes[b.1 as usize].cmp(&idx.mtimes[a.1 as usize]));
        }
        SortMode::Path => {
            matches.sort_unstable_by_key(|&(_, id)| idx.entry_path(id));
        }
    }

    let hits: Vec<Hit> = matches
        .iter()
        .skip(opts.offset)
        .take(opts.limit)
        .map(|&(_, id)| make_hit(idx, id))
        .collect();

    SearchResult {
        hits,
        total,
        elapsed_ms: start.elapsed().as_secs_f64() * 1000.0,
        truncated,
    }
}

pub fn make_hit(idx: &Index, id: u32) -> Hit {
    let name = idx.name(id).to_string();
    let ext = if idx.is_dir(id) {
        String::new()
    } else {
        name.rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default()
    };
    Hit {
        id,
        path: idx.entry_path(id),
        size: idx.sizes[id as usize],
        mtime: idx.mtimes[id as usize],
        is_dir: idx.is_dir(id),
        ext,
        name,
    }
}
