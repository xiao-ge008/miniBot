<script lang="ts">
  import { onMount } from 'svelte';
  import { ipc } from '$lib/core/ipc';
  import type { DrawOp } from '$lib/core/skills';
  import type { DrawResult } from '$lib/core/types';

  interface Props {
    op: DrawOp;
    autoExec?: boolean;
    fallbackInputImage?: string;
    onGenerated?: (path: string, dataUrl: string) => void;
    onPreview?: (item: { src: string; title: string; path: string }) => void;
    onToast?: (msg: string) => void;
  }

  let {
    op,
    autoExec = false,
    fallbackInputImage = '',
    onGenerated,
    onPreview,
    onToast,
  }: Props = $props();

  let running = $state(false);
  let error = $state('');
  let result = $state<DrawResult | null>(null);
  let triggered = $state(false);

  async function run() {
    if (running) return;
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
      result = res;
      onGenerated?.(res.path, res.data_url);
    } catch (e) {
      error = String(e);
    } finally {
      running = false;
    }
  }

  async function copyImg() {
    if (!result?.data_url) return;
    try {
      await ipc.copyImage(result.data_url);
      onToast?.('已复制图片到剪贴板');
    } catch (e) {
      onToast?.(`复制失败：${e}`);
    }
  }

  async function openImg() {
    if (!result?.path) return;
    try {
      await ipc.fsOpenPath(result.path);
    } catch (e) {
      onToast?.(`打开失败：${e}`);
    }
  }

  onMount(() => {
    if (autoExec && !triggered) {
      triggered = true;
      void run();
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
      {#if result}
        <button type="button" class="d-btn" onclick={copyImg}>复制</button>
        <button type="button" class="d-btn" onclick={openImg}>打开</button>
      {/if}
      <button type="button" class="d-btn primary" onclick={run} disabled={running}>
        {running ? '生成中…' : result ? '重新生成' : '立即生成'}
      </button>
    </div>
  </div>

  {#if running}
    <div class="draw-status">
      <span class="d-spinner"></span>
      <span>正在调度本地 Qwen-Image-2.1-Turbo {op.mode === 'edit' ? '改图' : '绘图'}…（如需释放 LLM 显存会自动切换）</span>
    </div>
  {:else if error}
    <div class="draw-err">{error}</div>
  {:else if result}
    <div class="draw-preview">
      <button
        type="button"
        class="draw-img-btn"
        onclick={() =>
          result &&
          onPreview?.({ src: result.data_url, title: op.prompt, path: result.path })}
        title="点击全屏浏览"
      >
        <img src={result.data_url} alt={op.prompt} />
      </button>
      <div class="draw-meta">
        {result.width}×{result.height} · {result.steps} 步 · {(result.elapsed_ms / 1000).toFixed(2)}s
      </div>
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
