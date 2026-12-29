import { appSettings } from "./settings-api";
import { forever } from "./settings-model";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { clipboardFileNames, clipboardPage, emptyClipboardSnapshot, recentClipboardText, type ClipboardPageRequest, type ClipboardEntry, type ClipboardSnapshot, type FilePreview } from "./clipboard-model";

const key = "jstools:clipboard-preview";
const native = isTauri();
function preview(): ClipboardSnapshot {
  const stored = localStorage.getItem(key);
  if (!stored) return emptyClipboardSnapshot();
  const parsed: unknown = JSON.parse(stored);
  if (!parsed || typeof parsed !== "object") throw new Error("预览历史读取失败。");
  const value = { ...emptyClipboardSnapshot(), ...parsed } as ClipboardSnapshot;
  if (!Array.isArray(value.entries) || typeof value.enabled !== "boolean" || value.entries.some((entry) =>
    !entry || typeof entry.text !== "string" || !Number.isSafeInteger(entry.id) ||
    !Number.isFinite(entry.copiedAt) || typeof entry.favorite !== "boolean" || !Number.isFinite(entry.copyCount))) {
    throw new Error("预览历史格式无效。");
  }
  const originalLength = value.entries.length;
  let recent = 0;
  value.entries = value.entries.filter(entry => { const days = appSettings.value.clipboard.retention[entry.kind ?? "text"]; return entry.favorite || (days === forever || (days !== 0 && Date.now() - entry.copiedAt < days * 86400000)) && (appSettings.value.clipboard.maxEntries === 0 || ++recent <= appSettings.value.clipboard.maxEntries); });
  if (originalLength !== value.entries.length) save(value);
  return value;
}
function save(value: ClipboardSnapshot) { value.revision = (value.revision || 0) + 1; localStorage.setItem(key, JSON.stringify(value)); }

export async function getClipboardHistory(request: ClipboardPageRequest): Promise<ClipboardSnapshot> {
  if (native) return invoke("clipboard_history", { ...request });
  const value = preview();
  return { ...value, ...clipboardPage(value.entries, request, value.revision), historyCount: value.entries.length, favoriteCount: value.entries.filter(entry => entry.favorite).length, recentCount: value.entries.filter(entry => !entry.favorite).length };
}
export async function getRecentClipboardInput(): Promise<string | null> {
  if (native) return invoke("recent_clipboard_input");
  const value = preview();
  return value.enabled && appSettings.value.clipboard.retention.text !== 0 ? recentClipboardText(value.entries[0]) : null;
}
export async function favoriteClipboard(id: number, favorite: boolean): Promise<void> {
  if (native) return invoke("clipboard_favorite", { id, favorite });
  const value = preview();
  if (favorite && value.entries.filter((entry) => entry.favorite).length >= 50) throw new Error("最多收藏 50 条。");
  const entry = value.entries.find((entry) => entry.id === id);
  if (entry) entry.favorite = favorite;
  save(value);
}
export async function deleteClipboard(id: number): Promise<void> {
  if (native) return invoke("clipboard_delete", { id });
  const value = preview(); value.entries = value.entries.filter((entry) => entry.id !== id); save(value);
}
export async function clearClipboard(): Promise<void> {
  if (native) return invoke("clipboard_clear");
  const value = preview(); value.entries = value.entries.filter((entry) => entry.favorite); save(value);
}
export async function setClipboardEnabled(enabled: boolean): Promise<void> {
  if (native) return invoke("clipboard_set_enabled", { enabled });
  const value = preview(); value.enabled = enabled; save(value);
}
export async function pasteClipboard(entry: ClipboardEntry): Promise<void> {
  if (native) return invoke("clipboard_paste", { id: entry.id });
  throw new Error("浏览器预览无法向其他应用粘贴，请使用 JSTools 桌面应用。");
}
export function addPreviewClipboard(text: string): void {
  const value = preview();
  if (!value.enabled || !text.trim()) return;
  if (new TextEncoder().encode(text).length > 1024 * 1024) throw new Error("单条文本不能超过 1 MB。");
  const existing = value.entries.find((entry) => entry.text === text);
  value.entries = value.entries.filter((entry) => entry.text !== text);
  value.entries.unshift(existing ? { ...existing, copiedAt: Date.now(), copyCount: existing.copyCount + 1 }
    : { id: value.entries.reduce((max, entry) => Math.max(max, entry.id), 0) + 1, text, copiedAt: Date.now(), favorite: false, copyCount: 1, sourceApp: { name: "浏览器预览", bundleId: null, icon: null, inferred: false } });
  let recent = 0;
  value.entries = value.entries.filter((entry) => entry.favorite || appSettings.value.clipboard.maxEntries === 0 || ++recent <= appSettings.value.clipboard.maxEntries);
  save(value);
}

export async function previewClipboardImage(id: number): Promise<string | null> { return native ? invoke("clipboard_preview", { id }) : null; }
export async function previewClipboardFile(entry: ClipboardEntry, index: number): Promise<FilePreview> {
  if (native) return invoke("clipboard_file_preview", { id: entry.id, index });
  return { name: clipboardFileNames(entry)[index] ?? "文件", fileType: "文件", size: 0, kind: "unsupported", text: null, image: null, truncated: false, message: "本地文件预览由桌面应用提供。" };
}
