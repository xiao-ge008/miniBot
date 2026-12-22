//! 纯本地知识库核心模块（零 GUI / 零 Tauri 依赖，可直接引入任意 Rust 项目）
//!
//! 核心能力：
//! 1. 多源 Markdown 落盘（每日摘录 notes/、图片与同名伴生描述 images/、网页快照 web/）
//! 2. SQLite FTS5 增量索引与 Markdown 结构化分块（保留标题与行号）
//! 3. 四阶段混合检索（FTS5 BM25 -> LIKE 中文短语兜底 -> 多因子加权 -> Laya GGUF 神经语义重排）
//! 4. Laya GGUF 常驻守护进程（stdin/stdout JSON Lines 协议、30 秒空闲自动释放、自动下载）

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

// ==================== 配置与基础数据结构 ====================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KbConfig {
    /// 知识库根目录（其下自动维护 notes/、images/、web/ 与 .sag/kb.sqlite）
    pub root_dir: PathBuf,
    /// Laya 模型与推理引擎存放目录（存放 laya 可执行文件与 laya_multilingual_q8_0.gguf）
    pub laya_dir: PathBuf,
    /// 是否启用 Laya GGUF 神经语义重排
    pub laya_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KbStats {
    pub base_path: String,
    pub notes_count: usize,
    pub images_count: usize,
    pub web_count: usize,
    pub chunks_count: usize,
    pub total_size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KbSyncSummary {
    pub folder_path: String,
    pub scanned_docs: usize,
    pub total_chunks: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KbSearchHit {
    pub path: String,
    pub relative_path: String,
    pub title: String,
    pub heading: String,
    pub content: String,
    pub line_start: usize,
    pub line_end: usize,
    pub score: f64,
    pub origin_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KbSearchResponse {
    pub query: String,
    pub hits: Vec<KbSearchHit>,
    pub context_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayaStatus {
    pub installed: bool,
    pub model_ready: bool,
    pub engine_ready: bool,
    pub size_mb: f64,
    pub model_path: String,
    pub bin_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayaDownloadProgress {
    pub file: String,
    pub downloaded_mb: f64,
    pub total_mb: f64,
    pub percent: u32,
    pub message: String,
}

fn nanoid_simple(len: usize) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .subsec_nanos();
    let s = format!("{:08x}", nanos);
    s[..len.min(s.len())].to_string()
}

/// 确保知识库三大核心分类目录存在
pub fn ensure_kb_dirs(root: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join("notes"))?;
    std::fs::create_dir_all(root.join("images"))?;
    std::fs::create_dir_all(root.join("web"))?;
    Ok(())
}

// ==================== 多源数据写入 ====================

/// 1. 文本/划词保存：按日期追加写入 notes/YYYY-MM-DD.md
pub fn save_clip(
    root: &Path,
    text: &str,
    source_app: Option<&str>,
    url: Option<&str>,
    distilled_summary: Option<&str>,
) -> Result<PathBuf, String> {
    if text.trim().is_empty() {
        return Err("内容为空".into());
    }
    ensure_kb_dirs(root).map_err(|e| format!("创建知识库目录失败: {e}"))?;

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let note_path = root.join("notes").join(format!("{today}.md"));
    let time_str = chrono::Local::now().format("%H:%M:%S").to_string();

    let mut block = String::new();
    if !note_path.exists() {
        block.push_str(&format!("# 每日知识摘录 - {today}\n\n"));
    }
    block.push_str(&format!("### 📌 摘录于 {time_str}\n"));
    if let Some(src) = source_app.filter(|s| !s.trim().is_empty()) {
        block.push_str(&format!("- **来源**：`{src}`\n"));
    }
    if let Some(u) = url.filter(|s| !s.trim().is_empty()) {
        block.push_str(&format!("- **链接**：{u}\n"));
    }

    if let Some(summary) = distilled_summary.map(str::trim).filter(|s| !s.is_empty()) {
        block.push_str("\n");
        block.push_str(summary);
        block.push_str("\n\n<details>\n<summary>📄 原始摘录片段（点击展开）</summary>\n\n```text\n");
        block.push_str(text.trim());
        block.push_str("\n```\n\n</details>\n\n---\n\n");
    } else {
        block.push_str("\n```text\n");
        block.push_str(text.trim());
        block.push_str("\n```\n\n---\n\n");
    }

    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&note_path)
        .map_err(|e| format!("打开笔记文件失败: {e}"))?;
    f.write_all(block.as_bytes())
        .map_err(|e| format!("写入笔记失败: {e}"))?;

    let _ = sync_kb_index(root);
    Ok(note_path)
}

/// 2. 图片资产保存：原图存入 images/{name}.png，伴生描述存入同名 images/{name}.md（支持以文搜图）
pub fn save_image(
    root: &Path,
    img_bytes: &[u8],
    ocr_text: Option<&str>,
    vision_desc: Option<&str>,
    source: Option<&str>,
) -> Result<PathBuf, String> {
    ensure_kb_dirs(root).map_err(|e| format!("创建知识库目录失败: {e}"))?;

    let now = chrono::Local::now();
    let base_name = format!("{}_{}", now.format("%Y%m%d_%H%M%S"), nanoid_simple(6));
    let images_dir = root.join("images");

    let img_path = images_dir.join(format!("{base_name}.png"));
    std::fs::write(&img_path, img_bytes).map_err(|e| format!("保存原图失败: {e}"))?;

    let md_path = images_dir.join(format!("{base_name}.md"));
    let mut md_content = format!(
        "---\nasset_type: image\nasset_name: {base_name}.png\ncreated_at: {}\norigin_image: {base_name}.png\n---\n\n# 图片资产 - {base_name}\n\n![原图]({base_name}.png)\n\n",
        now.to_rfc3339()
    );
    if let Some(src) = source.filter(|s| !s.trim().is_empty()) {
        md_content.push_str(&format!("**来源**: {src}\n\n"));
    }
    if let Some(desc) = vision_desc.filter(|s| !s.trim().is_empty()) {
        let trimmed = desc.trim();
        if trimmed.starts_with('#') {
            md_content.push_str(&format!("{trimmed}\n\n"));
        } else {
            md_content.push_str(&format!("## 🖼️ 视觉内容解析\n\n{trimmed}\n\n"));
        }
    }
    if let Some(ocr) = ocr_text.filter(|s| !s.trim().is_empty()) {
        md_content.push_str(&format!(
            "## 🔤 OCR 提取文字\n```text\n{}\n```\n\n",
            ocr.trim()
        ));
    }

    std::fs::write(&md_path, md_content.as_bytes()).map_err(|e| format!("保存伴生描述失败: {e}"))?;
    let _ = sync_kb_index(root);
    Ok(img_path)
}

/// 3. 网页快照保存：存入 web/{timestamp}_{title}.md
pub fn save_web(
    root: &Path,
    url: &str,
    title: Option<&str>,
    content: &str,
    distilled_summary: Option<&str>,
) -> Result<PathBuf, String> {
    ensure_kb_dirs(root).map_err(|e| format!("创建知识库目录失败: {e}"))?;

    let now = chrono::Local::now();
    let safe_title: String = title
        .unwrap_or("web_page")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || ('\u{4e00}'..='\u{9fa5}').contains(&c) {
                c
            } else {
                '_'
            }
        })
        .take(50)
        .collect();

    let file_name = format!("{}_{}.md", now.format("%Y%m%d_%H%M%S"), safe_title);
    let web_path = root.join("web").join(file_name);

    let mut body = String::new();
    if let Some(summary) = distilled_summary.map(str::trim).filter(|s| !s.is_empty()) {
        body.push_str("## ✨ 提纯总结\n\n");
        body.push_str(summary);
        body.push_str("\n\n---\n\n## 📄 原始内容\n\n");
    }
    body.push_str(content);

    let md = format!(
        "---\nurl: {url}\ntitle: {}\ncreated_at: {}\n---\n\n# {}\n\n- **原始网址**：{url}\n- **抓取时间**：{}\n\n---\n\n{body}\n",
        title.unwrap_or(url),
        now.to_rfc3339(),
        title.unwrap_or(url),
        now.format("%Y-%m-%d %H:%M:%S"),
    );

    std::fs::write(&web_path, md.as_bytes()).map_err(|e| format!("保存网页内容失败: {e}"))?;
    let _ = sync_kb_index(root);
    Ok(web_path)
}

/// 统计知识库文档数、图片数与索引切片数
pub fn get_kb_stats(root: &Path) -> Result<KbStats, String> {
    let _ = ensure_kb_dirs(root);
    let (mut doc_count, mut image_count, mut web_count, mut total_size) = (0, 0, 0, 0u64);
    scan_dir_stats(root, &mut doc_count, &mut image_count, &mut web_count, &mut total_size);

    let chunks_count = open_db(root)
        .ok()
        .and_then(|conn| {
            conn.query_row("SELECT count(*) FROM kb_fts", [], |r| r.get::<_, i64>(0))
                .ok()
        })
        .map(|v| v as usize)
        .unwrap_or(0);

    Ok(KbStats {
        base_path: root.to_string_lossy().to_string(),
        notes_count: doc_count,
        images_count: image_count,
        web_count,
        chunks_count,
        total_size_bytes: total_size,
    })
}

fn scan_dir_stats(
    dir: &Path,
    doc_count: &mut usize,
    image_count: &mut usize,
    web_count: &mut usize,
    total_size: &mut u64,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if is_ignored_entry(&name) {
            continue;
        }
        if p.is_dir() {
            scan_dir_stats(&p, doc_count, image_count, web_count, total_size);
        } else if p.is_file() {
            if let Ok(m) = e.metadata() {
                *total_size += m.len();
            }
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                match ext.to_lowercase().as_str() {
                    "md" | "markdown" | "txt" | "text" | "json" | "csv" | "log" | "yaml" | "yml" => {
                        *doc_count += 1;
                        if p.to_string_lossy().contains("web") {
                            *web_count += 1;
                        }
                    }
                    "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => *image_count += 1,
                    _ => {}
                }
            }
        }
    }
}

fn is_ignored_entry(name: &str) -> bool {
    name.starts_with('.')
        || name == "node_modules"
        || name == "target"
        || name == "dist"
        || name == "build"
}

// ==================== SQLite FTS5 增量索引与 Markdown 分块 ====================

fn open_db(root: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let sag_dir = root.join(".sag");
    let _ = std::fs::create_dir_all(&sag_dir);
    let conn = rusqlite::Connection::open(sag_dir.join("kb.sqlite"))?;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS kb_files (
            path TEXT PRIMARY KEY,
            mtime INTEGER
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS kb_fts USING fts5(
            doc_path,
            heading,
            content,
            line_start UNINDEXED,
            line_end UNINDEXED,
            tokenize='unicode61'
        );",
    )?;
    Ok(conn)
}

/// 增量扫描并同步知识库文件的 FTS5 索引（基于 mtime 变更检测）
pub fn sync_kb_index(root: &Path) -> Result<KbSyncSummary, String> {
    let mut conn = open_db(root).map_err(|e| format!("打开数据库失败: {e}"))?;
    let _ = ensure_kb_dirs(root);

    let mut doc_files = Vec::new();
    collect_doc_files(root, &mut doc_files);

    let tx = conn.transaction().map_err(|e| format!("开启事务失败: {e}"))?;

    // 1. 清理磁盘上已删除或移动的文件索引
    let mut stale_paths = Vec::new();
    if let Ok(mut stmt) = tx.prepare("SELECT path FROM kb_files") {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            for p in rows.flatten() {
                if !Path::new(&p).exists() {
                    stale_paths.push(p);
                }
            }
        }
    }
    for sp in stale_paths {
        let _ = tx.execute("DELETE FROM kb_fts WHERE doc_path = ?1", rusqlite::params![&sp]);
        let _ = tx.execute("DELETE FROM kb_files WHERE path = ?1", rusqlite::params![&sp]);
    }

    // 2. 增量切片新增或变更的文件
    for file_path in &doc_files {
        let Ok(meta) = std::fs::metadata(file_path) else {
            continue;
        };
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let p_str = file_path.to_string_lossy().to_string();

        let cached_mtime: Option<i64> = tx
            .query_row(
                "SELECT mtime FROM kb_files WHERE path = ?1",
                rusqlite::params![&p_str],
                |r| r.get(0),
            )
            .ok();
        if cached_mtime == Some(mtime) {
            continue;
        }

        let _ = tx.execute("DELETE FROM kb_fts WHERE doc_path = ?1", rusqlite::params![&p_str]);
        if let Ok(content) = std::fs::read_to_string(file_path) {
            for (heading, chunk_text, l_start, l_end) in chunk_markdown(&content) {
                let _ = tx.execute(
                    "INSERT INTO kb_fts (doc_path, heading, content, line_start, line_end) VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![&p_str, &heading, &chunk_text, l_start as i64, l_end as i64],
                );
            }
        }
        let _ = tx.execute(
            "INSERT INTO kb_files (path, mtime) VALUES (?1, ?2) ON CONFLICT(path) DO UPDATE SET mtime = excluded.mtime",
            rusqlite::params![&p_str, mtime],
        );
    }

    tx.commit().map_err(|e| format!("提交索引事务失败: {e}"))?;

    let total_chunks = conn
        .query_row("SELECT count(*) FROM kb_fts", [], |r| r.get::<_, i64>(0))
        .map(|v| v as usize)
        .unwrap_or(0);

    Ok(KbSyncSummary {
        folder_path: root.to_string_lossy().to_string(),
        scanned_docs: doc_files.len(),
        total_chunks,
    })
}

fn collect_doc_files(dir: &Path, list: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if is_ignored_entry(&name) {
            continue;
        }
        if p.is_dir() {
            collect_doc_files(&p, list);
        } else if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if matches!(
                    ext.to_lowercase().as_str(),
                    "md" | "markdown" | "txt" | "text" | "json" | "csv" | "log" | "yaml" | "yml"
                ) {
                    list.push(p);
                }
            }
        }
    }
}

/// 将 Markdown / 文本按标题、空行与长度阈值切片（保留精确行号）
pub fn chunk_markdown(text: &str) -> Vec<(String, String, usize, usize)> {
    let mut chunks = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    if lines.is_empty() {
        return chunks;
    }

    let mut current_heading = String::from("正文");
    let mut current_buf = Vec::new();
    let mut chunk_start_line = 1;
    let mut current_chars = 0;

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        let line_num = i + 1;

        let is_heading = trimmed.starts_with('#');
        let is_empty_break = trimmed.is_empty() && current_buf.len() >= 5;
        let is_length_overflow = current_buf.len() >= 35 || current_chars >= 1000;

        if is_heading || is_empty_break || is_length_overflow {
            if !current_buf.is_empty() {
                let chunk_text = current_buf.join("\n").trim().to_string();
                if !chunk_text.is_empty() {
                    chunks.push((
                        current_heading.clone(),
                        chunk_text,
                        chunk_start_line,
                        line_num.saturating_sub(1),
                    ));
                }
                current_buf.clear();
                current_chars = 0;
            }
            if is_heading {
                current_heading = trimmed.trim_start_matches('#').trim().to_string();
            }
            chunk_start_line = line_num;
        }

        current_buf.push(*line);
        current_chars += line.len();
    }

    if !current_buf.is_empty() {
        let chunk_text = current_buf.join("\n").trim().to_string();
        if !chunk_text.is_empty() {
            chunks.push((current_heading, chunk_text, chunk_start_line, lines.len()));
        }
    }

    chunks
}

// ==================== 四阶段混合检索 ====================

/// 提取中英文自然语言提问中的检索关键词（去停用词 + 中文 2/3-gram 切分）
pub fn extract_search_keywords(raw: &str) -> Vec<String> {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || ('\u{4e00}'..='\u{9fa5}').contains(&c) {
                c
            } else {
                ' '
            }
        })
        .collect();

    let stopwords = [
        "告诉我有关于", "帮我查一下", "帮我查查", "帮我查", "我想知道", "问一下", "请问一下", "请问",
        "知道吗", "你知道", "分别是谁", "干什么的", "是干嘛的", "干嘛的", "扮演谁", "是谁呀",
        "是谁啊", "是谁呢", "是谁的", "是谁", "谁是", "谁啊", "谁呀", "谁呢", "有谁", "是哪位",
        "是哪个", "哪一个", "是啥呀", "是啥啊", "是啥", "啥是", "介绍一下", "介绍下", "介绍",
        "讲讲", "说说", "聊聊", "解释一下", "解释下", "解释", "查询", "搜索", "了解", "什么是",
        "什么叫做", "什么叫", "什么样", "什么时候", "为什么", "怎么回事", "怎么", "怎样",
        "有哪些", "有什么", "有啥", "具体是", "通常", "平时", "经常", "一般", "往往",
        "主要", "比如", "一下", "一个", "有的", "并且", "以及", "还是", "或者", "因为",
        "所以", "如果", "但是", "可以", "能不能", "是否", "什么", "谁", "啥",
        "的", "了", "吗", "呢", "吧", "啊", "呀", "与", "和", "在", "中", "上", "下",
        "里", "到", "把", "被", "它", "他", "她", "你", "我", "们", "其", "这", "那", "是",
    ];

    let mut filtered = clean;
    for sw in stopwords {
        filtered = filtered.replace(sw, " ");
    }

    let mut keywords = Vec::new();
    let mut seen = HashSet::new();

    for part in filtered.split_whitespace() {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.is_ascii() {
            if trimmed.len() >= 2 {
                let lower = trimmed.to_lowercase();
                if seen.insert(lower.clone()) {
                    keywords.push(lower);
                }
            }
            continue;
        }

        let chars: Vec<char> = trimmed.chars().collect();
        let full: String = chars.iter().collect();
        if full.chars().count() >= 2 && seen.insert(full.clone()) {
            keywords.push(full);
        }
        if chars.len() >= 3 {
            for w in 2..=3 {
                for i in 0..=chars.len().saturating_sub(w) {
                    let sub: String = chars[i..i + w].iter().collect();
                    if seen.insert(sub.clone()) {
                        keywords.push(sub);
                    }
                }
            }
        }
    }

    if keywords.is_empty() {
        let raw_clean: Vec<char> = raw
            .chars()
            .filter(|c| c.is_alphanumeric() || ('\u{4e00}'..='\u{9fa5}').contains(c))
            .collect();
        if raw_clean.len() >= 2 {
            for i in 0..raw_clean.len() - 1 {
                let pair: String = raw_clean[i..i + 2].iter().collect();
                if seen.insert(pair.clone()) {
                    keywords.push(pair);
                }
            }
        } else if !raw_clean.is_empty() {
            keywords.push(raw_clean.into_iter().collect());
        }
    }

    keywords
}

fn resolve_associated_image(doc_path: &Path, content: &str) -> Option<String> {
    for ext in ["png", "jpg", "jpeg", "webp", "gif", "bmp"] {
        let same_name_img = doc_path.with_extension(ext);
        if same_name_img.exists() {
            return Some(same_name_img.to_string_lossy().to_string());
        }
    }
    if let Some(img_ref) = extract_image_ref_from_markdown(content) {
        if let Some(parent) = doc_path.parent() {
            let direct = parent.join(&img_ref);
            if direct.exists() {
                return Some(direct.to_string_lossy().to_string());
            }
        }
        if Path::new(&img_ref).exists() {
            return Some(img_ref);
        }
    }
    None
}

fn extract_image_ref_from_markdown(content: &str) -> Option<String> {
    for line in content.lines() {
        if let Some(start_idx) = line.find("![") {
            if let Some(open_paren) = line[start_idx..].find('(') {
                let after = &line[start_idx + open_paren + 1..];
                if let Some(close_paren) = after.find(')') {
                    let clean = after[..close_paren]
                        .trim()
                        .split_whitespace()
                        .next()
                        .unwrap_or("");
                    let lower = clean.to_lowercase();
                    if [".png", ".jpg", ".jpeg", ".webp", ".gif"]
                        .iter()
                        .any(|ext| lower.ends_with(ext))
                    {
                        return Some(clean.to_string());
                    }
                }
            }
        }
    }
    None
}

fn build_hit(
    root_str: &str,
    path_str: String,
    heading: String,
    content: String,
    line_start: usize,
    line_end: usize,
    base_score: f64,
) -> KbSearchHit {
    let p = Path::new(&path_str);
    let relative_path = if path_str.starts_with(root_str) {
        path_str[root_str.len()..]
            .trim_start_matches(['\\', '/'])
            .to_string()
    } else {
        path_str.clone()
    };
    let origin_image = resolve_associated_image(p, &content);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "未知文档".into());
    let title = if origin_image.is_some() || path_str.contains("images") {
        format!("🖼️ {stem}")
    } else {
        stem
    };
    KbSearchHit {
        path: path_str,
        relative_path,
        title,
        heading,
        content,
        line_start,
        line_end,
        score: base_score,
        origin_image,
    }
}

/// 执行知识库四阶段混合检索（FTS5 BM25 + LIKE 兜底 + 多因子加权 + Laya 神经重排）
pub fn search_kb(
    cfg: &KbConfig,
    raw_query: &str,
    limit: usize,
) -> Result<KbSearchResponse, String> {
    let _ = sync_kb_index(&cfg.root_dir);
    let conn = open_db(&cfg.root_dir).map_err(|e| format!("打开知识库数据库失败: {e}"))?;
    let root_str = cfg.root_dir.to_string_lossy().to_string();

    let keywords = extract_search_keywords(raw_query);
    if keywords.is_empty() {
        return Ok(KbSearchResponse {
            query: raw_query.to_string(),
            hits: vec![],
            context_text: String::new(),
        });
    }

    let mut candidate_map: HashMap<String, KbSearchHit> = HashMap::new();

    // 阶段 1：FTS5 MATCH + BM25
    let match_expr = keywords
        .iter()
        .map(|k| if k.is_ascii() { format!("{k}*") } else { format!("\"{k}\"*") })
        .collect::<Vec<_>>()
        .join(" OR ");

    if let Ok(mut stmt) = conn.prepare(
        "SELECT doc_path, heading, content, line_start, line_end, bm25(kb_fts) as rank
         FROM kb_fts
         WHERE kb_fts MATCH ?1
         ORDER BY rank ASC
         LIMIT 40",
    ) {
        if let Ok(rows) = stmt.query_map(rusqlite::params![&match_expr], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)? as usize,
                r.get::<_, i64>(4)? as usize,
                r.get::<_, f64>(5)?,
            ))
        }) {
            for (path_str, heading, content, l_start, l_end, rank) in rows.flatten() {
                let key = format!("{path_str}:{l_start}");
                candidate_map.insert(
                    key,
                    build_hit(&root_str, path_str, heading, content, l_start, l_end, 100.0 - rank.min(99.0)),
                );
            }
        }
    }

    // 阶段 2：SQL LIKE 兜底（弥补 unicode61 对中文无空格短语的漏召回）
    for kw in keywords.iter().take(4) {
        if kw.chars().count() < 2 {
            continue;
        }
        let pattern = format!("%{kw}%");
        if let Ok(mut stmt) = conn.prepare(
            "SELECT doc_path, heading, content, line_start, line_end
             FROM kb_fts
             WHERE content LIKE ?1 OR heading LIKE ?1 OR doc_path LIKE ?1
             LIMIT 25",
        ) {
            if let Ok(rows) = stmt.query_map(rusqlite::params![&pattern], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? as usize,
                    r.get::<_, i64>(4)? as usize,
                ))
            }) {
                for (path_str, heading, content, l_start, l_end) in rows.flatten() {
                    let key = format!("{path_str}:{l_start}");
                    candidate_map.entry(key).or_insert_with(|| {
                        build_hit(&root_str, path_str, heading, content, l_start, l_end, 50.0)
                    });
                }
            }
        }
    }

    // 阶段 3：多因子加权排序
    let mut hits: Vec<KbSearchHit> = candidate_map.into_values().collect();
    let clean_raw = raw_query.trim().to_lowercase();

    for hit in &mut hits {
        let content_lower = hit.content.to_lowercase();
        let heading_lower = hit.heading.to_lowercase();
        let path_lower = hit.path.to_lowercase();
        let mut matched = 0usize;
        let mut score = hit.score;

        for kw in &keywords {
            let kw_lower = kw.to_lowercase();
            let in_c = content_lower.contains(&kw_lower);
            let in_h = heading_lower.contains(&kw_lower);
            let in_p = path_lower.contains(&kw_lower);
            if in_c || in_h || in_p {
                matched += 1;
            }
            if in_h {
                score += 35.0;
            }
            if in_p {
                score += 25.0;
            }
            if in_c {
                score += 15.0;
            }
        }
        score += (matched as f64) * 25.0;
        if clean_raw.chars().count() >= 3 && content_lower.contains(&clean_raw) {
            score += 80.0;
        }
        hit.score = score;
    }

    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

    // 阶段 4：Laya GGUF 神经语义重排（可选）
    if cfg.laya_enabled && hits.len() > 1 {
        let _ = laya_rerank_hits(&cfg.laya_dir, raw_query, &mut hits);
    }

    hits.truncate(limit.max(1));

    // 拼装可直接注入 LLM 的 RAG 上下文
    let mut context_text = String::new();
    if !hits.is_empty() {
        context_text.push_str("\n\n【本地知识库检索参考资料（出处可核对）】：\n");
        context_text.push_str("请优先根据以下检索到的事实回答问题，并在引用句末标注对应角标 [1]、[2]：\n\n");
        for (idx, hit) in hits.iter().enumerate() {
            context_text.push_str(&format!(
                "[{}] 来源：《{}》- {} (第 {}-{} 行",
                idx + 1,
                hit.title,
                hit.relative_path,
                hit.line_start,
                hit.line_end
            ));
            if !hit.heading.is_empty() && hit.heading != "正文" {
                context_text.push_str(&format!("，章节：{}", hit.heading));
            }
            if let Some(img) = &hit.origin_image {
                context_text.push_str(&format!("，对应原图：{}", img));
            }
            context_text.push_str(")\n内容：\n");
            context_text.push_str(&hit.content);
            context_text.push_str("\n\n");
        }
    }

    Ok(KbSearchResponse {
        query: raw_query.to_string(),
        hits,
        context_text,
    })
}

// ==================== Laya GGUF 神经语义重排引擎 ====================

const LAYA_MODEL_FILE: &str = "laya_multilingual_q8_0.gguf";
const LAYA_IDLE_RELEASE_SECS: u64 = 30;

pub fn get_laya_bin_path(laya_dir: &Path) -> PathBuf {
    let bin = if cfg!(windows) { "laya.exe" } else { "laya" };
    laya_dir.join(bin)
}

pub fn get_laya_model_path(laya_dir: &Path) -> PathBuf {
    laya_dir.join(LAYA_MODEL_FILE)
}

/// 校验合法 GGUF 文件（>= 50MB 且头部魔数为 "GGUF"）
pub fn is_valid_gguf(path: &Path) -> bool {
    use std::io::Read;
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() < 50 * 1024 * 1024 {
        return false;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).is_ok() && &magic == b"GGUF"
}

pub fn check_laya_status(laya_dir: &Path) -> LayaStatus {
    let model_path = get_laya_model_path(laya_dir);
    let bin_path = get_laya_bin_path(laya_dir);
    let model_ready = is_valid_gguf(&model_path);
    let engine_ready = bin_path.exists();
    let size_mb = if model_ready {
        let bytes = std::fs::metadata(&model_path).map(|m| m.len()).unwrap_or(0);
        (bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0
    } else {
        0.0
    };
    LayaStatus {
        installed: model_ready && engine_ready,
        model_ready,
        engine_ready,
        size_mb,
        model_path: model_path.to_string_lossy().to_string(),
        bin_path: bin_path.to_string_lossy().to_string(),
    }
}

struct LayaDaemon {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    stdout: std::io::BufReader<std::process::ChildStdout>,
    model_path: PathBuf,
}

static LAYA_DAEMON: OnceLock<Mutex<Option<LayaDaemon>>> = OnceLock::new();
static LAYA_LAST_USED: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

fn laya_daemon_slot() -> &'static Mutex<Option<LayaDaemon>> {
    LAYA_DAEMON.get_or_init(|| Mutex::new(None))
}

fn laya_last_used() -> &'static Mutex<Option<Instant>> {
    LAYA_LAST_USED.get_or_init(|| Mutex::new(None))
}

/// 空闲超过 30 秒自动释放 Laya 守护进程（建议由定时任务每 10 秒调用一次）
pub fn release_laya_if_idle() {
    let Ok(mut daemon) = laya_daemon_slot().try_lock() else {
        return;
    };
    let Ok(mut last_used) = laya_last_used().try_lock() else {
        return;
    };
    if last_used
        .as_ref()
        .is_some_and(|t| t.elapsed().as_secs() >= LAYA_IDLE_RELEASE_SECS)
    {
        if let Some(mut d) = daemon.take() {
            let _ = d.child.kill();
            let _ = d.child.wait();
        }
        *last_used = None;
    }
}

/// 立即停止 Laya 守护进程（建议在主程序退出时调用）
pub fn stop_laya_daemon() {
    if let Ok(mut guard) = laya_daemon_slot().lock() {
        if let Some(mut d) = guard.take() {
            let _ = d.child.kill();
            let _ = d.child.wait();
        }
    }
    if let Ok(mut last_used) = laya_last_used().lock() {
        *last_used = None;
    }
}

impl LayaDaemon {
    fn spawn(bin_path: &Path, model_path: &Path) -> Result<Self, String> {
        use std::io::BufRead;
        use std::process::{Command, Stdio};

        let mut cmd = Command::new(bin_path);
        cmd.args(["daemon", &model_path.to_string_lossy(), "--device", "auto"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }

        let mut child = cmd.spawn().map_err(|e| format!("启动 Laya 失败: {e}"))?;
        let stdin = child.stdin.take().ok_or("无法打开 Laya stdin")?;
        let mut stdout = std::io::BufReader::new(child.stdout.take().ok_or("无法打开 Laya stdout")?);

        let mut line = String::new();
        loop {
            line.clear();
            let n = stdout
                .read_line(&mut line)
                .map_err(|e| format!("读取 Laya 就绪状态失败: {e}"))?;
            if n == 0 {
                let _ = child.kill();
                return Err("Laya 守护进程在就绪前退出".into());
            }
            if line.contains("\"status\"") && line.contains("\"ready\"") {
                break;
            }
        }

        Ok(Self {
            child,
            stdin,
            stdout,
            model_path: model_path.to_path_buf(),
        })
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn score_relevance(&mut self, query: &str, snippet: &str) -> Option<f64> {
        use std::io::{BufRead, Write};

        let req = serde_json::json!({
            "questions": {
                "q": {
                    "type": "noul",
                    "instructions": format!("文档内容是否与问题相关：{query}")
                }
            },
            "state": { "document": snippet }
        });
        let mut payload = serde_json::to_string(&req).ok()?;
        payload.push('\n');
        self.stdin.write_all(payload.as_bytes()).ok()?;
        self.stdin.flush().ok()?;

        let mut resp_line = String::new();
        if self.stdout.read_line(&mut resp_line).ok()? == 0 {
            return None;
        }
        let val: serde_json::Value = serde_json::from_str(resp_line.trim()).ok()?;
        val.get("answers")?.get("q")?.get("noul")?.as_f64()
    }
}

/// 使用 Laya GGUF 对前 8 条候选片段进行神经语义重排，返回 (打分条数, 耗时ms)
pub fn laya_rerank_hits(
    laya_dir: &Path,
    raw_query: &str,
    hits: &mut [KbSearchHit],
) -> Option<(usize, u128)> {
    let query = raw_query.trim();
    if query.is_empty() || hits.len() <= 1 {
        return None;
    }
    let model_path = get_laya_model_path(laya_dir);
    let bin_path = get_laya_bin_path(laya_dir);
    if !is_valid_gguf(&model_path) || !bin_path.exists() {
        return None;
    }

    let t0 = Instant::now();
    let mut guard = laya_daemon_slot().lock().ok()?;
    let needs_respawn = match guard.as_mut() {
        Some(d) => !d.is_alive() || d.model_path != model_path,
        None => true,
    };
    if needs_respawn {
        if let Some(mut old) = guard.take() {
            let _ = old.child.kill();
            let _ = old.child.wait();
        }
        *guard = Some(LayaDaemon::spawn(&bin_path, &model_path).ok()?);
    }

    let daemon = guard.as_mut()?;
    if let Ok(mut last_used) = laya_last_used().lock() {
        *last_used = Some(Instant::now());
    }

    let mut scored = 0usize;
    for hit in hits.iter_mut().take(8) {
        let combined = if hit.heading.is_empty() || hit.heading == "正文" {
            hit.content.clone()
        } else {
            format!("{}：{}", hit.heading, hit.content)
        };
        let snippet: String = combined
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .take(240)
            .collect();
        if snippet.is_empty() {
            continue;
        }
        if let Some(prob) = daemon.score_relevance(query, &snippet) {
            let p = prob.clamp(0.0, 1.0);
            hit.score += (p.sqrt() * 120.0) + (p * 80.0);
            scored += 1;
        } else {
            if let Some(mut broken) = guard.take() {
                let _ = broken.child.kill();
            }
            break;
        }
    }

    if let Ok(mut last_used) = laya_last_used().lock() {
        *last_used = Some(Instant::now());
    }

    if scored > 0 {
        hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        Some((scored, t0.elapsed().as_millis()))
    } else {
        None
    }
}

fn find_extracted_file(root: &Path, target_name: &str) -> Option<PathBuf> {
    let direct = root.join(target_name);
    if direct.is_file() {
        return Some(direct);
    }
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if let Some(found) = find_extracted_file(&p, target_name) {
                return Some(found);
            }
        }
    }
    None
}

/// 自动下载 Laya 原生推理引擎（monatis/ggmlc）与多语言量化模型（mys/laya-multilingual-GGUF）
pub async fn download_laya(
    laya_dir: &Path,
    mut on_progress: impl FnMut(LayaDownloadProgress),
) -> Result<LayaStatus, String> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;

    stop_laya_daemon();
    std::fs::create_dir_all(laya_dir).map_err(|e| format!("创建 Laya 目录失败: {e}"))?;

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .user_agent("kb-kit/1.0")
        .build()
        .map_err(|e| e.to_string())?;

    // 1. 下载 laya 可执行文件
    let bin_path = get_laya_bin_path(laya_dir);
    let bin_name = bin_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("laya")
        .to_string();

    if !bin_path.exists() {
        let asset_name = if cfg!(windows) {
            "laya-windows-x86_64-vulkan.zip"
        } else if cfg!(target_os = "macos") {
            "laya-macos-arm64-metal.tar.gz"
        } else {
            "laya-linux-x86_64-vulkan.tar.gz"
        };
        let rt_urls = [
            format!("https://ghfast.top/https://github.com/monatis/ggmlc/releases/latest/download/{asset_name}"),
            format!("https://gh-proxy.org/https://github.com/monatis/ggmlc/releases/latest/download/{asset_name}"),
            format!("https://github.com/monatis/ggmlc/releases/latest/download/{asset_name}"),
        ];
        on_progress(LayaDownloadProgress {
            file: bin_name.clone(),
            downloaded_mb: 0.0,
            total_mb: 17.5,
            percent: 2,
            message: "正在下载 Laya GGUF 推理引擎…".into(),
        });

        let archive_path = laya_dir.join(asset_name);
        let tmp_extract = laya_dir.join("laya_extract_tmp");
        for u in &rt_urls {
            if let Ok(resp) = client.get(u).send().await {
                if resp.status().is_success() {
                    if let Ok(bytes) = resp.bytes().await {
                        if std::fs::write(&archive_path, &bytes).is_ok() {
                            let _ = std::fs::remove_dir_all(&tmp_extract);
                            let _ = std::fs::create_dir_all(&tmp_extract);
                            let _ = std::process::Command::new("tar")
                                .args(["-xf", &archive_path.to_string_lossy(), "-C", &tmp_extract.to_string_lossy()])
                                .output();
                            if let Some(extracted) = find_extracted_file(&tmp_extract, &bin_name) {
                                let _ = std::fs::copy(&extracted, &bin_path);
                                #[cfg(not(windows))]
                                {
                                    use std::os::unix::fs::PermissionsExt;
                                    if let Ok(meta) = std::fs::metadata(&bin_path) {
                                        let mut perms = meta.permissions();
                                        perms.set_mode(0o755);
                                        let _ = std::fs::set_permissions(&bin_path, perms);
                                    }
                                }
                            }
                            let _ = std::fs::remove_dir_all(&tmp_extract);
                            let _ = std::fs::remove_file(&archive_path);
                            if bin_path.exists() {
                                break;
                            }
                        }
                    }
                }
            }
        }
        if !bin_path.exists() {
            return Err("下载 Laya 推理引擎失败".into());
        }
    }

    // 2. 下载 laya_multilingual_q8_0.gguf
    let model_path = get_laya_model_path(laya_dir);
    if !is_valid_gguf(&model_path) {
        let urls = [
            "https://hf-mirror.com/mys/laya-multilingual-GGUF/resolve/main/laya_multilingual_q8_0.gguf",
            "https://huggingface.co/mys/laya-multilingual-GGUF/resolve/main/laya_multilingual_q8_0.gguf",
        ];
        let mut last_err = String::new();
        let mut ok = false;

        for url in urls {
            let resp = match client.get(url).send().await {
                Ok(r) if r.status().is_success() => r,
                Ok(r) => {
                    last_err = format!("HTTP {}", r.status());
                    continue;
                }
                Err(e) => {
                    last_err = e.to_string();
                    continue;
                }
            };
            let total_bytes = resp.content_length().unwrap_or(361_712_736);
            let total_mb = (total_bytes as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
            let part_path = model_path.with_extension("gguf.part");
            let mut file = tokio::fs::File::create(&part_path)
                .await
                .map_err(|e| format!("创建临时文件失败: {e}"))?;

            let mut stream = resp.bytes_stream();
            let mut downloaded: u64 = 0;
            let mut last_emit = Instant::now();
            let mut failed = false;

            while let Some(chunk_res) = stream.next().await {
                match chunk_res {
                    Ok(chunk) => {
                        if let Err(e) = file.write_all(&chunk).await {
                            last_err = e.to_string();
                            failed = true;
                            break;
                        }
                        downloaded += chunk.len() as u64;
                        if last_emit.elapsed() >= Duration::from_millis(200) || downloaded == total_bytes {
                            let downloaded_mb = (downloaded as f64 / (1024.0 * 1024.0) * 10.0).round() / 10.0;
                            let percent = ((downloaded as f64 / total_bytes.max(1) as f64) * 100.0).clamp(0.0, 100.0) as u32;
                            on_progress(LayaDownloadProgress {
                                file: LAYA_MODEL_FILE.into(),
                                downloaded_mb,
                                total_mb,
                                percent,
                                message: format!("正在下载 {LAYA_MODEL_FILE} ({percent}%)"),
                            });
                            last_emit = Instant::now();
                        }
                    }
                    Err(e) => {
                        last_err = e.to_string();
                        failed = true;
                        break;
                    }
                }
            }
            let _ = file.flush().await;
            drop(file);

            if !failed && is_valid_gguf(&part_path) {
                let _ = tokio::fs::rename(&part_path, &model_path).await;
                ok = true;
                break;
            } else {
                let _ = tokio::fs::remove_file(&part_path).await;
            }
        }
        if !ok {
            return Err(format!("下载 Laya 模型失败: {last_err}"));
        }
    }

    Ok(check_laya_status(laya_dir))
}
