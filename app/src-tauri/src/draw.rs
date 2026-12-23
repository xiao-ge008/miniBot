//! 本地绘图引擎与模型管家（stable-diffusion.cpp + Qwen-Image-2.1-Turbo Q4）：
//! 1. 硬件准入校验：显卡显存 < 8GB 直接标记不支持（Apple Silicon 按统一内存判定）
//! 2. 自动下载适配硬件的 sd-cli 引擎（CUDA / Vulkan / Metal）
//! 3. 支持 HF 镜像（默认 hf-mirror.com，可切换 huggingface.co）下载 Q4 套件
//! 4. 统一文生图 & 改图调度：绘图前按配置释放本地 llama-server 显存，全局互斥防止双开爆显存

use crate::engine::{self, DownloadProgress, HardwareInfo};
use crate::settings::DrawSettings;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// 8GB 显卡准入阈值（容差留到 7.5GB，防止 8GB 卡 NVML 显示 7.9GB / 8188MB 被误判）
pub const MIN_VRAM_GB: f64 = 7.5;

const HF_REPO_DIFFUSION: &str = "AtomicChat/Qwen-Image-2.1-Turbo-GGUF";
const HF_REPO_TEXT_ENCODER: &str = "AtomicChat/Qwen-Image-2.1-Turbo-Uncensored-GGUF";
const HF_REPO_VAE: &str = "Comfy-Org/Qwen-Image-2.1";
const HF_PATH_VAE: &str = "vae/qwen_image_2.1_vae_bf16.safetensors";

const SD_RELEASE_API: &str =
    "https://api.github.com/repos/leejet/stable-diffusion.cpp/releases/latest";

static CANCEL_SLOT: OnceLock<Mutex<Option<Arc<AtomicBool>>>> = OnceLock::new();
static DRAW_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static DRAW_BUSY: AtomicBool = AtomicBool::new(false);
static CANCEL_DRAW: AtomicBool = AtomicBool::new(false);
static ACTIVE_SD_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn cancel_slot() -> &'static Mutex<Option<Arc<AtomicBool>>> {
    CANCEL_SLOT.get_or_init(|| Mutex::new(None))
}

fn draw_lock() -> &'static tokio::sync::Mutex<()> {
    DRAW_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

#[derive(Debug, Clone, Serialize)]
pub struct DrawModelItem {
    /// "diffusion" | "llm" | "vae" | "mmproj"
    pub id: String,
    pub label: String,
    pub role: String,
    pub filename: String,
    pub path: String,
    pub exists: bool,
    pub size_mb: f64,
    pub required: bool,
    pub repo: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DrawOverview {
    pub supported: bool,
    pub unsupported_reason: String,
    pub hardware: HardwareInfo,
    pub active_backend: String,
    pub engine_ready: bool,
    pub engine_path: String,
    pub engine_dir: String,
    pub models_dir: String,
    pub models: Vec<DrawModelItem>,
    pub all_required_models_ready: bool,
    pub busy: bool,
    pub mirror: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DrawRequest {
    pub prompt: String,
    #[serde(default)]
    pub negative_prompt: String,
    /// 可选：传入源图片路径或 data URL，有值时使用同一模型走改图模式
    #[serde(default)]
    pub input_image: String,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub steps: Option<u32>,
    #[serde(default)]
    pub cfg_scale: Option<f32>,
    #[serde(default)]
    pub sampling_method: Option<String>,
    #[serde(default)]
    pub sigmas: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    pub strength: Option<f32>,
    #[serde(default)]
    pub seed: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DrawResult {
    pub path: String,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub mode: String,
    pub elapsed_ms: u64,
    pub command_preview: String,
}

fn sd_exe_name() -> &'static str {
    if cfg!(windows) { "sd-cli.exe" } else { "sd-cli" }
}

/// 默认绘图根目录：优先使用程序旁边的 sd/（与 llama/ 同构），不可写则回退到 AppData
pub fn default_sd_dir(app: &AppHandle) -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            // 开发模式下 exe 在 target/debug，优先指向工作区根的 sd/
            let candidate = parent.join("sd");
            if candidate.exists() {
                return candidate;
            }
            if let Some(grand) = parent.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
                if grand.join("llama").exists() {
                    return grand.join("sd");
                }
            }
            if std::fs::create_dir_all(&candidate).is_ok() {
                let probe = candidate.join(".write_probe");
                if std::fs::write(&probe, b"ok").is_ok() {
                    let _ = std::fs::remove_file(&probe);
                    return candidate;
                }
            }
        }
    }
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("miniBot"))
        .join("sd")
}

pub fn resolve_engine_path(app: &AppHandle, s: &DrawSettings) -> PathBuf {
    let custom = s.engine_path.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    default_sd_dir(app).join(sd_exe_name())
}

pub fn resolve_models_dir(app: &AppHandle, s: &DrawSettings) -> PathBuf {
    let custom = s.models_dir.trim();
    if !custom.is_empty() {
        return PathBuf::from(custom);
    }
    default_sd_dir(app).join("models")
}

pub fn check_hardware_support(hw: &HardwareInfo) -> (bool, String) {
    if hw.gpu_vendor == "apple" {
        if hw.ram_gb >= MIN_VRAM_GB {
            return (true, String::new());
        }
        return (
            false,
            format!(
                "当前 Apple Silicon 统一内存不足 8GB（检测到 {:.1} GB），不支持本地 Qwen-Image-2.1-Turbo 绘图。",
                hw.ram_gb
            ),
        );
    }
    if hw.gpu_vendor == "cpu" || hw.vram_gb < MIN_VRAM_GB {
        let detail = if hw.gpu_vendor == "cpu" {
            "未检测到独立显卡".to_string()
        } else {
            format!("{} 显存为 {:.1} GB", hw.gpu_name, hw.vram_gb)
        };
        return (
            false,
            format!(
                "当前设备不支持本地绘图（{detail}，需要 ≥ 8GB 显存）。"
            ),
        );
    }
    (true, String::new())
}

fn resolve_backend(hw: &HardwareInfo, hint: &str) -> String {
    let h = hint.trim().to_lowercase();
    if !h.is_empty() && h != "auto" {
        return h;
    }
    match hw.gpu_vendor.as_str() {
        "nvidia" => "cuda".into(),
        "apple" => "metal".into(),
        "amd" | "intel" => "vulkan".into(),
        _ => "vulkan".into(),
    }
}

fn model_item(
    dir: &Path,
    id: &str,
    label: &str,
    role: &str,
    filename: &str,
    required: bool,
    repo: &str,
) -> DrawModelItem {
    let path = dir.join(filename);
    let meta = std::fs::metadata(&path).ok();
    let exists = meta.as_ref().map(|m| m.is_file() && m.len() > 1024).unwrap_or(false);
    let size_mb = meta
        .filter(|_| exists)
        .map(|m| ((m.len() as f64 / 1024.0 / 1024.0) * 10.0).round() / 10.0)
        .unwrap_or(0.0);
    DrawModelItem {
        id: id.into(),
        label: label.into(),
        role: role.into(),
        filename: filename.into(),
        path: path.to_string_lossy().into_owned(),
        exists,
        size_mb,
        required,
        repo: repo.into(),
    }
}

pub fn overview(app: &AppHandle) -> DrawOverview {
    let st = app.state::<crate::AppState>();
    let s = st.settings.get().draw;
    let hw = engine::detect_hardware();
    let (supported, unsupported_reason) = check_hardware_support(&hw);
    let active_backend = resolve_backend(&hw, &s.backend);
    let engine_path = resolve_engine_path(app, &s);
    let engine_dir = engine_path
        .parent()
        .map(PathBuf::from)
        .unwrap_or_else(|| default_sd_dir(app));
    let models_dir = resolve_models_dir(app, &s);
    let engine_ready = engine_path.is_file();

    let models = vec![
        model_item(
            &models_dir,
            "diffusion",
            "扩散主干 (DiT Q4)",
            "Qwen-Image-2.1-Turbo 去噪出图主模型",
            &s.diffusion_model,
            true,
            HF_REPO_DIFFUSION,
        ),
        model_item(
            &models_dir,
            "llm",
            "文本编码器 (Q4)",
            "Qwen3-VL-8B-Uncensored 提示词理解（可与 LLM 共享）",
            &s.llm_model,
            true,
            HF_REPO_TEXT_ENCODER,
        ),
        model_item(
            &models_dir,
            "vae",
            "VAE 解码器",
            "qwen_image_2.1_vae_bf16 图像编解码（支持 RGBA 透明通道）",
            &s.vae_model,
            true,
            HF_REPO_VAE,
        ),
        model_item(
            &models_dir,
            "mmproj",
            "视觉投影层 (可选/改图)",
            "用于图生图/指令修改图片时的参考图理解",
            &s.mmproj_model,
            false,
            HF_REPO_TEXT_ENCODER,
        ),
    ];
    let all_required_models_ready = models.iter().filter(|m| m.required).all(|m| m.exists);

    DrawOverview {
        supported,
        unsupported_reason,
        hardware: hw,
        active_backend,
        engine_ready,
        engine_path: engine_path.to_string_lossy().into_owned(),
        engine_dir: engine_dir.to_string_lossy().into_owned(),
        models_dir: models_dir.to_string_lossy().into_owned(),
        models,
        all_required_models_ready,
        busy: DRAW_BUSY.load(Ordering::SeqCst),
        mirror: s.mirror,
    }
}

pub fn cancel_download() {
    if let Some(flag) = cancel_slot().lock().unwrap().as_ref() {
        flag.store(true, Ordering::SeqCst);
    }
}

/// 立即取消当前正在执行的绘图/改图进程（防止卡死或重复触发挤爆显存）
pub fn cancel_generate() {
    CANCEL_DRAW.store(true, Ordering::SeqCst);
    let pid = ACTIVE_SD_PID.swap(0, Ordering::SeqCst);
    if pid > 0 {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("taskkill")
                .args(["/F", "/T", "/PID", &pid.to_string()])
                .creation_flags(0x0800_0000)
                .status();
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("kill")
                .args(["-9", &pid.to_string()])
                .status();
        }
    }
}

fn hf_host(mirror: &str) -> &'static str {
    if mirror.trim().eq_ignore_ascii_case("huggingface") {
        "https://huggingface.co"
    } else {
        "https://hf-mirror.com"
    }
}

fn extract_sd_archive(archive_path: &Path, dest_dir: &Path) -> anyhow::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let tar_ok = std::process::Command::new("tar.exe")
            .args([
                "-xf",
                &archive_path.to_string_lossy(),
                "-C",
                &dest_dir.to_string_lossy(),
            ])
            .creation_flags(0x0800_0000)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        if !tar_ok {
            let ps_cmd = format!(
                "$ProgressPreference = 'SilentlyContinue'; Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                archive_path.to_string_lossy().replace('\'', "''"),
                dest_dir.to_string_lossy().replace('\'', "''")
            );
            let status = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_cmd])
                .creation_flags(0x0800_0000)
                .status()?;
            if !status.success() {
                anyhow::bail!("解压绘图引擎压缩包失败");
            }
        }
    }
    #[cfg(not(windows))]
    {
        let status = if archive_path.to_string_lossy().ends_with(".zip") {
            std::process::Command::new("unzip")
                .args([
                    "-o",
                    &archive_path.to_string_lossy(),
                    "-d",
                    &dest_dir.to_string_lossy(),
                ])
                .status()?
        } else {
            std::process::Command::new("tar")
                .args([
                    "-xf",
                    &archive_path.to_string_lossy(),
                    "-C",
                    &dest_dir.to_string_lossy(),
                ])
                .status()?
        };
        if !status.success() {
            anyhow::bail!("解压绘图引擎压缩包失败");
        }
    }

    // 若解压出来包含子目录，尝试把 sd-cli[.exe] 及动态库扁平化到 dest_dir
    let exe_name = sd_exe_name();
    if !dest_dir.join(exe_name).is_file() {
        if let Some(found) = find_file_recursive(dest_dir, exe_name, 3) {
            if let Some(parent) = found.parent() {
                if parent != dest_dir {
                    for entry in std::fs::read_dir(parent)?.flatten() {
                        let dst = dest_dir.join(entry.file_name());
                        let _ = std::fs::rename(entry.path(), dst);
                    }
                }
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = dest_dir.join(exe_name);
        if p.is_file() {
            if let Ok(meta) = std::fs::metadata(&p) {
                let mut perm = meta.permissions();
                perm.set_mode(0o755);
                let _ = std::fs::set_permissions(&p, perm);
            }
        }
    }
    Ok(())
}

fn find_file_recursive(dir: &Path, target: &str, max_depth: usize) -> Option<PathBuf> {
    if max_depth == 0 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        if p.is_file() && p.file_name().and_then(|n| n.to_str()) == Some(target) {
            return Some(p);
        }
        if p.is_dir() {
            if let Some(found) = find_file_recursive(&p, target, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

async fn resolve_sd_release_urls(
    backend: &str,
) -> anyhow::Result<(String, String, Option<(String, String)>)> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("miniBot/1.0")
        .build()?;
    let json: serde_json::Value = client
        .get(SD_RELEASE_API)
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("查询 stable-diffusion.cpp 最新版本失败：{e}"))?
        .error_for_status()?
        .json()
        .await?;

    let assets = json["assets"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("GitHub Release 响应缺少 assets 字段"))?;

    let mut main_asset: Option<(String, String)> = None;
    let mut cudart_asset: Option<(String, String)> = None;

    for a in assets {
        let name = a["name"].as_str().unwrap_or_default();
        let url = a["browser_download_url"].as_str().unwrap_or_default();
        if name.is_empty() || url.is_empty() || !name.ends_with(".zip") {
            continue;
        }
        let lower = name.to_lowercase();
        if cfg!(windows) {
            if backend == "cuda" {
                if lower.contains("bin-win-cuda12") && lower.contains("x64") {
                    main_asset = Some((name.to_string(), url.to_string()));
                } else if lower.contains("cudart") && lower.contains("win") && lower.contains("cu12") {
                    cudart_asset = Some((name.to_string(), url.to_string()));
                }
            } else if lower.contains("bin-win-vulkan") && lower.contains("x64") {
                main_asset = Some((name.to_string(), url.to_string()));
            }
        } else if cfg!(target_os = "macos") {
            if lower.contains("darwin") && lower.contains("arm64") {
                main_asset = Some((name.to_string(), url.to_string()));
            }
        } else if lower.contains("linux") && lower.contains("x64") {
            if backend == "vulkan" && lower.contains("vulkan") {
                main_asset = Some((name.to_string(), url.to_string()));
            } else if backend != "vulkan" && !lower.contains("vulkan") {
                main_asset = Some((name.to_string(), url.to_string()));
            }
        }
    }

    let (name, url) = main_asset.ok_or_else(|| {
        anyhow::anyhow!("未在 latest release 中找到适配当前平台 ({backend}) 的 stable-diffusion.cpp 包")
    })?;
    Ok((name, url, cudart_asset))
}

pub async fn download_engine(
    app: &AppHandle,
    backend_hint: String,
    on_prog: Channel<DownloadProgress>,
) -> anyhow::Result<DrawOverview> {
    let hw = engine::detect_hardware();
    let (supported, reason) = check_hardware_support(&hw);
    if !supported {
        anyhow::bail!("{reason}");
    }
    let st = app.state::<crate::AppState>();
    let mut s = st.settings.get();
    let backend = resolve_backend(&hw, &backend_hint);
    let engine_dir = default_sd_dir(app);
    std::fs::create_dir_all(&engine_dir)?;

    let cancel = Arc::new(AtomicBool::new(false));
    *cancel_slot().lock().unwrap() = Some(cancel.clone());
    DRAW_BUSY.store(true, Ordering::SeqCst);
    let _guard = scopeguard_reset(&DRAW_BUSY);

    let _ = on_prog.send(DownloadProgress {
        target: "draw_engine".into(),
        stage: "downloading".into(),
        file: "查询 stable-diffusion.cpp 版本…".into(),
        downloaded_mb: 0.0,
        total_mb: 0.0,
        percent: 2,
        message: format!("正在查询适配 {backend} 的最新绘图引擎…"),
    });

    let (asset_name, url, cudart_opt) = resolve_sd_release_urls(&backend).await?;
    let archive_path = engine_dir.join("sd_engine_update.zip");
    engine::download_github_with_proxy(
        &url,
        &archive_path,
        "draw_engine",
        &asset_name,
        &cancel,
        &on_prog,
    )
    .await?;

    let _ = on_prog.send(DownloadProgress {
        target: "draw_engine".into(),
        stage: "extracting".into(),
        file: asset_name.clone(),
        downloaded_mb: 0.0,
        total_mb: 0.0,
        percent: 85,
        message: "正在解压绘图引擎…".into(),
    });
    extract_sd_archive(&archive_path, &engine_dir)?;
    let _ = std::fs::remove_file(&archive_path);

    // Windows CUDA 下若缺失 cudart/cublas 动态库，顺带补齐
    #[cfg(windows)]
    if backend == "cuda" {
        if let Some((rt_name, rt_url)) = cudart_opt {
            if !engine_dir.join("cublas64_12.dll").is_file() {
                let rt_zip = engine_dir.join("sd_cudart_update.zip");
                if engine::download_github_with_proxy(
                    &rt_url,
                    &rt_zip,
                    "draw_engine",
                    &rt_name,
                    &cancel,
                    &on_prog,
                )
                .await
                .is_ok()
                {
                    let _ = extract_sd_archive(&rt_zip, &engine_dir);
                    let _ = std::fs::remove_file(&rt_zip);
                }
            }
        }
    }
    let _ = cudart_opt;

    let exe_path = engine_dir.join(sd_exe_name());
    if !exe_path.is_file() {
        anyhow::bail!("解压完成但未找到 {}，请检查压缩包结构", sd_exe_name());
    }
    s.draw.engine_path = exe_path.to_string_lossy().into_owned();
    st.settings.set(s)?;

    let _ = on_prog.send(DownloadProgress {
        target: "draw_engine".into(),
        stage: "done".into(),
        file: asset_name,
        downloaded_mb: 0.0,
        total_mb: 0.0,
        percent: 100,
        message: "绘图引擎安装完成！".into(),
    });

    Ok(overview(app))
}

pub async fn download_models(
    app: &AppHandle,
    part: String,
    mirror_override: Option<String>,
    on_prog: Channel<DownloadProgress>,
) -> anyhow::Result<DrawOverview> {
    let hw = engine::detect_hardware();
    let (supported, reason) = check_hardware_support(&hw);
    if !supported {
        anyhow::bail!("{reason}");
    }

    let st = app.state::<crate::AppState>();
    let mut s = st.settings.get();
    let mirror = mirror_override
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| s.draw.mirror.clone());
    s.draw.mirror = mirror.clone();
    let _ = st.settings.set(s.clone());

    let host = hf_host(&mirror);
    let models_dir = resolve_models_dir(app, &s.draw);
    std::fs::create_dir_all(&models_dir)?;

    let tasks: Vec<(&str, String, String)> = match part.trim().to_lowercase().as_str() {
        "diffusion" => vec![(
            "diffusion",
            s.draw.diffusion_model.clone(),
            format!("{host}/{HF_REPO_DIFFUSION}/resolve/main/{}", s.draw.diffusion_model),
        )],
        "llm" => vec![(
            "llm",
            s.draw.llm_model.clone(),
            format!("{host}/{HF_REPO_TEXT_ENCODER}/resolve/main/{}", s.draw.llm_model),
        )],
        "vae" => vec![(
            "vae",
            s.draw.vae_model.clone(),
            format!("{host}/{HF_REPO_VAE}/resolve/main/{HF_PATH_VAE}"),
        )],
        "mmproj" => vec![(
            "mmproj",
            s.draw.mmproj_model.clone(),
            format!("{host}/{HF_REPO_TEXT_ENCODER}/resolve/main/{}", s.draw.mmproj_model),
        )],
        _ => vec![
            (
                "diffusion",
                s.draw.diffusion_model.clone(),
                format!("{host}/{HF_REPO_DIFFUSION}/resolve/main/{}", s.draw.diffusion_model),
            ),
            (
                "llm",
                s.draw.llm_model.clone(),
                format!("{host}/{HF_REPO_TEXT_ENCODER}/resolve/main/{}", s.draw.llm_model),
            ),
            (
                "vae",
                s.draw.vae_model.clone(),
                format!("{host}/{HF_REPO_VAE}/resolve/main/{HF_PATH_VAE}"),
            ),
        ],
    };

    let cancel = Arc::new(AtomicBool::new(false));
    *cancel_slot().lock().unwrap() = Some(cancel.clone());
    DRAW_BUSY.store(true, Ordering::SeqCst);
    let _guard = scopeguard_reset(&DRAW_BUSY);

    let total_tasks = tasks.len();
    for (idx, (id, filename, url)) in tasks.into_iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            anyhow::bail!("已取消下载");
        }
        let dest = models_dir.join(&filename);
        if dest.is_file() && std::fs::metadata(&dest).map(|m| m.len() > 1024 * 1024).unwrap_or(false)
        {
            let _ = on_prog.send(DownloadProgress {
                target: format!("draw_model_{id}"),
                stage: "done".into(),
                file: filename,
                downloaded_mb: 0.0,
                total_mb: 0.0,
                percent: 100,
                message: format!("已存在，跳过 ({}/{total_tasks})", idx + 1),
            });
            continue;
        }
        let _ = on_prog.send(DownloadProgress {
            target: format!("draw_model_{id}"),
            stage: "downloading".into(),
            file: filename.clone(),
            downloaded_mb: 0.0,
            total_mb: 0.0,
            percent: 0,
            message: format!("正在从 {mirror} 下载 {filename} ({}/{total_tasks})…", idx + 1),
        });
        engine::download_url_to_path_inner(
            &url,
            &dest,
            &format!("draw_model_{id}"),
            &filename,
            &cancel,
            &on_prog,
            false,
        )
        .await?;
    }

    let _ = on_prog.send(DownloadProgress {
        target: "draw_models".into(),
        stage: "done".into(),
        file: "全部模型就绪".into(),
        downloaded_mb: 0.0,
        total_mb: 0.0,
        percent: 100,
        message: "绘图模型下载完成！".into(),
    });

    Ok(overview(app))
}

struct BusyReset(&'static AtomicBool);
impl Drop for BusyReset {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
fn scopeguard_reset(flag: &'static AtomicBool) -> BusyReset {
    BusyReset(flag)
}

fn materialize_input_image(raw: &str) -> anyhow::Result<Option<(PathBuf, bool)>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Some(comma) = trimmed.find(',') {
        if trimmed.starts_with("data:image/") {
            let b64 = &trimmed[comma + 1..];
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64)?;
            let tmp = std::env::temp_dir().join(format!(
                "minibot_draw_in_{}.png",
                chrono::Utc::now().timestamp_millis()
            ));
            std::fs::write(&tmp, bytes)?;
            return Ok(Some((tmp, true)));
        }
    }
    let p = PathBuf::from(trimmed);
    if !p.is_file() {
        anyhow::bail!("找不到参考图片：{}", p.display());
    }
    Ok(Some((p, false)))
}

/// 统一生成与改图入口（自动与本地 LLM 进行显存调度互斥）
pub async fn generate_image(app: &AppHandle, req: DrawRequest) -> anyhow::Result<DrawResult> {
    let prompt = req.prompt.trim().to_string();
    if prompt.is_empty() {
        anyhow::bail!("请输入绘图提示词");
    }
    let hw = engine::detect_hardware();
    let (supported, reason) = check_hardware_support(&hw);
    if !supported {
        anyhow::bail!("{reason}");
    }

    let _lock = draw_lock().lock().await;
    CANCEL_DRAW.store(false, Ordering::SeqCst);
    DRAW_BUSY.store(true, Ordering::SeqCst);
    let _busy = scopeguard_reset(&DRAW_BUSY);

    let st = app.state::<crate::AppState>();
    let settings = st.settings.get();
    let ds = &settings.draw;

    let engine_path = resolve_engine_path(app, ds);
    if !engine_path.is_file() {
        anyhow::bail!("尚未安装绘图引擎（{}），请先在「设置 -> 绘图」中下载。", engine_path.display());
    }
    let models_dir = resolve_models_dir(app, ds);
    let diff_path = models_dir.join(&ds.diffusion_model);
    let llm_path = models_dir.join(&ds.llm_model);
    let vae_path = models_dir.join(&ds.vae_model);
    let mmproj_path = models_dir.join(&ds.mmproj_model);

    if !diff_path.is_file() || !llm_path.is_file() || !vae_path.is_file() {
        anyhow::bail!("绘图模型尚未下载完整，请先在「设置 -> 绘图」中下载全部必需模型。");
    }

    // 显存调度：开启“绘图前释放 LLM”或当前可用显存不足时，先释放 llama-server
    let snap = crate::gpu::snapshot();
    let low_free = snap.available && snap.free_mb < 10240;
    if ds.yield_llm_before_draw || low_free {
        st.llm
            .release(app, crate::llm::Status::Yielded, "让道给本地绘图引擎")
            .await;
    }

    let width = req.width.unwrap_or(ds.width).clamp(256, 2048);
    let height = req.height.unwrap_or(ds.height).clamp(256, 2048);
    let steps = req.steps.unwrap_or(ds.steps).clamp(1, 100);
    let cfg_scale = req.cfg_scale.unwrap_or(ds.cfg_scale);
    let sampling_method = req
        .sampling_method
        .as_deref()
        .filter(|m| !m.trim().is_empty())
        .unwrap_or(&ds.sampling_method)
        .trim()
        .to_string();
    let sigmas = req
        .sigmas
        .as_deref()
        .unwrap_or(&ds.sigmas)
        .trim()
        .to_string();

    let out_dir = if !settings.save_dir.trim().is_empty() {
        PathBuf::from(&settings.save_dir).join("draw")
    } else {
        std::env::temp_dir().join("miniBot_draw")
    };
    std::fs::create_dir_all(&out_dir)?;
    let out_path = out_dir.join(format!("draw_{}.png", chrono::Local::now().format("%Y%m%d_%H%M%S_%3f")));

    let input_opt = materialize_input_image(&req.input_image)?;
    let is_edit = input_opt.is_some();

    let mut args: Vec<String> = vec![
        "--diffusion-model".into(),
        diff_path.to_string_lossy().into_owned(),
        "--llm".into(),
        llm_path.to_string_lossy().into_owned(),
        "--vae".into(),
        vae_path.to_string_lossy().into_owned(),
        "-p".into(),
        prompt,
        "--steps".into(),
        steps.to_string(),
        "--cfg-scale".into(),
        format!("{cfg_scale}"),
        "--sampling-method".into(),
        sampling_method,
        "-W".into(),
        width.to_string(),
        "-H".into(),
        height.to_string(),
    ];

    if !sigmas.is_empty() {
        args.push("--sigmas".into());
        args.push(sigmas);
    }
    if ds.diffusion_fa {
        args.push("--diffusion-fa".into());
    }
    if !req.negative_prompt.trim().is_empty() {
        args.push("-n".into());
        args.push(req.negative_prompt.trim().to_string());
    }
    if let Some((ref in_path, _)) = input_opt {
        if !mmproj_path.is_file() {
            anyhow::bail!(
                "修改图片需要视觉投影模型（{}），请先在「设置 -> 绘图」中下载改图视觉投影 (mmproj)。",
                mmproj_path.display()
            );
        }
        // Qwen-Image-2.1 指令改图必须使用 -r (reference image) + --llm_vision，
        // 不能使用传统 SD 的 --init-img / --strength，否则不会走参考图编辑分支且会截断 Turbo 8 步 sigmas
        args.push("-r".into());
        args.push(in_path.to_string_lossy().into_owned());
        args.push("--llm_vision".into());
        args.push(mmproj_path.to_string_lossy().into_owned());
    }
    if let Some(seed) = req.seed {
        args.push("-s".into());
        args.push(seed.to_string());
    }
    if !ds.extra_args.trim().is_empty() {
        for tok in ds.extra_args.split_whitespace() {
            args.push(tok.to_string());
        }
    }
    args.push("-o".into());
    args.push(out_path.to_string_lossy().into_owned());

    let command_preview = format!("{} {}", sd_exe_name(), args.join(" "));
    let started = Instant::now();

    let mut cmd = tokio::process::Command::new(&engine_path);
    cmd.args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if let Some(dir) = engine_path.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }

    let child = cmd.spawn().map_err(|e| {
        anyhow::anyhow!("启动绘图引擎失败：{e}")
    })?;
    if let Some(pid) = child.id() {
        ACTIVE_SD_PID.store(pid, Ordering::SeqCst);
    }

    let wait_res = tokio::time::timeout(Duration::from_secs(300), child.wait_with_output()).await;
    ACTIVE_SD_PID.store(0, Ordering::SeqCst);

    if let Some((tmp_path, true)) = input_opt {
        let _ = std::fs::remove_file(tmp_path);
    }

    if CANCEL_DRAW.swap(false, Ordering::SeqCst) {
        anyhow::bail!("已取消绘图任务");
    }

    let output = match wait_res {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => anyhow::bail!("等待绘图引擎退出失败：{e}"),
        Err(_) => {
            cancel_generate();
            anyhow::bail!("绘图任务超时（超过 5 分钟），已自动终止以保护显存");
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let tail = if !stderr.trim().is_empty() {
            stderr.trim().chars().rev().take(600).collect::<String>().chars().rev().collect::<String>()
        } else {
            stdout.trim().chars().rev().take(600).collect::<String>().chars().rev().collect::<String>()
        };
        anyhow::bail!("绘图失败（退出码 {:?}）：{tail}", output.status.code());
    }

    if !out_path.is_file() {
        anyhow::bail!("绘图进程已结束，但未生成输出图片：{}", out_path.display());
    }
    let bytes = std::fs::read(&out_path)?;
    let data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    );

    Ok(DrawResult {
        path: out_path.to_string_lossy().into_owned(),
        data_url,
        width,
        height,
        steps,
        mode: if is_edit { "edit".into() } else { "generate".into() },
        elapsed_ms: started.elapsed().as_millis() as u64,
        command_preview,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct DrawMigrateResult {
    pub overview: DrawOverview,
    pub moved_count: usize,
    pub skipped_count: usize,
    pub total_mb: f64,
    pub removed_source: bool,
}

fn collect_draw_model_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return vec![];
    };
    let mut files = vec![];
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        if matches!(ext.as_str(), "gguf" | "safetensors") {
            files.push(p);
        }
    }
    files
}

fn copy_file_with_progress(
    src: &Path,
    dst: &Path,
    file_label: &str,
    copied_before: u64,
    total_bytes: u64,
    cancel: &AtomicBool,
    on_prog: &Channel<DownloadProgress>,
) -> anyhow::Result<u64> {
    use std::io::{Read, Write};
    let tmp = dst.with_extension(format!(
        "{}.part",
        dst.extension().and_then(|e| e.to_str()).unwrap_or("bin")
    ));
    let mut reader = std::fs::File::open(src)?;
    let mut writer = std::fs::File::create(&tmp)?;
    let mut buf = vec![0u8; 4 * 1024 * 1024]; // 4MB 缓冲，跨盘拷贝 10GB 更快
    let mut copied_this = 0u64;
    let mut last_emit = Instant::now();
    let total_mb = total_bytes as f64 / 1024.0 / 1024.0;

    loop {
        if cancel.load(Ordering::SeqCst) {
            drop(writer);
            let _ = std::fs::remove_file(&tmp);
            anyhow::bail!("已取消迁移");
        }
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        copied_this += n as u64;
        if last_emit.elapsed() >= Duration::from_millis(120) {
            let done_bytes = copied_before + copied_this;
            let pct = if total_bytes > 0 {
                ((done_bytes as f64 / total_bytes as f64) * 100.0).min(99.0) as u32
            } else {
                50
            };
            let _ = on_prog.send(DownloadProgress {
                target: "draw_migrate".into(),
                stage: "downloading".into(),
                file: file_label.to_string(),
                downloaded_mb: done_bytes as f64 / 1024.0 / 1024.0,
                total_mb,
                percent: pct,
                message: format!("正在迁移模型：{file_label}"),
            });
            last_emit = Instant::now();
        }
    }
    writer.flush()?;
    drop(writer);

    let src_len = std::fs::metadata(src)?.len();
    let tmp_len = std::fs::metadata(&tmp)?.len();
    if src_len != tmp_len {
        let _ = std::fs::remove_file(&tmp);
        anyhow::bail!("校验失败：{} 拷贝后大小不一致（源 {src_len} / 目标 {tmp_len}）", file_label);
    }
    if dst.exists() {
        let _ = std::fs::remove_file(dst);
    }
    std::fs::rename(&tmp, dst)?;
    Ok(copied_this)
}

/// 更换绘图模型目录，并可选将现有模型迁移（拷贝并校验）到新目录，避免占用默认 C 盘空间
pub async fn migrate_models_dir(
    app: &AppHandle,
    new_dir_str: String,
    remove_source: bool,
    on_prog: Channel<DownloadProgress>,
) -> anyhow::Result<DrawMigrateResult> {
    let trimmed = new_dir_str.trim();
    if trimmed.is_empty() {
        anyhow::bail!("目标目录不能为空");
    }
    let _lock = draw_lock().lock().await;
    let st = app.state::<crate::AppState>();
    let mut s = st.settings.get();
    let old_dir = resolve_models_dir(app, &s.draw);
    let new_dir = PathBuf::from(trimmed);
    std::fs::create_dir_all(&new_dir)?;

    // 规范化比对，防止同目录自我覆盖
    let old_canon = std::fs::canonicalize(&old_dir).unwrap_or_else(|_| old_dir.clone());
    let new_canon = std::fs::canonicalize(&new_dir).unwrap_or_else(|_| new_dir.clone());
    if old_canon == new_canon {
        return Ok(DrawMigrateResult {
            overview: overview(app),
            moved_count: 0,
            skipped_count: 0,
            total_mb: 0.0,
            removed_source: false,
        });
    }

    // 写权限探测
    let probe = new_dir.join(".minibot_write_probe");
    std::fs::write(&probe, b"ok").map_err(|e| anyhow::anyhow!("目标目录不可写：{e}"))?;
    let _ = std::fs::remove_file(&probe);

    let files = collect_draw_model_files(&old_dir);
    let total_bytes: u64 = files
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok().map(|m| m.len()))
        .sum();
    let total_mb = ((total_bytes as f64 / 1024.0 / 1024.0) * 10.0).round() / 10.0;

    let cancel = Arc::new(AtomicBool::new(false));
    *cancel_slot().lock().unwrap() = Some(cancel.clone());
    DRAW_BUSY.store(true, Ordering::SeqCst);
    let _busy = scopeguard_reset(&DRAW_BUSY);

    let app_clone = app.clone();
    let files_clone = files.clone();
    let new_dir_clone = new_dir.clone();
    let on_prog_clone = on_prog.clone();
    let cancel_clone = cancel.clone();

    let (moved_count, skipped_count) = tokio::task::spawn_blocking(move || -> anyhow::Result<(usize, usize)> {
        let mut moved = 0usize;
        let mut skipped = 0usize;
        let mut copied_so_far = 0u64;

        for src in files_clone {
            if cancel_clone.load(Ordering::SeqCst) {
                anyhow::bail!("已取消迁移");
            }
            let Some(name) = src.file_name() else {
                continue;
            };
            let label = name.to_string_lossy().into_owned();
            let dst = new_dir_clone.join(name);
            let src_len = std::fs::metadata(&src)?.len();

            if dst.is_file() && std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0) == src_len {
                if remove_source {
                    let _ = std::fs::remove_file(&src);
                }
                copied_so_far += src_len;
                skipped += 1;
                continue;
            }

            // 同盘且需要移除源文件时，优先尝试原子 rename（秒级完成）
            if remove_source && std::fs::rename(&src, &dst).is_ok() {
                copied_so_far += src_len;
                moved += 1;
                let pct = if total_bytes > 0 {
                    ((copied_so_far as f64 / total_bytes as f64) * 100.0).min(99.0) as u32
                } else {
                    99
                };
                let _ = on_prog_clone.send(DownloadProgress {
                    target: "draw_migrate".into(),
                    stage: "downloading".into(),
                    file: label.clone(),
                    downloaded_mb: copied_so_far as f64 / 1024.0 / 1024.0,
                    total_mb,
                    percent: pct,
                    message: format!("已快速移动：{label}"),
                });
                continue;
            }

            let written = copy_file_with_progress(
                &src,
                &dst,
                &label,
                copied_so_far,
                total_bytes,
                &cancel_clone,
                &on_prog_clone,
            )?;
            if remove_source {
                let _ = std::fs::remove_file(&src);
            }
            copied_so_far += written;
            moved += 1;
        }
        let _ = app_clone;
        Ok((moved, skipped))
    })
    .await??;

    s.draw.models_dir = new_dir.to_string_lossy().into_owned();
    st.settings.set(s)?;

    let _ = on_prog.send(DownloadProgress {
        target: "draw_migrate".into(),
        stage: "done".into(),
        file: new_dir.to_string_lossy().into_owned(),
        downloaded_mb: total_mb,
        total_mb,
        percent: 100,
        message: if moved_count + skipped_count == 0 {
            "已切换模型目录".into()
        } else if remove_source {
            format!("迁移完成（{moved_count} 个已移动，{skipped_count} 个跳过，已释放原目录空间）")
        } else {
            format!("复制完成（{moved_count} 个已复制，{skipped_count} 个跳过）")
        },
    });

    Ok(DrawMigrateResult {
        overview: overview(app),
        moved_count,
        skipped_count,
        total_mb,
        removed_source: remove_source,
    })
}
