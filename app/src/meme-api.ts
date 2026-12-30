import { invoke, isTauri } from '@tauri-apps/api/core';
import type { MemeItem, MemePage, MemePasteMode, MemeProvider } from './meme-model';
function native() { if (!isTauri()) throw new Error('在线表情搜索与直接粘贴请在 JSTools 桌面应用中使用。'); }
export async function searchMemes(query: string, provider: MemeProvider, page = 1): Promise<MemePage> { native(); return invoke('search_memes', { query, provider, page }); }
export async function memePreview(item: MemeItem): Promise<string> { native(); return invoke('meme_preview', { url: item.url }); }
export async function pasteMeme(item: MemeItem, mode: MemePasteMode): Promise<void> { native(); return invoke('paste_meme', { url: item.url, title: item.title, mode }); }
