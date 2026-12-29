import type { Tool } from './tools.ts';

export interface ToolUsage { id: string; usedAt: number; count: number }
export function enabledTools(tools: Tool[], disabled: string[] = []): Tool[] {
  const hidden = new Set(disabled); return tools.filter(tool => !hidden.has(tool.id));
}
export function recordToolUsage(current: ToolUsage[], id: string, now = Date.now()): ToolUsage[] {
  const previous = current.find(item => item.id === id);
  return [{ id, usedAt: now, count: (previous?.count ?? 0) + 1 }, ...current.filter(item => item.id !== id)].sort((a,b) => b.usedAt - a.usedAt).slice(0, 100);
}
export function recentTools(tools: Tool[], usage: ToolUsage[]): Tool[] {
  const byId = new Map(tools.map(tool => [tool.id, tool]));
  return [...usage].sort((a,b) => b.usedAt - a.usedAt).map(item => byId.get(item.id)).filter((tool): tool is Tool => tool !== undefined);
}
export function parseToolUsage(value: string | null): ToolUsage[] {
  try {
    const parsed: unknown = JSON.parse(value ?? '[]');
    if (!Array.isArray(parsed)) return [];
    const seen = new Set<string>();
    return parsed.filter((item): item is ToolUsage => {
      if (!item || typeof item.id !== 'string' || !Number.isFinite(item.usedAt) || !Number.isInteger(item.count) || item.count < 1 || seen.has(item.id)) return false;
      seen.add(item.id); return true;
    }).sort((a,b) => b.usedAt - a.usedAt).slice(0, 100);
  } catch { return []; }
}
