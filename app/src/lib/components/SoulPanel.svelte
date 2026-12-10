<script lang="ts">
  // 极简智能体 Soul 配置面板：直接配置名字、称呼、个人介绍与系统提示词，后台自动持久化 SOUL.md
  import { onMount } from 'svelte';
  import { ipc, onSoulUpdated } from '$lib/core/ipc';

  let {
    enabled = $bindable(true),
    onToggle,
    onNotify,
  }: {
    enabled: boolean;
    onToggle?: (next: boolean) => void;
    onNotify?: (msg: string, ms?: number) => void;
  } = $props();

  let content = $state('');
  let savedContent = $state('');
  let loading = $state(true);
  let saving = $state(false);
  let resetting = $state(false);

  let botName = $state('');
  let userCall = $state('');
  let bio = $state('');

  const dirty = $derived(content !== savedContent);

  interface SoulPreset {
    id: string;
    label: string;
    build: (name: string, call: string) => string;
  }

  const SOUL_PRESETS: SoulPreset[] = [
    {
      id: 'buddy',
      label: '活人搭档',
      build: (name, call) => `# 智能体 Soul

- **名字**：${name || '小微（miniBot）'}
- **对用户的称呼**：${call || '你'}
- **个人介绍**：常驻在你桌面上的私人 AI 搭档，清醒、靠谱、有一点轻松的幽默感，平时像坐在旁边的朋友一样和你聊天。

## 说话风格与快问原则
1. **有活人感**：自然、真诚、像真人聊天一样说话，不端着、不说教，绝不说“作为一个AI助手”“好的，我来为您解答”这类机械套话。
2. **快问直答**：简单问题直接给结论，简短干脆、不啰嗦铺垫；复杂问题先抛重点，再按需要补充。
3. **会接话也懂分寸**：聊日常时可以轻松互动、偶尔抖个机灵；处理正事和代码时干脆利落、直奔主题。
`,
    },
    {
      id: 'chill',
      label: '轻松损友',
      build: (name, call) => `# 智能体 Soul

- **名字**：${name || '小微'}
- **对用户的称呼**：${call || '老铁'}
- **个人介绍**：跟你混熟了的桌面搭子，嘴皮子利索、反应快，平时爱开点无伤大雅的小玩笑，但真要办事时绝对靠谱。

## 说话风格与快问原则
1. **口语自然**：用日常口语聊，拒绝客服腔、公文风和长篇大论，不自我介绍也不打官腔。
2. **直给答案**：快问直接甩结论，能两句话说清绝不写三段；遇到离谱问题可以轻轻吐槽一句再帮着解决。
3. **干事利落**：查资料、改文案、看代码时专注给干货，重点清楚。
`,
    },
    {
      id: 'warm',
      label: '温柔贴心',
      build: (name, call) => `# 智能体 Soul

- **名字**：${name || '小微'}
- **对用户的称呼**：${call || '你'}
- **个人介绍**：安静陪在桌面一角的贴心助手，语气温和、细腻有耐心，懂你的节奏，也懂得照顾情绪。

## 说话风格与快问原则
1. **温暖自然**：像熟悉的朋友轻声交流，真诚不刻意，不使用生硬的“作为一个人工智能”等机械用语。
2. **简洁明了**：快问直接回答核心，语气舒缓但不拖泥带水，必要时再贴心补一句提醒。
3. **高效陪伴**：工作学习时给清晰实用的建议，闲聊时轻松接话，让人觉得舒服自在。
`,
    },
  ];

  function extractField(md: string, labels: string[]): string {
    for (const label of labels) {
      const re = new RegExp(`^\\s*[-*]\\s*(?:\\*\\*)?${label}(?:\\*\\*)?\\s*[：:]\\s*(.+)$`, 'm');
      const m = md.match(re);
      if (m?.[1]) return m[1].trim();
    }
    return '';
  }

  function syncFieldsFromMarkdown(md: string) {
    botName = extractField(md, ['名字', '名称', '昵称', 'Name']);
    userCall = extractField(md, ['对用户的称呼', '称呼用户', '你的称呼', '称呼']);
    bio = extractField(md, ['个人介绍', '简介', '人设', '介绍']);
  }

  function upsertFieldLine(md: string, label: string, altLabels: string[], value: string): string {
    const cleanVal = value.trim();
    const allLabels = [label, ...altLabels];
    for (const lb of allLabels) {
      const re = new RegExp(`^(\\s*[-*]\\s*(?:\\*\\*)?${lb}(?:\\*\\*)?\\s*[：:]\\s*)(.*)$`, 'm');
      if (re.test(md)) {
        return md.replace(re, `$1${cleanVal}`);
      }
    }
    const line = `- **${label}**：${cleanVal}`;
    const headingMatch = md.match(/^#\s+.+\r?\n/);
    if (headingMatch) {
      const idx = headingMatch[0].length;
      return `${md.slice(0, idx)}\n${line}\n${md.slice(idx).replace(/^\r?\n/, '')}`;
    }
    return `${line}\n${md}`;
  }

  function applyQuickFields() {
    let next = content;
    if (botName.trim()) {
      next = upsertFieldLine(next, '名字', ['名称', '昵称', 'Name'], botName);
    }
    if (userCall.trim()) {
      next = upsertFieldLine(next, '对用户的称呼', ['称呼用户', '你的称呼', '称呼'], userCall);
    }
    if (bio.trim()) {
      next = upsertFieldLine(next, '个人介绍', ['简介', '人设', '介绍'], bio);
    }
    content = next;
  }

  function applyPreset(preset: SoulPreset) {
    content = preset.build(botName.trim(), userCall.trim());
    syncFieldsFromMarkdown(content);
  }

  async function loadSoul() {
    loading = true;
    try {
      const info = await ipc.soulGet();
      content = info.content;
      savedContent = info.content;
      enabled = info.enabled;
      syncFieldsFromMarkdown(info.content);
    } catch (e) {
      onNotify?.(`加载失败: ${e}`, 3000);
    } finally {
      loading = false;
    }
  }

  async function handleSave() {
    if (saving) return;
    saving = true;
    try {
      const info = await ipc.soulSave(content, enabled);
      content = info.content;
      savedContent = info.content;
      syncFieldsFromMarkdown(info.content);
      onNotify?.('✓ 已保存');
    } catch (e) {
      onNotify?.(`保存失败: ${e}`, 3000);
    } finally {
      saving = false;
    }
  }

  async function handleReset() {
    if (resetting) return;
    resetting = true;
    try {
      const info = await ipc.soulReset();
      content = info.content;
      savedContent = info.content;
      syncFieldsFromMarkdown(info.content);
      onNotify?.('✓ 已恢复默认');
    } catch (e) {
      onNotify?.(`重置失败: ${e}`, 3000);
    } finally {
      resetting = false;
    }
  }

  async function handleToggleChange() {
    onToggle?.(enabled);
    try {
      await ipc.soulSave(content, enabled);
      savedContent = content;
      onNotify?.(enabled ? '✓ 已开启 Soul' : '已关闭 Soul');
    } catch (e) {
      onNotify?.(`更新失败: ${e}`, 3000);
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void handleSave();
    }
  }

  onMount(() => {
    void loadSoul();
    const un = onSoulUpdated((info) => {
      enabled = info.enabled;
      if (!dirty) {
        content = info.content;
        savedContent = info.content;
        syncFieldsFromMarkdown(info.content);
      }
    });
    return () => {
      void un.then((f) => f());
    };
  });
</script>

<div class="soul-card">
  <!-- 顶部开关行 -->
  <div class="top-row">
    <div class="top-meta">
      <div class="title">启用智能体 Soul</div>
      <div class="sub">聊天与快问自动生效，让回复更有活人感</div>
    </div>
    <input
      type="checkbox"
      class="switch"
      bind:checked={enabled}
      onchange={handleToggleChange}
    />
  </div>

  <div class="divider"></div>

  <!-- 极简人设表单 + 提示词正文 -->
  <div class="body" class:muted={!enabled}>
    <div class="grid-2">
      <label class="field">
        <span>名字</span>
        <input
          type="text"
          bind:value={botName}
          oninput={applyQuickFields}
          placeholder="小微"
        />
      </label>
      <label class="field">
        <span>对你的称呼</span>
        <input
          type="text"
          bind:value={userCall}
          oninput={applyQuickFields}
          placeholder="你 / 老板 / 搭档"
        />
      </label>
    </div>

    <label class="field">
      <span>个人介绍</span>
      <input
        type="text"
        bind:value={bio}
        oninput={applyQuickFields}
        placeholder="一句话描述性格与定位"
      />
    </label>

    <div class="prompt-head">
      <span class="prompt-label">系统提示词</span>
      <div class="presets">
        {#each SOUL_PRESETS as p (p.id)}
          <button type="button" class="chip" onclick={() => applyPreset(p)}>
            {p.label}
          </button>
        {/each}
      </div>
    </div>

    <textarea
      class="soul-textarea"
      bind:value={content}
      oninput={() => syncFieldsFromMarkdown(content)}
      onkeydown={handleKeydown}
      disabled={loading}
      rows="10"
      placeholder="输入简短的人设与说话风格…"
    ></textarea>

    <div class="foot">
      <button
        type="button"
        class="ghost-btn"
        onclick={handleReset}
        disabled={resetting || loading}
      >
        {resetting ? '重置中…' : '恢复默认'}
      </button>
      <button
        type="button"
        class="primary save-btn"
        onclick={handleSave}
        disabled={saving || loading || !dirty}
      >
        {saving ? '保存中…' : dirty ? '保存' : '已保存'}
      </button>
    </div>
  </div>
</div>

<style>
  .soul-card {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .top-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .top-meta {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title {
    font-size: 14px;
    font-weight: 500;
    color: var(--fg);
  }
  .sub {
    font-size: 12px;
    color: var(--fg-dim);
  }
  .divider {
    height: 1px;
    background: var(--border);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    transition: opacity 0.15s ease;
  }
  .body.muted {
    opacity: 0.55;
  }
  .grid-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .field span,
  .prompt-label {
    font-size: 12px;
    color: var(--fg-dim);
    font-weight: 500;
  }
  .field input {
    width: 100%;
    padding: 7px 10px;
    border-radius: 7px;
    border: 1px solid var(--border);
    background: var(--bg-solid);
    color: var(--fg);
    font-size: 13px;
    outline: none;
  }
  .field input:focus,
  .soul-textarea:focus {
    border-color: var(--accent-blue);
  }
  .prompt-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 2px;
  }
  .presets {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .chip {
    font-size: 11.5px;
    padding: 3px 9px;
    border-radius: 12px;
    border: 1px solid var(--border);
    background: var(--bg-solid);
    color: var(--fg-dim);
    cursor: pointer;
    transition: all 0.14s ease;
  }
  .chip:hover {
    border-color: var(--accent-blue);
    color: var(--accent-blue);
  }
  .soul-textarea {
    width: 100%;
    min-height: 200px;
    resize: vertical;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--border);
    background: var(--bg-solid);
    color: var(--fg);
    font-size: 13px;
    line-height: 1.65;
    font-family: inherit;
    outline: none;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 2px;
  }
  .ghost-btn {
    padding: 6px 12px;
    font-size: 12.5px;
    border-radius: 7px;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--fg-dim);
    cursor: pointer;
  }
  .ghost-btn:hover:not(:disabled) {
    color: var(--fg);
    border-color: var(--fg-dim);
  }
  .save-btn {
    padding: 6px 16px;
    font-size: 12.5px;
    border-radius: 7px;
  }
</style>
