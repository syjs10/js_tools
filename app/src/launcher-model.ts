import type { Tool } from "./tools";

export interface LauncherSourceItem {
  id: string; kind: "app" | "bookmark" | "history"; title: string; subtitle: string;
  url: string | null; profile: string | null; score: number; icon?: string | null;
}
export type LauncherItem = LauncherSourceItem | { id: string; kind: "tool"; title: string; subtitle: string; score: number; tool: Tool };
export interface LauncherSourceResponse { items: LauncherSourceItem[]; warnings: string[] }
export function applicationSearchQuery(input: string): string {
  const query = input.trim();
  // Plain app names and pinyin can also be valid JSON/Base64; still look up applications.
  return Array.from(query).length <= 200 ? query : "";
}
export function mergeLauncherItems(tools: Tool[], sources: LauncherSourceItem[], query: string, recommended?: string): LauncherItem[] {
  const term = query.trim().toLowerCase();
  const items: LauncherItem[] = tools.map(tool => ({ id: "tool:" + tool.id, kind: "tool", title: tool.name, subtitle: tool.description,
    score: recommended === tool.id ? 10000 : term && (tool.id.toLowerCase() === term || tool.name.toLowerCase() === term) ? 1200 : 500, tool }));
  const seen = new Set(items.map(item => item.id));
  for (const source of sources) { if (source.kind === "app" && !seen.has(source.id)) { seen.add(source.id); items.push(source); } }
  return items.sort((a, b) => b.score - a.score);
}
export function launcherItemLabel(kind: LauncherItem["kind"]): string {
  return { tool: "工具", app: "应用", bookmark: "书签", history: "历史" }[kind];
}
export function launcherItemDomId(item: LauncherItem): string { return item.kind === "tool" ? "tool-" + item.tool.id : "launcher-" + encodeURIComponent(item.id); }
