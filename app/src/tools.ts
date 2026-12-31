export interface ToolOperation {
  id: string;
  label: string;
  example: string;
  placeholder: string;
  convert: (input: string) => string;
}

export interface Tool {
  id: string;
  name: string;
  description: string;
  icon: string;
  keywords: string[];
  operations: ToolOperation[];
}

function encodeBase64(input: string): string {
  const bytes = new TextEncoder().encode(input);
  let binary = "";
  for (let index = 0; index < bytes.length; index += 32768) {
    binary += String.fromCharCode(...bytes.subarray(index, index + 32768));
  }
  return btoa(binary);
}

function decodeBase64(input: string): string {
  const value = input.replace(/\s/g, "");
  if (!value || !/^[A-Za-z0-9+/]+={0,2}$/.test(value) ||
      value.length % 4 === 1 || (value.includes("=") && value.length % 4 !== 0)) {
    throw new Error("请输入有效的标准 Base64 文本。");
  }
  const binary = atob(value);
  if (btoa(binary).replace(/=+$/, "") !== value.replace(/=+$/, "")) {
    throw new Error("Base64 文本的末尾编码或填充不正确。");
  }
  try {
    return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(
      Uint8Array.from(binary, (character) => character.charCodeAt(0)),
    );
  } catch {
    throw new Error("解码结果不是有效的 UTF-8 文本，暂不支持二进制文件。");
  }
}

function timestampToDate(input: string, milliseconds: boolean): string {
  const value = input.trim();
  if (!/^-?\d+$/.test(value)) {
    throw new Error(`请输入整数形式的${milliseconds ? "毫秒" : "秒"}时间戳。`);
  }
  const timestamp = Number(value);
  const date = new Date(milliseconds ? timestamp : timestamp * 1000);
  if (!Number.isSafeInteger(timestamp) || Number.isNaN(date.getTime())) {
    throw new Error("时间戳超出支持的日期范围。");
  }
  return `本地时间：${date.toLocaleString("zh-CN", { hour12: false })}\nUTC：${date.toISOString()}`;
}

function dateToTimestamp(input: string, milliseconds: boolean): string {
  const value = input.trim();
  const match = /^(\d{4})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?(Z|[+-]\d{2}:\d{2})?$/.exec(value);
  if (!match) {
    throw new Error("请输入 YYYY-MM-DD HH:mm:ss 或 ISO 8601 日期；未指定时区时使用本地时区。");
  }
  const [, yearText, monthText, dayText, hourText, minuteText, secondText, , zone] = match;
  const year = Number(yearText);
  const month = Number(monthText);
  const day = Number(dayText);
  const hour = Number(hourText);
  const minute = Number(minuteText);
  const second = Number(secondText ?? 0);
  const leapYear = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const days = [31, leapYear ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  if (month < 1 || month > 12 || day < 1 || day > days[month - 1]! ||
      hour > 23 || minute > 59 || second > 59) {
    throw new Error("日期或时间不存在，请检查月份、天数和时分秒。");
  }
  const date = new Date(value.replace(" ", "T"));
  if (Number.isNaN(date.getTime())) throw new Error("日期或时区无效。");
  if (!zone && (date.getFullYear() !== year || date.getMonth() + 1 !== month ||
      date.getDate() !== day || date.getHours() !== hour ||
      date.getMinutes() !== minute || date.getSeconds() !== second)) {
    throw new Error("该时间在本地时区不存在，请指定 UTC 或时区偏移。");
  }
  return String(milliseconds ? date.getTime() : Math.floor(date.getTime() / 1000));
}

export const tools: Tool[] = [
 { id: 'file-search', name: '文件检索', description: '实时文件名索引，中文拼音检索与快速打开', icon: '⌕', keywords: ['文件','搜索','查找','everything','file','search','检索','磁盘','拼音'], operations: [] },
  { id: 'lan', name: '内网文件互传', description: '局域网文件分享，扫码连接与双向流式传输', icon: '⇄', keywords: ['内网','局域网','互传','传输','文件','lan','share','airdrop','传文件'], operations: [] },
  { id: 'mindmap', name: '脑图', description: '思维导图、节点布局、图片导出和本地工程库', icon: '⌘', keywords: ['脑图','思维导图','mindmap','mind','map','主题','工程'], operations: [] },
  { id: 'whiteboard', name: '白板', description: 'Excalidraw 手绘白板，图形、画笔与工程保存', icon: '✎', keywords: ['白板','绘图','画图','whiteboard','excalidraw','画布','工程'], operations: [] },
  { id: 'qrcode', name: '二维码', description: 'URL 和文本生成二维码，识别图片中的内容', icon: '▦', keywords: ['二维码','扫码','qr','qrcode','生成','识别'], operations: [] },
  { id: 'meme', name: '表情包搜索', description: '搜索斗图啦与发表情，预览图片并直接粘贴回原应用', icon: '☺', keywords: ['表情','表情包','斗图','meme','gif','贴图','biaoqing'], operations: [] },
  { id: 'todo', name: 'Todo List', description: '本地待办清单，完成状态、优先级与截止日期', icon: '✓', keywords: ['todo','待办','任务','清单','计划','事项'], operations: [] },
  { id: 'data-convert', name: '数据格式转换', description: 'JSON、YAML、XML、Go / Python 数据互转', icon: '⇄', keywords: ['json转yaml','json转go','json转xml','yaml转go','yaml转json','xml转json','json转python','python转json','go转json','python','dict','map','list','slice','数据','转换','convert','结构体','格式转换'], operations: [] },
  { id: 'word-count', name: '字数统计', description: '字数、字符、行数、段落与阅读时间', icon: 'Aa', keywords: ['字数','统计','文字','word','count','字符','阅读'], operations: [] },
  { id: 'token-count', name: 'Token 计算', description: '按国内外模型计算 Token，完整分段着色与字节预览', icon: 'TK', keywords: ['token','tokens','分词','计数','gpt','llm','令牌','qwen','deepseek','claude','gemini','kimi','glm','豆包','千问','混元'], operations: [] },
  { id: 'regex', name: 'RegEx 测试器', description: '实时测试正则表达式，高亮匹配与捕获组', icon: '.*', keywords: ['regex','regexp','正则','匹配','表达式','测试'], operations: [] },
  { id: 'uuid', name: 'UUID 生成器', description: '批量生成 UUID v4 / v7', icon: 'ID', keywords: ['uuid','guid','标识符','随机','生成器'], operations: [] },
  { id: 'hash', name: '哈希生成器', description: 'MD5、SHA-1、SHA-256 和 SHA-512 摘要', icon: '#', keywords: ['hash','哈希','摘要','md5','sha','sha256','sha512'], operations: [] },
  { id: 'base-convert', name: '进制转换', description: '二、八、十、十六及 2–36 进制大整数转换', icon: '01', keywords: ['进制','二进制','八进制','十六进制','十进制','binary','hex','radix'], operations: [] },
  { id: 'yaml', name: 'YAML 格式化', description: '美化、校验 YAML，高亮、折叠与自动折行', icon: 'Y', keywords: ['yaml','yml','格式化','校验','format','美化'], operations: [] },
  { id: 'markdown', name: 'Markdown 预览', description: '实时预览 Markdown、表格、代码块与任务列表', icon: 'M↓', keywords: ['markdown','md','预览','文档','preview','标记'], operations: [] },
  {
    id: "chrome", name: "Chrome 搜索", description: "进入插件后搜索 Chrome 历史和书签，在对应浏览器配置中打开", icon: "◎",
    keywords: ["chrome", "谷歌", "浏览器", "书签", "历史", "bookmark", "history"],
    operations: [],
  },
  {
    id: "clipboard", name: "剪贴板历史", description: "搜索复制过的文本、链接，预览并收藏常用内容", icon: "▤",
    keywords: ["clipboard", "剪贴板", "剪切板", "历史", "复制", "粘贴", "收藏", "history", "paste"],
    operations: [],
  },
  {
    id: "diff", name: "文本 Diff", description: "双栏文本比对，高亮行内差异与增删内容", icon: "±",
    keywords: ["diff", "比对", "对比", "比较", "差异", "文本", "compare", "difference"],
    operations: [],
  },
  {
    id: "json", name: "JSON 格式化", description: "格式化、压缩、转义与反转义 JSON", icon: "{}",
    keywords: ["json", "格式化", "压缩", "校验", "转义", "反转义", "format", "minify", "escape", "unescape"],
    operations: [
      {
        id: "format", label: "格式化", example: '{"name":"JSTools","tools":["JSON","Base64"],"ready":true}',
        placeholder: "粘贴 JSON 内容…", convert: (input) => JSON.stringify(JSON.parse(input), null, 2),
      },
      {
        id: "minify", label: "压缩", example: '{\n  "name": "JSTools",\n  "ready": true\n}',
        placeholder: "粘贴要压缩的 JSON…", convert: (input) => JSON.stringify(JSON.parse(input)),
      },
      {
        id: "escape", label: "转义", example: '{"name":"JSTools","ready":true}',
        placeholder: "输入要压缩并转义的 JSON…",
        convert: (input) => JSON.stringify(JSON.stringify(JSON.parse(input))),
      },
      {
        id: "unescape", label: "反转义", example: JSON.stringify('{"name":"JSTools","ready":true}'),
        placeholder: "输入 JSON 字符串或转义后的内容…",
        convert: (input) => {
          try {
            const value = input.trim();
            const result: unknown = JSON.parse(value.startsWith('"') ? value : `"${input}"`);
            if (typeof result !== "string") throw new Error("Expected JSON string");
            return result;
          } catch {
            throw new Error("反转义失败，请输入有效的 JSON 字符串或转义内容，检查引号、反斜杠和转义序列。");
          }
        },
      },
    ],
  },
  {
    id: "base64", name: "Base64 编解码", description: "文本与 Base64 互转，支持中文和 Emoji", icon: "64",
    keywords: ["base64", "编码", "解码", "encode", "decode"],
    operations: [
      { id: "encode", label: "编码", example: "你好，JSTools 👋", placeholder: "输入要编码的文本…", convert: encodeBase64 },
      { id: "decode", label: "解码", example: "5L2g5aW977yMSlNUb29scyDwn5GL", placeholder: "粘贴 Base64 文本…", convert: decodeBase64 },
    ],
  },
  {
    id: "url", name: "URL 编解码", description: "编码或解码 URL 参数与路径片段", icon: "%",
    keywords: ["url", "uri", "编码", "解码", "链接", "参数", "encode", "decode"],
    operations: [
      { id: "encode", label: "编码参数", example: "工具合集 & JavaScript", placeholder: "输入 URL 参数或路径片段…", convert: encodeURIComponent },
      {
        id: "decode", label: "解码参数", example: "%E5%B7%A5%E5%85%B7%E5%90%88%E9%9B%86%20%26%20JavaScript",
        placeholder: "粘贴包含 % 编码的文本…",
        convert: (input) => {
          try { return decodeURIComponent(input); }
          catch { throw new Error("URL 编码无效，请检查 % 后的十六进制字符及 UTF-8 编码。"); }
        },
      },
    ],
  },
  {
    id: "timestamp", name: "时间戳转换", description: "秒、毫秒、纳秒与日期互转，支持时区和时间计算", icon: "◷",
    keywords: ["时间", "时间戳", "日期", "时区", "时间计算", "timestamp", "unix", "date", "time", "timezone"],
    operations: [
      { id: "seconds-to-date", label: "秒 → 日期", example: "1704067200", placeholder: "输入秒时间戳，例如 1704067200…", convert: (input) => timestampToDate(input, false) },
      { id: "milliseconds-to-date", label: "毫秒 → 日期", example: "1704067200123", placeholder: "输入毫秒时间戳，例如 1704067200123…", convert: (input) => timestampToDate(input, true) },
      { id: "date-to-seconds", label: "日期 → 秒", example: "2024-01-01T00:00:00Z", placeholder: "2024-01-01 08:00:00 或 2024-01-01T00:00:00Z…", convert: (input) => dateToTimestamp(input, false) },
      { id: "date-to-milliseconds", label: "日期 → 毫秒", example: "2024-01-01T00:00:00.123Z", placeholder: "输入日期，支持毫秒与时区偏移…", convert: (input) => dateToTimestamp(input, true) },
    ],
  },
  {
    id: "translate", name: "文本翻译", description: "自动识别语言、中英互译与多语言翻译", icon: "译",
    keywords: ["translate", "translation", "翻译", "中英", "英文", "中文", "语言"],
    operations: [],
  },
];

export function searchTools(query: string): Tool[] {
  const terms = query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  return tools.filter((tool) => {
    const searchable = [tool.name, tool.description, ...tool.keywords].join(" ").toLocaleLowerCase();
    return terms.every((term) => searchable.includes(term));
  });
}

export interface InputToolSuggestion {
  toolId: "json" | "base64" | "url";
  operationId: string;
  label: string;
}

export function detectInputTool(input: string): InputToolSuggestion | null {
  const value = input.trim();
  if (!value) return null;
  // JSON takes precedence over URL and Base64, including primitive JSON values.
  try {
    const parsed: unknown = JSON.parse(value);
    const encodedDocument = typeof parsed === "string" && /^[{[]/.test(parsed.trim());
    return { toolId: "json", operationId: encodedDocument ? "unescape" : "format", label: "JSON" };
  } catch { /* An unfinished object or array still belongs in the JSON editor. */ }
  if (/^[{[]/.test(value)) return { toolId: "json", operationId: "format", label: "JSON" };

  if (/%[0-9a-f]{2}/i.test(value)) {
    try {
      if (decodeURIComponent(value) !== value) return { toolId: "url", operationId: "decode", label: "URL 编码" };
    } catch { /* A partial percent sequence alone is not enough to identify URL content. */ }
  }
  if (!/\s/.test(value)) {
    try {
      const url = new URL(/^www\./i.test(value) ? "https://" + value : value);
      if (/^(https?|ftp|file):$/.test(url.protocol) || url.protocol === "mailto:") {
        return { toolId: "url", operationId: "encode", label: "URL" };
      }
    } catch { /* Keep ordinary tool-name searches unchanged. */ }
  }

  const compact = value.replace(/\s/g, "");
  if (compact.length >= 4) {
    try {
      const decoded = decodeBase64(value);
      // The shipped Base64 tool handles text. Do not recommend binary or control-only payloads.
      if (decoded.trim() && !/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/.test(decoded)) {
        return { toolId: "base64", operationId: "decode", label: "Base64" };
      }
    } catch { /* Validation rejects ordinary words, invalid padding and non-UTF-8 payloads. */ }
  }
  return null;
}

export function searchLauncherTools(input: string, pasted = false): { tools: Tool[]; suggestion: InputToolSuggestion | null; content: boolean } {
  const suggestion = detectInputTool(input);
  const content = Boolean(input.trim()) && (pasted || suggestion !== null);
  const available = (content ? tools : searchTools(input)).filter(tool => tool.id !== "clipboard");
  return {
    tools: suggestion ? [...available.filter(tool => tool.id === suggestion.toolId), ...available.filter(tool => tool.id !== suggestion.toolId)] : available,
    suggestion,
    content,
  };
}

export function searchInputDisplay(input: string): string {
  // A single-line input strips CR/LF; the original document is kept separately for the editor.
  return input.replace(/[\r\n]/g, "");
}

export function pasteSearchInput(current: string, pasted: string, start: number, end: number): string {
  const rawOffset = (offset: number) => {
    let displayed = 0;
    for (let index = 0; index < current.length; index++) {
      if (displayed === offset) return index;
      if (current[index] !== "\r" && current[index] !== "\n") displayed++;
    }
    return current.length;
  };
  return current.slice(0, rawOffset(start)) + pasted + current.slice(rawOffset(end));
}

export function convertInput(operation: ToolOperation, input: string): string {
  if (input === "") throw new Error("请先输入要处理的内容。");
  try {
    return operation.convert(input);
  } catch (error) {
    if (error instanceof SyntaxError) throw new Error(`JSON 格式错误：${error.message}`);
    throw error;
  }
}
