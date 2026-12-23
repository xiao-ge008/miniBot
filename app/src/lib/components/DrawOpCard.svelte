<script lang="ts">
  import { onMount } from 'svelte';
  import { fileMediaUrl, ipc } from '$lib/core/ipc';
  import type { DrawOp } from '$lib/core/skills';

  const CACHE_KEY = 'minibot_draw_card_cache_v1';
  const MAX_CACHE_ITEMS = 300;

  interface CachedDrawEntry {
    executed: boolean;
    path?: string;
    width?: number;
    height?: number;
    steps?: number;
    mode?: string;
    elapsed_ms?: number;
    error?: string;
    ts: number;
  }

  // 全局内存守卫：跨组件销毁/重建（切换会话、重新挂载）也绝不重复自动触发同一张卡片
  const sessionAutoTriggered = new Set<string>();
  const inFlightKeys = new Set<string>();

  function loadCache(): Record<string, CachedDrawEntry> {
    try {
      const raw = localStorage.getItem(CACHE_KEY);
      if (!raw) return {};
      const parsed = JSON.parse(raw);
      return parsed && typeof parsed === 'object' ? parsed : {};
    } catch {
      return {};
    }
  }

  function saveCache(map: Record<string, CachedDrawEntry>) {
    try {
      const keys = Object.keys(map);
      if (keys.length > MAX_CACHE_ITEMS) {
        keys
          .sort((a, b) => (map[a]?.ts ?? 0) - (map[b]?.ts ?? 0))
          .slice(0, keys.length - MAX_CACHE_ITEMS)
          .forEach((k) => delete map[k]);
      }
      localStorage.setItem(CACHE_KEY, JSON.stringify(map));
    } catch {
      // localStorage 满或禁用时忽略
    }
  }

  function getCached(key: string): CachedDrawEntry | null {
    if (!key) return null;
    const map = loadCache();
    return map[key] ?? null;
  }

  function setCached(key: string, entry: CachedDrawEntry) {
    if (!key) return;
    const map = loadCache();
    map[key] = entry;
    saveCache(map);
  }

  interface Props {
    op: DrawOp;
    cardKey?: string;
    autoExec?: boolean;
    fallbackInputImage?: string;
    onGenerated?: (path: string, dataUrl: string) => void;
    onPreview?: (item: { src: string; title: string; path: string }) => void;
    onToast?: (msg: string) => void;
  }

  let {
    op,
    cardKey = '',
    autoExec = false,
    fallbackInputImage = '',
    onGenerated,
    onPreview,
    onToast,
  }: Props = $props();

  let running = $state(false);
  let error = $state('');
  let imgSrc = $state('');
  let imgPath = $state('');
  let metaText = $state('');

  function formatMeta(w?: number, h?: number, steps?: number, elapsedMs?: number): string {
    const parts: string[] = [];
    if (w && h) parts.push(`${w}×${h}`);
    if (steps) parts.push(`${steps} 步`);
    if (typeof elapsedMs === 'number' && elapsedMs > 0) {
      parts.push(`${(elapsedMs / 1000).toFixed(2)}s`);
    }
    return parts.join(' · ');
  }

  async function restoreFromCache() {
    const cached = getCached(cardKey);
    if (!cached) return false;
    if (cached.path) {
      imgPath = cached.path;
      // 优先走零拷贝本地媒体协议 URL，避免把几 MB base64 塞进响应式状态
      imgSrc = fileMediaUrl(cached.path);
      metaText = formatMeta(cached.width, cached.height, cached.steps, cached.elapsed_ms);
      onGenerated?.(cached.path, '');
    } else if (cached.error) {
      error = cached.error;
    }
    return cached.executed;
  }

  async function handleImgError() {
    // 若本地媒体 URL 加载失败且有物理路径，尝试回退 readImageFile
    if (imgPath && !imgSrc.startsWith('data:image/')) {
      try {
        imgSrc = await ipc.readImageFile(imgPath);
      } catch {
        // 文件可能已被移动或删除
      }
    }
  }

  async function run(isManual = false) {
    if (running) return;
    if (cardKey && !isManual && (inFlightKeys.has(cardKey) || sessionAutoTriggered.has(cardKey))) {
      return;
    }
    if (cardKey) {
      inFlightKeys.add(cardKey);
      sessionAutoTriggered.add(cardKey);
      // 执行前先持久化标记 executed=true，防止生成中途重启/切会话导致死循环重跑
      setCached(cardKey, { executed: true, path: imgPath || undefined, ts: Date.now() });
    }
    running = true;
    error = '';
    try {
      const inputImage =
        op.mode === 'edit' ? (op.input_image?.trim() || fallbackInputImage || '') : '';
      if (op.mode === 'edit' && !inputImage) {
        throw new Error('改图模式未找到参考图片，请先上传图片或指定图片路径。');
      }
      const res = await ipc.drawGenerate({
        prompt: op.prompt,
        negative_prompt: op.negative_prompt,
        input_image: inputImage || undefined,
        width: op.width,
        height: op.height,
        steps: op.steps,
        cfg_scale: op.cfg_scale,
        strength: op.strength,
        seed: op.seed,
      });
      imgPath = res.path;
      // 展示阶段优先走 data_url 立即渲染；持久化仅保存轻量 path
      imgSrc = res.data_url;
      metaText = formatMeta(res.width, res.height, res.steps, res.elapsed_ms);
      if (cardKey) {
        setCached(cardKey, {
          executed: true,
          path: res.path,
          width: res.width,
          height: res.height,
          steps: res.steps,
          mode: res.mode,
          elapsed_ms: res.elapsed_ms,
          ts: Date.now(),
        });
      }
      onGenerated?.(res.path, res.data_url);
    } catch (e) {
      const msg = String(e);
      error = msg;
      if (cardKey) {
        setCached(cardKey, {
          executed: true,
          path: imgPath || undefined,
          error: msg,
          ts: Date.now(),
        });
      }
    } finally {
      if (cardKey) inFlightKeys.delete(cardKey);
      running = false;
    }
  }

  async function cancel() {
    try {
      await ipc.drawCancelGenerate();
      onToast?.('已发送取消绘图指令');
    } catch (e) {
      onToast?.(`取消失败：${e}`);
    }
  }

  async function copyImg() {
    if (!imgSrc) return;
    try {
      const data = imgSrc.startsWith('data:') ? imgSrc : await ipc.readImageFile(imgPath);
      await ipc.copyImage(data);
      onToast?.('已复制图片到剪贴板');
    } catch (e) {
      onToast?.(`复制失败：${e}`);
    }
  }

  async function openImg() {
    if (!imgPath) return;
    try {
      await ipc.fsOpenPath(imgPath);
    } catch (e) {
      onToast?.(`打开失败：${e}`);
    }
  }

  onMount(async () => {
    const alreadyExecuted = await restoreFromCache();
    // 严格守卫：只有「当前新回复」且「从未执行过」且「内存未在执行」才自动调度 1 次
    if (autoExec && !alreadyExecuted && (!cardKey || !sessionAutoTriggered.has(cardKey))) {
      void run(false);
    }
  });
</script>

<div class="draw-card">
  <div class="draw-head">
    <span class="draw-badge" class:edit={op.mode === 'edit'}>
      {op.mode === 'edit' ? '改图' : '生图'}
    </span>
    <span class="draw-prompt" title={op.prompt}>{op.prompt}</span>
    <div class="draw-actions">
      {#if imgSrc && !running}
        <button type="button" class="d-btn" onclick={copyImg}>复制</button>
        {#if imgPath}
          <button type="button" class="d-btn" onclick={openImg}>打开</button>
        {/if}
      {/if}
      {#if running}
        <button type="button" class="d-btn danger" onclick={cancel}>取消</button>
      {:else}
        <button type="button" class="d-btn primary" onclick={() => run(true)}>
          {imgSrc ? '重新生成' : '立即生成'}
        </button>
      {/if}
    </div>
  </div>

  {#if running}
    <div class="draw-status">
      <span class="d-spinner"></span>
      <span>正在调度本地 Qwen-Image-2.1-Turbo {op.mode === 'edit' ? '改图' : '绘图'}…（如需释放 LLM 显存会自动切换）</span>
    </div>
  {:else if error}
    <div class="draw-err">{error}</div>
  {:else if imgSrc}
    <div class="draw-preview">
      <button
        type="button"
        class="draw-img-btn"
        onclick={() => onPreview?.({ src: imgSrc, title: op.prompt, path: imgPath })}
        title="点击全屏浏览"
      >
        <img
          src={imgSrc}
          alt={op.prompt}
          loading="lazy"
          decoding="async"
          onerror={handleImgError}
        />
      </button>
      {#if metaText}
        <div class="draw-meta">{metaText}</div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .draw-card {
    margin-top: 10px;
    border-radius: 10px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.12));
    background: var(--panel-elevated, rgba(255, 255, 255, 0.03));
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .draw-head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .draw-badge {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(59, 130, 246, 0.18);
    color: #60a5fa;
    flex-shrink: 0;
  }
  .draw-badge.edit {
    background: rgba(168, 85, 247, 0.18);
    color: #c084fc;
  }
  .draw-prompt {
    font-size: 12px;
    color: var(--fg-dim, #9aa4b2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    flex: 1;
    min-width: 0;
  }
  .draw-actions {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }
  .d-btn {
    font-size: 11px;
    padding: 4px 9px;
    border-radius: 6px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.14));
    background: transparent;
    color: inherit;
    cursor: pointer;
  }
  .d-btn.primary {
    background: var(--accent-blue, #3b82f6);
    border-color: transparent;
    color: #fff;
  }
  .d-btn.danger {
    background: rgba(239, 68, 68, 0.18);
    border-color: rgba(239, 68, 68, 0.45);
    color: #f87171;
  }
  .d-btn:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .draw-status {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--fg-dim, #9aa4b2);
    padding: 6px 0;
  }
  .d-spinner {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid rgba(255, 255, 255, 0.2);
    border-top-color: var(--accent-blue, #3b82f6);
    animation: draw-spin 0.8s linear infinite;
  }
  @keyframes draw-spin {
    to {
      transform: rotate(360deg);
    }
  }
  .draw-err {
    font-size: 12px;
    color: #fca5a5;
    background: rgba(239, 68, 68, 0.12);
    border: 1px solid rgba(239, 68, 68, 0.35);
    border-radius: 6px;
    padding: 6px 8px;
    word-break: break-word;
  }
  .draw-preview {
    display: flex;
    flex-direction: column;
    gap: 5px;
    align-items: flex-start;
  }
  .draw-img-btn {
    padding: 0;
    border: none;
    background: none;
    cursor: zoom-in;
    max-width: 100%;
    display: inline-block;
  }
  .draw-preview img {
    max-width: 100%;
    max-height: 420px;
    border-radius: 8px;
    border: 1px solid var(--border, rgba(255, 255, 255, 0.1));
  }
  .draw-meta {
    font-size: 11px;
    color: var(--fg-dim, #9aa4b2);
  }
</style>
