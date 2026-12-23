use regex::bytes::Regex;

/// One name-matching term.
pub enum Term {
    /// Case-insensitive substring (needle is lowercase).
    Substr(Vec<u8>),
    /// Glob on the file name (compiled to a case-insensitive anchored regex).
    Glob(Regex),
    /// Raw regex on the file name.
    Regex(Regex),
}

pub struct NameTerm {
    pub term: Term,
    pub negated: bool,
}

#[derive(Default)]
pub struct Query {
    pub terms: Vec<NameTerm>,
    /// Lower-case extensions without dot; empty = any.
    pub exts: Vec<String>,
    pub size_min: Option<u64>,
    pub size_max: Option<u64>,
    pub mtime_min: Option<i64>,
    pub mtime_max: Option<i64>,
    /// None = both; true = dirs only; false = files only.
    pub dirs_only: Option<bool>,
    /// Case-insensitive substrings the full path must contain / not contain.
    pub path_incl: Vec<String>,
    pub path_excl: Vec<String>,
    /// Content search needle (case-insensitive), if any.
    pub content: Option<String>,
    pub include_hidden: bool,
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
            && self.exts.is_empty()
            && self.size_min.is_none()
            && self.size_max.is_none()
            && self.mtime_min.is_none()
            && self.mtime_max.is_none()
            && self.dirs_only.is_none()
            && self.path_incl.is_empty()
            && self.path_excl.is_empty()
            && self.content.is_none()
    }

    pub fn needs_path(&self) -> bool {
        !self.path_incl.is_empty() || !self.path_excl.is_empty()
    }
}

/// Parse the query language.
///
/// Syntax (whitespace-separated tokens, quotes group):
///   word            substring match on name (AND across words)
///   *.rs / foo?.txt glob on name
///   re:pattern      regex on name
///   -word           negated term
///   ext:pdf,docx    extension filter
///   size:>10mb size:<1gb size:1mb..10mb
///   modified:>2024-01-01  modified:today|yesterday|week|month|year
///   kind:file|folder
///   path:src        path must contain
///   -path:target    path must not contain
///   content:text    file content contains (streaming grep)
///   hidden:yes      include hidden files
pub fn parse(input: &str) -> Result<Query, String> {
    let mut q = Query::default();
    for token in tokenize(input) {
        let (neg, tok) = match token.strip_prefix('-') {
            Some(rest) if rest.len() > 1 && !rest.starts_with('-') => (true, rest.to_string()),
            _ => (false, token),
        };

        if let Some((key, val)) = tok.split_once(':') {
            let key_l = key.to_ascii_lowercase();
            match key_l.as_str() {
                "ext" => {
                    for e in val.split([',', '|', ';']) {
                        let e = e.trim().trim_start_matches('.').to_ascii_lowercase();
                        if !e.is_empty() {
                            q.exts.push(e);
                        }
                    }
                    continue;
                }
                "size" => {
                    parse_size_filter(val, &mut q)?;
                    continue;
                }
                "modified" | "dt" | "date" => {
                    parse_date_filter(val, &mut q)?;
                    continue;
                }
                "kind" | "type" => {
                    match val.to_ascii_lowercase().as_str() {
                        "dir" | "folder" | "directory" => q.dirs_only = Some(true),
                        "file" => q.dirs_only = Some(false),
                        other => return Err(format!("unknown kind: {other}")),
                    }
                    continue;
                }
                "path" | "in" => {
                    let v = val.replace('/', "\\").to_ascii_lowercase();
                    if neg {
                        q.path_excl.push(v);
                    } else {
                        q.path_incl.push(v);
                    }
                    continue;
                }
                "content" => {
                    q.content = Some(val.to_string());
                    continue;
                }
                "hidden" => {
                    q.include_hidden = matches!(
                        val.to_ascii_lowercase().as_str(),
                        "yes" | "true" | "1" | "on"
                    );
                    continue;
                }
                "re" | "regex" => {
                    let re = Regex::new(&format!("(?i){val}"))
                        .map_err(|e| format!("invalid regex: {e}"))?;
                    q.terms.push(NameTerm {
                        term: Term::Regex(re),
                        negated: neg,
                    });
                    continue;
                }
                _ => {} // fall through: token contains ':' but isn't a filter (e.g. "12:30")
            }
        }

        let term = if tok.contains('*') || tok.contains('?') {
            Term::Glob(glob_to_regex(&tok)?)
        } else {
            Term::Substr(tok.to_ascii_lowercase().into_bytes())
        };
        q.terms.push(NameTerm { term, negated: neg });
    }
    Ok(q)
}

/// Split on whitespace, honoring double quotes.
fn tokenize(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for c in input.chars() {
        match c {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn glob_to_regex(glob: &str) -> Result<Regex, String> {
    let mut re = String::with_capacity(glob.len() * 2 + 8);
    re.push_str("(?i)^");
    for c in glob.chars() {
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).map_err(|e| format!("invalid glob: {e}"))
}

fn parse_size_filter(val: &str, q: &mut Query) -> Result<(), String> {
    if let Some((lo, hi)) = val.split_once("..") {
        q.size_min = Some(parse_size(lo)?);
        q.size_max = Some(parse_size(hi)?);
    } else if let Some(rest) = val.strip_prefix(">=").or(val.strip_prefix('>')) {
        q.size_min = Some(parse_size(rest)?);
    } else if let Some(rest) = val.strip_prefix("<=").or(val.strip_prefix('<')) {
        q.size_max = Some(parse_size(rest)?);
    } else {
        // bare size means "at least this big"
        q.size_min = Some(parse_size(val)?);
    }
    Ok(())
}

pub fn parse_size(s: &str) -> Result<u64, String> {
    let s = s.trim().to_ascii_lowercase();
    let (num, mult) = if let Some(n) = s.strip_suffix("tb") {
        (n, 1u64 << 40)
    } else if let Some(n) = s.strip_suffix("gb") {
        (n, 1 << 30)
    } else if let Some(n) = s.strip_suffix("mb") {
        (n, 1 << 20)
    } else if let Some(n) = s.strip_suffix("kb") {
        (n, 1 << 10)
    } else if let Some(n) = s.strip_suffix('b') {
        (n, 1)
    } else {
        (s.as_str(), 1)
    };
    let num = num.trim();
    let v: f64 = num.parse().map_err(|_| format!("invalid size: {s}"))?;
    Ok((v * mult as f64) as u64)
}

fn parse_date_filter(val: &str, q: &mut Query) -> Result<(), String> {
    let now = crate::filesearch::core::index::unix_now();
    const DAY: i64 = 86_400;
    let lower = val.to_ascii_lowercase();
    match lower.as_str() {
        "today" => {
            q.mtime_min = Some(now - DAY);
            return Ok(());
        }
        "yesterday" => {
            q.mtime_min = Some(now - 2 * DAY);
            q.mtime_max = Some(now - DAY);
            return Ok(());
        }
        "week" => {
            q.mtime_min = Some(now - 7 * DAY);
            return Ok(());
        }
        "month" => {
            q.mtime_min = Some(now - 30 * DAY);
            return Ok(());
        }
        "year" => {
            q.mtime_min = Some(now - 365 * DAY);
            return Ok(());
        }
        _ => {}
    }
    if let Some((lo, hi)) = lower.split_once("..") {
        q.mtime_min = Some(parse_date(lo)?);
        q.mtime_max = Some(parse_date(hi)? + DAY);
    } else if let Some(rest) = lower.strip_prefix(">=").or(lower.strip_prefix('>')) {
        q.mtime_min = Some(parse_date(rest)?);
    } else if let Some(rest) = lower.strip_prefix("<=").or(lower.strip_prefix('<')) {
        q.mtime_max = Some(parse_date(rest)? + DAY);
    } else {
        let d = parse_date(&lower)?;
        q.mtime_min = Some(d);
        q.mtime_max = Some(d + DAY);
    }
    Ok(())
}

/// Parse `YYYY-MM-DD` (or `YYYY/MM/DD`) into unix seconds (UTC midnight).
pub fn parse_date(s: &str) -> Result<i64, String> {
    let s = s.trim().replace('/', "-");
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 3 {
        return Err(format!("invalid date: {s} (expected YYYY-MM-DD)"));
    }
    let y: i64 = parts[0].parse().map_err(|_| format!("invalid year: {s}"))?;
    let m: i64 = parts[1].parse().map_err(|_| format!("invalid month: {s}"))?;
    let d: i64 = parts[2].parse().map_err(|_| format!("invalid day: {s}"))?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(format!("invalid date: {s}"));
    }
    // Days since epoch via civil-days algorithm (Howard Hinnant).
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Ok(days * 86_400)
}
