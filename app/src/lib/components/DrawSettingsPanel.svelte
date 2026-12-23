<script lang="ts">
  import { onMount } from 'svelte';
  import { ipc } from '$lib/core/ipc';
  import type {
    DownloadProgress,
    DrawOverview,
    DrawResult,
    DrawSettings,
  } from '$lib/core/types';

  const DEFAULT_SIGMAS =
    '1.0,0.978453,0.95418,0.926626,0.89508,0.845148,0.704534,0.414568,0.0';

  const DEFAULT_DRAW: DrawSettings = {
    enabled: false,
    mirror: 'hf-mirror',
    backend: 'auto',
    engine_path: '',
    models_dir: '',
    diffusion_model: 'Qwen-Image-2.1-Turbo-AD-Q4_K.gguf',
    llm_model: 'Qwen-Image-2.1-Turbo-Uncensored-AD-Q4_K.gguf',
    vae_model: 'qwen_image_2.1_vae_bf16.safetensors',
    mmproj_model: 'mmproj-Qwen-Image-2.1-Turbo-Uncensored-F16.gguf',
    steps: 8,
    cfg_scale: 1.0,
    sampling_method: 'euler',
    sigmas: DEFAULT_SIGMAS,
    width: 1024,
    height: 1024,
    diffusion_fa: true,
    yield_llm_before_draw: true,
    extra_args: '',
  };

  interface Props {
    draw?: DrawSettings;
    onSave: () => void | Promise<void>;
    onNotify?: (msg: string) => void;
  }

  let { draw = $bindable<DrawSettings>({ ...DEFAULT_DRAW }), onSave, onNotify }: Props = $props();

  let overview = $state<DrawOverview | null>(null);
  let loading = $state(true);
  let downloading = $state(false);
  let dlProgress = $state<DownloadProgress | null>(null);
  let dlError = $state('');
  let removeSourceOnMigrate = $state(true);

  let testPrompt = $state('a cozy minimalist desk setup at night, warm lamp light, clean illustration');
  let testInputImage = $state('');
  let testInputName = $state('');
  let generating = $state(false);
  let genError = $state('');
  let genResult = $state<DrawResult | null>(null);

  function ensureDefaults() {
    if (!draw) {
      draw = { ...DEFAULT_DRAW };
    }
  }

  async function refreshOverview() {
    loading = true;
    try {
      overview = await ipc.drawOverview();
    } catch (e) {
      dlError = String(e);
    } finally {
      loading = false;
    }
  }

  async function saveChanges() {
    ensureDefaults();
    await onSave();
  }

  async function handleDownloadEngine() {
    if (!overview?.supported || downloading) return;
    downloading = true;
    dlError = '';
    dlProgress = null;
    try {
      overview = await ipc.drawDownloadEngine(draw.backend || 'auto', (p) => {
        dlProgress = p;
      });
      onNotify?.('绘图引擎安装完成');
    } catch (e) {
      dlError = String(e);
    } finally {
      downloading = false;
    }
  }

  async function handleDownloadModels(part: string) {
    if (!overview?.supported || downloading) return;
    downloading = true;
    dlError = '';
    dlProgress = null;
    try {
      overview = await ipc.drawDownloadModels(part, draw.mirror || 'hf-mirror', (p) => {
        dlProgress = p;
      });
      onNotify?.(part === 'all' ? '全部必需绘图模型已就绪' : '模型下载完成');
    } catch (e) {
      dlError = String(e);
    } finally {
      downloading = false;
    }
  }

  async function handleCancelDownload() {
    try {
      await ipc.drawCancelDownload();
      onNotify?.('正在取消…');
    } catch (e) {
      dlError = String(e);
    }
  }

  async function handleChangeModelsDir() {
    if (downloading || generating) return;
    dlError = '';
    try {
      const picked = await ipc.drawPickModelsDir();
      if (!picked) return;
      downloading = true;
      dlProgress = {
        target: 'draw_migrate',
        stage: 'downloading',
        file: picked,
        downloaded_mb: 0,
        total_mb: 0,
        percent: 0,
        message: '正在准备迁移模型目录…',
      };
      const res = await ipc.drawMigrateModelsDir(picked, removeSourceOnMigrate, (p) => {
        dlProgress = p;
      });
      overview = res.overview;
      draw.models_dir = res.overview.models_dir;
      onNotify?.(
        res.moved_count + res.skipped_count === 0
          ? '已切换绘图模型目录'
          : removeSourceOnMigrate
            ? `已迁移 ${res.moved_count} 个模型并释放原目录空间`
            : `已复制 ${res.moved_count} 个模型到新目录`,
      );
    } catch (e) {
      dlError = String(e);
    } finally {
      downloading = false;
    }
  }

  function restoreTurboDefaults() {
    draw.steps = 8;
    draw.cfg_scale = 1.0;
    draw.sampling_method = 'euler';
    draw.sigmas = DEFAULT_SIGMAS;
    draw.width = 1024;
    draw.height = 1024;
    draw.diffusion_fa = true;
    saveChanges();
    onNotify?.('已恢复 Qwen-Image-2.1-Turbo 推荐参数');
  }

  function setSize(w: number, h: number) {
    draw.width = w;
    draw.height = h;
    saveChanges();
  }

  function onPickInputImage(ev: Event) {
    const input = ev.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    testInputName = file.name;
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        testInputImage = reader.result;
      }
    };
    reader.readAsDataURL(file);
  }

  function clearInputImage() {
    testInputImage = '';
    testInputName = '';
  }

  async function handleTestGenerate() {
    if (!overview?.supported || generating) return;
    if (!testPrompt.trim()) {
      genError = '请输入提示词';
      return;
    }
    generating = true;
    genError = '';
    try {
      genResult = await ipc.drawGenerate({
        prompt: testPrompt.trim(),
        input_image: testInputImage || undefined,
        width: draw.width,
        height: draw.height,
        steps: draw.steps,
        cfg_scale: draw.cfg_scale,
        sampling_method: draw.sampling_method,
        sigmas: draw.sigmas,
      });
      onNotify?.(
        `${genResult.mode === 'edit' ? '改图' : '生图'}完成（${(genResult.elapsed_ms / 1000).toFixed(1)}s）`,
      );
    } catch (e) {
      genError = String(e);
    } finally {
      generating = false;
    }
  }

  onMount(() => {
    ensureDefaults();
    refreshOverview();
  });
</script>

<div class="draw-panel">
  <!-- 硬件检测与 8GB 准入 -->
  <section class="group">
    <div class="group-title">硬件检测与引擎状态</div>
    <div class="card">
      {#if loading && !overview}
        <div class="muted">正在检测显卡与显存信息…</div>
      {:else if overview}
        <div class="status-row">
          <div class="status-main">
            <div class="gpu-title">
              <span>{overview.hardware.gpu_name || '未检测到 GPU'}</span>
              {#if overview.supported}
                <span class="badge ok">支持本地绘图</span>
              {:else}
                <span class="badge bad">不支持（需 ≥ 8GB）</span>
              {/if}
            </div>
            <div class="muted">
              {#if overview.hardware.gpu_vendor === 'apple'}
                Apple Silicon 统一内存 {overview.hardware.ram_gb.toFixed(1)} GB · 加速后端：{overview.active_backend.toUpperCase()}
              {:else}
                显存 {overview.hardware.vram_gb.toFixed(1)} GB · 内存 {overview.hardware.ram_gb.toFixed(1)} GB · 加速后端：{overview.active_backend.toUpperCase()}
              {/if}
            </div>
          </div>
          <button type="button" class="btn-ghost" onclick={refreshOverview} disabled={downloading || generating}>
            重新检测
          </button>
        </div>

        {#if !overview.supported}
          <div class="warn-box">
            <strong>不支持：</strong>{overview.unsupported_reason}
          </div>
        {:else}
          <div class="divider"></div>
          <div class="status-row">
            <div class="status-main">
              <div class="row-label">
                推理引擎（stable-diffusion.cpp）
                {#if overview.engine_ready}
                  <span class="badge ok">已安装</span>
                {:else}
                  <span class="badge warn">未安装</span>
                {/if}
              </div>
              <div class="muted path-text">{overview.engine_path}</div>
            </div>
            <div class="btn-group">
              <button
                type="button"
                class="btn-primary"
                onclick={handleDownloadEngine}
                disabled={downloading}
              >
                {overview.engine_ready ? '更新引擎' : '下载引擎'}
              </button>
              <button type="button" class="btn-ghost" onclick={() => ipc.drawOpenDir('engine')}>
                打开目录
              </button>
            </div>
          </div>
        {/if}
      {/if}
    </div>
  </section>

  <!-- 模型下载（支持 HF 镜像） -->
  <section class="group">
    <div class="group-title">Qwen-Image-2.1-Turbo (Q4) 模型套件</div>
    <div class="card">
      <div class="status-row">
        <div class="status-main">
          <div class="row-label">模型下载源</div>
          <div class="muted">文生图与改图共用同一套 Q4 模型；文本编码器使用去拒绝方向的 Qwen3-VL-8B</div>
        </div>
        <select
          class="select-input"
          bind:value={draw.mirror}
          onchange={saveChanges}
          disabled={downloading}
        >
          <option value="hf-mirror">HF 国内镜像 (hf-mirror.com)</option>
          <option value="huggingface">HuggingFace 官方源</option>
        </select>
      </div>

      <div class="divider"></div>

      {#if overview}
        <div class="model-list">
          {#each overview.models as m (m.id)}
            <div class="model-item">
              <div class="model-meta">
                <div class="row-label">
                  {m.label}
                  {#if m.exists}
                    <span class="badge ok">已下载 ({m.size_mb >= 1024 ? (m.size_mb / 1024).toFixed(2) + ' GB' : m.size_mb.toFixed(0) + ' MB'})</span>
                  {:else}
                    <span class="badge muted-b">{m.required ? '必需' : '可选'}</span>
                  {/if}
                </div>
                <div class="muted">{m.role}</div>
                <div class="muted path-text">{m.filename}</div>
              </div>
              <button
                type="button"
                class="btn-ghost"
                onclick={() => handleDownloadModels(m.id)}
                disabled={!overview.supported || downloading}
              >
                {m.exists ? '已就绪' : '下载'}
              </button>
            </div>
          {/each}
        </div>

        <div class="actions-bar">
          <button
            type="button"
            class="btn-primary"
            onclick={() => handleDownloadModels('all')}
            disabled={!overview.supported || downloading}
          >
            {overview.all_required_models_ready ? '检查并补齐必需模型' : '一键下载必需 3 件套'}
          </button>
          <button
            type="button"
            class="btn-ghost"
            onclick={() => handleDownloadModels('mmproj')}
            disabled={!overview.supported || downloading}
          >
            下载改图视觉投影 (mmproj)
          </button>
          <button type="button" class="btn-ghost" onclick={() => ipc.drawOpenDir('models')}>
            打开模型目录
          </button>
          <button
            type="button"
            class="btn-ghost"
            onclick={handleChangeModelsDir}
            disabled={downloading || generating}
          >
            更换目录
          </button>
          {#if downloading}
            <button type="button" class="btn-danger" onclick={handleCancelDownload}>取消</button>
          {/if}
        </div>
        <div class="dir-meta-row">
          <span class="muted path-text">当前模型目录：{overview.models_dir}</span>
          <label class="muted inline-check">
            <input type="checkbox" bind:checked={removeSourceOnMigrate} disabled={downloading} />
            <span>迁移后删除原目录文件（释放 C 盘空间）</span>
          </label>
        </div>
      {/if}

      {#if dlProgress}
        <div class="progress-wrap">
          <div class="progress-head">
            <span>{dlProgress.message || dlProgress.file}</span>
            <span>{dlProgress.percent}%</span>
          </div>
          <div class="progress-track">
            <div class="progress-fill" style="width: {Math.min(100, Math.max(0, dlProgress.percent))}%"></div>
          </div>
          {#if dlProgress.total_mb > 0}
            <div class="muted">
              {dlProgress.downloaded_mb.toFixed(1)} MB / {dlProgress.total_mb.toFixed(1)} MB
            </div>
          {/if}
        </div>
      {/if}

      {#if dlError}
        <div class="error-box">{dlError}</div>
      {/if}
    </div>
  </section>

  <!-- 步数与参数配置 -->
  <section class="group">
    <div class="group-title">调度与采样参数</div>
    <div class="card">
      <div class="switch-row">
        <div>
          <div class="row-label">启用本地绘图</div>
          <div class="muted">开启后可通过 OpenAI 网关 /v1/images/generations 与内置工具调度出图</div>
        </div>
        <input type="checkbox" bind:checked={draw.enabled} onchange={saveChanges} />
      </div>

      <div class="divider"></div>

      <div class="switch-row">
        <div>
          <div class="row-label">绘图前自动释放 LLM 显存</div>
          <div class="muted">推荐 8GB–16GB 显卡开启：生图/改图前先让 llama-server 让道，避免显存溢出</div>
        </div>
        <input type="checkbox" bind:checked={draw.yield_llm_before_draw} onchange={saveChanges} />
      </div>

      <div class="divider"></div>

      <div class="grid-3">
        <label class="field">
          <span>步数 (--steps)</span>
          <input type="number" min="1" max="100" step="1" bind:value={draw.steps} onchange={saveChanges} />
        </label>
        <label class="field">
          <span>CFG (--cfg-scale)</span>
          <input type="number" min="0.1" max="20" step="0.1" bind:value={draw.cfg_scale} onchange={saveChanges} />
        </label>
        <label class="field">
          <span>采样方法 (--sampling-method)</span>
          <select bind:value={draw.sampling_method} onchange={saveChanges}>
            <option value="euler">euler（推荐）</option>
            <option value="euler_a">euler_a</option>
            <option value="heun">heun</option>
            <option value="dpm2">dpm2</option>
            <option value="dpm++2m">dpm++2m</option>
            <option value="dpm++2s_a">dpm++2s_a</option>
            <option value="lcm">lcm</option>
          </select>
        </label>
      </div>

      <div class="grid-3">
        <label class="field">
          <span>宽度 (-W)</span>
          <input type="number" min="256" max="2048" step="64" bind:value={draw.width} onchange={saveChanges} />
        </label>
        <label class="field">
          <span>高度 (-H)</span>
          <input type="number" min="256" max="2048" step="64" bind:value={draw.height} onchange={saveChanges} />
        </label>
        <label class="field">
          <span>计算后端</span>
          <select bind:value={draw.backend} onchange={saveChanges}>
            <option value="auto">自动检测</option>
            <option value="cuda">NVIDIA CUDA</option>
            <option value="vulkan">Vulkan (AMD / Intel)</option>
            <option value="metal">Apple Metal</option>
          </select>
        </label>
      </div>

      <div class="quick-sizes">
        <span class="muted">快捷尺寸：</span>
        <button type="button" class="chip" onclick={() => setSize(768, 768)}>768×768</button>
        <button type="button" class="chip" onclick={() => setSize(1024, 1024)}>1024×1024</button>
        <button type="button" class="chip" onclick={() => setSize(832, 1216)}>832×1216 (竖)</button>
        <button type="button" class="chip" onclick={() => setSize(1216, 832)}>1216×832 (横)</button>
      </div>

      <label class="field">
        <div class="field-head">
          <span>Sigmas 调度表 (--sigmas)</span>
          <button type="button" class="link-btn" onclick={restoreTurboDefaults}>恢复 Turbo 默认</button>
        </div>
        <input type="text" bind:value={draw.sigmas} onchange={saveChanges} placeholder="留空则使用引擎默认调度" />
      </label>

      <div class="switch-row">
        <div>
          <div class="row-label">启用 Flash Attention (--diffusion-fa)</div>
          <div class="muted">显著加速并降低显存占用（Turbo 默认推荐开启）</div>
        </div>
        <input type="checkbox" bind:checked={draw.diffusion_fa} onchange={saveChanges} />
      </div>

      <label class="field">
        <span>额外 CLI 参数（可选）</span>
        <input
          type="text"
          bind:value={draw.extra_args}
          onchange={saveChanges}
          placeholder="例如：--vae-tiling 或 --offload-to-cpu"
        />
      </label>
    </div>
  </section>

  <!-- 快速生图 / 改图测试 -->
  <section class="group">
    <div class="group-title">快速测试（同一模型文生图 / 改图）</div>
    <div class="card">
      <label class="field">
        <span>提示词 (-p)</span>
        <textarea rows="2" bind:value={testPrompt} placeholder="输入英文或中文画面描述…"></textarea>
      </label>

      <div class="ref-row">
        <label class="btn-ghost file-btn">
          <span>{testInputName ? `参考图：${testInputName}` : '选择参考图（可选，用于改图）'}</span>
          <input type="file" accept="image/*" hidden onchange={onPickInputImage} />
        </label>
        {#if testInputImage}
          <span class="muted">已启用参考图编辑模式（-r + mmproj）</span>
          <button type="button" class="btn-ghost" onclick={clearInputImage}>清除</button>
        {/if}
        <button
          type="button"
          class="btn-primary ml-auto"
          onclick={handleTestGenerate}
          disabled={!overview?.supported || !overview?.engine_ready || !overview?.all_required_models_ready || generating}
        >
          {generating ? '生成中…' : testInputImage ? '测试改图' : '测试生图'}
        </button>
      </div>

      {#if genError}
        <div class="error-box">{genError}</div>
      {/if}

      {#if genResult}
        <div class="preview-wrap">
          <img src={genResult.data_url} alt="生成结果预览" class="preview-img" />
          <div class="muted">
            {genResult.mode === 'edit' ? '改图' : '文生图'} · {genResult.width}×{genResult.height} · {genResult.steps} 步 · 耗时 {(genResult.elapsed_ms / 1000).toFixed(2)}s
          </div>
          <div class="muted path-text">已保存：{genResult.path}</div>
        </div>
      {/if}
    </div>
  </section>
</div>

<style>
  .draw-panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .card {
    background: var(--panel-elevated, rgba(255, 255, 255, 0.04));
    border: 1px solid var(--border, rgba(255, 255, 255, 0.1));
    border-radius: 10px;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .group-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted, #9aa4b2);
    margin-bottom: 6px;
    letter-spacing: 0.02em;
  }
  .status-row,
  .switch-row,
  .model-item,
  .ref-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .ref-row {
    flex-wrap: wrap;
  }
  .status-main,
  .model-meta {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .gpu-title,
  .row-label {
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .muted {
    font-size: 12px;
    color: var(--text-muted, #9aa4b2);
  }
  .path-text {
    word-break: break-all;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 11px;
  }
  .divider {
    height: 1px;
    background: var(--border, rgba(255, 255, 255, 0.08));
  }
  .badge {
    font-size: 11px;
    font-weight: 500;
    padding: 2px 7px;
    border-radius: 999px;
  }
  .badge.ok {
    background: rgba(34, 197, 94, 0.16);
    color: #4ade80;
  }
  .badge.warn {
    background: rgba(245, 158, 11, 0.16);
    color: #fbbf24;
  }
  .badge.bad {
    background: rgba(239, 68, 68, 0.16);
    color: #f87171;
  }
  .badge.muted-b {
    background: rgba(148, 163, 184, 0.16);
    color: #cbd5e1;
  }
  .warn-box {
    background: rgba(239, 68, 68, 0.12);
    border: 1px solid rgba(239, 68, 68, 0.35);
    color: #fca5a5;
    padding: 10px 12px;
    border-radius: 8px;
    font-size: 12px;
  }
  .error-box {
    background: rgba(239, 68, 68, 0.12);
    border: 1px solid rgba(239, 68, 68, 0.35);
    color: #fca5a5;
    padding: 8px 10px;
    border-radius: 8px;
    font-size: 12px;
    word-break: break-word;
  }
  .model-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .model-item {
    padding: 8px 10px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.025);
    border: 1px solid var(--border, rgba(255, 255, 255, 0.07));
  }
  .btn-group,
  .actions-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .btn-primary,
  .btn-ghost,
  .btn-danger,
  .chip {
    font-size: 12px;
    padding: 6px 12px;
    border-radius: 7px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.14));
    cursor: pointer;
    transition: opacity 0.15s;
  }
  .btn-primary {
    background: var(--accent-blue, #3b82f6);
    border-color: transparent;
    color: #fff;
    font-weight: 500;
  }
  .btn-ghost {
    background: transparent;
    color: var(--text, inherit);
  }
  .btn-danger {
    background: rgba(239, 68, 68, 0.18);
    border-color: rgba(239, 68, 68, 0.4);
    color: #f87171;
  }
  .btn-primary:disabled,
  .btn-ghost:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .chip {
    padding: 3px 9px;
    font-size: 11px;
    background: rgba(255, 255, 255, 0.04);
    color: inherit;
  }
  .quick-sizes {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .grid-3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    font-size: 12px;
  }
  .field-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .link-btn {
    background: none;
    border: none;
    color: var(--accent-blue, #60a5fa);
    cursor: pointer;
    font-size: 11px;
    padding: 0;
  }
  .field input,
  .field select,
  .field textarea,
  .select-input {
    background: var(--panel, rgba(0, 0, 0, 0.2));
    color: var(--text, inherit);
    border: 1px solid var(--border, rgba(255, 255, 255, 0.14));
    border-radius: 7px;
    padding: 6px 9px;
    font-size: 12px;
  }
  .progress-wrap {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .progress-head {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
  }
  .progress-track {
    height: 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    overflow: hidden;
  }
  .progress-fill {
    height: 100%;
    background: var(--accent-blue, #3b82f6);
    transition: width 0.2s;
  }
  .file-btn {
    display: inline-flex;
    align-items: center;
  }
  .ml-auto {
    margin-left: auto;
  }
  .preview-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
  .preview-img {
    max-width: 100%;
    max-height: 360px;
    border-radius: 8px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.12));
  }
  .dir-meta-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    padding-top: 2px;
  }
  .inline-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    user-select: none;
  }
</style>
