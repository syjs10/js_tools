export interface ClipboardEntry {
  id: number;
  text: string;
  copiedAt: number;
  favorite: boolean;
  copyCount: number;
  kind?: "text" | "image" | "file";
  sourceApp?: { name: string; bundleId: string | null; icon: string | null; inferred: boolean } | null;
}

export function recentClipboardText(entry: ClipboardEntry | undefined, now = Date.now()): string | null {
  if (!entry || (entry.kind && entry.kind !== "text") || !entry.text.trim()) return null;
  const age = now - entry.copiedAt;
  return Number.isFinite(age) && age >= 0 && age <= 60000 ? entry.text : null;
}
export interface FilePreview {
  name: string;
  fileType: string;
  size: number;
  kind: "text" | "image" | "unsupported";
  text: string | null;
  image: string | null;
  truncated: boolean;
  message: string | null;
}
export interface ClipboardSnapshot {
  entries: ClipboardEntry[]; enabled: boolean; error: string | null;
  total: number; historyCount: number; favoriteCount: number; recentCount: number;
  hasMore: boolean; revision: number; reset: boolean;
}
export interface ClipboardPageRequest { query: string; filter: ClipboardFilter; offset: number; limit: number; revision?: number }
export function emptyClipboardSnapshot(): ClipboardSnapshot {
  return { entries: [], enabled: true, error: null, total: 0, historyCount: 0, favoriteCount: 0, recentCount: 0, hasMore: false, revision: 0, reset: false };
}
export function clipboardPage(entries: ClipboardEntry[], request: ClipboardPageRequest, revision: number): Pick<ClipboardSnapshot, "entries" | "total" | "hasMore" | "revision" | "reset"> {
  const matches = filterClipboard(entries, request.query, request.filter);
  const reset = request.offset > 0 && request.revision !== revision;
  const offset = reset ? 0 : Math.max(0, request.offset);
  const limit = Math.max(1, Math.min(50, request.limit));
  return { entries: matches.slice(offset, offset + limit), total: matches.length, hasMore: offset + limit < matches.length, revision, reset };
}
export type ClipboardFilter = "all" | "favorites" | "links" | "images" | "files";

export function clipboardKind(text: string): "链接" | "JSON" | "文本" {
  if (/^https?:\/\/[^\s]+$/i.test(text.trim())) return "链接";
  if (/^[{[]/.test(text.trim())) {
    try { JSON.parse(text); return "JSON"; } catch { /* 普通文本。 */ }
  }
  return "文本";
}

export function filterClipboard(entries: ClipboardEntry[], query: string, filter: ClipboardFilter): ClipboardEntry[] {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return entries.filter((entry) => (filter !== "favorites" || entry.favorite) &&
    (filter !== "links" || ((!entry.kind || entry.kind === "text") && clipboardKind(entry.text) === "链接")) &&
    (filter !== "images" || entry.kind === "image") && (filter !== "files" || entry.kind === "file") &&
    terms.every((term) => [entry.kind === "file" ? clipboardFileNames(entry).join(" ") : entry.text, entry.sourceApp?.name ?? ""].join(" ").toLowerCase().includes(term)));
}

export function clipboardFileNames(entry: ClipboardEntry): string[] {
  if (entry.kind !== "file") return [];
  return entry.text.split(/\r?\n/).filter(Boolean).map((path) => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || "文件");
}
export function clipboardEntryTitle(entry: ClipboardEntry): string {
  if (entry.kind !== "file") return clipboardTitle(entry.text);
  const names = clipboardFileNames(entry);
  return (names[0] || "文件") + (names.length > 1 ? " 等 " + names.length + " 个文件" : "");
}
export function formatFileSize(size: number): string {
  if (size < 1024) return size + " B";
  if (size < 1024 * 1024) return (size / 1024).toFixed(1) + " KB";
  return (size / (1024 * 1024)).toFixed(1) + " MB";
}

export function clipboardTitle(text: string): string {
  return text.split(/\r?\n/).find((line) => line.trim())?.trim().slice(0, 120) || "空白文本";
}
export function clipboardTime(timestamp: number, now = Date.now()): string {
  const minutes = Math.max(0, Math.floor((now - timestamp) / 60000));
  if (minutes === 0) return "刚刚";
  if (minutes < 60) return String(minutes) + " 分钟前";
  if (minutes < 1440) return String(Math.floor(minutes / 60)) + " 小时前";
  return new Date(timestamp).toLocaleDateString("zh-CN", { month: "numeric", day: "numeric" });
}
