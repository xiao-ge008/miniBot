// miniBot 内置技能注册表（自动注入智能体系统提示词，让模型掌握聊天框原生能力）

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

export const BUILTIN_SKILLS: BuiltinSkill[] = [
  CHAT_RENDER_SKILL,
  CHAT_INTERACTIVE_OPTIONS_SKILL,
];

/** 获取当前启用的全部内置技能系统提示词 */
export function getBuiltinChatSkillsPrompt(): string {
  return BUILTIN_SKILLS.filter((s) => s.enabledByDefault)
    .map((s) => s.prompt.trim())
    .filter(Boolean)
    .join('\n\n');
}
