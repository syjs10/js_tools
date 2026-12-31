export interface AppSettings {
  wakeShortcut: string;
  detachShortcut: string;
  autostart: boolean;
  disabledTools: string[];
  clipboard: { shortcut: string; maxEntries: number; retention: { text: number; image: number; file: number } };
  plugins: Record<string, Record<string, string | number | boolean>>;
}
export const forever = 4294967295;
export function defaultSettings(): AppSettings {
  return { wakeShortcut: "Alt+Space", detachShortcut: "CmdOrCtrl+Shift+Enter", autostart: false, disabledTools: [], clipboard: { shortcut: "CmdOrCtrl+Shift+KeyV", maxEntries: 200, retention: { text: 30, image: 7, file: 7 } }, plugins: {} };
}
// Upgrade only previous defaults; retain custom shortcuts and avoid conflicts.
export function migrateDefaultShortcuts(settings: AppSettings): boolean {
  let changed = false;
  const defaults = defaultSettings();
  if (settings.wakeShortcut === "Alt+KeyT" && ![settings.clipboard.shortcut, settings.detachShortcut].includes(defaults.wakeShortcut)) {
    settings.wakeShortcut = defaults.wakeShortcut; changed = true;
  }
  if (settings.clipboard.shortcut === "Alt+KeyV" && ![settings.wakeShortcut, settings.detachShortcut].includes(defaults.clipboard.shortcut)) {
    settings.clipboard.shortcut = defaults.clipboard.shortcut; changed = true;
  }
  return changed;
}
export const retentionOptions = [
  { value: 0, label: "不保存" }, { value: 1, label: "1 天" }, { value: 7, label: "7 天" },
  { value: 30, label: "30 天" }, { value: 90, label: "90 天" }, { value: 365, label: "1 年" }, { value: forever, label: "永久" },
];
export function shortcutFromEvent(event: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "metaKey" | "shiftKey" | "isComposing" | "repeat">): string | null {
  if (event.isComposing || event.repeat || !/^(Key[A-Z]|Digit[0-9]|F[1-9][0-9]?|Space|Enter|ArrowUp|ArrowDown|ArrowLeft|ArrowRight)$/.test(event.code)) return null;
  if (!(event.ctrlKey || event.altKey || event.metaKey)) return null;
  return [...(event.ctrlKey ? ["Ctrl"] : []), ...(event.altKey ? ["Alt"] : []), ...(event.metaKey ? ["Super"] : []), ...(event.shiftKey ? ["Shift"] : []), event.code].join("+");
}
export function shortcutLabel(value: string): string { return value.replace(/CmdOrCtrl/g, "Ctrl / ⌘").replace(/Super/g, "⌘").replace(/Alt/g, "Option / Alt").replace(/Key([A-Z])/g, "$1").replace(/Digit([0-9])/g, "$1").replace(/\+/g, " + "); }
export function validLocalShortcut(value: string): boolean {
  const parts = value.split("+");
  const key = parts.pop() ?? "";
  return /^(Key[A-Z]|Digit[0-9]|F([1-9]|1[0-9]|2[0-4])|Space|Enter|ArrowUp|ArrowDown|ArrowLeft|ArrowRight)$/.test(key) &&
    parts.length > 0 && new Set(parts).size === parts.length && parts.every(part => ["Ctrl", "Alt", "Super", "Shift", "CmdOrCtrl"].includes(part)) &&
    parts.some(part => part !== "Shift");
}
export function validateSettings(value: AppSettings): string | null {
  if (!Array.isArray(value.disabledTools) || value.disabledTools.some(id => typeof id !== 'string') || new Set(value.disabledTools).size !== value.disabledTools.length) return '工具开启设置无效。';
  const meme = value.plugins.meme;
  if (meme && (meme.provider !== undefined && !['doutula','fabiaoqing'].includes(String(meme.provider)) || meme.pasteMode !== undefined && !['auto','image','file'].includes(String(meme.pasteMode)))) return '表情包设置无效。';
  const timestamp = value.plugins.timestamp;
  if (timestamp) {
    if (timestamp.unit !== undefined && !['auto', 'seconds', 'milliseconds', 'nanoseconds'].includes(String(timestamp.unit))) return '时间戳输入单位无效。';
    if (timestamp.timeZone !== undefined && timestamp.timeZone !== 'system') {
      try { if (typeof timestamp.timeZone !== 'string' || !timestamp.timeZone) return '时间戳时区无效。'; new Intl.DateTimeFormat('en', { timeZone: timestamp.timeZone }); }
      catch { return '时间戳时区无效。'; }
    }
  }
  if (value.plugins.json?.wrap !== undefined && typeof value.plugins.json.wrap !== "boolean") return "JSON 折行设置无效。";
  if (value.plugins.yaml?.wrap !== undefined && typeof value.plugins.yaml.wrap !== 'boolean' || value.plugins.yaml?.indent !== undefined && ![2,4].includes(Number(value.plugins.yaml.indent))) return 'YAML 设置无效。';
  const translation = value.plugins.translate;
  if (translation) {
    const languages = ["zh-CN","zh-TW","en","ja","ko","fr","de","es","ru","pt","it"];
    if (translation.autoTranslate !== undefined && typeof translation.autoTranslate !== "boolean") return "自动翻译设置无效。";
    if ((translation.source !== undefined && translation.source !== "auto" && !languages.includes(String(translation.source))) || (translation.target !== undefined && translation.target !== "smart" && !languages.includes(String(translation.target)))) return "翻译语言设置无效。";
  }
  if (!value.detachShortcut || !validLocalShortcut(value.detachShortcut)) return "请录制有效的独立窗口快捷键。";
  if ([value.wakeShortcut, value.clipboard.shortcut].includes(value.detachShortcut)) return "独立窗口快捷键不能与唤醒快捷键相同。";
  if (!Number.isSafeInteger(value.clipboard.maxEntries) || value.clipboard.maxEntries < 0 || value.clipboard.maxEntries > 1000000) return "最多条数请输入 1 到 1000000，或选择不限制。";
  if (typeof value.autostart !== "boolean") return "开机启动设置无效。";
  if (!value.wakeShortcut || !value.clipboard.shortcut) return "请录制两个唤醒快捷键。";
  if (value.wakeShortcut === value.clipboard.shortcut) return "软件唤醒和剪贴板快捷键不能相同。";
  if (Object.values(value.clipboard.retention).some(days => !retentionOptions.some(option => option.value === days))) return "保存时间选项无效。";
  return null;
}
