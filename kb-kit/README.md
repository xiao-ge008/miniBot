# 本地知识库核心模块（kb-kit）

本文件夹只包含**纯粹的本地知识库核心代码与技术说明**，已彻底剥离所有 GUI / Tauri / 前端 / 视觉队列等业务耦合，可直接引入到任何 Rust 项目中，或作为跨语言移植参考。

```text
kb-kit/
├── kb.rs        # 纯 Rust 知识库核心（存储 / FTS5 索引 / 四阶段混合检索 / Laya GGUF 重排）
└── README.md    # 本技术说明文档
```

---

## 1. 整体架构

```mermaid
flowchart LR
    A["多源写入<br/>save_clip / save_image / save_web"] --> B["本地目录<br/>notes/ images/ web/"]
    B -->|"mtime 增量同步<br/>Markdown 按标题分块"| C[".sag/kb.sqlite<br/>SQLite FTS5"]
    C --> D["阶段 1: FTS5 MATCH + BM25"]
    D --> E["阶段 2: SQL LIKE 兜底<br/>(中文无空格短语)"]
    E --> F["阶段 3: 多因子加权<br/>(标题/路径/重合度/完整短语)"]
    F --> G["阶段 4: Laya GGUF 重排<br/>(stdin/stdout Daemon)"]
    G --> H["KbSearchResponse<br/>(hits + RAG context_text)"]
```

---

## 2. 目录存储规范

```text
{root_dir}/
├── notes/
│   └── YYYY-MM-DD.md           # 按日期自动追加合并的文本摘录
├── images/
│   ├── {ts}_{id}.png           # 图片原图
│   └── {ts}_{id}.md            # 同名伴生描述（检索命中自动关联原图路径）
├── web/
│   └── {ts}_{title}.md         # 网页正文快照
└── .sag/
    └── kb.sqlite               # SQLite FTS5 索引（纯派生缓存，随时可删并重建）
```

- 所有以 `.` 开头的隐藏目录及 `node_modules` / `target` / `dist` / `build` 自动豁免扫描。
- 支持索引的文档后缀：`md`, `markdown`, `txt`, `text`, `json`, `csv`, `log`, `yaml`, `yml`。

---

## 3. 核心算法说明

### 3.1 SQLite FTS5 增量索引（`sync_kb_index`）
- 表结构：`kb_files(path PRIMARY KEY, mtime)` + `kb_fts USING fts5(doc_path, heading, content, line_start UNINDEXED, line_end UNINDEXED, tokenize='unicode61')`。
- 同步流程：删除磁盘不存在的旧记录 → 对比 `mtime` 跳过未变更文件 → 对新增/变更文件调用 `chunk_markdown()`（按 `#` 标题、空行及 35 行 / 1000 字符阈值切分，保留精确 `line_start` / `line_end`）→ 单事务提交。

### 3.2 四阶段混合检索（`search_kb`）
1. **关键词提取（`extract_search_keywords`）**：过滤中文常见问答停用词，英文保留词元，中文保留全词并切分 2-gram / 3-gram。
2. **阶段 1（FTS5 + BM25）**：构造 `OR` 前缀表达式查询 `kb_fts`，取 Top 40，基础分 `100 - min(bm25, 99)`。
3. **阶段 2（LIKE 兜底）**：取前 4 个长度 ≥ 2 的关键词执行 `LIKE '%kw%'`（各 25 条去重合并），解决 SQLite `unicode61` 对中文无空格长短语漏召回问题。
4. **阶段 3（多因子加权）**：标题命中 `+35`、文件路径命中 `+25`、正文命中 `+15`、命中关键词数 `×25`、包含完整原问句 `+80`。
5. **阶段 4（Laya 神经语义重排）**：若启用 Laya，对前 8 条候选计算相关性概率 $p \in [0, 1]$，非线性加分 `sqrt(p) * 120 + p * 80` 后重排。

### 3.3 Laya GGUF 重排引擎协议
基于两个开源项目，零 Python 依赖：
- 推理执行器：[`monatis/ggmlc`](https://github.com/monatis/ggmlc)（`laya` 二进制，支持 Vulkan / Metal / CPU）
- 多语言重排模型：[`mys/laya-multilingual-GGUF`](https://huggingface.co/mys/laya-multilingual-GGUF)（`laya_multilingual_q8_0.gguf`，约 345MB）

进程以守护模式启动：
```bash
laya daemon /path/to/laya_multilingual_q8_0.gguf --device auto
```
收到含 `"status":"ready"` 后，通过 `stdin`/`stdout` 按行交互 JSON：
```json
// 请求 (stdin)
{"questions":{"q":{"type":"noul","instructions":"文档内容是否与问题相关：{query}"}},"state":{"document":"{snippet}"}}

// 响应 (stdout) -> 读取 answers.q.noul (0.0 ~ 1.0)
```
空闲超过 **30 秒** 调用 `release_laya_if_idle()` 自动释放进程；程序退出时调用 `stop_laya_daemon()`。

---

## 4. 引入到新项目（Cargo 依赖与用法）

### 4.1 `Cargo.toml` 依赖
```toml
[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.41", features = ["bundled"] }
chrono = "0.4"
# 以下 3 项仅在需要调用 download_laya() 自动下载模型时需要
tokio = { version = "1", features = ["fs", "io-util"] }
futures-util = "0.3"
reqwest = { version = "0.13", default-features = false, features = ["stream", "rustls"] }
```

### 4.2 最小调用示例
```rust
mod kb;
use std::path::PathBuf;

let cfg = kb::KbConfig {
    root_dir: PathBuf::from("./my_knowledge"),
    laya_dir: PathBuf::from("./models/laya"),
    laya_enabled: true, // 未下载模型时会自动跳过重排，不影响基础检索
};

// 1. 写入内容（自动增量更新 FTS5 索引）
kb::save_clip(&cfg.root_dir, "Rust SQLite FTS5 全文检索笔记...", Some("app"), None, None)?;

// 2. 四阶段混合检索并获取可直接拼进 LLM 的 RAG 上下文
let res = kb::search_kb(&cfg, "SQLite 全文检索", 5)?;
println!("命中数: {}", res.hits.len());
println!("RAG 上下文:\n{}", res.context_text);

// 3. （可选）下载 Laya 重排引擎与模型
// kb::download_laya(&cfg.laya_dir, |p| println!("{} {}%", p.file, p.percent)).await?;

// 4. 定时回收空闲 Laya / 退出时清理
kb::release_laya_if_idle();
kb::stop_laya_daemon();
```
