import { convertFileSrc } from '@tauri-apps/api/core';
import type { KbSearchHit } from './types';

// 富媒体增强 Markdown 渲染（零依赖）：
// 支持标题、粗斜体、行内代码、代码块、列表、引用、表格、链接、知识库角标、
// SVG 实时矢量渲染、HTML 沙箱交互渲染、安全内联 HTML、图片/音频/视频标签渲染

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function escAttr(s: string): string {
  return esc(s).replace(/"/g, '&quot;').replace(/'/g, '&#39;');
}

/** 规范化并校验媒体 URL（支持 http/https/data/blob/相对路径/本地绝对路径） */
export function sanitizeMediaUrl(raw: string, allowData = true): string {
  const s = (raw || '').trim();
  if (!s) return '';
  const lower = s.toLowerCase();
  if (lower.startsWith('javascript:') || lower.startsWith('vbscript:')) return '';
  if (lower.startsWith('http://') || lower.startsWith('https://') || lower.startsWith('blob:') || s.startsWith('/')) {
    return s;
  }
  if (allowData && lower.startsWith('data:')) {
    if (/^data:(image|audio|video)\/[a-z0-9.+-]+;base64,/i.test(s) || /^data:image\/svg\+xml/i.test(s)) {
      return s;
    }
    return '';
  }
  // 本地文件路径（Windows 盘符 / file:// / Unix 绝对路径）转为 Tauri asset URL
  let filePath = s;
  if (lower.startsWith('file:///')) {
    filePath = decodeURIComponent(s.slice(8));
  } else if (lower.startsWith('file://')) {
    filePath = decodeURIComponent(s.slice(7));
  }
  if (/^[a-zA-Z]:[\\/]/.test(filePath) || filePath.startsWith('\\\\')) {
    try {
      return convertFileSrc(filePath);
    } catch {
      return '';
    }
  }
  return '';
}

/** 安全消毒 SVG 源码：移除脚本与事件属性，保留所有矢量绘图与动画元素 */
function sanitizeSvg(raw: string): string {
  return raw
    .replace(/<script\b[^>]*>[\s\S]*?<\/script>/gi, '')
    .replace(/<foreignObject\b[^>]*>[\s\S]*?<\/foreignObject>/gi, '')
    .replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, '')
    .replace(/(?:xlink:)?href\s*=\s*(?:"\s*javascript:[^"]*"|'\s*javascript:[^']*')/gi, '');
}

/** 生成稳定短哈希，避免流式/重渲染时 iframe ID 频繁抖动 */
function shortHash(str: string): string {
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return (h >>> 0).toString(36);
}

/** 构建 SVG 可视化预览卡片（支持 预览/源码 切换、复制、下载） */
function renderSvgCard(rawSvg: string): string {
  const cleanSvg = sanitizeSvg(rawSvg.trim());
  return `<div class="rich-card rich-svg" data-rich-kind="svg">
  <div class="rich-bar">
    <span class="rich-badge">🎨 SVG 图形</span>
    <div class="rich-tabs">
      <button type="button" class="rich-tab-btn active" data-rich-tab="preview">预览</button>
      <button type="button" class="rich-tab-btn" data-rich-tab="code">源码</button>
    </div>
    <div class="rich-ops">
      <button type="button" class="rich-op-btn" data-rich-action="copy" title="复制 SVG 源码">复制</button>
      <button type="button" class="rich-op-btn" data-rich-action="download" title="下载 .svg 文件">下载</button>
    </div>
  </div>
  <div class="rich-pane rich-pane-preview">
    <div class="rich-svg-stage">${cleanSvg}</div>
  </div>
  <div class="rich-pane rich-pane-code" hidden>
    <pre><code>${esc(rawSvg.trim())}</code></pre>
  </div>
  <textarea class="rich-raw-store" hidden>${esc(rawSvg.trim())}</textarea>
</div>`;
}

/** 构建 HTML 沙箱交互预览卡片（支持 CSS/Canvas/轻量 JS、预览/源码 切换、复制、下载） */
function renderHtmlCard(rawHtml: string): string {
  const trimmed = rawHtml.trim();
  const frameId = `rf_${shortHash(trimmed)}`;
  const isFullDoc = /<!doctype\s+html|<html[\s>]/i.test(trimmed);
  const autoResizeScript = `<script>
(function(){
  function postH(){
    try{
      var b=document.body,d=document.documentElement;
      var h=Math.max(b?b.scrollHeight:0,d?d.scrollHeight:0,b?b.offsetHeight:0);
      if(h>0) parent.postMessage({type:'mb-rich-height',id:'${frameId}',height:h},'*');
    }catch(e){}
  }
  window.addEventListener('load',postH);
  window.addEventListener('resize',postH);
  if(typeof ResizeObserver!=='undefined'){
    new ResizeObserver(postH).observe(document.documentElement);
  }
  setTimeout(postH,60);
  setTimeout(postH,300);
})();
</script>`;

  const baseStyle = `<style>
html,body{margin:0;padding:12px;box-sizing:border-box;font-family:system-ui,-apple-system,'Segoe UI','PingFang SC','Microsoft YaHei',sans-serif;font-size:14px;line-height:1.6;color:#e5e7eb;background:transparent;}
*,*::before,*::after{box-sizing:border-box;}
img,svg,video,canvas{max-width:100%;height:auto;}
a{color:#78a9ef;}
@media (prefers-color-scheme: light){
  html,body{color:#171717;}
  a{color:#245fbd;}
}
</style>`;

  let srcdoc: string;
  if (isFullDoc) {
    srcdoc = trimmed.includes('</body>')
      ? trimmed.replace('</body>', `${autoResizeScript}</body>`)
      : `${trimmed}${autoResizeScript}`;
  } else {
    srcdoc = `<!DOCTYPE html><html><head><meta charset="utf-8">${baseStyle}</head><body>${trimmed}${autoResizeScript}</body></html>`;
  }

  return `<div class="rich-card rich-html" data-rich-kind="html">
  <div class="rich-bar">
    <span class="rich-badge">🧩 HTML 预览</span>
    <div class="rich-tabs">
      <button type="button" class="rich-tab-btn active" data-rich-tab="preview">预览</button>
      <button type="button" class="rich-tab-btn" data-rich-tab="code">源码</button>
    </div>
    <div class="rich-ops">
      <button type="button" class="rich-op-btn" data-rich-action="copy" title="复制 HTML 源码">复制</button>
      <button type="button" class="rich-op-btn" data-rich-action="download" title="下载 .html 文件">下载</button>
    </div>
  </div>
  <div class="rich-pane rich-pane-preview">
    <iframe
      class="rich-html-frame"
      data-rich-frame-id="${frameId}"
      sandbox="allow-scripts"
      srcdoc="${escAttr(srcdoc)}"
      loading="lazy"
      title="HTML 预览"
    ></iframe>
  </div>
  <div class="rich-pane rich-pane-code" hidden>
    <pre><code>${esc(trimmed)}</code></pre>
  </div>
  <textarea class="rich-raw-store" hidden>${esc(trimmed)}</textarea>
</div>`;
}

/** 渲染单个安全 <img> 标签 */
function renderSafeImg(src: string, alt = '', width = '', height = ''): string {
  const safeSrc = sanitizeMediaUrl(src, true);
  if (!safeSrc) return '';
  const wAttr = width && /^\d+(%|px)?$/.test(width) ? ` width="${escAttr(width)}"` : '';
  const hAttr = height && /^\d+(%|px)?$/.test(height) ? ` height="${escAttr(height)}"` : '';
  return `<span class="md-img-wrap"><img class="md-img" src="${escAttr(safeSrc)}" alt="${escAttr(alt)}" title="${escAttr(alt || '点击放大查看图片')}" loading="lazy"${wAttr}${hAttr} /></span>`;
}

/** 渲染安全 <audio> 播放器 */
function renderSafeAudio(rawTag: string): string {
  const srcAttr = rawTag.match(/\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
  const directSrc = sanitizeMediaUrl(srcAttr?.[1] || srcAttr?.[2] || '', true);
  const sources: string[] = [];
  const sourceRe = /<source\b([^>]*)>/gi;
  let m: RegExpExecArray | null;
  while ((m = sourceRe.exec(rawTag)) !== null) {
    const sMatch = m[1].match(/\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
    const tMatch = m[1].match(/\btype\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
    const sUrl = sanitizeMediaUrl(sMatch?.[1] || sMatch?.[2] || '', true);
    if (sUrl) {
      const tAttr = tMatch?.[1] || tMatch?.[2] ? ` type="${escAttr(tMatch[1] || tMatch[2])}"` : '';
      sources.push(`<source src="${escAttr(sUrl)}"${tAttr} />`);
    }
  }
  if (!directSrc && sources.length === 0) return esc(rawTag);
  const loopAttr = /\bloop\b/i.test(rawTag) ? ' loop' : '';
  const srcPart = directSrc ? ` src="${escAttr(directSrc)}"` : '';
  return `<div class="md-audio-wrap"><audio class="md-audio" controls preload="metadata"${loopAttr}${srcPart}>${sources.join('')}您的浏览器不支持音频播放</audio></div>`;
}

/** 渲染安全 <video> 播放器 */
function renderSafeVideo(rawTag: string): string {
  const openTag = rawTag.match(/<video\b([^>]*)>/i)?.[1] ?? '';
  const srcAttr = openTag.match(/\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
  const posterAttr = openTag.match(/\bposter\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
  const directSrc = sanitizeMediaUrl(srcAttr?.[1] || srcAttr?.[2] || '', true);
  const posterUrl = sanitizeMediaUrl(posterAttr?.[1] || posterAttr?.[2] || '', true);
  const sources: string[] = [];
  const sourceRe = /<source\b([^>]*)>/gi;
  let m: RegExpExecArray | null;
  while ((m = sourceRe.exec(rawTag)) !== null) {
    const sMatch = m[1].match(/\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
    const tMatch = m[1].match(/\btype\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
    const sUrl = sanitizeMediaUrl(sMatch?.[1] || sMatch?.[2] || '', true);
    if (sUrl) {
      const tAttr = tMatch?.[1] || tMatch?.[2] ? ` type="${escAttr(tMatch[1] || tMatch[2])}"` : '';
      sources.push(`<source src="${escAttr(sUrl)}"${tAttr} />`);
    }
  }
  if (!directSrc && sources.length === 0) return esc(rawTag);
  const loopAttr = /\bloop\b/i.test(openTag) ? ' loop' : '';
  const mutedAttr = /\bmuted\b/i.test(openTag) ? ' muted' : '';
  const posterPart = posterUrl ? ` poster="${escAttr(posterUrl)}"` : '';
  const srcPart = directSrc ? ` src="${escAttr(directSrc)}"` : '';
  return `<div class="md-video-wrap"><video class="md-video" controls playsinline preload="metadata"${loopAttr}${mutedAttr}${posterPart}${srcPart}>${sources.join('')}您的浏览器不支持视频播放</video></div>`;
}

/** 允许的安全内联/结构 HTML 标签白名单 */
const SAFE_HTML_TAGS = new Set([
  'b', 'i', 'u', 's', 'del', 'ins', 'em', 'strong', 'small', 'mark', 'kbd', 'sub', 'sup',
  'br', 'hr', 'span', 'div', 'p', 'details', 'summary', 'figure', 'figcaption',
  'table', 'thead', 'tbody', 'tr', 'th', 'td', 'ul', 'ol', 'li', 'blockquote', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6',
  'a', 'center', 'font', 'progress', 'meter',
]);

/** 清洗单个白名单 HTML 标签的属性，拦截事件与危险协议 */
function sanitizeAllowedTag(fullTag: string, isClose: boolean, tagName: string, attrs: string): string {
  const lower = tagName.toLowerCase();
  if (!SAFE_HTML_TAGS.has(lower)) return esc(fullTag);
  if (isClose) return `</${lower}>`;
  const selfClose = /\/\s*>$/.test(fullTag) ? ' /' : '';
  if (!attrs.trim()) return `<${lower}${selfClose}>`;

  const allowedAttrs = new Set([
    'style', 'title', 'open', 'align', 'colspan', 'rowspan', 'width', 'height',
    'color', 'size', 'value', 'max', 'min', 'href', 'target', 'rel',
  ]);
  const safeParts: string[] = [];
  const attrRe = /([a-zA-Z0-9_-]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
  let am: RegExpExecArray | null;
  while ((am = attrRe.exec(attrs)) !== null) {
    const k = am[1].toLowerCase();
    const v = am[2] ?? am[3] ?? am[4] ?? '';
    if (!allowedAttrs.has(k)) continue;
    if (k === 'href') {
      const safeHref = sanitizeMediaUrl(v, false);
      if (!safeHref) continue;
      safeParts.push(`href="${escAttr(safeHref)}" target="_blank" rel="noopener noreferrer"`);
      continue;
    }
    if (k === 'style') {
      // 过滤 expression / url(javascript:) 等危险 CSS
      const cleanStyle = v.replace(/expression\s*\(|javascript:|behavior\s*:|@import/gi, '');
      safeParts.push(`style="${escAttr(cleanStyle)}"`);
      continue;
    }
    if (k === 'open') {
      safeParts.push('open');
      continue;
    }
    safeParts.push(`${k}="${escAttr(v)}"`);
  }
  return `<${lower}${safeParts.length ? ' ' + safeParts.join(' ') : ''}${selfClose}>`;
}

function inline(s: string, kbHits?: KbSearchHit[] | null): string {
  // 1. 提取受保护的片段（行内代码、Markdown 图片、安全多媒体/HTML 标签），避免被后续正则破坏
  const tokens: string[] = [];
  const stash = (html: string) => {
    const idx = tokens.length;
    tokens.push(html);
    return `\u0000TK${idx}\u0000`;
  };

  let work = s;

  // 行内代码优先保护，防止代码里的 <svg>/<img> 被误渲染
  work = work.replace(/`([^`]+)`/g, (_, code: string) => stash(`<code>${esc(code)}</code>`));

  // 行内 <svg ...>...</svg>
  work = work.replace(/<svg\b[\s\S]*?<\/svg>/gi, (m) => stash(renderSvgCard(m)));

  // 行内 <audio ...>...</audio> 或自闭合 <audio .../>
  work = work.replace(/<audio\b[^>]*>[\s\S]*?<\/audio>|<audio\b[^>]*\/?>/gi, (m) => stash(renderSafeAudio(m)));

  // 行内 <video ...>...</video> 或自闭合 <video .../>
  work = work.replace(/<video\b[^>]*>[\s\S]*?<\/video>|<video\b[^>]*\/?>/gi, (m) => stash(renderSafeVideo(m)));

  // 行内 <img ...>
  work = work.replace(/<img\b([^>]*)\/?>/gi, (full, attrs: string) => {
    const srcM = attrs.match(/\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)')/i);
    const altM = attrs.match(/\balt\s*=\s*(?:"([^"]*)"|'([^']*)')/i);
    const wM = attrs.match(/\bwidth\s*=\s*(?:"([^"]*)"|'([^']*)'|(\d+))/i);
    const hM = attrs.match(/\bheight\s*=\s*(?:"([^"]*)"|'([^']*)'|(\d+))/i);
    const html = renderSafeImg(
      srcM?.[1] || srcM?.[2] || '',
      altM?.[1] ?? altM?.[2] ?? '',
      wM?.[1] || wM?.[2] || wM?.[3] || '',
      hM?.[1] || hM?.[2] || hM?.[3] || '',
    );
    return html ? stash(html) : full;
  });

  // Markdown 图片：![alt](url)
  work = work.replace(/!\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g, (full, alt: string, url: string) => {
    const html = renderSafeImg(url, alt);
    return html ? stash(html) : full;
  });

  // 安全内联 HTML 标签（如 <br>, <details>, <summary>, <span style="...">, <kbd>, <mark>, <u> 等）
  work = work.replace(/<(\/)?([a-zA-Z][a-zA-Z0-9]*)(\s[^<>]*)?\/?>/g, (full, slash: string, tag: string, attrs: string) => {
    if (!SAFE_HTML_TAGS.has(tag.toLowerCase())) return full;
    return stash(sanitizeAllowedTag(full, Boolean(slash), tag, attrs ?? ''));
  });

  // 2. 转义剩余普通文本并应用 Markdown 行内格式
  let res = esc(work)
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
    .replace(/(^|[^*])\*([^*\s][^*]*)\*/g, '$1<em>$2</em>')
    .replace(/~~([^~]+)~~/g, '<del>$1</del>')
    .replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/g, '<a href="$2" target="_blank" rel="noopener noreferrer">$1</a>');

  // 将 [1]、[2] 等引用角标渲染为带交互的高亮可点击链接
  if (kbHits && kbHits.length > 0) {
    res = res.replace(/\[(\d+)\]/g, (match, numStr) => {
      const idx = parseInt(numStr, 10) - 1;
      const hit = kbHits[idx];
      if (hit) {
        const tip = `📄 来源：《${hit.title || '文档'}》- ${hit.relative_path || ''} (第 ${hit.line_start || 1}-${hit.line_end || 1} 行)\n点击直接打开原文`;
        return `<a href="javascript:void(0)" class="kb-cite-link" data-cite-idx="${numStr}" title="${escAttr(tip)}">[${numStr}]</a>`;
      }
      return match;
    });
  }

  // 3. 还原受保护的富媒体/HTML 片段
  res = res.replace(/\u0000TK(\d+)\u0000/g, (_, idxStr: string) => tokens[Number(idxStr)] ?? '');
  return res;
}

export function renderMarkdown(src: string, kbHits?: KbSearchHit[] | null): string {
  const lines = src.replace(/\r/g, '').split('\n');
  const out: string[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();

    // 1. 围栏代码块（支持 svg / html 实时可视化渲染，兼容未标注语言的纯 <svg> 代码块）
    if (trimmed.startsWith('```')) {
      const lang = trimmed.slice(3).trim().toLowerCase().split(/\s+/)[0] ?? '';
      const buf: string[] = [];
      i++;
      let closed = false;
      while (i < lines.length) {
        if (lines[i].trim().startsWith('```')) {
          closed = true;
          i++;
          break;
        }
        buf.push(lines[i++]);
      }
      const code = buf.join('\n');
      const codeTrim = code.trim();
      const looksLikeSvg =
        (lang === 'svg' || ((lang === '' || lang === 'xml') && /^<svg[\s>]/i.test(codeTrim))) &&
        /<\/svg>\s*$/i.test(codeTrim);
      const looksLikeHtml = lang === 'html' || lang === 'htm';

      if (looksLikeSvg && closed) {
        out.push(renderSvgCard(codeTrim));
      } else if (looksLikeHtml && closed && codeTrim.length > 0) {
        out.push(renderHtmlCard(codeTrim));
      } else if (!closed && (lang === 'svg' || lang === 'html' || lang === 'htm' || /^<svg[\s>]/i.test(codeTrim))) {
        const label = lang === 'html' || lang === 'htm' ? 'HTML' : 'SVG';
        out.push(
          `<div class="rich-card rich-pending"><div class="rich-bar"><span class="rich-badge">⏳ 正在生成 ${label}，完成后自动渲染…</span></div><pre><code>${esc(code)}</code></pre></div>`,
        );
      } else {
        const langBadge = lang ? `<div class="code-lang-tag">${esc(lang)}</div>` : '';
        out.push(`<div class="md-code-wrap">${langBadge}<pre><code>${esc(code)}</code></pre></div>`);
      }
      continue;
    }

    // 2. 裸多行 <svg ...>...</svg> 块
    if (/^<svg\b/i.test(trimmed)) {
      const buf: string[] = [line];
      let closed = /<\/svg>/i.test(line);
      i++;
      while (!closed && i < lines.length) {
        buf.push(lines[i]);
        if (/<\/svg>/i.test(lines[i])) closed = true;
        i++;
      }
      const block = buf.join('\n');
      if (closed) {
        out.push(renderSvgCard(block));
      } else {
        out.push(
          `<div class="rich-card rich-pending"><div class="rich-bar"><span class="rich-badge">⏳ 正在绘制 SVG…</span></div><pre><code>${esc(block)}</code></pre></div>`,
        );
      }
      continue;
    }

    // 3. 裸多行 <audio ...>...</audio> 或 <video ...>...</video> 块
    if (/^<(audio|video)\b/i.test(trimmed)) {
      const tag = trimmed.match(/^<(audio|video)\b/i)![1].toLowerCase();
      const closeRe = new RegExp(`</${tag}>`, 'i');
      const buf: string[] = [line];
      let closed = closeRe.test(line) || /\/>\s*$/.test(trimmed);
      i++;
      while (!closed && i < lines.length) {
        buf.push(lines[i]);
        if (closeRe.test(lines[i])) closed = true;
        i++;
      }
      const block = buf.join('\n');
      out.push(tag === 'audio' ? renderSafeAudio(block) : renderSafeVideo(block));
      continue;
    }

    // 4. 水平分割线
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      out.push('<hr />');
      i++;
      continue;
    }

    // 5. 表格
    if (/^\s*\|.*\|\s*$/.test(line) && i + 1 < lines.length && /^\s*\|?\s*:?-{2,}/.test(lines[i + 1])) {
      const row = (l: string) => l.trim().replace(/^\||\|$/g, '').split('|').map((c) => inline(c.trim(), kbHits));
      const head = row(line);
      i += 2;
      const body: string[][] = [];
      while (i < lines.length && /^\s*\|.*\|\s*$/.test(lines[i])) body.push(row(lines[i++]));
      out.push(
        `<table><thead><tr>${head.map((h) => `<th>${h}</th>`).join('')}</tr></thead><tbody>${body
          .map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join('')}</tr>`)
          .join('')}</tbody></table>`,
      );
      continue;
    }

    // 6. 标题
    const h = line.match(/^(#{1,6})\s+(.*)$/);
    if (h) {
      out.push(`<h${h[1].length}>${inline(h[2], kbHits)}</h${h[1].length}>`);
      i++;
      continue;
    }

    // 7. 无序列表
    if (/^\s*[-*+]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*+]\s+/.test(lines[i])) items.push(inline(lines[i++].replace(/^\s*[-*+]\s+/, ''), kbHits));
      out.push(`<ul>${items.map((x) => `<li>${x}</li>`).join('')}</ul>`);
      continue;
    }

    // 8. 有序列表
    if (/^\s*\d+[.)]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i])) items.push(inline(lines[i++].replace(/^\s*\d+[.)]\s+/, ''), kbHits));
      out.push(`<ol>${items.map((x) => `<li>${x}</li>`).join('')}</ol>`);
      continue;
    }

    // 9. 引用块
    if (line.startsWith('>')) {
      const buf: string[] = [];
      while (i < lines.length && lines[i].startsWith('>')) buf.push(inline(lines[i++].replace(/^>\s?/, ''), kbHits));
      out.push(`<blockquote>${buf.join('<br>')}</blockquote>`);
      continue;
    }

    if (trimmed === '') {
      i++;
      continue;
    }

    // 10. 普通段落
    const para: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !/^(\s*```|#{1,6}\s|\s*[-*+]\s|\s*\d+[.)]\s|>|\s*<(svg|audio|video)\b)/i.test(lines[i])
    ) {
      para.push(inline(lines[i++], kbHits));
    }
    if (para.length === 0) {
      out.push(`<p>${inline(lines[i++], kbHits)}</p>`);
    } else {
      out.push(`<p>${para.join('<br>')}</p>`);
    }
  }
  return out.join('');
}

export interface RichClickCallbacks {
  onCopy?: (text: string) => void;
  onPreviewImage?: (src: string, alt: string) => void;
}

/**
 * 统一处理富媒体卡片的点击交互（预览/源码切换、复制源码、下载 SVG/HTML、点击图片放大）
 * 返回 true 表示事件已被处理
 */
export function handleRichContentClick(e: MouseEvent, callbacks?: RichClickCallbacks): boolean {
  const el = e.target as HTMLElement | null;
  if (!el) return false;

  // 1. 预览 / 源码 标签页切换
  const tabBtn = el.closest<HTMLButtonElement>('.rich-tab-btn');
  if (tabBtn) {
    e.preventDefault();
    e.stopPropagation();
    const card = tabBtn.closest<HTMLElement>('.rich-card');
    const tab = tabBtn.dataset.richTab;
    if (card && tab) {
      card.querySelectorAll<HTMLButtonElement>('.rich-tab-btn').forEach((b) => {
        b.classList.toggle('active', b.dataset.richTab === tab);
      });
      const previewPane = card.querySelector<HTMLElement>('.rich-pane-preview');
      const codePane = card.querySelector<HTMLElement>('.rich-pane-code');
      if (previewPane) previewPane.hidden = tab !== 'preview';
      if (codePane) codePane.hidden = tab !== 'code';
    }
    return true;
  }

  // 2. 复制 / 下载 源码
  const opBtn = el.closest<HTMLButtonElement>('.rich-op-btn');
  if (opBtn) {
    e.preventDefault();
    e.stopPropagation();
    const card = opBtn.closest<HTMLElement>('.rich-card');
    const store = card?.querySelector<HTMLTextAreaElement>('.rich-raw-store');
    const raw = store?.value ?? '';
    const action = opBtn.dataset.richAction;
    if (!raw || !action) return true;

    if (action === 'copy') {
      if (callbacks?.onCopy) {
        callbacks.onCopy(raw);
      } else {
        navigator.clipboard?.writeText(raw).catch(() => {});
      }
      const oldText = opBtn.textContent;
      opBtn.textContent = '✓ 已复制';
      setTimeout(() => {
        opBtn.textContent = oldText || '复制';
      }, 1200);
    } else if (action === 'download') {
      const kind = card?.dataset.richKind === 'html' ? 'html' : 'svg';
      const mime = kind === 'html' ? 'text/html;charset=utf-8' : 'image/svg+xml;charset=utf-8';
      const blob = new Blob([raw], { type: mime });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `minibot-${kind}-${Date.now()}.${kind}`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    }
    return true;
  }

  // 3. 点击渲染出的图片放大查看
  const img = el.closest<HTMLImageElement>('img.md-img');
  if (img && callbacks?.onPreviewImage) {
    e.preventDefault();
    e.stopPropagation();
    callbacks.onPreviewImage(img.src, img.alt || '图片预览');
    return true;
  }

  return false;
}

/** 挂载 HTML 沙箱 iframe 自动高度调整监听，返回清理函数 */
export function attachRichFrameResizeListener(): () => void {
  const onMsg = (ev: MessageEvent) => {
    const data = ev.data;
    if (!data || data.type !== 'mb-rich-height' || typeof data.id !== 'string' || typeof data.height !== 'number') {
      return;
    }
    const clamped = Math.max(100, Math.min(640, Math.ceil(data.height) + 8));
    const frame = document.querySelector<HTMLIFrameElement>(`iframe[data-rich-frame-id="${CSS.escape(data.id)}"]`);
    if (frame) {
      frame.style.height = `${clamped}px`;
    }
  };
  window.addEventListener('message', onMsg);
  return () => window.removeEventListener('message', onMsg);
}

export interface ParsedInteractiveContent {
  /** 去除 options 块后的干净正文 */
  body: string;
  /** 解析出的互动选项列表（最多 5 项） */
  options: string[];
  /** 流式输出中是否正在生成 options 块 */
  optionsPending: boolean;
}

/**
 * 从 AI 回复正文中提取 ```options ... ```（或 ```choices / <options>）互动选项块
 * 流式输出尚未闭合时会返回 optionsPending=true 并隐藏未完成标签
 */
export function extractInteractiveOptions(raw: string): ParsedInteractiveContent {
  if (!raw) return { body: '', options: [], optionsPending: false };

  const src = raw.replace(/\r/g, '');
  const options: string[] = [];
  let optionsPending = false;

  const parseLines = (block: string) => {
    const seen = new Set<string>(options);
    for (const rawLine of block.split('\n')) {
      const cleaned = rawLine
        .trim()
        .replace(/^[-*+•▪▸►]\s+/, '')
        .replace(/^\d+[.)、]\s*/, '')
        .replace(/^\[[ xX]?\]\s*/, '')
        .trim();
      if (!cleaned || cleaned.length > 120) continue;
      if (!seen.has(cleaned)) {
        seen.add(cleaned);
        options.push(cleaned);
        if (options.length >= 5) break;
      }
    }
  };

  // 1. 提取已闭合的 ```options / ```choices / ```suggestions 块
  let body = src.replace(/```(?:options|choices|suggestions)[ \t]*\n([\s\S]*?)```/gi, (_, inner: string) => {
    parseLines(inner);
    return '';
  });

  // 2. 兼容已闭合的 <options>...</options> 标签
  body = body.replace(/<options\b[^>]*>([\s\S]*?)<\/options>/gi, (_, inner: string) => {
    parseLines(inner);
    return '';
  });

  // 3. 流式输出中未闭合的 ```options 或 <options> 块：隐藏原始片段并标记 pending
  const unclosedFence = body.match(/```(?:options|choices|suggestions)(?:[ \t]*\n[\s\S]*)?$/i);
  if (unclosedFence) {
    optionsPending = true;
    body = body.slice(0, unclosedFence.index);
  } else {
    const unclosedTag = body.match(/<options\b[^>]*>[\s\S]*$/i);
    if (unclosedTag) {
      optionsPending = true;
      body = body.slice(0, unclosedTag.index);
    }
  }

  return {
    body: body.trimEnd(),
    options,
    optionsPending,
  };
}
