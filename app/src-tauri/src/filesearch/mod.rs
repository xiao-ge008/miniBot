//! Windows 本地毫秒级文件检索模块（代码级内嵌 pts-core 引擎，MIT License）
//!
//! - 仅在 Windows 平台启用完整索引与 `notify` 实时监听；
//! - 非 Windows 平台提供安全空桩，保持跨平台可编译；
//! - 提供 `mbfile://` 自定义协议的 HTTP Range 分片读取，支持大视频/音频流式播放与拖拽进度条。

use serde::{Deserialize, Serialize};
use std::path::Path;

#[cfg(windows)]
pub mod core;

/// 文件分类（用于前端默认过滤与预览方式分发）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Image,
    Video,
    Audio,
    Text,
    Doc,
    Archive,
    Folder,
    Other,
}

/// 单条文件命中结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchHit {
    pub path: String,
    pub name: String,
    pub parent: String,
    pub ext: String,
    pub kind: String,
    pub size: u64,
    pub modified: u64,
    pub is_dir: bool,
    pub previewable: bool,
}

/// 文件搜索响应
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchResponse {
    pub query: String,
    pub effective_query: String,
    pub category: String,
    pub total: usize,
    pub took_ms: f64,
    pub hits: Vec<FileSearchHit>,
    pub context_text: String,
    pub status: FileSearchStatus,
}

/// 索引引擎状态
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSearchStatus {
    pub supported: bool,
    pub ready: bool,
    pub building: bool,
    pub indexed_count: u64,
    pub scanned_count: u64,
    pub built_at: u64,
    pub index_path: String,
    pub error: Option<String>,
}

/// 文本文件内容预览结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileTextPreview {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub truncated: bool,
    pub content: String,
}

pub fn classify_ext(ext: &str, is_dir: bool) -> &'static str {
    if is_dir {
        return "folder";
    }
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "svg" | "ico" | "avif" | "tiff"
        | "tif" | "jfif" => "image",
        "mp4" | "webm" | "mkv" | "mov" | "avi" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg" => {
            "video"
        }
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => "audio",
        "txt" | "md" | "markdown" | "mdown" | "mdx" | "json" | "jsonl" | "yaml" | "yml"
        | "toml" | "xml" | "csv" | "tsv" | "log" | "ini" | "cfg" | "conf" | "env" | "rs"
        | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "svelte" | "vue" | "html" | "htm"
        | "css" | "scss" | "sass" | "less" | "py" | "go" | "java" | "kt" | "c" | "cpp" | "cc"
        | "h" | "hpp" | "cs" | "php" | "rb" | "swift" | "sql" | "sh" | "bash" | "zsh" | "bat"
        | "cmd" | "ps1" | "gradle" | "cmake" | "makefile" | "dockerfile" | "gitignore"
        | "editorconfig" | "srt" | "vtt" | "lrc" => "text",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" => "doc",
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" => "archive",
        _ => "other",
    }
}

pub fn category_exts(category: &str) -> Option<&'static str> {
    match category.trim().to_ascii_lowercase().as_str() {
        "image" | "img" | "images" | "pic" | "图片" => {
            Some("jpg,jpeg,png,gif,webp,bmp,svg,ico,avif,tiff,tif,jfif")
        }
        "video" | "videos" | "视频" => Some("mp4,webm,mkv,mov,avi,wmv,flv,m4v,mpg,mpeg"),
        "audio" | "music" | "音频" => Some("mp3,wav,flac,aac,ogg,m4a,wma,opus"),
        "text" | "code" | "文本" | "代码" => Some(
            "txt,md,markdown,json,yaml,yml,toml,xml,csv,log,ini,cfg,conf,rs,ts,tsx,js,jsx,svelte,vue,html,css,py,go,java,c,cpp,h,cs,sql,sh,bat,ps1,srt,vtt,lrc",
        ),
        "doc" | "docs" | "文档" => Some("pdf,doc,docx,xls,xlsx,ppt,pptx,txt,md"),
        _ => None,
    }
}

pub fn is_previewable(kind: &str) -> bool {
    matches!(kind, "image" | "video" | "audio" | "text")
}

/// 根据文件扩展名返回浏览器可用的 MIME 类型
pub fn mime_for_path(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "avif" => "image/avif",
        "tif" | "tiff" => "image/tiff",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "flv" => "video/x-flv",
        "mpg" | "mpeg" => "video/mpeg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "aac" => "audio/aac",
        "ogg" | "opus" => "audio/ogg",
        "m4a" => "audio/mp4",
        "wma" => "audio/x-ms-wma",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" | "markdown" | "csv" | "srt" | "vtt" | "lrc" => {
            "text/plain; charset=utf-8"
        }
        "json" => "application/json; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "xml" => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// 将命中列表格式化为给智能体阅读的参考上下文
pub fn format_hits_context(
    query: &str,
    effective_query: &str,
    is_fallback: bool,
    total: usize,
    took_ms: f64,
    hits: &[FileSearchHit],
) -> String {
    if hits.is_empty() {
        return format!(
            "\n\n【本地文件检索结果（原始提问：{}，实际查询：{}）】\n未在本地索引中找到匹配的文件。\n提示：你已具备本地文件检索能力，请直接告知用户暂未命中，并建议换用更短关键词或高级语法（如 `ext:mp4`、`path:Downloads 关键词`、`content:关键词`）。\n",
            query,
            if effective_query.is_empty() { "无" } else { effective_query }
        );
    }
    let mut lines = Vec::with_capacity(hits.len());
    for (i, h) in hits.iter().enumerate() {
        let size_s = if h.is_dir {
            "文件夹".to_string()
        } else {
            format_size(h.size)
        };
        let time_s = if h.modified > 0 {
            chrono::DateTime::from_timestamp(h.modified as i64, 0)
                .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_default()
        } else {
            String::new()
        };
        lines.push(format!(
            "{}. [{}] {} | 大小: {} | 修改: {} | 路径: {}",
            i + 1,
            h.kind,
            h.name,
            size_s,
            time_s,
            h.path
        ));
    }
    let mode_note = if is_fallback {
        "（未找到精确匹配，已自动放宽条件返回相近结果，请在回复中如实说明）"
    } else {
        "（精确匹配）"
    };
    format!(
        "\n\n【本地文件检索结果（关键词：{}，实际查询：{} {}，共命中 {} 项，耗时 {:.1}ms，展示前 {} 项）】\n{}\n\n请基于以上本地文件搜索结果简洁准确地回复用户；用户可在聊天区域直接点击卡片预览图片、播放视频/音频或查看文本内容。\n",
        query,
        effective_query,
        mode_note,
        total,
        took_ms,
        hits.len(),
        lines.join("\n")
    )
}

/// 读取本地文本文件预览内容（带大小截断保护）
pub fn read_text_preview(path_str: &str, max_bytes: usize) -> Result<FileTextPreview, String> {
    use std::io::Read;
    let p = Path::new(path_str);
    if !p.exists() || !p.is_file() {
        return Err("文件不存在或不是普通文件".into());
    }
    let meta = std::fs::metadata(p).map_err(|e| format!("读取文件信息失败: {e}"))?;
    let size = meta.len();
    let cap = max_bytes.clamp(4096, 512 * 1024);
    let mut f = std::fs::File::open(p).map_err(|e| format!("打开文件失败: {e}"))?;
    let to_read = (size as usize).min(cap);
    let mut buf = vec![0u8; to_read];
    let n = f.read(&mut buf).map_err(|e| format!("读取文件失败: {e}"))?;
    buf.truncate(n);
    let truncated = size as usize > cap;
    let content = String::from_utf8_lossy(&buf).into_owned();
    let name = p
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = p
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    Ok(FileTextPreview {
        path: path_str.to_string(),
        name,
        ext,
        size,
        truncated,
        content,
    })
}

/// URL 解码（用于解析 `mbfile://` 查询参数）
fn url_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(h), Some(l)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push((h << 4) | l);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 处理 `mbfile://` 自定义协议请求，支持 HTTP `Range` 分片流式播放视频/音频与直出图片
pub fn serve_mbfile_request(req: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};

    let build_err = |status: u16, msg: &str| {
        tauri::http::Response::builder()
            .status(status)
            .header("content-type", "text/plain; charset=utf-8")
            .header("access-control-allow-origin", "*")
            .body(msg.as_bytes().to_vec())
            .unwrap()
    };

    let raw_path = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find_map(|p| p.strip_prefix("path=")))
        .map(url_decode)
        .unwrap_or_default();

    if raw_path.is_empty() {
        return build_err(400, "missing path");
    }

    let path = Path::new(&raw_path);
    if !path.exists() || !path.is_file() {
        return build_err(404, "file not found");
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = classify_ext(&ext, false);
    if !matches!(kind, "image" | "video" | "audio" | "doc" | "text") {
        return build_err(403, "unsupported file type");
    }

    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => return build_err(500, &format!("open failed: {e}")),
    };
    let total_len = match file.metadata() {
        Ok(m) => m.len(),
        Err(e) => return build_err(500, &format!("metadata failed: {e}")),
    };
    let mime = mime_for_path(path);

    if total_len == 0 {
        return tauri::http::Response::builder()
            .status(200)
            .header("content-type", mime)
            .header("content-length", "0")
            .header("accept-ranges", "bytes")
            .header("access-control-allow-origin", "*")
            .body(Vec::new())
            .unwrap();
    }

    // 每次 Range 分片上限 4MB，防止大视频一次载入过多内存
    const MAX_CHUNK: u64 = 4 * 1024 * 1024;
    let range_hdr = req
        .headers()
        .get("range")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());

    if let Some(range) = range_hdr {
        if let Some(spec) = range.trim().strip_prefix("bytes=") {
            let mut parts = spec.split('-');
            let start_s = parts.next().unwrap_or("").trim();
            let end_s = parts.next().unwrap_or("").trim();
            let start: u64 = if start_s.is_empty() {
                let suffix: u64 = end_s.parse().unwrap_or(0);
                total_len.saturating_sub(suffix)
            } else {
                start_s.parse().unwrap_or(0)
            };
            if start >= total_len {
                return tauri::http::Response::builder()
                    .status(416)
                    .header("content-range", format!("bytes */{total_len}"))
                    .header("access-control-allow-origin", "*")
                    .body(Vec::new())
                    .unwrap();
            }
            let raw_end = if start_s.is_empty() || end_s.is_empty() {
                total_len - 1
            } else {
                end_s.parse::<u64>().unwrap_or(total_len - 1).min(total_len - 1)
            };
            let end = raw_end.min(start.saturating_add(MAX_CHUNK - 1));
            let chunk_len = (end - start + 1) as usize;
            let mut buf = vec![0u8; chunk_len];
            if file.seek(SeekFrom::Start(start)).is_err() {
                return build_err(500, "seek failed");
            }
            let mut read_total = 0;
            while read_total < chunk_len {
                match file.read(&mut buf[read_total..]) {
                    Ok(0) => break,
                    Ok(n) => read_total += n,
                    Err(e) => return build_err(500, &format!("read failed: {e}")),
                }
            }
            buf.truncate(read_total);
            let actual_end = start + read_total.saturating_sub(1) as u64;
            return tauri::http::Response::builder()
                .status(206)
                .header("content-type", mime)
                .header("accept-ranges", "bytes")
                .header(
                    "content-range",
                    format!("bytes {start}-{actual_end}/{total_len}"),
                )
                .header("content-length", read_total.to_string())
                .header("access-control-allow-origin", "*")
                .header("cache-control", "no-store")
                .body(buf)
                .unwrap();
        }
    }

    // 无 Range 头时直接返回（若是超大视频，返回前 4MB 的 206 促使浏览器按 Range 续传）
    if matches!(kind, "video" | "audio") && total_len > MAX_CHUNK {
        let chunk_len = MAX_CHUNK as usize;
        let mut buf = vec![0u8; chunk_len];
        let mut read_total = 0;
        while read_total < chunk_len {
            match file.read(&mut buf[read_total..]) {
                Ok(0) => break,
                Ok(n) => read_total += n,
                Err(e) => return build_err(500, &format!("read failed: {e}")),
            }
        }
        buf.truncate(read_total);
        let actual_end = read_total.saturating_sub(1) as u64;
        return tauri::http::Response::builder()
            .status(206)
            .header("content-type", mime)
            .header("accept-ranges", "bytes")
            .header(
                "content-range",
                format!("bytes 0-{actual_end}/{total_len}"),
            )
            .header("content-length", read_total.to_string())
            .header("access-control-allow-origin", "*")
            .body(buf)
            .unwrap();
    }

    // 普通图片/小媒体直接返回完整字节（上限 25MB 防止异常文件撑爆内存）
    if total_len > 25 * 1024 * 1024 {
        return build_err(413, "file too large for direct response");
    }
    let mut buf = Vec::with_capacity(total_len as usize);
    if let Err(e) = file.read_to_end(&mut buf) {
        return build_err(500, &format!("read failed: {e}"));
    }
    tauri::http::Response::builder()
        .status(200)
        .header("content-type", mime)
        .header("accept-ranges", "bytes")
        .header("content-length", buf.len().to_string())
        .header("access-control-allow-origin", "*")
        .header("cache-control", "no-store")
        .body(buf)
        .unwrap()
}

/// 解析后的自然语言检索意图
pub struct ParsedIntent {
    pub keywords: Vec<String>,
    pub quoted_keywords: Vec<String>,
    pub category: String,
    pub path_hints: Vec<String>,
    pub exact_exts: Vec<String>,
    pub prefer_recent: bool,
    pub prefer_folder: bool,
    pub is_advanced: bool,
}

/// 提取引号/书名号中的精确文件名关键词（避免被停用词误删）
fn extract_quoted_terms(s: &str) -> Vec<String> {
    let pairs = [
        ('"', '"'),
        ('\'', '\''),
        ('“', '”'),
        ('‘', '’'),
        ('「', '」'),
        ('『', '』'),
        ('《', '》'),
    ];
    let chars: Vec<char> = s.chars().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(&(_, close)) = pairs.iter().find(|&&(open, _)| open == chars[i]) {
            if let Some(rel_end) = chars[i + 1..].iter().position(|&c| c == close) {
                let end = i + 1 + rel_end;
                let inner: String = chars[i + 1..end].iter().collect();
                let trimmed = inner.trim();
                if !trimmed.is_empty() && trimmed.chars().count() <= 80 {
                    out.push(trimmed.to_string());
                }
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// 从自然语言提问中自动提取：关键词 / 引号精确词 / 文件分类 / 目录提示 / 精确扩展名 / 时间排序倾向 / 文件夹倾向
pub fn parse_natural_intent(raw: &str, explicit_category: &str) -> ParsedIntent {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();

    // 若用户直接使用了 pts 高级语法，原样透传
    let is_advanced = ["ext:", "size:", "modified:", "kind:", "path:", "content:", "re:", "hidden:"]
        .iter()
        .any(|k| lower.contains(k))
        || trimmed.contains('*');

    let mut category = explicit_category.trim().to_ascii_lowercase();
    if category.is_empty() || category == "auto" {
        if contains_any(&lower, &["视频", "录像", "影片", "电影", "动画", "video", "mp4", "mkv", "mov", "avi", "webm"]) {
            category = "video".into();
        } else if contains_any(&lower, &["图片", "照片", "截图", "壁纸", "相片", "image", "png", "jpg", "jpeg", "webp", "gif"]) {
            category = "image".into();
        } else if contains_any(&lower, &["音频", "音乐", "录音", "歌曲", "audio", "mp3", "wav", "flac", "m4a", "ogg"]) {
            category = "audio".into();
        } else if contains_any(&lower, &["文本", "代码", "日志", "笔记", "txt", "md", "json", "log", "csv", "yaml"]) {
            category = "text".into();
        } else if contains_any(&lower, &["文档", "报告", "表格", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx"]) {
            category = "doc".into();
        } else {
            category = "all".into();
        }
    }

    if is_advanced {
        return ParsedIntent {
            keywords: vec![trimmed.to_string()],
            quoted_keywords: Vec::new(),
            category,
            path_hints: Vec::new(),
            exact_exts: Vec::new(),
            prefer_recent: false,
            prefer_folder: false,
            is_advanced: true,
        };
    }

    let quoted_keywords = extract_quoted_terms(trimmed);

    // 是否明确是在找文件夹/目录（而不是“某个文件夹里的文件”）
    let prefer_folder = contains_any(
        &lower,
        &["找文件夹", "搜文件夹", "查文件夹", "哪些文件夹", "有什么文件夹", "找目录", "搜目录", "哪些目录"],
    ) || (contains_any(&lower, &["文件夹", "目录"])
        && !contains_any(&lower, &["文件夹里", "目录里", "里的", "中的", "下的", "里面的"])
        && category == "all");

    // 1. 识别常用目录语义提示（转为 path:，不放入文件名关键词里）
    let mut path_hints: Vec<String> = Vec::new();
    if contains_any(&lower, &["桌面", "desktop"]) {
        path_hints.push("desktop".into());
    }
    if contains_any(&lower, &["下载目录", "下载文件夹", "下载里", "下载的", "downloads", "download"]) {
        path_hints.push("downloads".into());
    }
    if contains_any(&lower, &["我的文档", "文档目录", "documents"]) {
        path_hints.push("documents".into());
    }
    if contains_any(&lower, &["相册", "图片目录", "图片文件夹", "pictures"]) {
        path_hints.push("pictures".into());
    }
    if contains_any(&lower, &["视频目录", "视频文件夹", "videos"]) {
        path_hints.push("videos".into());
    }
    if contains_any(&lower, &["音乐目录", "音乐文件夹", "music"]) {
        path_hints.push("music".into());
    }
    // 盘符提示，例如 "D盘" / "h盘" / "c:\"
    for b in b'c'..=b'z' {
        let ch = b as char;
        let p_cn = format!("{ch}盘");
        let p_cn_sp = format!("{ch} 盘");
        let p_root = format!("{ch}:\\");
        if lower.contains(&p_cn) || lower.contains(&p_cn_sp) || lower.contains(&p_root) {
            path_hints.push(format!("{ch}:\\"));
            break;
        }
    }

    // 2. 是否优先按最近修改时间排序
    let prefer_recent = contains_any(
        &lower,
        &["最近", "最新", "刚刚", "刚才", "今天", "昨天", "前天", "本周", "这周", "本月", "这个月", "刚下载", "刚保存"],
    );

    // 3. 剥离常见中文口语、动作词、位置词与标点
    let mut cleaned = trimmed
        .replace(
            [
                '，', '。', '？', '！', '、', '；', '：', '“', '”', '‘', '’',
                '「', '」', '『', '』', '（', '）', '【', '】', '《', '》',
                ',', '?', '!', ';', '"', '\'', '(', ')', '[', ']',
            ],
            " ",
        );

    // 去掉已经转为 path_hints 的盘符表达
    for b in b'c'..=b'z' {
        let ch = b as char;
        let upper = ch.to_ascii_uppercase();
        cleaned = cleaned
            .replace(&format!("{ch}盘"), " ")
            .replace(&format!("{upper}盘"), " ")
            .replace(&format!("{ch} 盘"), " ")
            .replace(&format!("{upper} 盘"), " ");
    }

    // 按长度降序剥离短语停用词（先删长短语避免残片）
    let phrases = [
        "请帮我找一下", "请帮我查找", "帮我找一下", "帮我搜一下", "帮我查一下",
        "帮我找找", "帮我查找", "帮我搜索", "帮我找出", "帮我列出", "帮我整理",
        "帮我打开", "帮我播放", "帮我删除", "帮我删掉", "帮我清理", "帮我看看",
        "帮我找下", "帮我搜下", "帮我查下", "帮我找", "帮我搜", "帮我查",
        "给我找一下", "给我搜一下", "给我看看", "给我列出",
        "在哪个文件夹", "在哪个目录", "存放在哪里", "保存在哪里",
        "下载文件夹", "下载目录", "文档目录",
        "图片文件夹", "图片目录", "视频文件夹", "视频目录", "音乐文件夹", "音乐目录",
        "桌面上的", "桌面上", "桌面里", "电脑里的", "电脑里", "电脑上",
        "本机里的", "本机里", "本地里的", "本地的", "文件夹里", "目录里", "磁盘里", "硬盘里",
        "找一下", "搜一下", "查一下", "翻一下", "看一下", "列一下", "找找", "找出", "找下", "搜下", "查下", "查找", "搜索", "列出",
        "在哪里", "在哪儿", "在哪", "有哪些", "有什么", "有没有", "有啥", "放哪", "存哪",
        "文件名叫", "文件名为", "名字叫", "叫做", "名叫", "名为", "文件名", "扩展名", "后缀是", "后缀为",
        "包含", "带有", "含有", "关于", "所有的", "所有", "最近的", "最近", "最新的", "最新",
        "刚才的", "刚刚的", "今天的", "昨天的", "前天的", "这周的", "本周的",
        "里面的", "里边的", "上面的", "下面的", "其中的", "中的", "里的", "上的", "下的",
        "的文件", "文件", "文件夹", "目录", "路径", "格式", "电脑", "本机", "本地", "系统",
        "图片", "照片", "截图", "壁纸", "相片", "视频", "录像", "影片", "电影", "动画",
        "音频", "音乐", "录音", "歌曲", "文本", "代码", "日志", "笔记", "文档", "表格",
        "压缩包", "桌面", "下载", "相册", "我的", "一下", "给我", "帮我", "请问", "麻烦",
        "能不能", "可以", "我想", "我要", "显示", "看看", "播放", "打开", "预览", "定位",
        "整理", "归档", "分类", "重命名", "改名", "移动", "复制", "备份",
        "删除", "删掉", "移除", "清理", "写入", "写进", "追加", "保存", "创建", "新建",
        "找到", "里边", "里面", "上面", "下面", "这边", "那边", "出来", "一个", "一些", "那个", "这个",
        "什么", "哪些", "哪个", "哪里", "多少",
    ];
    for f in phrases {
        cleaned = cleaned.replace(f, " ");
    }

    let known_exts = [
        "jpg", "jpeg", "png", "gif", "webp", "bmp", "svg", "ico", "avif", "tif", "tiff",
        "mp4", "webm", "mkv", "mov", "avi", "wmv", "flv", "m4v", "mpg", "mpeg",
        "mp3", "wav", "flac", "aac", "ogg", "m4a", "wma", "opus",
        "txt", "md", "markdown", "json", "yaml", "yml", "toml", "xml", "csv", "log",
        "rs", "ts", "tsx", "js", "jsx", "svelte", "vue", "html", "css", "py", "go", "java",
        "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "zip", "7z", "rar",
    ];

    let mut exact_exts: Vec<String> = Vec::new();
    let mut keywords: Vec<String> = Vec::new();

    for raw_tok in cleaned.split_whitespace() {
        let tok = raw_tok
            .trim_matches(|c: char| c == '的' || c == '里' || c == '上' || c == '下' || c == '中' || c == '吧' || c == '吗' || c == '呢' || c == '啊')
            .trim();
        if tok.is_empty() {
            continue;
        }
        // 单字无意义中文助词/动词跳过
        if matches!(
            tok,
            "我" | "你" | "他" | "她" | "的" | "了" | "吗" | "呢" | "吧" | "啊" | "把" | "给" | "被"
                | "在" | "有" | "无" | "是" | "个" | "张" | "段" | "份" | "条" | "些" | "那" | "这"
                | "里" | "上" | "下" | "中" | "到" | "去" | "来" | "和" | "与" | "或" | "盘" | "找"
                | "搜" | "查" | "看" | "帮" | "请" | "让" | "叫" | "名" | "放" | "存" | "列"
        ) {
            continue;
        }
        let tl = tok.to_ascii_lowercase();
        let tl_ext = tl.trim_start_matches('.');
        if !tok.contains('.') && known_exts.contains(&tl_ext) {
            if !exact_exts.contains(&tl_ext.to_string()) {
                exact_exts.push(tl_ext.to_string());
            }
            continue;
        }
        if !keywords.contains(&tok.to_string()) {
            keywords.push(tok.to_string());
        }
    }

    ParsedIntent {
        keywords,
        quoted_keywords,
        category,
        path_hints,
        exact_exts,
        prefer_recent,
        prefer_folder,
        is_advanced: false,
    }
}

/// 兼容旧调用的简化入口
#[allow(dead_code)]
pub fn parse_natural_query(raw: &str, explicit_category: &str) -> (String, String) {
    let it = parse_natural_intent(raw, explicit_category);
    (it.keywords.join(" "), it.category)
}

fn contains_any(s: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| s.contains(k))
}

// =========================================================================
// Windows 原生 pts-core 搜索引擎实现
// =========================================================================
#[cfg(windows)]
mod win_impl {
    use super::*;
    use crate::filesearch::core::{
        build_index, parse_query, persist, search, watch, BuildOptions, BuildProgress, Config,
        Index, SearchOptions, SortMode,
    };
    use parking_lot::{Mutex, RwLock};
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    pub struct FileSearchManager {
        index: Arc<RwLock<Option<Arc<RwLock<Index>>>>>,
        watcher: Mutex<Option<notify::RecommendedWatcher>>,
        building: AtomicBool,
        progress: Arc<BuildProgress>,
        built_at: AtomicU64,
        indexed_count: AtomicU64,
        last_error: Mutex<Option<String>>,
        init_started: AtomicBool,
    }

    impl Default for FileSearchManager {
        fn default() -> Self {
            Self {
                index: Arc::new(RwLock::new(None)),
                watcher: Mutex::new(None),
                building: AtomicBool::new(false),
                progress: Arc::new(BuildProgress::default()),
                built_at: AtomicU64::new(0),
                indexed_count: AtomicU64::new(0),
                last_error: Mutex::new(None),
                init_started: AtomicBool::new(false),
            }
        }
    }

    impl FileSearchManager {
        pub fn status(&self) -> FileSearchStatus {
            let err = self.last_error.lock().clone();
            let ready = self.index.read().is_some();
            FileSearchStatus {
                supported: true,
                ready,
                building: self.building.load(Ordering::Relaxed),
                indexed_count: self.indexed_count.load(Ordering::Relaxed),
                scanned_count: self.progress.scanned.load(Ordering::Relaxed),
                built_at: self.built_at.load(Ordering::Relaxed),
                index_path: persist::index_path().to_string_lossy().into_owned(),
                error: err,
            }
        }

        /// 后台初始化：优先秒加载本地缓存，不存在则自动并行建索引并挂上实时监听
        pub fn ensure_started(self: &Arc<Self>) {
            if self.init_started.swap(true, Ordering::SeqCst) {
                return;
            }
            let me = Arc::clone(self);
            std::thread::Builder::new()
                .name("minibot-filesearch-init".into())
                .spawn(move || {
                    let path = persist::index_path();
                    if path.exists() {
                        match persist::load(&path) {
                            Ok(idx) => {
                                me.apply_index(idx);
                                return;
                            }
                            Err(e) => {
                                *me.last_error.lock() =
                                    Some(format!("加载缓存索引失败，准备重建: {e}"));
                            }
                        }
                    }
                    me.rebuild_blocking();
                })
                .ok();
        }

        /// 触发后台全盘重建索引
        pub fn trigger_rebuild(self: &Arc<Self>) -> bool {
            if self.building.load(Ordering::Relaxed) {
                return false;
            }
            let me = Arc::clone(self);
            std::thread::Builder::new()
                .name("minibot-filesearch-rebuild".into())
                .spawn(move || {
                    me.rebuild_blocking();
                })
                .ok();
            true
        }

        fn rebuild_blocking(&self) {
            if self.building.swap(true, Ordering::SeqCst) {
                return;
            }
            self.progress.scanned.store(0, Ordering::Relaxed);
            self.progress.done.store(0, Ordering::Relaxed);
            *self.last_error.lock() = None;

            let cfg = Config::load();
            let opts = BuildOptions {
                roots: cfg.effective_roots(),
                exclude_names: cfg.exclude_names,
            };
            let idx = build_index(&opts, Arc::clone(&self.progress));
            let path = persist::index_path();
            if let Err(e) = persist::save(&idx, &path) {
                *self.last_error.lock() = Some(format!("保存索引缓存失败: {e}"));
            }
            self.apply_index(idx);
            self.building.store(false, Ordering::SeqCst);
        }

        fn apply_index(&self, idx: Index) {
            self.indexed_count.store(idx.len() as u64, Ordering::Relaxed);
            self.built_at.store(idx.built_at.max(0) as u64, Ordering::Relaxed);
            let shared = Arc::new(RwLock::new(idx));
            *self.index.write() = Some(Arc::clone(&shared));
            // 启动文件系统实时监听（新建/删除/改名即时更新内存索引）
            if let Ok(w) = watch::start_watcher(shared) {
                *self.watcher.lock() = Some(w);
            }
        }

        /// 执行毫秒级文件搜索（支持自然语言意图解析 + 5 级智能渐进兜底）
        pub fn search_files(
            self: &Arc<Self>,
            raw_query: &str,
            category: &str,
            limit: usize,
        ) -> FileSearchResponse {
            self.ensure_started();
            let t0 = Instant::now();
            let lim = limit.clamp(1, 200);
            let intent = parse_natural_intent(raw_query, category);
            let cleaned = intent.keywords.join(" ");
            let detected_cat = intent.category.clone();

            let Some(shared_idx) = self.index.read().clone() else {
                let st = self.status();
                let ctx = if st.building {
                    "\n\n【本地文件检索状态】\n正在首次扫描本地磁盘建立毫秒级索引（已扫描 ".to_string()
                        + &st.scanned_count.to_string()
                        + " 项），请稍候几秒后再试。\n"
                } else {
                    "\n\n【本地文件检索状态】\n本地文件索引尚未就绪，正在后台初始化。\n".to_string()
                };
                return FileSearchResponse {
                    query: raw_query.to_string(),
                    effective_query: cleaned,
                    category: detected_cat,
                    total: 0,
                    took_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    hits: Vec::new(),
                    context_text: ctx,
                    status: st,
                };
            };

            let ext_clause = if !intent.exact_exts.is_empty() {
                Some(format!("ext:{}", intent.exact_exts.join(",")))
            } else {
                category_exts(&detected_cat).map(|e| format!("ext:{e}"))
            };
            let path_clause: Vec<String> = intent
                .path_hints
                .iter()
                .map(|p| format!("path:{p}"))
                .collect();

            let use_recent =
                intent.prefer_recent || intent.keywords.is_empty() || intent.is_advanced;
            let opts = SearchOptions {
                limit: lim,
                offset: 0,
                sort: if use_recent && intent.keywords.is_empty() {
                    SortMode::MtimeDesc
                } else if intent.prefer_recent {
                    SortMode::MtimeDesc
                } else {
                    SortMode::Relevance
                },
            };

            let run_q = |idx_g: &Index, q_str: &str| -> Option<crate::filesearch::core::search::SearchResult> {
                let q = parse_query(q_str).ok()?;
                Some(search(idx_g, &q, &opts))
            };

            // 构造多级渐进查询候选（从精准到宽松，优先文件避免短文件夹名刷屏）
            let mut candidates: Vec<(String, bool)> = Vec::new();
            let kind_clause: Option<&str> = if intent.prefer_folder {
                Some("kind:dir")
            } else if ext_clause.is_none() {
                // 未限定扩展名时，优先只匹配文件，避免大量目录抢占结果位
                Some("kind:file")
            } else {
                None
            };

            if intent.is_advanced {
                candidates.push((raw_query.trim().to_string(), false));
            } else {
                // 0) 若用户输入了引号/书名号包裹的精确词，优先级最高
                if !intent.quoted_keywords.is_empty() {
                    let mut p0 = intent.quoted_keywords.clone();
                    p0.extend(path_clause.clone());
                    if let Some(ref ec) = ext_clause {
                        p0.push(ec.clone());
                    }
                    if let Some(kc) = kind_clause {
                        p0.push(kc.to_string());
                    }
                    candidates.push((p0.join(" "), false));

                    // 引号词去掉 ext/kind 限制再试一次
                    let mut p0b = intent.quoted_keywords.clone();
                    p0b.extend(path_clause.clone());
                    candidates.push((p0b.join(" "), false));
                }

                // 1) 最精准：关键词 + path_hints + ext + kind
                let mut parts1 = intent.keywords.clone();
                parts1.extend(path_clause.clone());
                if let Some(ref ec) = ext_clause {
                    parts1.push(ec.clone());
                }
                if let Some(kc) = kind_clause {
                    parts1.push(kc.to_string());
                }
                candidates.push((parts1.join(" "), false));

                // 1b) 去掉 kind 限制（如果前面加了 kind:file，允许命中同名文件夹）
                if kind_clause.is_some() && !intent.keywords.is_empty() {
                    let mut parts1b = intent.keywords.clone();
                    parts1b.extend(path_clause.clone());
                    if let Some(ref ec) = ext_clause {
                        parts1b.push(ec.clone());
                    }
                    candidates.push((parts1b.join(" "), false));
                }

                // 2) 去掉 ext 限制：关键词 + path_hints（应对类型词与扩展名不完全一致）
                if ext_clause.is_some() && !intent.keywords.is_empty() {
                    let mut parts2 = intent.keywords.clone();
                    parts2.extend(path_clause.clone());
                    parts2.push("kind:file".into());
                    candidates.push((parts2.join(" "), true));

                    let mut parts2b = intent.keywords.clone();
                    parts2b.extend(path_clause.clone());
                    candidates.push((parts2b.join(" "), true));
                }

                // 3) 把关键词当作完整路径匹配：path:kw + path_hints + ext + kind:file（例如 "找 miniBot 里的 png"）
                if !intent.keywords.is_empty() {
                    let mut parts3: Vec<String> = intent
                        .keywords
                        .iter()
                        .map(|k| format!("path:{k}"))
                        .collect();
                    parts3.extend(path_clause.clone());
                    if let Some(ref ec) = ext_clause {
                        parts3.push(ec.clone());
                    } else if !intent.prefer_folder {
                        parts3.push("kind:file".into());
                    }
                    candidates.push((parts3.join(" "), true));

                    // 3b) path:kw 不限扩展名/类型
                    if ext_clause.is_some() {
                        let mut parts3b: Vec<String> = intent
                            .keywords
                            .iter()
                            .map(|k| format!("path:{k}"))
                            .collect();
                        parts3b.extend(path_clause.clone());
                        if !intent.prefer_folder {
                            parts3b.push("kind:file".into());
                        }
                        candidates.push((parts3b.join(" "), true));
                    }
                }

                // 4) 多关键词时，取最长/最有区分度的单个词尝试（优先 file）
                if intent.keywords.len() > 1 {
                    if let Some(best_kw) = intent.keywords.iter().max_by_key(|k| k.len()) {
                        candidates.push((format!("{best_kw} kind:file"), true));
                        candidates.push((best_kw.clone(), true));
                    }
                }

                // 5) 仅按路径提示 + 分类（去掉未命中的自然语言杂词，按最新修改返回）
                if !path_clause.is_empty() || ext_clause.is_some() {
                    let mut parts5 = path_clause.clone();
                    if let Some(ref ec) = ext_clause {
                        parts5.push(ec.clone());
                    }
                    if let Some(kc) = kind_clause {
                        parts5.push(kc.to_string());
                    }
                    if !parts5.is_empty() {
                        candidates.push((parts5.join(" "), true));
                    }
                }
            }

            // 去重候选查询
            let mut dedup: Vec<(String, bool)> = Vec::new();
            for (c, fb) in candidates {
                let t = c.trim().to_string();
                if !t.is_empty() && !dedup.iter().any(|(x, _)| x == &t) {
                    dedup.push((t, fb));
                }
            }

            let idx_guard = shared_idx.read();
            let mut effective = dedup.first().map(|(s, _)| s.clone()).unwrap_or_default();
            let mut is_fallback = false;
            let mut chosen: Option<crate::filesearch::core::search::SearchResult> = None;
            for (i, (q_str, fb)) in dedup.iter().enumerate() {
                if let Some(r) = run_q(&idx_guard, q_str) {
                    if !r.hits.is_empty() || i + 1 == dedup.len() {
                        effective = q_str.clone();
                        is_fallback = *fb && !r.hits.is_empty();
                        chosen = Some(r);
                        break;
                    }
                }
            }
            drop(idx_guard);

            let res = chosen.unwrap_or_else(|| crate::filesearch::core::search::SearchResult {
                hits: Vec::new(),
                total: 0,
                elapsed_ms: 0.0,
                truncated: false,
            });

            let hits: Vec<FileSearchHit> = res
                .hits
                .into_iter()
                .map(|h| {
                    let ext = h.ext.to_ascii_lowercase();
                    let kind = classify_ext(&ext, h.is_dir).to_string();
                    let previewable = is_previewable(&kind);
                    let parent = Path::new(&h.path)
                        .parent()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    FileSearchHit {
                        path: h.path,
                        name: h.name,
                        parent,
                        ext,
                        previewable,
                        kind,
                        size: h.size,
                        modified: h.mtime.max(0) as u64,
                        is_dir: h.is_dir,
                    }
                })
                .collect();

            let took_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let total = res.total as usize;
            eprintln!(
                "[filesearch] raw={raw_query:?} -> effective={effective:?} (fallback={is_fallback}) | cat={detected_cat} | hits={}/{} | {:.1}ms",
                hits.len(),
                total,
                took_ms
            );
            let ctx = format_hits_context(raw_query, &effective, is_fallback, total, took_ms, &hits);

            FileSearchResponse {
                query: raw_query.to_string(),
                effective_query: effective,
                category: detected_cat,
                total,
                took_ms,
                hits,
                context_text: ctx,
                status: self.status(),
            }
        }
    }
}

// =========================================================================
// 非 Windows 平台空桩（保证 macOS / Linux 构建无依赖冲突）
// =========================================================================
#[cfg(not(windows))]
mod win_impl {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    pub struct FileSearchManager;

    impl FileSearchManager {
        pub fn status(&self) -> FileSearchStatus {
            FileSearchStatus {
                supported: false,
                ready: false,
                building: false,
                indexed_count: 0,
                scanned_count: 0,
                built_at: 0,
                index_path: String::new(),
                error: Some("本地极速文件搜索仅支持 Windows 平台".into()),
            }
        }
        pub fn ensure_started(self: &Arc<Self>) {}
        pub fn trigger_rebuild(self: &Arc<Self>) -> bool {
            false
        }
        pub fn search_files(
            self: &Arc<Self>,
            raw_query: &str,
            category: &str,
            _limit: usize,
        ) -> FileSearchResponse {
            FileSearchResponse {
                query: raw_query.to_string(),
                effective_query: String::new(),
                category: category.to_string(),
                total: 0,
                took_ms: 0.0,
                hits: Vec::new(),
                context_text: "\n\n【本地文件检索】当前平台不支持（仅支持 Windows）。\n".into(),
                status: self.status(),
            }
        }
    }
}

pub use win_impl::FileSearchManager;

/// 在系统资源管理器中选中并打开文件所在目录
pub fn reveal_in_folder(path_str: &str) -> Result<(), String> {
    let p = Path::new(path_str);
    if !p.exists() {
        return Err("文件不存在".into());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(format!("/select,{}", path_str))
            .spawn()
            .map_err(|e| format!("打开资源管理器失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("仅支持 Windows".into())
    }
}

// =========================================================================
// 文件整理安全执行引擎（创建文件夹 / 重命名 / 移动 / 复制）
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileOpAction {
    /// 操作类型：mkdir | rename | move | copy | delete | write | append
    pub op: String,
    /// mkdir / rename / delete / write / append 使用的目标路径
    #[serde(default)]
    pub path: Option<String>,
    /// rename 的新文件名（不含目录分隔符）
    #[serde(default)]
    pub new_name: Option<String>,
    /// move / copy 的源路径
    #[serde(default)]
    pub src: Option<String>,
    /// move / copy 的目标目录
    #[serde(default)]
    pub dst_dir: Option<String>,
    /// write / append 的文本内容
    #[serde(default)]
    pub content: Option<String>,
    /// 给用户展示的操作说明
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileOpResult {
    pub index: usize,
    pub op: String,
    pub ok: bool,
    pub message: String,
    pub target_path: Option<String>,
    /// 可逆操作（rename / move）的撤销动作
    pub undo: Option<FileOpAction>,
}

#[cfg(windows)]
fn is_valid_filename(name: &str) -> bool {
    let t = name.trim();
    if t.is_empty() || t == "." || t == ".." {
        return false;
    }
    !t.chars()
        .any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
}

#[cfg(windows)]
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
fn move_to_recycle_bin(target: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let is_dir = target.is_dir();
    let script = if is_dir {
        "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($env:MINIBOT_TRASH_PATH, 'OnlyErrorDialogs', 'SendToRecycleBin')"
    } else {
        "Add-Type -AssemblyName Microsoft.VisualBasic; [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($env:MINIBOT_TRASH_PATH, 'OnlyErrorDialogs', 'SendToRecycleBin')"
    };
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("MINIBOT_TRASH_PATH", target.as_os_str())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("调用回收站接口失败: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        Err(if stderr.is_empty() {
            "移入回收站失败".into()
        } else {
            stderr
        })
    }
}

#[cfg(windows)]
fn exec_single_op(index: usize, act: &FileOpAction) -> FileOpResult {
    let op = act.op.trim().to_ascii_lowercase();
    let fail = |msg: String| FileOpResult {
        index,
        op: op.clone(),
        ok: false,
        message: msg,
        target_path: None,
        undo: None,
    };

    match op.as_str() {
        "mkdir" | "create_dir" => {
            let raw = act.path.as_deref().unwrap_or("").trim();
            if raw.is_empty() {
                return fail("缺少目标文件夹路径".into());
            }
            let p = Path::new(raw);
            if p.exists() {
                return if p.is_dir() {
                    FileOpResult {
                        index,
                        op,
                        ok: true,
                        message: "文件夹已存在".into(),
                        target_path: Some(raw.to_string()),
                        undo: None,
                    }
                } else {
                    fail("同名文件已存在，无法创建文件夹".into())
                };
            }
            match std::fs::create_dir_all(p) {
                Ok(_) => FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: "已创建文件夹".into(),
                    target_path: Some(raw.to_string()),
                    undo: None,
                },
                Err(e) => fail(format!("创建文件夹失败: {e}")),
            }
        }
        "rename" => {
            let raw = act.path.as_deref().or(act.src.as_deref()).unwrap_or("").trim();
            let new_name = act.new_name.as_deref().unwrap_or("").trim();
            if raw.is_empty() || new_name.is_empty() {
                return fail("缺少原路径或新文件名".into());
            }
            if !is_valid_filename(new_name) {
                return fail("新文件名包含非法字符或路径分隔符".into());
            }
            let src = Path::new(raw);
            if !src.exists() {
                return fail("原文件/文件夹不存在".into());
            }
            let Some(parent) = src.parent() else {
                return fail("无法获取所在目录".into());
            };
            let old_name = src
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let dst = parent.join(new_name);
            if dst == src {
                return FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: "名称未变化".into(),
                    target_path: Some(raw.to_string()),
                    undo: None,
                };
            }
            if dst.exists() {
                return fail(format!("目标已存在同名项：{new_name}"));
            }
            let dst_str = dst.to_string_lossy().into_owned();
            match std::fs::rename(src, &dst) {
                Ok(_) => FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: format!("已重命名为 {new_name}"),
                    target_path: Some(dst_str.clone()),
                    undo: Some(FileOpAction {
                        op: "rename".into(),
                        path: Some(dst_str),
                        new_name: Some(old_name),
                        src: None,
                        dst_dir: None,
                        content: None,
                        reason: Some("撤销重命名".into()),
                    }),
                },
                Err(e) => fail(format!("重命名失败: {e}")),
            }
        }
        "move" => {
            let raw_src = act.src.as_deref().or(act.path.as_deref()).unwrap_or("").trim();
            let raw_dir = act.dst_dir.as_deref().unwrap_or("").trim();
            if raw_src.is_empty() || raw_dir.is_empty() {
                return fail("缺少源路径或目标目录".into());
            }
            let src = Path::new(raw_src);
            if !src.exists() {
                return fail("源文件/文件夹不存在".into());
            }
            let Some(name) = src.file_name() else {
                return fail("无法解析文件名".into());
            };
            let old_dir = src
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let dst_dir = Path::new(raw_dir);
            if let Err(e) = std::fs::create_dir_all(dst_dir) {
                return fail(format!("创建目标目录失败: {e}"));
            }
            let dst = dst_dir.join(name);
            if dst == src {
                return FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: "已在目标目录中".into(),
                    target_path: Some(raw_src.to_string()),
                    undo: None,
                };
            }
            if dst.exists() {
                return fail("目标目录已存在同名文件/文件夹".into());
            }
            let dst_str = dst.to_string_lossy().into_owned();
            // 优先原子 rename；跨盘符时自动回退为 copy + remove
            let res = std::fs::rename(src, &dst).or_else(|_| {
                if src.is_dir() {
                    copy_dir_recursive(src, &dst)?;
                    std::fs::remove_dir_all(src)
                } else {
                    std::fs::copy(src, &dst)?;
                    std::fs::remove_file(src)
                }
            });
            match res {
                Ok(_) => FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: format!("已移动到 {raw_dir}"),
                    target_path: Some(dst_str.clone()),
                    undo: if old_dir.is_empty() {
                        None
                    } else {
                        Some(FileOpAction {
                            op: "move".into(),
                            path: None,
                            new_name: None,
                            src: Some(dst_str),
                            dst_dir: Some(old_dir),
                            content: None,
                            reason: Some("撤销移动".into()),
                        })
                    },
                },
                Err(e) => fail(format!("移动失败: {e}")),
            }
        }
        "copy" => {
            let raw_src = act.src.as_deref().or(act.path.as_deref()).unwrap_or("").trim();
            let raw_dir = act.dst_dir.as_deref().unwrap_or("").trim();
            if raw_src.is_empty() || raw_dir.is_empty() {
                return fail("缺少源路径或目标目录".into());
            }
            let src = Path::new(raw_src);
            if !src.exists() {
                return fail("源文件/文件夹不存在".into());
            }
            let Some(name) = src.file_name() else {
                return fail("无法解析文件名".into());
            };
            let dst_dir = Path::new(raw_dir);
            if let Err(e) = std::fs::create_dir_all(dst_dir) {
                return fail(format!("创建目标目录失败: {e}"));
            }
            let dst = dst_dir.join(name);
            if dst.exists() {
                return fail("目标目录已存在同名文件/文件夹".into());
            }
            let res = if src.is_dir() {
                copy_dir_recursive(src, &dst)
            } else {
                std::fs::copy(src, &dst).map(|_| ())
            };
            match res {
                Ok(_) => FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: format!("已复制到 {raw_dir}"),
                    target_path: Some(dst.to_string_lossy().into_owned()),
                    undo: None,
                },
                Err(e) => fail(format!("复制失败: {e}")),
            }
        }
        "write" | "append" => {
            let raw = act.path.as_deref().or(act.src.as_deref()).unwrap_or("").trim();
            if raw.is_empty() {
                return fail("缺少目标文本文件路径".into());
            }
            let content = act.content.as_deref().unwrap_or("");
            let p = Path::new(raw);
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            // 安全白名单：仅允许写入文本/代码类文件，防止误覆盖二进制文件
            if !ext.is_empty() && classify_ext(&ext, false) != "text" {
                return fail(format!("为防止损坏文件，仅支持写入文本/代码类扩展名（不支持 .{ext}）"));
            }
            if let Some(parent) = p.parent() {
                if !parent.as_os_str().is_empty() {
                    if let Err(e) = std::fs::create_dir_all(parent) {
                        return fail(format!("创建父目录失败: {e}"));
                    }
                }
            }
            // 若原文件存在且 ≤ 512KB，记录原内容用于一键撤销
            let prev_backup = if p.exists() && p.is_file() {
                std::fs::metadata(p)
                    .ok()
                    .filter(|m| m.len() <= 512 * 1024)
                    .and_then(|_| std::fs::read_to_string(p).ok())
            } else {
                None
            };
            let existed = p.exists();
            let res = if op == "append" {
                use std::io::Write;
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)
                    .and_then(|mut f| {
                        if existed {
                            f.write_all(b"\n")?;
                        }
                        f.write_all(content.as_bytes())
                    })
            } else {
                std::fs::write(p, content.as_bytes())
            };
            match res {
                Ok(_) => {
                    let bytes = content.len();
                    let undo = prev_backup.map(|old| FileOpAction {
                        op: "write".into(),
                        path: Some(raw.to_string()),
                        new_name: None,
                        src: None,
                        dst_dir: None,
                        content: Some(old),
                        reason: Some("恢复写入前原内容".into()),
                    });
                    FileOpResult {
                        index,
                        op: op.clone(),
                        ok: true,
                        message: if op == "append" {
                            format!("已追加 {bytes} 字节")
                        } else if existed {
                            format!("已覆盖写入 {bytes} 字节")
                        } else {
                            format!("已新建并写入 {bytes} 字节")
                        },
                        target_path: Some(raw.to_string()),
                        undo,
                    }
                }
                Err(e) => fail(format!("写入文本失败: {e}")),
            }
        }
        "delete" | "trash" | "remove" => {
            let raw = act.path.as_deref().or(act.src.as_deref()).unwrap_or("").trim();
            if raw.is_empty() {
                return fail("缺少待删除路径".into());
            }
            let target = Path::new(raw);
            if !target.exists() {
                return fail("文件/文件夹不存在或已被删除".into());
            }
            match move_to_recycle_bin(target) {
                Ok(_) => FileOpResult {
                    index,
                    op,
                    ok: true,
                    message: "已移入系统回收站".into(),
                    target_path: Some(raw.to_string()),
                    undo: None,
                },
                Err(e) => fail(format!("移入回收站失败: {e}")),
            }
        }
        _ => fail(format!("不支持的操作类型：{op}")),
    }
}

/// 批量安全执行文件整理操作
pub fn apply_file_ops(actions: &[FileOpAction]) -> Vec<FileOpResult> {
    #[cfg(windows)]
    {
        actions
            .iter()
            .enumerate()
            .map(|(i, act)| exec_single_op(i, act))
            .collect()
    }
    #[cfg(not(windows))]
    {
        actions
            .iter()
            .enumerate()
            .map(|(i, act)| FileOpResult {
                index: i,
                op: act.op.clone(),
                ok: false,
                message: "仅支持 Windows 平台".into(),
                target_path: None,
                undo: None,
            })
            .collect()
    }
}
