// miniBot 内置技能注册表（自动注入智能体系统提示词，让模型掌握聊天框原生能力）
import type { FileOpAction } from './types';

export interface BuiltinSkill {
  id: string;
  name: string;
  description: string;
  enabledByDefault: boolean;
  prompt: string;
}

/**
 * 内置技能：聊天框富媒体渲染能力（SVG / HTML 沙箱 / 图片 / 音频 / 视频）
 */
export const CHAT_RENDER_SKILL: BuiltinSkill = {
  id: 'chat-rich-render',
  name: '聊天框富媒体渲染',
  description: '让智能体直接在聊天框中实时渲染 SVG 矢量图、HTML 交互预览、图片、音频与视频标签',
  enabledByDefault: true,
  prompt: `【内置技能：聊天框原生富媒体渲染】
当前 miniBot 聊天框已原生支持实时渲染 SVG、HTML、图片、音频与视频。当用户要求画图、做图表、演示网页/动画/卡片，或展示图片/语音/视频时，请直接按以下规范输出，系统会自动在聊天框内渲染预览（不要再让用户“保存成 .svg/.html 文件用浏览器打开”）：

1. SVG 矢量绘图 / 图标 / 流程图 / 简笔画：
   - 直接输出 \`\`\`svg 代码块，内部包含完整的 \`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 W H" width="W" height="H">...</svg>\`。
   - 必须提供明确的 \`viewBox\`，避免依赖外部字体或外链图片；注意在深色与浅色主题下均清晰可见（可自带柔和背景或清晰描边）。

2. HTML 交互界面 / 数据图表 / 卡片 / Canvas 动画：
   - 直接输出 \`\`\`html 代码块（支持内联 \`<style>\`、\`<canvas>\` 与轻量 \`<script>\` 交互），聊天框会在安全沙箱中实时渲染并自动适配高度，用户也可一键切换查看源码或下载。

3. 媒体标签与常用排版 HTML：
   - 图片：使用 \`![描述](图片URL或data:image/...)\` 或 \`<img src="图片URL" alt="描述" />\`。
   - 语音/音频：使用 \`<audio controls src="音频URL或data:audio/..."></audio>\`。
   - 视频：使用 \`<video controls src="视频URL或data:video/..."></video>\`。
   - 轻量排版：支持 \`<details><summary>标题</summary>内容</details>\`、\`<kbd>\`、\`<mark>\`、\`<span style="...">\` 等安全 HTML 标签。

4. 使用原则：
   - 普通文字问答保持自然简洁的 Markdown，无需强行输出 HTML/SVG；
   - 一旦涉及画图、界面原型、可视化或多媒体展示，直接输出规范代码块/标签，让用户在聊天框中所见即所得。`,
};

/**
 * 内置技能：每轮对话互动选项引导（3~5 个可点击快捷选项，自动渲染为交互按钮）
 */
export const CHAT_INTERACTIVE_OPTIONS_SKILL: BuiltinSkill = {
  id: 'chat-interactive-options',
  name: '每轮互动选项引导',
  description: '让智能体在每轮回复末尾提供 3~5 个贴合当前语境的可点击选项，提升多轮互动体验',
  enabledByDefault: true,
  prompt: `【内置技能：每轮互动选项（提升对话交互体验）】
为了让用户能够更流畅地与你多轮互动，请在**每一轮回答的最后**，尽量附上 **3~5 个**贴合当前话题、可直接点击发送的后续互动选项。

输出格式规范（聊天框会自动解析并渲染为可点击按钮，点击即自动发送开启下一轮对话）：
- 必须使用 \`\`\`options 代码块放在回复的**最末尾**，每行一个选项，以 \`- \` 开头，选项块之后不要再输出任何文字：
\`\`\`options
- 帮我把核心思路画成 SVG 图示
- 展开讲讲其中的关键细节
- 举一个实际场景的例子
- 换个角度给出不同方案
\`\`\`
- 每个选项尽量简短具体（建议 6~24 字），覆盖“深入追问 / 动手实践 / 可视化展示 / 换个方向”等不同分支，避免无意义的“好的”“继续”。`,
};

/**
 * 内置技能：Windows 本地极速文件检索（代码级内嵌 pts-core）
 * - 仅在 Windows 平台启用；macOS 等其他平台不会注入此技能提示词，也不会触发检索。
 */
export const FILE_SEARCH_SKILL: BuiltinSkill = {
  id: 'windows-local-file-search',
  name: '本地极速文件检索 (Windows)',
  description: '自动识别用户的本地找文件意图，毫秒级检索图片、视频、音频、文本与代码并在聊天区直接点击播放/预览',
  enabledByDefault: true,
  prompt: `【内置技能：Windows 本地极速文件检索与安全整理】
当前 Windows 版 miniBot 已内置毫秒级本地文件检索引擎（类似 Everything，支持实时索引与图片/视频/音频/文本聊天区直接预览播放）以及安全文件整理能力（创建文件夹、重命名、移动归档、复制）。

一、查找与预览：
1. 你**已经拥有**完整的本地文件检索工具！**严禁**回复“我无法访问你的本地文件”“我没有搜索文件的工具”“我不会使用搜索文件工具”或要求用户自己去打开资源管理器查找。
2. 当用户提出查找、搜索、定位、打开、播放或整理本地文件/图片/视频/音频/文档/代码时，系统会自动触发本地检索并将命中的【本地文件检索结果】注入当前上下文，同时在聊天区渲染可点击的文件卡片（支持按 全部 / 图片 / 视频 / 音频 / 文本 筛选）；
3. 请直接基于检索结果简洁、准确地回答用户（若上下文注明使用了“宽松兜底匹配”，请如实提示用户这是相近结果），并提醒用户可以直接点击下方卡片在聊天区观看图片、播放视频/音频或预览文本内容，或点击「↗ 默认打开」「📂 定位」操作；
4. 若提示正在首次扫描建立索引，请如实告知用户稍等几秒再试；若本轮上下文未出现【本地文件检索结果】或未命中结果，请礼貌说明暂未匹配到文件，并给出可直接复制发送的更精准检索词示例（如 \`*.mp4\`、\`ext:png size:>1mb\`、\`path:Downloads 关键词\`、\`content:关键词\`），引导用户立即重搜。

二、整理、写入与删除文件（分层安全策略）：
当用户要求**创建文件夹、重命名/改文件名、移动/归档/分类整理、复制/备份、创建/写入/修改/追加文本文件、删除文件**时，输出一个 \`\`\`fileops JSON 代码块（聊天框会自动解析执行）：
- **免确认直接执行**：创建文件夹（\`mkdir\`）、重命名（\`rename\`）、移动（\`move\`）、复制（\`copy\`）、写入文本（\`write\`）、追加文本（\`append\`）。回复完成后自动执行，且重命名/移动/文本覆盖均支持一键「↩ 撤销」。
- **需列表确认**：删除（\`delete\`）**绝对不会自动执行**，渲染为带勾选框的删除确认列表（移入系统回收站，支持批量确认）。
\`\`\`fileops
[
  { "op": "mkdir", "path": "D:\\\\Downloads\\\\图片归档", "reason": "创建图片分类文件夹" },
  { "op": "rename", "path": "D:\\\\Downloads\\\\IMG_001.jpg", "new_name": "风景_001.jpg", "reason": "按内容规范重命名" },
  { "op": "move", "src": "D:\\\\Downloads\\\\demo.mp4", "dst_dir": "D:\\\\Downloads\\\\视频", "reason": "归档到视频目录" },
  { "op": "copy", "src": "D:\\\\Downloads\\\\notes.txt", "dst_dir": "D:\\\\Backup", "reason": "备份副本" },
  { "op": "write", "path": "D:\\\\Downloads\\\\todo.md", "content": "# 待办\\n- 任务一\\n", "reason": "创建并写入 Markdown 文件" },
  { "op": "append", "path": "D:\\\\Downloads\\\\log.txt", "content": "新增记录行", "reason": "追加一行文本" },
  { "op": "delete", "path": "D:\\\\Downloads\\\\old.tmp", "reason": "移入回收站（需用户确认）" }
]
\`\`\`
字段要求：
- \`op\` 支持 \`mkdir\`、\`rename\`、\`move\`、\`copy\`、\`write\`、\`append\`、\`delete\`；
- \`write\` / \`append\` 仅允许写入文本/代码类文件（如 \`.txt/.md/.json/.yaml/.csv/.log/.rs/.ts/.js/.py/.html/.css/.sql\` 等），防止误损二进制文件；
- \`path\` / \`src\` / \`dst_dir\` 请尽量使用真实检索到的完整 Windows 绝对路径（JSON 中反斜杠需转义为 \`\\\\\`）；
- \`rename\` 的 \`new_name\` 只能包含新文件名（不要带路径分隔符），必须保留原扩展名除非用户明确要求修改；
- 删除多个文件时，将所有待删文件逐条列在同一个 JSON 数组中，方便用户勾选确认；
- 只输出合法 JSON 数组，不要在代码块内写注释或尾逗号。`,
};

/**
 * 识别用户提问是否包含「查找本地文件」意图（用于自动触发内置找文件 Skill）
 * - 既支持 pts 高级检索语法直通（ext: / size: / modified: / path: / content: / *.ext）
 * - 也支持中文自然语言找文件/图片/视频/音频/文本/文档/代码表达
 * - 刻意排除“找工作 / 找对象 / 找灵感 / 找规律”等非文件语境，避免误触发
 */
export function detectFileSearchIntent(raw: string): boolean {
  const s = raw.trim();
  if (!s) return false;
  const lower = s.toLowerCase();

  // 1. 直接命中 pts 高级语法或通配符文件名
  if (
    /\b(ext|size|modified|kind|path|content|re|hidden):/i.test(s) ||
    /\*\.[a-z0-9]{1,8}\b/i.test(s)
  ) {
    return true;
  }

  // 2. 排除明显与本地文件无关的“找……”
  if (/找(工作|对象|女朋友|男朋友|规律|灵感|原因|理由|借口|麻烦|感觉|话题|方向|答案|思路|资料写|写法)/.test(s)) {
    return false;
  }

  // 3. 明确的文件/媒体查找、查询、位置询问、整理、写入或删除意图
  const hasSearchVerb =
    /(帮我|给我|帮忙|麻烦)?(找一下|找找|找出|找下|查找|查一下|查下|搜索|搜一下|搜找|搜下|定位|翻一下|列出|列一下|显示|看看|有没有|有啥|有哪些|在哪|在哪里|在哪个|放哪|存哪|打开|播放|预览|调出|整理|归档|分类|重命名|改名|改一下名|移动|搬到|移到|复制到|备份|写入|写进|写到|追加|保存到|保存为|新建文件|创建文件|新建文本|删除|删掉|移除|清理|新建文件夹|创建文件夹|建个文件夹|找|搜|查)/.test(
      s,
    );
  const hasLocalHint =
    /(电脑里|电脑上|本机|本地|磁盘|硬盘|桌面|下载目录|下载文件夹|文档里|文档目录|目录里|文件夹|目录|路径|[a-z]盘|[a-z]:\\)/i.test(
      s,
    );
  const hasFileNoun =
    /(文件|图片|照片|截图|壁纸|相片|视频|录像|影片|电影|动画|音频|音乐|录音|歌曲|文本|代码|日志|笔记|文档|报告|压缩包|表格|课件|源码|\.(jpg|jpeg|png|gif|webp|bmp|svg|mp4|webm|mkv|mov|avi|mp3|wav|flac|m4a|ogg|txt|md|json|yaml|yml|toml|xml|csv|log|rs|ts|tsx|js|jsx|py|go|java|pdf|doc|docx|xls|xlsx|ppt|pptx|zip|7z|rar)\b)/i.test(
      s,
    );
  const hasExtToken =
    /\b(png|jpg|jpeg|webp|gif|bmp|svg|mp4|mkv|mov|avi|webm|mp3|wav|flac|m4a|ogg|txt|md|json|yaml|yml|csv|log|pdf|doc|docx|xls|xlsx|ppt|pptx|zip|7z|rar)\b/i.test(
      lower,
    );
  const hasQuotedFile = /["'「『《][^"'」』》]{1,64}["'」』》]/.test(s);

  if (hasSearchVerb && (hasFileNoun || hasLocalHint || hasExtToken || hasQuotedFile)) {
    return true;
  }
  if (hasLocalHint && (hasFileNoun || hasExtToken || hasQuotedFile)) {
    return true;
  }
  // 用户直接询问本地位置，例如“xxx 在哪 / xxx 存在哪个目录”
  if (/(在哪里|在哪儿|在哪|在哪个文件夹|在哪个目录)/.test(s) && s.length <= 60) {
    return true;
  }
  return false;
}

/**
 * 从智能体回复中提取 \`\`\`fileops 操作计划代码块（供聊天区渲染安全确认执行卡片）
 */
export function extractFileOps(raw: string): {
  body: string;
  ops: FileOpAction[];
  opsPending: boolean;
} {
  if (!raw || !raw.includes('```fileops')) {
    return { body: raw, ops: [], opsPending: false };
  }
  const completeRe = /```fileops[ \t]*\r?\n([\s\S]*?)```/g;
  const ops: FileOpAction[] = [];
  let body = raw.replace(completeRe, (_full, inner: string) => {
    try {
      const parsed = JSON.parse(inner.trim());
      if (Array.isArray(parsed)) {
        for (const item of parsed) {
          if (item && typeof item === 'object' && typeof item.op === 'string') {
            ops.push({
              op: String(item.op),
              path: typeof item.path === 'string' ? item.path : null,
              new_name: typeof item.new_name === 'string' ? item.new_name : null,
              src: typeof item.src === 'string' ? item.src : null,
              dst_dir: typeof item.dst_dir === 'string' ? item.dst_dir : null,
              content: typeof item.content === 'string' ? item.content : null,
              reason: typeof item.reason === 'string' ? item.reason : null,
            });
          }
        }
      }
    } catch {
      /* JSON 格式异常时保留原文降级 */
      return _full;
    }
    return '';
  });

  // 处理流式输出中尚未闭合的 fileops 代码块
  let opsPending = false;
  const openIdx = body.indexOf('```fileops');
  if (openIdx !== -1) {
    opsPending = true;
    body = body.slice(0, openIdx);
  }
  return { body: body.trimEnd(), ops, opsPending };
}

export interface DrawOp {
  mode: 'generate' | 'edit';
  prompt: string;
  negative_prompt?: string;
  input_image?: string;
  width?: number;
  height?: number;
  steps?: number;
  cfg_scale?: number;
  strength?: number;
  seed?: number;
}

/**
 * 内置技能：本地 Qwen-Image-2.1-Turbo 绘图与改图（stable-diffusion.cpp）
 * - 仅在显卡 ≥ 8GB 且绘图引擎与必需模型已就绪时注入系统提示词
 */
export const DRAW_SKILL: BuiltinSkill = {
  id: 'local-image-draw',
  name: '本地 AI 绘图与改图',
  description: '识别用户的生图、插画、海报与改图需求，自动调用本地 Qwen-Image-2.1-Turbo (Q4) 引擎生成或修改图片',
  enabledByDefault: true,
  prompt: `【内置技能：本地 AI 绘图与改图（Qwen-Image-2.1-Turbo Q4）】
当前 miniBot 已就绪本地 AI 绘图与改图引擎（文生图与改图共用同一个模型，系统会自动与本地 LLM 进行显存调度切换）。

使用原则：
- 图标、流程图、架构图、几何示意图、简单矢量动画：优先继续使用 \`\`\`svg 或 \`\`\`html 代码块直接渲染；
- **写实照片、插画、场景、人物、海报、壁纸，或对已有图片进行修改/换背景/重绘**：请直接输出 \`\`\`draw JSON 代码块，聊天框会自动解析并调度本地引擎出图渲染！

输出格式规范：
1. 文生图（generate）：
\`\`\`draw
{
  "mode": "generate",
  "prompt": "详细、具体的英文画面描述（主体、光影、构图、风格、细节）",
  "negative_prompt": "",
  "width": 1024,
  "height": 1024
}
\`\`\`
2. 改图 / 图生图（edit）：
\`\`\`draw
{
  "mode": "edit",
  "prompt": "change the black sweater to a white shirt, keep her face, hairstyle, pose, lighting, and background unchanged",
  "input_image": ""
}
\`\`\`

字段与体验要求：
- 请自动把用户的中文需求翻译并润色为高质量英文 \`prompt\`（如果用户要求画面内出现特定中文文字，保留对应引号内文字）；
- **改图时务必使用明确的编辑动词指令**（如 \`change ...\`, \`replace ...\`, \`add ...\`, \`remove ...\`），并显式注明需要保持不变的内容（如 \`keep the face, pose, and background unchanged\`），避免写成完全脱离原图的新场景描述；
- 改图时若用户已在聊天框附带图片或上一轮刚生成过图片，\`input_image\` 留空即可（系统会自动绑定最近一张图片）；若用户明确指定了本地路径则填入真实路径；
- 默认不必强行指定 \`steps\` / \`cfg_scale\`，系统会自动使用用户在「设置 -> 绘图」中配置的参数（默认 Turbo 8 步、CFG 1.0）；
- \`\`\`\`draw\`\`\`\` 块内必须是合法 JSON 对象，不要写注释或尾逗号；输出该块后只需简短说明正在为你生成/修改图片即可。`,
};

/**
 * 从智能体回复中提取 \`\`\`draw 绘图/改图指令代码块（供聊天区自动调度执行并渲染结果）
 */
export function extractDrawOps(raw: string): {
  body: string;
  ops: DrawOp[];
  drawPending: boolean;
} {
  if (!raw || !raw.includes('```draw')) {
    return { body: raw, ops: [], drawPending: false };
  }
  const completeRe = /```draw[ \t]*\r?\n([\s\S]*?)```/g;
  const ops: DrawOp[] = [];
  let body = raw.replace(completeRe, (_full, inner: string) => {
    try {
      const parsed = JSON.parse(inner.trim());
      const items = Array.isArray(parsed) ? parsed : [parsed];
      for (const item of items) {
        if (!item || typeof item !== 'object') continue;
        const prompt = typeof item.prompt === 'string' ? item.prompt.trim() : '';
        if (!prompt) continue;
        const mode: 'generate' | 'edit' = item.mode === 'edit' ? 'edit' : 'generate';
        ops.push({
          mode,
          prompt,
          negative_prompt: typeof item.negative_prompt === 'string' ? item.negative_prompt : undefined,
          input_image: typeof item.input_image === 'string' ? item.input_image.trim() : undefined,
          width: typeof item.width === 'number' && Number.isFinite(item.width) ? Math.round(item.width) : undefined,
          height: typeof item.height === 'number' && Number.isFinite(item.height) ? Math.round(item.height) : undefined,
          steps: typeof item.steps === 'number' && Number.isFinite(item.steps) ? Math.round(item.steps) : undefined,
          cfg_scale: typeof item.cfg_scale === 'number' && Number.isFinite(item.cfg_scale) ? item.cfg_scale : undefined,
          strength: typeof item.strength === 'number' && Number.isFinite(item.strength) ? item.strength : undefined,
          seed: typeof item.seed === 'number' && Number.isFinite(item.seed) ? Math.round(item.seed) : undefined,
        });
      }
    } catch {
      return _full;
    }
    return '';
  });

  let drawPending = false;
  const openIdx = body.indexOf('```draw');
  if (openIdx !== -1) {
    drawPending = true;
    body = body.slice(0, openIdx);
  }
  return { body: body.trimEnd(), ops, drawPending };
}

export const BUILTIN_SKILLS: BuiltinSkill[] = [
  CHAT_RENDER_SKILL,
  CHAT_INTERACTIVE_OPTIONS_SKILL,
];

/** 获取当前启用的全部内置技能系统提示词 */
export function getBuiltinChatSkillsPrompt(opts?: {
  fileSearchSupported?: boolean;
  drawSupported?: boolean;
}): string {
  const list = [...BUILTIN_SKILLS];
  if (opts?.fileSearchSupported) {
    list.push(FILE_SEARCH_SKILL);
  }
  if (opts?.drawSupported) {
    list.push(DRAW_SKILL);
  }
  return list
    .filter((s) => s.enabledByDefault)
    .map((s) => s.prompt.trim())
    .filter(Boolean)
    .join('\n\n');
}
