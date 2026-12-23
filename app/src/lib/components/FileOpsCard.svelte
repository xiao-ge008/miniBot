<script lang="ts">
  import { onMount } from 'svelte';
  import { ipc } from '$lib/core/ipc';
  import type { FileOpAction, FileOpResult } from '$lib/core/types';

  interface Props {
    ops: FileOpAction[];
    /** 是否对非删除操作（mkdir/rename/move/copy）自动执行（仅新生成的消息传入 true） */
    autoExec?: boolean;
    /** 消息唯一键（防止重复自动执行） */
    msgKey?: string;
    onToast?: (msg: string) => void;
  }

  let { ops, autoExec = false, msgKey = '', onToast }: Props = $props();

  const isDeleteOp = (op: string) =>
    ['delete', 'trash', 'remove'].includes(op.trim().toLowerCase());

  // 拆分为「免确认自动执行项」与「需列表确认删除项」
  const autoItems = $derived(
    ops.map((item, origIdx) => ({ item, origIdx })).filter((x) => !isDeleteOp(x.item.op)),
  );
  const deleteItems = $derived(
    ops.map((item, origIdx) => ({ item, origIdx })).filter((x) => isDeleteOp(x.item.op)),
  );

  // 删除项勾选状态（默认全选，用户可取消不想删除的文件）
  let deleteChecked = $state<Record<number, boolean>>({});
  let executingAuto = $state(false);
  let executingDelete = $state(false);
  let results = $state<Record<number, FileOpResult>>({});
  let undone = $state<Record<number, boolean>>({});
  let autoTriggered = $state(false);

  $effect(() => {
    const next: Record<number, boolean> = { ...deleteChecked };
    let changed = false;
    for (const d of deleteItems) {
      if (!(d.origIdx in next)) {
        next[d.origIdx] = true;
        changed = true;
      }
    }
    if (changed) deleteChecked = next;
  });

  const selectedDeleteCount = $derived(
    deleteItems.filter((d) => deleteChecked[d.origIdx] && !results[d.origIdx]?.ok).length,
  );
  const pendingDeleteCount = $derived(deleteItems.filter((d) => !results[d.origIdx]?.ok).length);

  function opIcon(op: string): string {
    switch (op.toLowerCase()) {
      case 'mkdir':
      case 'create_dir':
        return '📁';
      case 'rename':
        return '✏️';
      case 'move':
        return '📦';
      case 'copy':
        return '📋';
      case 'write':
        return '📝';
      case 'append':
        return '➕';
      case 'delete':
      case 'trash':
      case 'remove':
        return '🗑️';
      default:
        return '🗂️';
    }
  }

  function opLabel(op: string): string {
    switch (op.toLowerCase()) {
      case 'mkdir':
      case 'create_dir':
        return '新建文件夹';
      case 'rename':
        return '重命名';
      case 'move':
        return '移动';
      case 'copy':
        return '复制';
      case 'write':
        return '写入文本';
      case 'append':
        return '追加文本';
      case 'delete':
      case 'trash':
      case 'remove':
        return '移入回收站';
      default:
        return op;
    }
  }

  function describeOp(a: FileOpAction): { from: string; to: string } {
    const op = a.op.toLowerCase();
    if (
      op === 'mkdir' ||
      op === 'create_dir' ||
      op === 'write' ||
      op === 'append' ||
      isDeleteOp(op)
    ) {
      return { from: '', to: a.path ?? a.src ?? '' };
    }
    if (op === 'rename') {
      return { from: a.path ?? a.src ?? '', to: a.new_name ?? '' };
    }
    return { from: a.src ?? a.path ?? '', to: a.dst_dir ?? '' };
  }

  async function runAutoOps() {
    if (autoItems.length === 0 || executingAuto) return;
    executingAuto = true;
    try {
      const payload = autoItems.map((x) => x.item);
      const resList = await ipc.fsApplyOps(payload);
      const nextResults = { ...results };
      let okCount = 0;
      let failCount = 0;
      resList.forEach((r, idx) => {
        const origIdx = autoItems[idx].origIdx;
        nextResults[origIdx] = r;
        if (r.ok) okCount += 1;
        else failCount += 1;
      });
      results = nextResults;
      onToast?.(
        failCount === 0
          ? `⚡ 已自动完成 ${okCount} 项文件操作`
          : `自动执行完成：成功 ${okCount} 项，失败 ${failCount} 项`,
      );
    } catch (e) {
      onToast?.(`自动执行失败：${String(e)}`);
    } finally {
      executingAuto = false;
    }
  }

  function toggleAllDelete(v: boolean) {
    const next: Record<number, boolean> = { ...deleteChecked };
    for (const d of deleteItems) {
      if (!results[d.origIdx]?.ok) {
        next[d.origIdx] = v;
      }
    }
    deleteChecked = next;
  }

  async function runSelectedDeletes() {
    const targets = deleteItems.filter((d) => deleteChecked[d.origIdx] && !results[d.origIdx]?.ok);
    if (targets.length === 0 || executingDelete) return;
    executingDelete = true;
    try {
      const payload = targets.map((t) => t.item);
      const resList = await ipc.fsApplyOps(payload);
      const nextResults = { ...results };
      let okCount = 0;
      let failCount = 0;
      resList.forEach((r, idx) => {
        const origIdx = targets[idx].origIdx;
        nextResults[origIdx] = r;
        if (r.ok) okCount += 1;
        else failCount += 1;
      });
      results = nextResults;
      onToast?.(
        failCount === 0
          ? `🗑️ 已将 ${okCount} 项移入系统回收站`
          : `删除完成：成功 ${okCount} 项，失败 ${failCount} 项`,
      );
    } catch (e) {
      onToast?.(`删除失败：${String(e)}`);
    } finally {
      executingDelete = false;
    }
  }

  async function undoOne(origIdx: number, undoAction: FileOpAction) {
    executingAuto = true;
    try {
      const [res] = await ipc.fsApplyOps([undoAction]);
      if (res?.ok) {
        undone = { ...undone, [origIdx]: true };
        onToast?.(`↩ 已撤销：${res.message}`);
      } else {
        onToast?.(`撤销失败：${res?.message ?? '未知错误'}`);
      }
    } catch (e) {
      onToast?.(`撤销失败：${String(e)}`);
    } finally {
      executingAuto = false;
    }
  }

  async function reveal(path: string) {
    try {
      await ipc.fsRevealPath(path);
    } catch (e) {
      onToast?.(`定位失败：${String(e)}`);
    }
  }

  // 新消息挂载后：自动执行 mkdir/rename/move/copy（delete 绝不自动执行！）
  const seenKeys =
    typeof globalThis !== 'undefined'
      ? (((globalThis as Record<string, unknown>).__mbFileOpsSeen ??= new Set<string>()) as Set<string>)
      : new Set<string>();

  onMount(() => {
    if (!autoExec || autoItems.length === 0 || autoTriggered) return;
    if (msgKey && seenKeys.has(msgKey)) return;
    if (msgKey) seenKeys.add(msgKey);
    autoTriggered = true;
    void runAutoOps();
  });
</script>

<!-- 1. 免确认自动整理区（创建文件夹 / 重命名 / 移动 / 复制） -->
{#if autoItems.length > 0}
  <div class="fop-card">
    <div class="fop-head">
      <div class="fop-title">
        <span>⚡ 文件整理操作（{autoItems.length} 项）</span>
        {#if executingAuto}
          <span class="fop-tag info">正在执行…</span>
        {:else if autoItems.every((x) => results[x.origIdx]?.ok)}
          <span class="fop-tag ok">已自动完成</span>
        {:else if autoItems.some((x) => results[x.origIdx])}
          <span class="fop-tag warn">部分完成</span>
        {:else}
          <span class="fop-tag muted">免确认直达</span>
        {/if}
      </div>
      <div class="fop-head-btns">
        {#if !autoItems.every((x) => results[x.origIdx]?.ok)}
          <button type="button" class="fop-btn" onclick={runAutoOps} disabled={executingAuto}>
            {executingAuto ? '执行中…' : '▶ 执行'}
          </button>
        {/if}
      </div>
    </div>

    <div class="fop-list">
      {#each autoItems as { item, origIdx } (origIdx)}
        {@const d = describeOp(item)}
        {@const res = results[origIdx]}
        {@const isUndone = undone[origIdx]}
        <div class="fop-row" class:ok={res?.ok && !isUndone} class:err={res && !res.ok}>
          <span class="fop-badge">{opIcon(item.op)} {opLabel(item.op)}</span>
          <div class="fop-detail">
            <div class="fop-path">
              {#if d.from}
                <span class="fop-from" title={d.from}>{d.from}</span>
                <span class="fop-arrow">→</span>
              {/if}
              <span class="fop-to" title={d.to}>{d.to}</span>
            </div>
            {#if item.reason && !res}
              <div class="fop-reason">{item.reason}</div>
            {/if}
            {#if (item.op === 'write' || item.op === 'append') && item.content}
              <details class="fop-content-wrap">
                <summary>查看写入内容（{item.content.length} 字符）</summary>
                <pre class="fop-content-pre">{item.content}</pre>
              </details>
            {/if}
            {#if res}
              <div class="fop-status" class:ok={res.ok} class:err={!res.ok}>
                {isUndone ? '↩ 已撤销' : res.ok ? `✓ ${res.message}` : `✕ ${res.message}`}
              </div>
            {/if}
          </div>
          <div class="fop-row-acts">
            {#if res?.ok && !isUndone && res.undo}
              <button
                type="button"
                class="fop-act"
                onclick={() => undoOne(origIdx, res.undo!)}
                disabled={executingAuto}
                title="撤销该操作"
              >
                ↩ 撤销
              </button>
            {/if}
            {#if res?.ok && !isUndone && res.target_path}
              <button
                type="button"
                class="fop-act"
                onclick={() => reveal(res.target_path!)}
                title="在资源管理器中定位"
              >
                📂
              </button>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </div>
{/if}

<!-- 2. 删除确认清单（移入系统回收站，永远不自动执行，支持多文件勾选确认） -->
{#if deleteItems.length > 0}
  <div class="fop-card danger">
    <div class="fop-head">
      <div class="fop-title">
        <span>🗑️ 待确认删除清单（{deleteItems.length} 项）</span>
        <span class="fop-tag danger">移入回收站 · 需确认</span>
      </div>
      {#if pendingDeleteCount > 0}
        <div class="fop-head-btns">
          <button
            type="button"
            class="fop-link"
            onclick={() => toggleAllDelete(true)}
            disabled={executingDelete}
          >
            全选
          </button>
          <button
            type="button"
            class="fop-link"
            onclick={() => toggleAllDelete(false)}
            disabled={executingDelete}
          >
            取消
          </button>
          <button
            type="button"
            class="fop-del-btn"
            onclick={runSelectedDeletes}
            disabled={executingDelete || selectedDeleteCount === 0}
          >
            {executingDelete ? '删除中…' : `🗑️ 确认删除 (${selectedDeleteCount})`}
          </button>
        </div>
      {/if}
    </div>

    <div class="fop-list">
      {#each deleteItems as { item, origIdx } (origIdx)}
        {@const d = describeOp(item)}
        {@const res = results[origIdx]}
        <div class="fop-row" class:ok={res?.ok} class:err={res && !res.ok}>
          <label class="fop-check">
            <input
              type="checkbox"
              bind:checked={deleteChecked[origIdx]}
              disabled={executingDelete || Boolean(res?.ok)}
            />
          </label>
          <span class="fop-badge danger">🗑️ 删除</span>
          <div class="fop-detail">
            <div class="fop-path">
              <span class="fop-to" title={d.to}>{d.to}</span>
            </div>
            {#if item.reason && !res}
              <div class="fop-reason">{item.reason}</div>
            {/if}
            {#if (item.op === 'write' || item.op === 'append') && item.content}
              <details class="fop-content-wrap">
                <summary>查看写入内容（{item.content.length} 字符）</summary>
                <pre class="fop-content-pre">{item.content}</pre>
              </details>
            {/if}
            {#if res}
              <div class="fop-status" class:ok={res.ok} class:err={!res.ok}>
                {res.ok ? `✓ ${res.message}` : `✕ ${res.message}`}
              </div>
            {/if}
          </div>
          {#if !res?.ok && d.to}
            <div class="fop-row-acts">
              <button
                type="button"
                class="fop-act"
                onclick={() => reveal(d.to)}
                title="在资源管理器中查看"
              >
                📂
              </button>
            </div>
          {/if}
        </div>
      {/each}
    </div>
  </div>
{/if}

<style>
  .fop-card {
    margin-top: 10px;
    border: 1px solid rgba(52, 211, 153, 0.28);
    background: rgba(16, 185, 129, 0.05);
    border-radius: 10px;
    padding: 8px 10px;
  }

  .fop-card.danger {
    border-color: rgba(248, 113, 113, 0.38);
    background: rgba(239, 68, 68, 0.07);
  }

  .fop-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 8px;
  }

  .fop-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.92);
  }

  .fop-tag {
    font-size: 10.5px;
    font-weight: 500;
    padding: 1px 6px;
    border-radius: 999px;
    border: 1px solid transparent;
  }

  .fop-tag.ok {
    background: rgba(16, 185, 129, 0.18);
    color: #6ee7b7;
    border-color: rgba(52, 211, 153, 0.38);
  }

  .fop-tag.info {
    background: rgba(99, 102, 241, 0.2);
    color: #c7d2fe;
    border-color: rgba(129, 140, 248, 0.4);
  }

  .fop-tag.warn {
    background: rgba(245, 158, 11, 0.16);
    color: #fcd34d;
    border-color: rgba(245, 158, 11, 0.35);
  }

  .fop-tag.muted {
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.72);
    border-color: rgba(255, 255, 255, 0.14);
  }

  .fop-tag.danger {
    background: rgba(239, 68, 68, 0.18);
    color: #fca5a5;
    border-color: rgba(248, 113, 113, 0.42);
  }

  .fop-head-btns {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .fop-link {
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.65);
    font-size: 11px;
    cursor: pointer;
    padding: 2px 5px;
  }

  .fop-link:hover {
    color: #fff;
  }

  .fop-btn {
    border: 1px solid rgba(52, 211, 153, 0.5);
    background: rgba(16, 185, 129, 0.2);
    color: #d1fae5;
    font-size: 11.5px;
    font-weight: 500;
    padding: 3px 10px;
    border-radius: 7px;
    cursor: pointer;
  }

  .fop-btn:hover:not(:disabled) {
    background: rgba(16, 185, 129, 0.32);
    color: #fff;
  }

  .fop-del-btn {
    border: 1px solid rgba(248, 113, 113, 0.65);
    background: rgba(220, 38, 38, 0.35);
    color: #fee2e2;
    font-size: 11.5px;
    font-weight: 500;
    padding: 3px 10px;
    border-radius: 7px;
    cursor: pointer;
  }

  .fop-del-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.55);
    color: #fff;
  }

  .fop-del-btn:disabled,
  .fop-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .fop-list {
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-height: 280px;
    overflow-y: auto;
  }

  .fop-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.22);
    border: 1px solid rgba(255, 255, 255, 0.08);
  }

  .fop-row.ok {
    border-color: rgba(52, 211, 153, 0.32);
    background: rgba(16, 185, 129, 0.08);
  }

  .fop-row.err {
    border-color: rgba(248, 113, 113, 0.4);
    background: rgba(239, 68, 68, 0.1);
  }

  .fop-check {
    display: flex;
    align-items: center;
    padding-top: 2px;
  }

  .fop-badge {
    font-size: 11px;
    white-space: nowrap;
    padding: 1px 6px;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.88);
    flex-shrink: 0;
  }

  .fop-badge.danger {
    background: rgba(239, 68, 68, 0.2);
    color: #fecaca;
  }

  .fop-detail {
    min-width: 0;
    flex: 1;
  }

  .fop-path {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 11.5px;
    word-break: break-all;
  }

  .fop-from {
    color: rgba(255, 255, 255, 0.6);
  }

  .fop-arrow {
    color: rgba(129, 140, 248, 0.9);
  }

  .fop-to {
    color: #f4f4f5;
    font-weight: 500;
  }

  .fop-reason {
    margin-top: 2px;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.5);
  }

  .fop-status {
    margin-top: 2px;
    font-size: 11px;
  }

  .fop-status.ok {
    color: #6ee7b7;
  }

  .fop-status.err {
    color: #fca5a5;
  }

  .fop-row-acts {
    display: flex;
    gap: 4px;
    flex-shrink: 0;
  }

  .fop-act {
    border: 1px solid rgba(255, 255, 255, 0.14);
    background: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.85);
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 5px;
    cursor: pointer;
    white-space: nowrap;
  }

  .fop-act:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.14);
  }

  .fop-content-wrap {
    margin-top: 4px;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.65);
  }

  .fop-content-wrap summary {
    cursor: pointer;
    user-select: none;
  }

  .fop-content-pre {
    margin: 4px 0 0;
    padding: 6px 8px;
    max-height: 160px;
    overflow: auto;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.35);
    border: 1px solid rgba(255, 255, 255, 0.08);
    color: #e4e4e7;
    font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    font-size: 11px;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
