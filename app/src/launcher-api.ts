import { invoke, isTauri } from "@tauri-apps/api/core";
import type { LauncherSourceResponse } from "./launcher-model";

export async function searchLauncherSources(query: string): Promise<LauncherSourceResponse> {
  if (!isTauri()) return { items: [], warnings: [] };
  return invoke("search_launcher_sources", { query });
}
export async function searchChromeSources(query: string): Promise<LauncherSourceResponse> {
  if (!isTauri()) return { items: [], warnings: ["Chrome 历史和书签检索由桌面应用提供。"] };
  return invoke("search_chrome_sources", { query });
}
export async function openLauncherSource(id: string): Promise<void> {
  if (!isTauri()) throw new Error("本地应用和 Chrome 检索由桌面应用提供。");
  return invoke("open_launcher_item", { id });
}
