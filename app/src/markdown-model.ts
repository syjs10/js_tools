import DOMPurify, { type Config } from 'dompurify';
import { Marked } from 'marked';

export const MARKDOWN_MAX_INPUT_LENGTH = 100_000;
export const markdownSanitizeConfig: Config = {
  ALLOWED_TAGS: ['p', 'br', 'hr', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'blockquote', 'pre', 'code', 'em', 'strong', 'del', 'ul', 'ol', 'li', 'a', 'table', 'thead', 'tbody', 'tr', 'th', 'td', 'input'],
  ALLOWED_ATTR: ['href', 'title', 'type', 'checked', 'disabled', 'align', 'start'],
  ALLOWED_URI_REGEXP: /^https?:\/\//i,
  ALLOW_DATA_ATTR: false, ALLOW_ARIA_ATTR: false, ALLOW_UNKNOWN_PROTOCOLS: false,
  FORBID_TAGS: ['img', 'iframe', 'script', 'style', 'svg', 'math', 'form', 'object', 'embed', 'video', 'audio', 'source', 'picture', 'link', 'meta', 'base'],
  FORBID_ATTR: ['style', 'src', 'srcset', 'id', 'name', 'target', 'formaction', 'autofocus'],
  RETURN_TRUSTED_TYPE: false,
};

function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character]!);
}

/** Only explicit, absolute HTTP(S) links can leave the preview. */
export function markdownLinkUrl(value: string): string | null {
  if (!/^https?:\/\//i.test(value) || /[\u0000-\u0020\u007f]/u.test(value)) return null;
  try {
    const url = new URL(value);
    return url.protocol === 'http:' || url.protocol === 'https:' ? url.href : null;
  } catch { return null; }
}

const parser = new Marked({
  gfm: true, breaks: false, async: false,
  renderer: {
    // Raw HTML stays readable as text and cannot start resource loads while sanitizing.
    html({ text }) { return escapeHtml(text); },
    image({ text }) { return `<em>${escapeHtml(`[图片：${text || '无说明'} · 资源未加载]`)}</em>`; },
    link({ href, title, tokens }) {
      const label = this.parser.parseInline(tokens);
      const url = markdownLinkUrl(href);
      return url ? `<a href="${escapeHtml(url)}"${title ? ` title="${escapeHtml(title)}"` : ''}>${label}</a>` : label;
    },
  },
});

/** Intermediate HTML for structure tests; the preview/copy API is renderMarkdown. */
export function markdownToHtml(text: string): string {
  if (text.length > MARKDOWN_MAX_INPUT_LENGTH) throw new RangeError(`Markdown 过长，最多 ${MARKDOWN_MAX_INPUT_LENGTH.toLocaleString()} 个 UTF-16 单元。`);
  return parser.parse(text, { async: false });
}

export function sanitizeMarkdownHtml(html: string): string {
  if (typeof DOMPurify.sanitize !== 'function' || !DOMPurify.isSupported) throw new Error('Markdown 安全预览需要支持 DOMPurify 的浏览器环境。');
  return DOMPurify.sanitize(html, markdownSanitizeConfig);
}

export function renderMarkdown(text: string): string {
  return sanitizeMarkdownHtml(markdownToHtml(text));
}
