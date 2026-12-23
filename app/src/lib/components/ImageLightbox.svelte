<script lang="ts">
  import { onMount, tick } from 'svelte';

  export interface GalleryImage {
    src: string;
    title: string;
    path?: string;
  }

  interface Props {
    items: GalleryImage[];
    initialIndex?: number;
    onClose: () => void;
    onCopy?: (item: GalleryImage) => void;
    onReveal?: (item: GalleryImage) => void;
  }

  let { items, initialIndex = 0, onClose, onCopy, onReveal }: Props = $props();

  let current = $state(0);
  let playing = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;

  // 左右拖拽滑动状态
  let dragging = $state(false);
  let dragStartX = 0;
  let dragOffsetX = $state(0);
  let wheelCooldown = false;
  let thumbStripEl = $state<HTMLDivElement | null>(null);

  const count = $derived(items.length);
  const activeItem = $derived(items[current] ?? null);

  function clampIndex(idx: number): number {
    if (count === 0) return 0;
    return ((idx % count) + count) % count;
  }

  async function goTo(idx: number) {
    if (count === 0) return;
    current = clampIndex(idx);
    await tick();
    const el = thumbStripEl?.querySelector(`[data-thumb-idx="${current}"]`) as HTMLElement | null;
    el?.scrollIntoView({ behavior: 'smooth', block: 'nearest', inline: 'center' });
  }

  function prev() {
    if (count <= 1) return;
    void goTo(current - 1);
  }

  function next() {
    if (count <= 1) return;
    void goTo(current + 1);
  }

  function stopAutoPlay() {
    playing = false;
    if (timer) {
      clearInterval(timer);
      timer = null;
    }
  }

  function toggleAutoPlay() {
    if (count <= 1) return;
    if (playing) {
      stopAutoPlay();
      return;
    }
    playing = true;
    timer = setInterval(() => {
      void goTo(current + 1);
    }, 3000);
  }

  function handleKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      stopAutoPlay();
      onClose();
    } else if (e.key === 'ArrowLeft') {
      e.preventDefault();
      prev();
    } else if (e.key === 'ArrowRight') {
      e.preventDefault();
      next();
    } else if (e.key === ' ') {
      e.preventDefault();
      toggleAutoPlay();
    }
  }

  function handlePointerDown(e: PointerEvent) {
    if (count <= 1) return;
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    dragging = true;
    dragStartX = e.clientX;
    dragOffsetX = 0;
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
  }

  function handlePointerMove(e: PointerEvent) {
    if (!dragging) return;
    dragOffsetX = e.clientX - dragStartX;
  }

  function handlePointerUp() {
    if (!dragging) return;
    const dx = dragOffsetX;
    dragging = false;
    dragOffsetX = 0;
    if (dx > 60) {
      prev();
    } else if (dx < -60) {
      next();
    }
  }

  function handleWheel(e: WheelEvent) {
    if (count <= 1 || wheelCooldown) return;
    const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (Math.abs(delta) < 18) return;
    e.preventDefault();
    wheelCooldown = true;
    if (delta > 0) next();
    else prev();
    setTimeout(() => {
      wheelCooldown = false;
    }, 220);
  }

  $effect(() => {
    current = clampIndex(initialIndex);
  });

  onMount(() => {
    window.addEventListener('keydown', handleKeydown, true);
    void goTo(initialIndex);
    return () => {
      window.removeEventListener('keydown', handleKeydown, true);
      stopAutoPlay();
    };
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="lb-backdrop"
  role="dialog"
  aria-modal="true"
  tabindex="-1"
  onclick={() => {
    stopAutoPlay();
    onClose();
  }}
  onwheel={handleWheel}
>
  <!-- 顶部工具栏 -->
  <div class="lb-topbar" onclick={(e) => e.stopPropagation()} role="presentation">
    <div class="lb-title-wrap">
      <span class="lb-counter">{count > 0 ? `${current + 1} / ${count}` : '0 / 0'}</span>
      <span class="lb-title" title={activeItem?.title ?? ''}>
        {activeItem?.title || '图片预览'}
      </span>
    </div>

    <div class="lb-actions">
      {#if count > 1}
        <button
          type="button"
          class="lb-btn"
          class:active={playing}
          onclick={toggleAutoPlay}
          title="自动轮播（Space）"
        >
          {playing ? '⏸ 暂停' : '▶ 播放'}
        </button>
      {/if}
      {#if activeItem && onCopy}
        <button type="button" class="lb-btn" onclick={() => onCopy?.(activeItem)}>
          复制
        </button>
      {/if}
      {#if activeItem?.path && onReveal}
        <button
          type="button"
          class="lb-btn"
          onclick={() => onReveal?.(activeItem)}
          title={activeItem.path}
        >
          📂 定位原图
        </button>
      {/if}
      <button
        type="button"
        class="lb-btn close"
        onclick={() => {
          stopAutoPlay();
          onClose();
        }}
        title="关闭（Esc）"
      >
        ✕
      </button>
    </div>
  </div>

  <!-- 中间主图展示区（支持左右拖拽滑动） -->
  <div
    class="lb-stage"
    role="presentation"
    onclick={(e) => e.stopPropagation()}
    onpointerdown={handlePointerDown}
    onpointermove={handlePointerMove}
    onpointerup={handlePointerUp}
    onpointercancel={handlePointerUp}
  >
    {#if count > 1}
      <button
        type="button"
        class="lb-nav prev"
        onclick={(e) => {
          e.stopPropagation();
          prev();
        }}
        onpointerdown={(e) => e.stopPropagation()}
        title="上一张（←）"
        aria-label="上一张"
      >
        ‹
      </button>
    {/if}

    {#if activeItem}
      <img
        src={activeItem.src}
        alt={activeItem.title}
        class="lb-img"
        class:dragging
        draggable="false"
        style="transform: translate3d({dragOffsetX}px, 0, 0);"
      />
    {/if}

    {#if count > 1}
      <button
        type="button"
        class="lb-nav next"
        onclick={(e) => {
          e.stopPropagation();
          next();
        }}
        onpointerdown={(e) => e.stopPropagation()}
        title="下一张（→）"
        aria-label="下一张"
      >
        ›
      </button>
    {/if}
  </div>

  <!-- 底部缩略图导航条 -->
  {#if count > 1}
    <div
      class="lb-thumbs"
      bind:this={thumbStripEl}
      onclick={(e) => e.stopPropagation()}
      role="presentation"
    >
      {#each items as item, idx (`${idx}-${item.src.slice(0, 64)}`)}
        <button
          type="button"
          class="lb-thumb"
          class:active={idx === current}
          data-thumb-idx={idx}
          onclick={() => goTo(idx)}
          title={item.title || `第 ${idx + 1} 张`}
        >
          <img src={item.src} alt={item.title} draggable="false" />
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .lb-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9999;
    background: rgba(5, 7, 12, 0.94);
    backdrop-filter: blur(10px);
    display: flex;
    flex-direction: column;
    user-select: none;
  }

  .lb-topbar {
    height: 52px;
    padding: 0 18px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    background: linear-gradient(180deg, rgba(0, 0, 0, 0.55), transparent);
    flex-shrink: 0;
  }

  .lb-title-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    flex: 1;
  }

  .lb-counter {
    font-size: 12px;
    font-weight: 600;
    color: #e2e8f0;
    background: rgba(255, 255, 255, 0.14);
    padding: 3px 9px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .lb-title {
    font-size: 13px;
    color: #cbd5e1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .lb-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .lb-btn {
    font-size: 12px;
    color: #f1f5f9;
    background: rgba(255, 255, 255, 0.1);
    border: 1px solid rgba(255, 255, 255, 0.18);
    border-radius: 7px;
    padding: 5px 11px;
    cursor: pointer;
    transition: background 0.15s;
  }

  .lb-btn:hover {
    background: rgba(255, 255, 255, 0.2);
  }

  .lb-btn.active {
    background: rgba(59, 130, 246, 0.35);
    border-color: rgba(96, 165, 250, 0.7);
  }

  .lb-btn.close {
    padding: 5px 10px;
  }

  .lb-btn.close:hover {
    background: rgba(239, 68, 68, 0.65);
    border-color: rgba(248, 113, 113, 0.8);
  }

  .lb-stage {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 8px 64px;
    overflow: hidden;
    touch-action: pan-y;
    cursor: grab;
  }

  .lb-stage:active {
    cursor: grabbing;
  }

  .lb-img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    border-radius: 6px;
    box-shadow: 0 18px 48px rgba(0, 0, 0, 0.6);
    transition: transform 0.22s ease;
    pointer-events: none;
  }

  .lb-img.dragging {
    transition: none;
  }

  .lb-nav {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 44px;
    height: 64px;
    border-radius: 10px;
    border: 1px solid rgba(255, 255, 255, 0.18);
    background: rgba(15, 23, 42, 0.55);
    color: #f8fafc;
    font-size: 32px;
    line-height: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 0.15s;
  }

  .lb-nav:hover {
    background: rgba(30, 41, 59, 0.9);
  }

  .lb-nav.prev {
    left: 12px;
  }

  .lb-nav.next {
    right: 12px;
  }

  .lb-thumbs {
    height: 76px;
    padding: 8px 16px 12px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    overflow-x: auto;
    flex-shrink: 0;
    background: linear-gradient(0deg, rgba(0, 0, 0, 0.55), transparent);
  }

  .lb-thumb {
    width: 54px;
    height: 54px;
    padding: 0;
    border-radius: 6px;
    overflow: hidden;
    border: 2px solid transparent;
    background: rgba(255, 255, 255, 0.08);
    cursor: pointer;
    opacity: 0.6;
    flex-shrink: 0;
    transition: opacity 0.15s, border-color 0.15s, transform 0.15s;
  }

  .lb-thumb:hover {
    opacity: 0.9;
  }

  .lb-thumb.active {
    opacity: 1;
    border-color: #60a5fa;
    transform: scale(1.06);
  }

  .lb-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
</style>
