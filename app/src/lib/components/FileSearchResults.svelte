<script lang="ts">
  import { ipc, fileMediaUrl } from '$lib/core/ipc';
  import type { FileSearchHit, FileTextPreview } from '$lib/core/types';

  interface Props {
    hits: FileSearchHit[];
    onToast?: (msg: string) => void;
  }

  let { hits, onToast }: Props = $props();

  let activeFilter = $state<string>('all');
  let previewHit = $state<FileSearchHit | null>(null);
  let textPreview = $state<FileTextPreview | null>(null);
  let textLoading = $state(false);
  let textError = $state('');

  const FILTERS = [
    { key: 'all', label: '全部' },
    { key: 'image', label: '图片' },
    { key: 'video', label: '视频' },
    { key: 'audio', label: '音频' },
    { key: 'text', label: '文本' },
  ];

  const counts = $derived.by(() => {
    const map: Record<string, number> = { all: hits.length, image: 0, video: 0, audio: 0, text: 0 };
    for (const h of hits) {
      if (h.kind in map) map[h.kind] += 1;
    }
    return map;
  });

  const visibleHits = $derived(
    activeFilter === 'all' ? hits : hits.filter((h) => h.kind === activeFilter),
  );

  function kindIcon(kind: string): string {
    switch (kind) {
      case 'image': return '🖼️';
      case 'video': return '🎬';
      case 'audio': return '🎵';
      case 'text': return '📄';
      case 'doc': return '📕';
      case 'archive': return '🗜️';
      case 'folder': return '📁';
      default: return '📎';
    }
  }

  function formatSize(bytes: number, isDir: boolean): string {
    if (isDir) return '文件夹';
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
  }

  function formatTime(sec: number): string {
    if (!sec) return '';
    const d = new Date(sec * 1000);
    const pad = (n: number) => String(n).padStart(2, '0');
    return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
  }

  async function openPreview(hit: FileSearchHit) {
    if (!hit.previewable) {
      try {
        await ipc.fsOpenPath(hit.path);
        onToast?.(`已用默认程序打开：${hit.name}`);
      } catch (e) {
        onToast?.(`打开失败：${String(e)}`);
      }
      return;
    }
    previewHit = hit;
    textPreview = null;
    textError = '';
    if (hit.kind === 'text') {
      textLoading = true;
      try {
        textPreview = await ipc.fsReadText(hit.path, 256 * 1024);
      } catch (e) {
        textError = String(e);
      } finally {
        textLoading = false;
      }
    }
  }

  function closePreview() {
    previewHit = null;
    textPreview = null;
    textError = '';
  }

  async function openSystem(path: string, name: string) {
    try {
      await ipc.fsOpenPath(path);
      onToast?.(`已打开：${name}`);
    } catch (e) {
      onToast?.(`打开失败：${String(e)}`);
    }
  }

  async function revealSystem(path: string, name: string) {
    try {
      await ipc.fsRevealPath(path);
      onToast?.(`已定位：${name}`);
    } catch (e) {
      onToast?.(`定位失败：${String(e)}`);
    }
  }
</script>

{#if hits.length > 0}
  <div class="fs-box">
    <div class="fs-head">
      <span class="fs-title">📂 本地文件检索 ({hits.length})</span>
      <div class="fs-filters">
        {#each FILTERS as f}
          {#if f.key === 'all' || counts[f.key] > 0}
            <button
              type="button"
              class="fs-chip"
              class:active={activeFilter === f.key}
              onclick={() => (activeFilter = f.key)}
            >
              {f.label}
              <span class="fs-count">{counts[f.key]}</span>
            </button>
          {/if}
        {/each}
      </div>
    </div>

    <div class="fs-list">
      {#each visibleHits as hit (hit.path)}
        <div class="fs-row">
          <button
            type="button"
            class="fs-main"
            onclick={() => openPreview(hit)}
            title={hit.previewable ? `点击预览：${hit.path}` : `点击用系统默认程序打开：${hit.path}`}
          >
            {#if hit.kind === 'image'}
              <img class="fs-thumb" src={fileMediaUrl(hit.path)} alt={hit.name} loading="lazy" />
            {:else}
              <span class="fs-icon">{kindIcon(hit.kind)}</span>
            {/if}
            <div class="fs-meta">
              <div class="fs-name">{hit.name}</div>
              <div class="fs-sub">
                <span>{formatSize(hit.size, hit.is_dir)}</span>
                {#if hit.modified}
                  <span>· {formatTime(hit.modified)}</span>
                {/if}
                <span class="fs-parent">· {hit.parent}</span>
              </div>
            </div>
          </button>
          <div class="fs-actions">
            {#if hit.previewable}
              <button
                type="button"
                class="fs-act"
                onclick={() => openPreview(hit)}
                title={hit.kind === 'video' || hit.kind === 'audio' ? '在聊天区播放' : '在聊天区预览'}
              >
                {hit.kind === 'video' || hit.kind === 'audio' ? '▶ 播放' : '👁 预览'}
              </button>
            {/if}
            <button
              type="button"
              class="fs-act"
              onclick={() => openSystem(hit.path, hit.name)}
              title="使用系统默认程序打开"
            >
              ↗ 打开
            </button>
            <button
              type="button"
              class="fs-act"
              onclick={() => revealSystem(hit.path, hit.name)}
              title="在资源管理器中定位"
            >
              📂 定位
            </button>
          </div>
        </div>
      {/each}
    </div>
  </div>
{/if}

{#if previewHit}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="fs-modal-mask" onclick={closePreview} role="button" tabindex="0">
    <div class="fs-modal" onclick={(e) => e.stopPropagation()} role="presentation">
      <div class="fs-modal-head">
        <span class="fs-modal-icon">{kindIcon(previewHit.kind)}</span>
        <div class="fs-modal-title-wrap">
          <div class="fs-modal-title">{previewHit.name}</div>
          <div class="fs-modal-path" title={previewHit.path}>{previewHit.path}</div>
        </div>
        <div class="fs-modal-btns">
          <button
            type="button"
            class="fs-act"
            onclick={() => openSystem(previewHit!.path, previewHit!.name)}
          >
            ↗ 默认打开
          </button>
          <button
            type="button"
            class="fs-act"
            onclick={() => revealSystem(previewHit!.path, previewHit!.name)}
          >
            📂 定位
          </button>
          <button type="button" class="fs-close" onclick={closePreview} title="关闭预览">✕</button>
        </div>
      </div>

      <div class="fs-modal-body">
        {#if previewHit.kind === 'image'}
          <img class="fs-preview-img" src={fileMediaUrl(previewHit.path)} alt={previewHit.name} />
        {:else if previewHit.kind === 'video'}
          <!-- svelte-ignore a11y_media_has_caption -->
          <video
            class="fs-preview-video"
            src={fileMediaUrl(previewHit.path)}
            controls
            autoplay
            preload="metadata"
          ></video>
        {:else if previewHit.kind === 'audio'}
          <div class="fs-audio-wrap">
            <div class="fs-audio-badge">🎵 {previewHit.name}</div>
            <audio
              class="fs-preview-audio"
              src={fileMediaUrl(previewHit.path)}
              controls
              autoplay
              preload="metadata"
            ></audio>
          </div>
        {:else if previewHit.kind === 'text'}
          {#if textLoading}
            <div class="fs-tip">正在读取文件内容…</div>
          {:else if textError}
            <div class="fs-tip err">读取失败：{textError}</div>
          {:else if textPreview}
            {#if textPreview.truncated}
              <div class="fs-trunc-tip">
                文件较大（{formatSize(textPreview.size, false)}），当前仅展示前 256 KB 内容。
              </div>
            {/if}
            <pre class="fs-preview-text">{textPreview.content}</pre>
          {/if}
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .fs-box {
    margin-top: 10px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--panel) 72%, var(--bg-solid));
    border-radius: 10px;
    padding: 8px 10px;
    color: var(--fg);
  }

  .fs-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 6px;
  }

  .fs-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--fg);
  }

  .fs-filters {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .fs-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    font-size: 11px;
    border-radius: 999px;
    border: 1px solid var(--border);
    background: var(--panel-elevated);
    color: var(--fg-dim);
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .fs-chip:hover {
    background: var(--hover);
    color: var(--fg);
  }

  .fs-chip.active {
    background: color-mix(in srgb, var(--accent-blue) 16%, var(--panel-elevated));
    border-color: color-mix(in srgb, var(--accent-blue) 52%, transparent);
    color: var(--accent-blue);
    font-weight: 600;
  }

  .fs-count {
    opacity: 0.85;
    font-size: 10px;
  }

  .fs-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 280px;
    overflow-y: auto;
  }

  .fs-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 5px 7px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--panel-elevated) 78%, transparent);
    border: 1px solid transparent;
    transition: background 0.12s ease, border-color 0.12s ease;
  }

  .fs-row:hover {
    background: var(--hover);
    border-color: var(--border);
  }

  .fs-main {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    flex: 1;
    border: none;
    background: transparent;
    text-align: left;
    color: inherit;
    cursor: pointer;
    padding: 0;
  }

  .fs-thumb {
    width: 34px;
    height: 34px;
    object-fit: cover;
    border-radius: 6px;
    flex-shrink: 0;
    background: var(--panel);
    border: 1px solid var(--border);
  }

  .fs-icon {
    width: 34px;
    height: 34px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 18px;
    border-radius: 6px;
    background: var(--hover);
    border: 1px solid var(--border);
    flex-shrink: 0;
  }

  .fs-meta {
    min-width: 0;
    flex: 1;
  }

  .fs-name {
    font-size: 12.5px;
    font-weight: 500;
    color: var(--fg);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fs-sub {
    display: flex;
    gap: 6px;
    font-size: 11px;
    color: var(--fg-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fs-parent {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fs-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .fs-act {
    border: 1px solid var(--border);
    background: var(--panel-elevated);
    color: var(--fg);
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 6px;
    cursor: pointer;
    white-space: nowrap;
    transition: background 0.12s ease, border-color 0.12s ease, color 0.12s ease;
  }

  .fs-act:hover {
    background: var(--hover);
    border-color: color-mix(in srgb, var(--fg) 22%, transparent);
    color: var(--fg);
  }

  /* 预览弹窗 */
  .fs-modal-mask {
    position: fixed;
    inset: 0;
    z-index: 9999;
    background: rgba(0, 0, 0, 0.56);
    backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 20px;
  }

  .fs-modal {
    width: min(92vw, 960px);
    max-height: 88vh;
    background: var(--panel-elevated);
    border: 1px solid var(--border);
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    box-shadow: var(--shadow);
    color: var(--fg);
  }

  .fs-modal-head {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
    background: var(--panel);
  }

  .fs-modal-icon {
    font-size: 20px;
    flex-shrink: 0;
  }

  .fs-modal-title-wrap {
    min-width: 0;
    flex: 1;
  }

  .fs-modal-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--fg);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fs-modal-path {
    font-size: 11px;
    color: var(--fg-dim);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .fs-modal-btns {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .fs-close {
    width: 26px;
    height: 26px;
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--panel-elevated);
    color: var(--fg-dim);
    cursor: pointer;
    transition: all 0.12s ease;
  }

  .fs-close:hover {
    background: rgba(239, 68, 68, 0.16);
    border-color: rgba(239, 68, 68, 0.45);
    color: #dc2626;
  }

  .fs-modal-body {
    padding: 14px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    min-height: 180px;
    background: var(--bg-solid);
  }

  .fs-preview-img {
    max-width: 100%;
    max-height: 74vh;
    object-fit: contain;
    border-radius: 8px;
  }

  .fs-preview-video {
    max-width: 100%;
    max-height: 72vh;
    border-radius: 8px;
    background: #000;
    outline: none;
  }

  .fs-audio-wrap {
    width: min(560px, 100%);
    padding: 20px;
    border-radius: 10px;
    background: var(--panel);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 14px;
    align-items: center;
  }

  .fs-audio-badge {
    font-size: 14px;
    font-weight: 500;
    color: var(--fg);
    word-break: break-all;
    text-align: center;
  }

  .fs-preview-audio {
    width: 100%;
  }

  .fs-trunc-tip {
    align-self: stretch;
    margin-bottom: 8px;
    padding: 6px 10px;
    border-radius: 6px;
    font-size: 11.5px;
    background: rgba(245, 158, 11, 0.12);
    border: 1px solid rgba(245, 158, 11, 0.35);
    color: #b45309;
  }

  :global(:root[data-theme='dark']) .fs-trunc-tip {
    color: #fcd34d;
  }

  @media (prefers-color-scheme: dark) {
    :global(:root:not([data-theme='light'])) .fs-trunc-tip {
      color: #fcd34d;
    }
  }

  .fs-preview-text {
    align-self: stretch;
    margin: 0;
    padding: 12px;
    border-radius: 8px;
    background: var(--panel);
    border: 1px solid var(--border);
    color: var(--fg);
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 12px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 70vh;
    overflow: auto;
  }

  .fs-tip {
    font-size: 13px;
    color: var(--fg-dim);
  }

  .fs-tip.err {
    color: var(--danger);
  }

  /* 浅色模式下为文件夹图标和滚动条补强对比度 */
  :global(:root[data-theme='light']) .fs-box {
    background: #f7f7f9;
    border-color: rgba(24, 24, 27, 0.12);
  }

  :global(:root[data-theme='light']) .fs-row {
    background: #ffffff;
    border-color: rgba(24, 24, 27, 0.06);
  }

  :global(:root[data-theme='light']) .fs-row:hover {
    background: #f0f4ff;
    border-color: rgba(36, 95, 189, 0.22);
  }

  :global(:root[data-theme='light']) .fs-chip.active {
    background: #e8f0fe;
    border-color: #245fbd;
    color: #1d4ed8;
  }

  :global(:root[data-theme='light']) .fs-act {
    background: #ffffff;
    border-color: rgba(24, 24, 27, 0.14);
    color: #27272a;
  }

  :global(:root[data-theme='light']) .fs-act:hover {
    background: #f4f4f5;
    color: #09090b;
  }
</style>
