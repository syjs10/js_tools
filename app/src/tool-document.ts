import { validLocalShortcut } from "./settings-model.ts";

export const windowTools = ['file-search', 'lan', 'mindmap', 'whiteboard', 'qrcode', 'meme', 'todo', 'json', 'diff', 'clipboard', 'base64', 'url', 'timestamp', 'translate', 'chrome', 'data-convert', 'word-count', 'token-count', 'regex', 'uuid', 'hash', 'base-convert', 'yaml', 'markdown'] as const;
export type WindowTool = typeof windowTools[number];
export function isWindowTool(value: unknown): value is WindowTool { return typeof value === 'string' && (windowTools as readonly string[]).includes(value); }

export type ToolDocument =
  | { tool: Exclude<WindowTool, 'diff' | 'clipboard'>; text: string; state?: Record<string, unknown> }
  | { tool: "diff"; left: string; right: string }
  | { tool: "clipboard" };

export function parseToolDocument(value: unknown): ToolDocument {
  if (typeof value !== "object" || value === null) throw new Error("窗口内容无效。");
  const document = value as Record<string, unknown>;
  if (document.tool === "clipboard") return { tool: "clipboard" };
  if (isWindowTool(document.tool) && document.tool !== 'diff' && document.tool !== 'clipboard' && typeof document.text === "string") {
    if (document.state !== undefined && (typeof document.state !== 'object' || document.state === null || Array.isArray(document.state))) throw new Error('窗口内容无效。');
    return { tool: document.tool, text: document.text, ...(document.state === undefined ? {} : { state: document.state as Record<string,unknown> }) };
  }
  if (document.tool === "diff" && typeof document.left === "string" && typeof document.right === "string") {
    return { tool: "diff", left: document.left, right: document.right };
  }
  throw new Error("窗口内容无效。");
}

export function detachedWindowTool(search: string): WindowTool | null {
  const params = new URLSearchParams(search);
  const tool = params.get("tool");
  return params.get("detached") === "1" && isWindowTool(tool) ? tool : null;
}

export function isDetachShortcut(event: Pick<KeyboardEvent, "key" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey" | "isComposing" | "repeat"> & { code?: string }, shortcut = "CmdOrCtrl+Shift+Enter"): boolean {
  if (event.isComposing || event.repeat || !validLocalShortcut(shortcut)) return false;
  const parts = shortcut.split("+"); const key = parts.pop()!;
  const code = event.code || (/^[a-z]$/i.test(event.key) ? "Key" + event.key.toUpperCase() : /^[0-9]$/.test(event.key) ? "Digit" + event.key : event.key === " " ? "Space" : event.key);
  const either = parts.includes("CmdOrCtrl");
  return code === key && (either ? event.ctrlKey || event.metaKey : event.ctrlKey === parts.includes("Ctrl") && event.metaKey === parts.includes("Super")) &&
    event.shiftKey === parts.includes("Shift") && event.altKey === parts.includes("Alt");
}
