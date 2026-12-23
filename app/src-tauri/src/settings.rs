//! 设置：JSON 文件持久化，位于 %APPDATA%\com.minibot.app\settings.json
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub capture: String,
    pub record: String,
    pub launcher: String,
    pub selection: String,
    pub color: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            capture: "Alt+Q".into(),
            record: "Alt+R".into(),
            launcher: "Alt+Space".into(),
            selection: "Alt+W".into(),
            color: "Alt+C".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ModelParams {
    /// 上下文窗口长度（默认 32768 = 32K）
    pub ctx: u32,
    /// GPU 卸载层数（默认 99 表示全部加载至显卡，0 表示纯 CPU）
    pub ngl: i32,
    /// KV Cache K 量化类型："q8_0"（默认） | "f16" | "q4_0" | "bf16" | "iq4_nl"
    pub kv_quant: String,
    /// KV Cache V 量化类型（空字符串表示与 K 相同）
    pub kv_quant_v: String,
    /// 默认思考等级："off"（默认） | "low" | "medium" | "high" | "max"
    pub reasoning_effort: String,
    /// 闲置多少秒后自动释放显存（默认 30 秒）
    pub idle_secs: u64,
    /// 推理 CPU 线程数（0 表示由引擎自动决定）
    pub threads: i32,
    /// 批处理 / Prompt 处理线程数（0 表示与推理线程一致）
    pub threads_batch: i32,
    /// 逻辑批处理大小 -b（0 表示引擎默认 2048）
    pub batch_size: u32,
    /// 物理微批处理大小 -ub（0 表示引擎默认 512）
    pub ubatch_size: u32,
    /// Flash Attention："auto"（默认） | "on" | "off"
    pub flash_attn: String,
    /// 进程/线程优先级：-1(低) | 0(正常) | 1(中) | 2(高) | 3(实时)
    pub prio: i32,
    /// MoE 专家卸载策略："auto"（默认随 ngl） | "cpu_layers"（前 N 层放内存） | "cpu_all"（全部专家放内存）
    pub moe_mode: String,
    /// moe_mode == "cpu_layers" 时放到 CPU 内存的层数（--n-cpu-moe N）
    pub moe_cpu_layers: u32,
    /// GPU 侧热点 MoE 专家缓存大小（MiB，0 表示禁用，--moe-cache-mib N）
    pub moe_cache_mib: u32,
    /// GPU 显存自动适配 -fit："auto"（默认不干预） | "on" | "off"
    pub fit_mode: String,
    /// -fit 显存预留目标（MiB，0 表示引擎默认 1024；如设 2048~3072 给桌面与截图预留显存，--fit-target）
    pub fit_target_mib: u32,
    /// KV Cache 卸载到 GPU："auto"（默认启用） | "on" | "off"（--no-kv-offload）
    pub kv_offload: String,
    /// 内存映射 mmap："auto"（默认） | "on" | "off"（--no-mmap）
    pub mmap_mode: String,
    /// 完整 SWA 滑动窗口缓存："auto"（默认） | "on"（--swa-full） | "off"
    pub swa_full: String,
    /// 投机解码模式："none"（默认） | "draft-mtp" | "draft-dflash2" | "draft-dflash" | "draft-eagle3" | "draft-simple" | "ngram-simple" | "ngram-cache" | "ngram-mod" | "ngram-map-k"
    pub spec_type: String,
    /// 投机解码外部草稿模型 .gguf 路径（-md，用于 draft-dflash2 / draft-dflash / draft-eagle3 / draft-simple）
    pub spec_draft_model: String,
    /// 投机解码草稿模型 GPU 卸载层数（--spec-draft-ngl，默认 99，0=纯 CPU）
    pub spec_draft_ngl: i32,
    /// 投机解码步长（--spec-draft-n-max，0 表示引擎默认）
    pub spec_draft_n_max: u32,
    /// 投机解码最小概率阈值（--spec-draft-p-min，空字符串表示引擎默认，如 "0.5" / "0.75"）
    pub spec_draft_p_min: String,
    /// 额外启动参数（如 --threads 8）
    pub extra_args: String,
    /// 本地推理引擎后端："llama"（默认） | "polystrata"（仅 N 卡专属 Qwen4/MoE 极速引擎）
    pub engine_backend: String,
}

pub fn normalize_reasoning_effort(v: &str) -> String {
    match v.trim().to_lowercase().as_str() {
        "off" | "low" | "medium" | "high" | "max" => v.trim().to_lowercase(),
        _ => "off".into(),
    }
}

pub fn normalize_kv_quant(v: &str, allow_empty: bool) -> String {
    let norm = v.trim().to_lowercase();
    if allow_empty && norm.is_empty() {
        return String::new();
    }
    match norm.as_str() {
        "f32" | "f16" | "bf16" | "f8_e4m3" | "q8_0" | "q4_0" | "q4_1" | "iq4_nl" | "q5_0" | "q5_1" => norm,
        _ if allow_empty => String::new(),
        _ => "q8_0".into(),
    }
}

fn normalize_tri_toggle(v: &str) -> String {
    match v.trim().to_lowercase().as_str() {
        "on" | "off" => v.trim().to_lowercase(),
        _ => "auto".into(),
    }
}

impl ModelParams {
    pub fn sanitized(&self) -> Self {
        let moe_mode = match self.moe_mode.trim().to_lowercase().as_str() {
            "cpu_all" | "cpu_layers" => self.moe_mode.trim().to_lowercase(),
            _ => "auto".into(),
        };
        let spec_type = match self.spec_type.trim().to_lowercase().as_str() {
            "draft-mtp"
            | "draft-dflash2"
            | "draft-dflash"
            | "draft-eagle3"
            | "draft-simple"
            | "ngram-simple"
            | "ngram-cache"
            | "ngram-mod"
            | "ngram-map-k" => self.spec_type.trim().to_lowercase(),
            _ => "none".into(),
        };
        let spec_draft_p_min = self
            .spec_draft_p_min
            .trim()
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 1.0)
            .map(|v| format!("{v:.2}"))
            .unwrap_or_default();
        let engine_backend = match self.engine_backend.trim().to_lowercase().as_str() {
            "polystrata" => "polystrata".into(),
            _ => "llama".into(),
        };
        Self {
            ctx: self.ctx.max(2048),
            ngl: self.ngl.clamp(0, 999),
            kv_quant: normalize_kv_quant(&self.kv_quant, false),
            kv_quant_v: normalize_kv_quant(&self.kv_quant_v, true),
            reasoning_effort: normalize_reasoning_effort(&self.reasoning_effort),
            idle_secs: self.idle_secs.max(30),
            threads: self.threads.clamp(0, 256),
            threads_batch: self.threads_batch.clamp(0, 256),
            batch_size: if self.batch_size == 0 { 0 } else { self.batch_size.clamp(32, 16384) },
            ubatch_size: if self.ubatch_size == 0 { 0 } else { self.ubatch_size.clamp(32, 16384) },
            flash_attn: normalize_tri_toggle(&self.flash_attn),
            prio: self.prio.clamp(-1, 3),
            moe_mode,
            moe_cpu_layers: if self.moe_cpu_layers == 0 { 20 } else { self.moe_cpu_layers.clamp(1, 256) },
            moe_cache_mib: self.moe_cache_mib.min(65536),
            fit_mode: normalize_tri_toggle(&self.fit_mode),
            fit_target_mib: self.fit_target_mib.min(32768),
            kv_offload: normalize_tri_toggle(&self.kv_offload),
            mmap_mode: normalize_tri_toggle(&self.mmap_mode),
            swa_full: normalize_tri_toggle(&self.swa_full),
            spec_type,
            spec_draft_model: self.spec_draft_model.trim().to_string(),
            spec_draft_ngl: self.spec_draft_ngl.clamp(0, 999),
            spec_draft_n_max: self.spec_draft_n_max.min(64),
            spec_draft_p_min,
            extra_args: self.extra_args.trim().to_string(),
            engine_backend,
        }
    }
}

impl Default for ModelParams {
    fn default() -> Self {
        Self {
            ctx: 32768,
            ngl: 99,
            kv_quant: "q8_0".into(),
            kv_quant_v: String::new(),
            reasoning_effort: "off".into(),
            idle_secs: 30,
            threads: 0,
            threads_batch: 0,
            batch_size: 0,
            ubatch_size: 0,
            flash_attn: "auto".into(),
            prio: 0,
            moe_mode: "auto".into(),
            moe_cpu_layers: 20,
            moe_cache_mib: 0,
            fit_mode: "auto".into(),
            fit_target_mib: 0,
            kv_offload: "auto".into(),
            mmap_mode: "auto".into(),
            swa_full: "auto".into(),
            spec_type: "none".into(),
            spec_draft_model: String::new(),
            spec_draft_ngl: 99,
            spec_draft_n_max: 0,
            spec_draft_p_min: String::new(),
            extra_args: String::new(),
            engine_backend: "llama".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomLocalModel {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub folder_path: String,
    pub model_path: String,
    pub mmproj_path: String,
    pub vision: bool,
    pub quant_tag: String,
    pub size_label: String,
    pub params: ModelParams,
}

impl Default for CustomLocalModel {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            desc: String::new(),
            folder_path: String::new(),
            model_path: String::new(),
            mmproj_path: String::new(),
            vision: false,
            quant_tag: "GGUF".into(),
            size_label: String::new(),
            params: ModelParams::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LlmSettings {
    /// 本地推理引擎可执行文件路径
    pub server_path: String,
    /// 默认模型统一存放目录（固定为 llama/models 目录）
    pub models_dir: String,
    pub model_path: String,
    pub mmproj_path: String,
    /// 模型下载源：modelscope（默认） | hf-mirror | huggingface
    pub mirror: String,
    pub port: u16,
    pub ctx: u32,
    /// GPU 卸载层数（默认 99）
    pub ngl: i32,
    /// KV Cache K 量化精度（默认 q8_0）
    pub kv_quant: String,
    /// KV Cache V 量化精度（空字符串表示跟随 K）
    pub kv_quant_v: String,
    /// 当前激活模型的默认思考等级："off" | "low" | "medium" | "high" | "max"
    pub reasoning_effort: String,
    /// 闲置多少秒后释放模型
    pub idle_secs: u64,
    /// 预估所需显存（MB），低于该值触发让道检查
    pub required_vram_mb: u64,
    pub threads: i32,
    pub threads_batch: i32,
    pub batch_size: u32,
    pub ubatch_size: u32,
    pub flash_attn: String,
    pub prio: i32,
    pub moe_mode: String,
    pub moe_cpu_layers: u32,
    pub moe_cache_mib: u32,
    pub fit_mode: String,
    pub fit_target_mib: u32,
    pub kv_offload: String,
    pub mmap_mode: String,
    pub swa_full: String,
    pub spec_type: String,
    pub spec_draft_model: String,
    pub spec_draft_ngl: i32,
    pub spec_draft_n_max: u32,
    pub spec_draft_p_min: String,
    pub extra_args: String,
    /// 当前激活模型使用的本地推理引擎后端："llama" | "polystrata"
    pub engine_backend: String,
    /// 每个模型（如 q4m / q2s / custom_xxx）各自独立的参数配置
    pub model_params: std::collections::HashMap<String, ModelParams>,
    /// 用户自定义的多个本地模型列表
    pub custom_models: Vec<CustomLocalModel>,
    /// 是否开启云端 OpenAI 兼容模型 API（开启后所有对话/划词/识图均走云端 API，无需本地显卡与高配 CPU）
    pub api_enabled: bool,
    /// 云端服务商标识：siliconflow | deepseek | dashscope | zhipu | doubao | moonshot | openai | ollama | custom
    pub api_provider: String,
    /// 云端 OpenAI 兼容接口地址（如 https://api.siliconflow.cn/v1）
    pub api_base_url: String,
    /// 云端 API Key
    pub api_key: String,
    /// 云端模型名称（如 Qwen/Qwen2.5-VL-72B-Instruct、deepseek-chat）
    pub api_model: String,
    /// 云端模型是否支持视觉多模态（Vision）；若为 false，识图/传图时自动使用本地离线 OCR 提取文字后发给云端模型
    pub api_vision: bool,
}

pub fn default_server_bin_name() -> &'static str {
    if cfg!(windows) {
        "llama-server.exe"
    } else {
        "llama-server"
    }
}

impl Default for LlmSettings {
    fn default() -> Self {
        let base = default_engine_dir();
        let models_dir = base.join("models");
        // 若存在默认内置 LFM3 子目录则优先指向已有模型，否则指向默认 Q4_K_M 路径
        let (default_model, default_mmproj) = if models_dir.join("LFM3/LFM3-VL-2B-heretic-Q4_K_M.gguf").exists() {
            (
                models_dir.join("LFM3/LFM3-VL-2B-heretic-Q4_K_M.gguf"),
                models_dir.join("LFM3/LFM3-VL-2B-heretic-mmproj-F16.gguf"),
            )
        } else {
            (
                models_dir.join("LFM3-VL-2B-Q4_K_M.gguf"),
                models_dir.join("mmproj-LFM3-VL-2B-f16.gguf"),
            )
        };
        Self {
            server_path: base.join(default_server_bin_name()).to_string_lossy().into(),
            models_dir: models_dir.to_string_lossy().into(),
            model_path: default_model.to_string_lossy().into(),
            mmproj_path: default_mmproj.to_string_lossy().into(),
            mirror: "modelscope".into(),
            port: 18080,
            ctx: 32768,
            ngl: 99,
            kv_quant: "q8_0".into(),
            kv_quant_v: String::new(),
            reasoning_effort: "off".into(),
            idle_secs: 30,
            required_vram_mb: 2400,
            threads: 0,
            threads_batch: 0,
            batch_size: 0,
            ubatch_size: 0,
            flash_attn: "auto".into(),
            prio: 0,
            moe_mode: "auto".into(),
            moe_cpu_layers: 20,
            moe_cache_mib: 0,
            fit_mode: "auto".into(),
            fit_target_mib: 0,
            kv_offload: "auto".into(),
            mmap_mode: "auto".into(),
            swa_full: "auto".into(),
            spec_type: "none".into(),
            spec_draft_model: String::new(),
            spec_draft_ngl: 99,
            spec_draft_n_max: 0,
            spec_draft_p_min: String::new(),
            extra_args: String::new(),
            engine_backend: "llama".into(),
            model_params: std::collections::HashMap::new(),
            custom_models: Vec::new(),
            api_enabled: false,
            api_provider: "siliconflow".into(),
            api_base_url: "https://api.siliconflow.cn/v1".into(),
            api_key: String::new(),
            api_model: "Qwen/Qwen2.5-VL-72B-Instruct".into(),
            api_vision: true,
        }
    }
}

/// 定位默认引擎目录（优先可执行文件所在目录及上级目录，macOS .app 下回退 Application Support 目录）
pub fn default_engine_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = find_llama_dir(&exe) {
            return p;
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(p) = find_llama_dir(&cwd) {
            return p;
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(data_dir) = dirs::data_local_dir() {
            return data_dir.join("com.minibot.app").join("llama");
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.join("llama");
        }
    }
    PathBuf::from("llama")
}

/// 从指定路径向上查找 llama 目录
fn find_llama_dir(start: &std::path::Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let cand = dir.join("llama");
        if cand.join("llama-server.exe").exists()
            || cand.join("llama-server").exists()
            || cand.join("models").exists()
        {
            return Some(cand);
        }
        cur = dir.parent();
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TipSettings {
    pub enabled: bool,
    pub hide_ms: u64,
    pub min_chars: usize,
    pub max_chars: usize,
    /// 进程名黑名单（小写，如 keepass.exe）
    pub blacklist: Vec<String>,
}

impl Default for TipSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            hide_ms: 3000,
            min_chars: 2,
            max_chars: 20000,
            blacklist: vec![
                "keepass.exe".into(),
                "keepassxc.exe".into(),
                "1password.exe".into(),
                "bitwarden.exe".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TtsSettings {
    /// 默认 Edge TTS 发音人（如 zh-CN-XiaoxiaoNeural）
    pub voice: String,
    /// 语速调节（如 "+0%", "+25%", "-15%"）
    pub rate: String,
    /// 音量调节（如 "+0%"）
    pub volume: String,
    /// 是否对纯外文（英/日/韩）智能匹配母语发音人
    pub auto_lang: bool,
}

impl Default for TtsSettings {
    fn default() -> Self {
        Self {
            voice: "zh-CN-XiaoxiaoNeural".into(),
            rate: "+0%".into(),
            volume: "+0%".into(),
            auto_lang: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ApiSettings {
    /// 是否开启对外 OpenAI 兼容网关
    pub enabled: bool,
    pub port: u16,
    /// 允许局域网访问（开启时强制要求 api_key）
    pub lan: bool,
    pub api_key: String,
    /// 显卡忙时外部请求策略：reject | force
    pub busy_policy: String,
    /// 调用方未指定时是否启用思考链
    pub thinking: bool,
    /// 对外 OpenAI 网关暴露的模型 ID（留空时自动使用当前本地 GGUF 模型文件名）
    pub model_id: String,
}

impl Default for ApiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: 18181,
            lan: false,
            api_key: String::new(),
            busy_policy: "reject".into(),
            thinking: true,
            model_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// 主题模式：system | light | dark
    pub theme: String,
    /// 自定义字体名称（空字符串表示使用默认字体栈）
    pub font_family: String,
    /// 基础字号（px，默认 14）
    pub font_size: u32,
    /// 正文行高（默认 1.68）
    pub line_height: f32,
    /// AI 聊天/结果窗默认宽度（默认 520）
    pub result_width: f64,
    /// AI 聊天/结果窗默认高度（默认 460）
    pub result_height: f64,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            font_family: String::new(),
            font_size: 14,
            line_height: 1.68,
            result_width: 520.0,
            result_height: 460.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeSettings {
    /// 知识库根目录路径（空则默认使用 %APPDATA%/miniBot/Knowledge）
    pub base_path: String,
    /// 是否开启 Laya 极速决策引擎加速（若本地已存在模型）
    pub laya_enabled: bool,
    /// 聊天框是否默认开启知识库搜索（默认 false）
    pub auto_search: bool,
    /// 检索候选数量（默认 20）
    pub candidate_count: usize,
    /// 最终向模型提供的证据片段数量（默认 5）
    pub top_k: usize,
    /// 保存文本/网页片段时是否自动调用 AI 提纯与总结（默认 true）
    pub clip_auto_distill: bool,
}

pub fn default_knowledge_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(appdata) = dirs::data_dir() {
            return appdata.join("miniBot").join("Knowledge");
        }
    }
    #[cfg(not(windows))]
    {
        if let Some(appdata) = dirs::data_local_dir() {
            return appdata.join("com.minibot.app").join("Knowledge");
        }
    }
    PathBuf::from("Knowledge")
}

impl Default for KnowledgeSettings {
    fn default() -> Self {
        Self {
            base_path: default_knowledge_dir().to_string_lossy().into(),
            laya_enabled: false,
            auto_search: false,
            candidate_count: 20,
            top_k: 5,
            clip_auto_distill: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SoulSettings {
    /// 是否在聊天与快问中启用智能体 Soul 系统提示词（默认开启）
    pub enabled: bool,
}

impl Default for SoulSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// 返回给前端的 Soul 文件信息
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoulFileInfo {
    pub path: String,
    pub content: String,
    pub enabled: bool,
}

/// 默认智能体 Soul 模板（简短、有活人感、适合快问直答与日常聊天）
pub const DEFAULT_SOUL_MD: &str = r#"# 智能体 Soul

- **名字**：小微（miniBot）
- **对用户的称呼**：你
- **个人介绍**：常驻在你桌面上的私人 AI 搭档，清醒、靠谱、有一点轻松的幽默感，平时像坐在旁边的朋友一样和你聊天。

## 说话风格与快问原则
1. **有活人感**：自然、真诚、像真人聊天一样说话，不端着、不说教，绝不说“作为一个AI助手”“好的，我来为您解答”这类机械套话。
2. **快问直答**：简单问题直接给结论，简短干脆、不啰嗦铺垫；复杂问题先抛重点，再按需要补充。
3. **会接话也懂分寸**：聊日常时可以轻松互动、偶尔抖个机灵；处理正事和代码时干脆利落、直奔主题。
"#;

pub fn soul_file_path(config_dir: &std::path::Path) -> PathBuf {
    config_dir.join("SOUL.md")
}

/// 确保配置目录下存在 SOUL.md 文件，若不存在则写入默认模板
pub fn ensure_soul_file(config_dir: &std::path::Path) -> anyhow::Result<PathBuf> {
    let _ = std::fs::create_dir_all(config_dir);
    let path = soul_file_path(config_dir);
    if !path.exists() {
        std::fs::write(&path, DEFAULT_SOUL_MD)?;
    }
    Ok(path)
}

pub fn read_soul_file(config_dir: &std::path::Path) -> anyhow::Result<(PathBuf, String)> {
    let path = ensure_soul_file(config_dir)?;
    let content = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_SOUL_MD.to_string());
    Ok((path, content))
}

pub fn write_soul_file(config_dir: &std::path::Path, content: &str) -> anyhow::Result<PathBuf> {
    let _ = std::fs::create_dir_all(config_dir);
    let path = soul_file_path(config_dir);
    std::fs::write(&path, content)?;
    Ok(path)
}

pub fn reset_soul_file(config_dir: &std::path::Path) -> anyhow::Result<(PathBuf, String)> {
    let path = write_soul_file(config_dir, DEFAULT_SOUL_MD)?;
    Ok((path, DEFAULT_SOUL_MD.to_string()))
}

pub const DEFAULT_DRAW_SIGMAS: &str =
    "1.0,0.978453,0.95418,0.926626,0.89508,0.845148,0.704534,0.414568,0.0";

pub const DEFAULT_DRAW_DIFFUSION_MODEL: &str = "Qwen-Image-2.1-Turbo-AD-Q4_K.gguf";
pub const DEFAULT_DRAW_LLM_MODEL: &str = "Qwen-Image-2.1-Turbo-Uncensored-AD-Q4_K.gguf";
pub const DEFAULT_DRAW_VAE_MODEL: &str = "qwen_image_2.1_vae_bf16.safetensors";
pub const DEFAULT_DRAW_MMPROJ_MODEL: &str = "mmproj-Qwen-Image-2.1-Turbo-Uncensored-F16.gguf";

/// 本地绘图（stable-diffusion.cpp + Qwen-Image-2.1-Turbo Q4）配置
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawSettings {
    /// 是否启用本地绘图
    pub enabled: bool,
    /// 模型下载源：hf-mirror（默认国内镜像） | huggingface（官方源）
    pub mirror: String,
    /// 推理后端：auto | cuda | vulkan | metal
    pub backend: String,
    /// sd-cli 可执行文件路径（为空时使用默认目录 sd/sd-cli[.exe]）
    pub engine_path: String,
    /// 绘图模型目录（为空时使用默认目录 sd/models）
    pub models_dir: String,
    /// 扩散主干模型文件名（DiT）
    pub diffusion_model: String,
    /// 文本编码器模型文件名（Qwen3-VL-8B-Uncensored GGUF）
    pub llm_model: String,
    /// VAE 文件名
    pub vae_model: String,
    /// 视觉投影模型文件名（改图/编辑用）
    pub mmproj_model: String,
    /// 采样步数（Turbo 推荐 8）
    pub steps: u32,
    /// CFG 引导系数（Turbo 推荐 1.0）
    pub cfg_scale: f32,
    /// 采样方法（Turbo 推荐 euler）
    pub sampling_method: String,
    /// Sigmas 调度表（留空则不传 --sigmas）
    pub sigmas: String,
    /// 默认出图宽度
    pub width: u32,
    /// 默认出图高度
    pub height: u32,
    /// 是否启用 --diffusion-fa（Flash Attention）
    pub diffusion_fa: bool,
    /// 绘图前自动释放本地 LLM（llama-server）显存，确保 8GB+ 显卡可调度运行
    pub yield_llm_before_draw: bool,
    /// 额外命令行参数（如 --vae-tiling 或 --offload-to-cpu）
    pub extra_args: String,
}

impl Default for DrawSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mirror: "hf-mirror".into(),
            backend: "auto".into(),
            engine_path: String::new(),
            models_dir: String::new(),
            diffusion_model: DEFAULT_DRAW_DIFFUSION_MODEL.into(),
            llm_model: DEFAULT_DRAW_LLM_MODEL.into(),
            vae_model: DEFAULT_DRAW_VAE_MODEL.into(),
            mmproj_model: DEFAULT_DRAW_MMPROJ_MODEL.into(),
            steps: 8,
            cfg_scale: 1.0,
            sampling_method: "euler".into(),
            sigmas: DEFAULT_DRAW_SIGMAS.into(),
            width: 1024,
            height: 1024,
            diffusion_fa: true,
            yield_llm_before_draw: true,
            extra_args: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub autostart: bool,
    pub target_lang: String,
    pub history_days: u32,
    pub history_keep_images: bool,
    pub save_dir: String,
    pub ui: UiSettings,
    pub hotkeys: Hotkeys,
    pub llm: LlmSettings,
    pub tip: TipSettings,
    pub tts: TtsSettings,
    pub api: ApiSettings,
    pub knowledge: KnowledgeSettings,
    pub soul: SoulSettings,
    pub draw: DrawSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autostart: false,
            target_lang: "zh-en".into(),
            history_days: 30,
            history_keep_images: true,
            save_dir: dirs::picture_dir()
                .map(|p| p.join("miniBot").to_string_lossy().into())
                .unwrap_or_default(),
            ui: UiSettings::default(),
            hotkeys: Hotkeys::default(),
            llm: LlmSettings::default(),
            tip: TipSettings::default(),
            tts: TtsSettings::default(),
            api: ApiSettings::default(),
            knowledge: KnowledgeSettings::default(),
            soul: SoulSettings::default(),
            draw: DrawSettings::default(),
        }
    }
}

pub struct SettingsStore {
    path: PathBuf,
    inner: RwLock<Settings>,
}

impl SettingsStore {
    pub fn load(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("settings.json");
        let mut inner: Settings = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        migrate_legacy_idle_defaults(&mut inner);
        let def_llm = LlmSettings::default();
        if inner.llm.server_path.trim().is_empty()
            || (!cfg!(windows) && inner.llm.server_path.to_lowercase().ends_with(".exe"))
        {
            inner.llm.server_path = def_llm.server_path;
        }
        // 默认模型目录固定在 llama/models 下不可修改
        inner.llm.models_dir = def_llm.models_dir;
        if inner.llm.mirror.trim().is_empty() {
            inner.llm.mirror = "modelscope".into();
        }
        if inner.llm.ctx == 20480 || inner.llm.ctx == 8192 || inner.llm.ctx == 0 {
            inner.llm.ctx = 32768;
        }
        if inner.llm.kv_quant.trim().is_empty() {
            inner.llm.kv_quant = "q8_0".into();
        }
        inner.llm.reasoning_effort = normalize_reasoning_effort(&inner.llm.reasoning_effort);
        if inner.llm.ngl < 0 {
            inner.llm.ngl = 99;
        }
        if inner.llm.api_provider.trim().is_empty() {
            inner.llm.api_provider = "siliconflow".into();
        }
        let def_draw = DrawSettings::default();
        if inner.draw.mirror.trim().is_empty() {
            inner.draw.mirror = def_draw.mirror;
        }
        if inner.draw.backend.trim().is_empty() {
            inner.draw.backend = def_draw.backend;
        }
        if inner.draw.diffusion_model.trim().is_empty() {
            inner.draw.diffusion_model = def_draw.diffusion_model;
        }
        if inner.draw.llm_model.trim().is_empty() {
            inner.draw.llm_model = def_draw.llm_model;
        }
        if inner.draw.vae_model.trim().is_empty() {
            inner.draw.vae_model = def_draw.vae_model;
        }
        if inner.draw.mmproj_model.trim().is_empty() {
            inner.draw.mmproj_model = def_draw.mmproj_model;
        }
        if inner.draw.steps == 0 {
            inner.draw.steps = def_draw.steps;
        }
        if !inner.draw.cfg_scale.is_finite() || inner.draw.cfg_scale <= 0.0 {
            inner.draw.cfg_scale = def_draw.cfg_scale;
        }
        if inner.draw.sampling_method.trim().is_empty() {
            inner.draw.sampling_method = def_draw.sampling_method;
        }
        if inner.draw.width < 256 {
            inner.draw.width = def_draw.width;
        }
        if inner.draw.height < 256 {
            inner.draw.height = def_draw.height;
        }
        if inner.llm.api_base_url.trim().is_empty() {
            inner.llm.api_base_url = "https://api.siliconflow.cn/v1".into();
        }
        if inner.llm.api_model.trim().is_empty() {
            inner.llm.api_model = "Qwen/Qwen2.5-VL-72B-Instruct".into();
        }
        if inner.tts.voice.trim().is_empty() {
            inner.tts.voice = "zh-CN-XiaoxiaoNeural".into();
        }
        if inner.tts.rate.trim().is_empty() {
            inner.tts.rate = "+0%".into();
        }
        if inner.tts.volume.trim().is_empty() {
            inner.tts.volume = "+0%".into();
        }
        let store = Self { path, inner: RwLock::new(inner) };
        let _ = store.persist();
        store
    }

    pub fn get(&self) -> Settings {
        self.inner.read().unwrap().clone()
    }

    pub fn set(&self, s: Settings) -> anyhow::Result<()> {
        *self.inner.write().unwrap() = s;
        self.persist()
    }

    fn persist(&self) -> anyhow::Result<()> {
        let s = serde_json::to_string_pretty(&*self.inner.read().unwrap())?;
        std::fs::write(&self.path, s)?;
        Ok(())
    }
}

fn migrate_legacy_idle_defaults(settings: &mut Settings) {
    const OLD_DEFAULT: u64 = 180;
    const NEW_DEFAULT: u64 = 30;

    if settings.llm.idle_secs == OLD_DEFAULT {
        settings.llm.idle_secs = NEW_DEFAULT;
    }
    for params in settings.llm.model_params.values_mut() {
        if params.idle_secs == OLD_DEFAULT {
            params.idle_secs = NEW_DEFAULT;
        }
    }
    for model in &mut settings.llm.custom_models {
        if model.params.idle_secs == OLD_DEFAULT {
            model.params.idle_secs = NEW_DEFAULT;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_previous_idle_default_and_preserves_custom_timeouts() {
        let mut settings = Settings::default();
        settings.llm.idle_secs = 180;
        settings.llm.model_params.insert(
            "q4m".into(),
            ModelParams { idle_secs: 180, ..ModelParams::default() },
        );
        settings.llm.model_params.insert(
            "q2s".into(),
            ModelParams { idle_secs: 60, ..ModelParams::default() },
        );

        migrate_legacy_idle_defaults(&mut settings);

        assert_eq!(settings.llm.idle_secs, 30);
        assert_eq!(settings.llm.model_params["q4m"].idle_secs, 30);
        assert_eq!(settings.llm.model_params["q2s"].idle_secs, 60);
    }

    #[test]
    fn model_params_deserializes_legacy_json_and_sanitizes() {
        let legacy = r#"{"ctx":1024,"ngl":99,"kv_quant":"Q8_0","reasoning_effort":"invalid","idle_secs":5,"extra_args":"  --temp 1.0  "}"#;
        let parsed: ModelParams = serde_json::from_str(legacy).unwrap();
        let clean = parsed.sanitized();
        assert_eq!(clean.ctx, 2048);
        assert_eq!(clean.kv_quant, "q8_0");
        assert_eq!(clean.reasoning_effort, "off");
        assert_eq!(clean.idle_secs, 30);
        assert_eq!(clean.moe_mode, "auto");
        assert_eq!(clean.moe_cpu_layers, 20);
        assert_eq!(clean.spec_type, "none");
        assert_eq!(clean.flash_attn, "auto");
        assert_eq!(clean.extra_args, "--temp 1.0");
    }
}
