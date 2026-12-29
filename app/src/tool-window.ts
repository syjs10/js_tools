import { invoke, isTauri } from "@tauri-apps/api/core";
import { parseToolDocument, type ToolDocument } from "./tool-document";

const documentPrefix = "jstools:tool-window:";

export async function openToolWindow(document: ToolDocument): Promise<void> {
  if (isTauri()) {
    await invoke("open_tool_window", { document });
    return;
  }
  const documentId = crypto.randomUUID();
  const key = documentPrefix + documentId;
  const url = new URL(window.location.href);
  url.search = new URLSearchParams({ tool: document.tool, detached: "1", document: documentId }).toString();
  // 新窗口继承 sessionStorage，以初始快照传递内容，不把文本放进 URL。
  sessionStorage.setItem(key, JSON.stringify(document));
  try {
    const opened = window.open(url.href, "_blank", "popup,width=1100,height=760");
    if (!opened) throw new Error("浏览器阻止了新窗口，请允许本站弹出窗口后重试。");
  } finally {
    sessionStorage.removeItem(key);
  }
}

export async function takeToolWindowDocument(): Promise<ToolDocument> {
  if (isTauri()) return parseToolDocument(await invoke("take_tool_window_document"));
  const documentId = new URLSearchParams(window.location.search).get("document");
  if (!documentId) throw new Error("请从工具页面使用快捷键打开独立窗口。");
  const key = documentPrefix + documentId;
  const value = sessionStorage.getItem(key);
  sessionStorage.removeItem(key);
  if (value === null) throw new Error("无法读取窗口初始内容，请从启动器重新打开。");
  return parseToolDocument(JSON.parse(value));
}
