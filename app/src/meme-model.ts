export const memeProviders = [{ id: 'doutula', name: '斗图啦', website: 'https://www.doutula.com/' }, { id: 'fabiaoqing', name: '发表情', website: 'https://fabiaoqing.com/' }] as const;
export type MemeProvider = typeof memeProviders[number]['id'];
export type MemePasteMode = 'auto' | 'image' | 'file';
export interface MemeItem { id: string; title: string; url: string; pageUrl: string; provider: MemeProvider; animated: boolean }
export interface MemePage { items: MemeItem[]; hasMore: boolean; page: number; provider: MemeProvider }
export function mergeMemes(current: MemeItem[], incoming: MemeItem[]): MemeItem[] { const seen = new Set(current.map(item => item.url)); return [...current, ...incoming.filter(item => !seen.has(item.url) && Boolean(seen.add(item.url)))]; }
export function memeSearchError(query: string): string | null { return query.trim() ? null : '输入关键词搜索表情包。'; }
