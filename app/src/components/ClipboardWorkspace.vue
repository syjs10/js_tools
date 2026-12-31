<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { previewClipboardImage, addPreviewClipboard, clearClipboard, pasteClipboard, deleteClipboard, favoriteClipboard, getClipboardHistory, setClipboardEnabled } from "../clipboard-api";
import { appSettings, openSettings } from "../settings-api";
import { shortcutLabel } from "../settings-model";
import { isDetachShortcut } from "../tool-document";
import ClipboardQr from './ClipboardQr.vue';
import ClipboardFilePreview from "./ClipboardFilePreview.vue";
import AccessibilityPermission from "./AccessibilityPermission.vue";
import { clipboardEntryTitle, clipboardFileNames, clipboardKind, clipboardTime, emptyClipboardSnapshot, type ClipboardFilter, type ClipboardSnapshot } from "../clipboard-model";

withDefaults(defineProps<{ detached?: boolean; direct?: boolean }>(), { detached: false, direct: false });
const native = isTauri();
const snapshot = ref<ClipboardSnapshot>(emptyClipboardSnapshot());
const listRef = ref<HTMLDivElement | null>(null);
const sentinelRef = ref<HTMLDivElement | null>(null);
const loadingMore = ref(false);
const pageError = ref("");
let retryRefresh = false;
let observer: IntersectionObserver | undefined;
const query = ref("");
const filter = ref<ClipboardFilter>("all");
const selectedId = ref<number | null>(null);
const imagePreview = ref<string | null>(null);
const searchRef = ref<HTMLInputElement | null>(null);
const loading = ref(true);
const busy = ref(false);
const error = ref("");
const status = ref("");
const pasteFailed = ref(false);
const permissionRef = ref<InstanceType<typeof AccessibilityPermission> | null>(null);
const confirmClear = ref(false);
const failedIcons = ref(new Set<number>());
let disposed = false;
let unlisten: (() => void) | undefined;
let refreshVersion = 0;
function storageChanged(event: StorageEvent) { if (event.key === "jstools:clipboard-preview") void refresh(); }
const matches = computed(() => snapshot.value.entries);
const selected = computed(() => matches.value.find((entry) => entry.id === selectedId.value) ?? null);
const favorites = computed(() => snapshot.value.favoriteCount);

watch(matches, (entries) => {
  if (!entries.some((entry) => entry.id === selectedId.value)) selectedId.value = entries[0]?.id ?? null;
}, { immediate: true });
watch([query, filter], () => { selectedId.value = null; status.value = ""; snapshot.value = { ...snapshot.value, entries: [], hasMore: false }; if (listRef.value) listRef.value.scrollTop = 0; void refresh(); });
watch(() => appSettings.value.clipboard, () => { void refresh(); });
watch(selectedId, async () => {
  status.value = "";
  imagePreview.value = null;
  const entry = selected.value;
  if (entry?.kind === "image") { try { const data = await previewClipboardImage(entry.id); if (selectedId.value === entry.id) imagePreview.value = data; } catch(cause) { error.value = String(cause); } }
  await nextTick();
  document.getElementById("clipboard-" + selectedId.value)?.scrollIntoView({ block: "nearest" });
});

async function refresh() {
  const version = ++refreshVersion;
  const targetCount = Math.max(50, snapshot.value.entries.length);
  const list = listRef.value;
  const top = list?.getBoundingClientRect().top ?? 0;
  const anchor = list ? [...list.querySelectorAll<HTMLButtonElement>(".history-row")].find(row => row.getBoundingClientRect().bottom > top) : undefined;
  const anchorId = anchor?.id;
  const anchorOffset = anchor ? anchor.getBoundingClientRect().top - top : 0;
  loading.value = true; loadingMore.value = false; pageError.value = "";
  const request = { query: query.value, filter: filter.value, offset: 0, limit: 50 };
  try {
    let value = await getClipboardHistory(request);
    let resets = 0;
    while (value.hasMore && value.entries.length < targetCount) {
      if (disposed || version !== refreshVersion) return;
      const page = await getClipboardHistory({ ...request, offset: value.entries.length, revision: value.revision });
      if (page.reset) { value = page; if (++resets >= 2) break; }
      else value = { ...page, entries: [...value.entries, ...page.entries] };
    }
    if (!disposed && version === refreshVersion) {
      snapshot.value = value;
      await nextTick();
      const restored = anchorId ? document.getElementById(anchorId) : null;
      if (list && restored) list.scrollTop += restored.getBoundingClientRect().top - list.getBoundingClientRect().top - anchorOffset;
    }
  } catch (cause) { if (!disposed && version === refreshVersion) { retryRefresh = true; pageError.value = String(cause); } }
  finally {
    if (!disposed && version === refreshVersion) {
      loading.value = false;
      await nextTick();
      if (listRef.value && listRef.value.scrollTop + listRef.value.clientHeight >= listRef.value.scrollHeight - 120) void loadMore();
    }
  }
}
async function loadMore() {
  if (disposed || loading.value || loadingMore.value || !snapshot.value.hasMore || pageError.value) return;
  const version = refreshVersion;
  loadingMore.value = true;
  try {
    const page = await getClipboardHistory({ query: query.value, filter: filter.value, offset: snapshot.value.entries.length, limit: 50, revision: snapshot.value.revision });
    if (disposed || version !== refreshVersion) return;
    if (page.reset) {
      snapshot.value = page;
      if (listRef.value) listRef.value.scrollTop = 0;
    } else {
      const known = new Set(snapshot.value.entries.map(entry => entry.id));
      snapshot.value = { ...page, entries: [...snapshot.value.entries, ...page.entries.filter(entry => !known.has(entry.id))] };
    }
  } catch (cause) { if (!disposed && version === refreshVersion) { retryRefresh = false; pageError.value = String(cause); } }
  finally {
    if (!disposed && version === refreshVersion) {
      loadingMore.value = false;
      await nextTick();
      onListScroll();
    }
  }
}
function onListScroll() {
  const list = listRef.value;
  if (list && list.scrollTop + list.clientHeight >= list.scrollHeight - 120) void loadMore();
}
async function retryPage() {
  pageError.value = "";
  if (retryRefresh || !snapshot.value.entries.length) await refresh(); else await loadMore();
}

function focus() { searchRef.value?.focus(); }
async function action(run: () => Promise<void>) {
  if (busy.value) return;
  busy.value = true; error.value = ""; status.value = "";
  try { await run(); await refresh(); }
  catch (cause) { error.value = cause instanceof Error ? cause.message : String(cause); }
  finally { busy.value = false; }
}
async function paste() {
  const entry = selected.value;
  if (!entry || busy.value) return;
  busy.value = true; error.value = ""; status.value = ""; pasteFailed.value = false;
  try { await pasteClipboard(entry); }
  catch (cause) {
    error.value = cause instanceof Error ? cause.message : String(cause);
    pasteFailed.value = true;
    await nextTick();
    await permissionRef.value?.check();
  }
  finally { busy.value = false; }
}
async function importCurrent() {
  await action(async () => { addPreviewClipboard(await navigator.clipboard.readText()); });
}
function demo() {
  const texts = ["会议记录\n\n本周完成 JSON 编辑器和文本 Diff。\n下周继续完善剪贴板历史。", "https://www.alfredapp.com/help/features/clipboard/", '{\n  "name": "JSTools",\n  "features": ["JSON", "Diff", "Clipboard"],\n  "local": true\n}'];
  void action(async () => { for (const text of texts) addPreviewClipboard(text); });
}
async function move(direction: number) {
  const count = matches.value.length;
  if (!count) return;
  const index = matches.value.findIndex((entry) => entry.id === selectedId.value);
  if (direction > 0 && index === count - 1 && snapshot.value.hasMore) {
    await loadMore();
    if (matches.value.length > count) selectedId.value = matches.value[count]!.id;
    return;
  }
  selectedId.value = matches.value[(index + direction + count) % count]!.id;
}
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  const modifier = event.metaKey || event.ctrlKey;
  if (isDetachShortcut(event, appSettings.value.detachShortcut)) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    if (event.target instanceof HTMLTextAreaElement) return;
    event.preventDefault(); event.stopPropagation(); move(event.key === "ArrowDown" ? 1 : -1);
  } else if (event.key === "Enter") {
    event.preventDefault(); event.stopPropagation(); if (!event.repeat) void paste();
  } else if (modifier && event.key.toLowerCase() === "f") {
    event.preventDefault(); event.stopPropagation(); focus();
  } else if (modifier && event.key.toLowerCase() === "s" && selected.value) {
    event.preventDefault(); event.stopPropagation();
    const entry = selected.value; void action(() => favoriteClipboard(entry.id, !entry.favorite));
  } else if (event.key === "Escape" && (query.value || confirmClear.value)) {
    event.preventDefault(); event.stopPropagation(); query.value = ""; confirmClear.value = false; focus();
  }
}
onMounted(async () => {
  if (native) {
    try {
      const off = await listen("clipboard-history-changed", () => { void refresh(); });
      if (disposed) off(); else unlisten = off;
    } catch (cause) { error.value = String(cause); }
  } else { window.addEventListener("storage", storageChanged); }
  await refresh(); await nextTick(); focus();
  if (!disposed && listRef.value && sentinelRef.value) { observer = new IntersectionObserver(entries => { if (entries.some(entry => entry.isIntersecting)) void loadMore(); }, { root: listRef.value, rootMargin: "120px" }); observer.observe(sentinelRef.value); }
});
onUnmounted(() => { disposed = true; refreshVersion += 1; observer?.disconnect(); unlisten?.(); window.removeEventListener("storage", storageChanged); });
defineExpose({ focus });
</script>

<template>
  <section class="clipboard-workspace" aria-label="剪贴板历史工作区" @keydown="onKeydown">
    <div class="clipboard-toolbar">
      <div class="history-search"><span aria-hidden="true">⌕</span><input ref="searchRef" v-model="query" aria-label="搜索剪贴板历史" placeholder="搜索内容、文件名或来源应用…" autocomplete="off" spellcheck="false" /></div>
      <button class="pause" type="button" :disabled="busy" @click="action(() => setClipboardEnabled(!snapshot.enabled))"><span :class="{ paused: !snapshot.enabled }" />{{ snapshot.enabled ? '暂停记录' : '继续记录' }}</button>
    </div>
    <div class="history-filters" role="group" aria-label="历史筛选">
      <button type="button" :class="{ active: filter === 'all' }" :aria-pressed="filter === 'all'" @click="filter = 'all'">全部 <small>{{ snapshot.historyCount }}</small></button>
      <button type="button" :class="{ active: filter === 'favorites' }" :aria-pressed="filter === 'favorites'" @click="filter = 'favorites'">收藏 <small>{{ favorites }}</small></button>
      <button type="button" :class="{ active: filter === 'links' }" :aria-pressed="filter === 'links'" @click="filter = 'links'">链接</button>
      <button type="button" :class="{ active: filter === 'images' }" @click="filter='images'">图片</button><button type="button" :class="{ active: filter === 'files' }" @click="filter='files'">文件</button>
      <span class="spacer" /><button type="button" @click="openSettings().catch(cause => error=String(cause))">设置</button>
      <button class="clear-history" type="button" :disabled="busy || !snapshot.recentCount" @click="confirmClear = !confirmClear">清空历史</button>
    </div>
    <div v-if="!native" class="preview-note">浏览器预览：后台记录由桌面应用提供。<button type="button" @click="importCurrent">读取当前剪贴板</button><button type="button" @click="demo">填入示例</button></div>
    <div v-if="confirmClear" class="confirm-clear" role="alert">清空未收藏的记录？收藏会保留。<button type="button" :disabled="busy" @click="action(async () => { await clearClipboard(); confirmClear = false; })">确认清空</button><button type="button" @click="confirmClear = false">取消</button></div>
    <div class="history-content">
      <div ref="listRef" class="history-list" role="listbox" aria-label="剪贴板历史" @scroll.passive="onListScroll">
        <div v-if="loading && !matches.length" class="empty-list">正在读取历史…</div>
        <div v-else-if="!matches.length && !pageError" class="empty-list"><span class="empty-icon">▤</span><strong>{{ query || filter !== 'all' ? '没有匹配的记录' : '还没有剪贴板记录' }}</strong><span>{{ query || filter !== 'all' ? '试试其他关键词或切换到全部' : '复制一段文字，历史会自动出现在这里' }}</span></div>
        <button v-for="entry in matches" :id="'clipboard-' + entry.id" :key="entry.id" type="button" class="history-row" :class="{ selected: selectedId === entry.id }" role="option" :aria-selected="selectedId === entry.id" @click="selectedId = entry.id" @dblclick="paste">
          <img v-if="entry.sourceApp?.icon && !failedIcons.has(entry.id)" class="source-app-icon" :src="entry.sourceApp.icon" :alt="entry.sourceApp.name + ' 图标'" @error="failedIcons.add(entry.id)" />
          <span v-else class="entry-icon" :class="{ link: clipboardKind(entry.text) === '链接', json: clipboardKind(entry.text) === 'JSON' }" aria-hidden="true">{{ entry.sourceApp?.name?.slice(0, 1) || (entry.kind === 'image' ? '▧' : entry.kind === 'file' ? '▱' : clipboardKind(entry.text) === 'JSON' ? '{}' : clipboardKind(entry.text) === '链接' ? '↗' : 'T') }}</span>
          <span class="entry-content"><strong>{{ clipboardEntryTitle(entry) }}</strong><span class="entry-source" :title="entry.sourceApp?.inferred ? '复制时的前台应用' : '复制来源'">{{ entry.sourceApp?.name || '来源未知' }}<small v-if="entry.sourceApp?.inferred"> · 前台应用</small></span><span>{{ clipboardTime(entry.copiedAt) }} · {{ entry.kind === 'file' ? clipboardFileNames(entry).length + ' 个文件' : entry.kind === 'image' ? '图片' : Array.from(entry.text).length + ' 字符' }} <span v-if="entry.copyCount > 1">· {{ entry.copyCount }} 次</span></span></span>
          <span v-if="entry.favorite" class="favorite-star" aria-label="已收藏">★</span>
        </button>
        <div ref="sentinelRef" class="page-state" role="status"><span v-if="loadingMore">正在加载更多…</span><template v-else-if="pageError"><span>{{ pageError }}</span><button type="button" @click="retryPage">重试</button></template><button v-else-if="snapshot.hasMore" type="button" @click="loadMore">加载更多</button><span v-else-if="matches.length">已加载全部 {{ snapshot.total }} 条</span></div>
      </div>
      <div class="history-preview">
        <template v-if="selected">
          <div class="preview-heading"><span>{{ selected.kind === 'image' ? '图片' : selected.kind === 'file' ? '文件' : clipboardKind(selected.text) }}预览</span><button type="button" :disabled="busy" :aria-label="selected.favorite ? '取消收藏' : '收藏记录'" :class="{ starred: selected.favorite }" @click="action(() => favoriteClipboard(selected!.id, !selected!.favorite))">{{ selected.favorite ? '★ 已收藏' : '☆ 收藏' }}</button></div>
          <div class="preview-source"><img v-if="selected.sourceApp?.icon && !failedIcons.has(selected.id)" :src="selected.sourceApp.icon" alt="" /><span>{{ selected.sourceApp?.inferred ? '复制时前台应用：' : '来自：' }}{{ selected.sourceApp?.name || '来源未知' }}</span></div>
          <ClipboardFilePreview v-if="selected.kind === 'file'" :entry="selected" />
          <div v-else-if="selected.kind === 'image'" class="image-preview"><img v-if="imagePreview" :src="imagePreview" alt="剪贴板图片预览" /><span v-else>正在读取图片…</span></div>
          <textarea v-else class="preview-text" :value="selected.text" readonly aria-label="剪贴板完整内容" spellcheck="false" />
          <ClipboardQr v-if="selected.kind === 'image'" :key="selected.id" :source="imagePreview" /><div class="preview-meta">{{ new Date(selected.copiedAt).toLocaleString('zh-CN', { hour12: false }) }}<span>{{ selected.kind === 'file' ? clipboardFileNames(selected).length + ' 个文件' : selected.kind === 'image' ? '图片' : selected.text.split('\n').length + ' 行' }}</span></div>
          <div class="preview-actions"><button class="delete-entry" type="button" :disabled="busy" @click="action(() => deleteClipboard(selected!.id))">删除记录</button><span class="spacer" /><button class="copy-entry" type="button" :disabled="busy" @click="paste">粘贴内容 <kbd>↵</kbd></button></div>
        </template>
        <div v-else class="preview-empty">选择一条记录<br /><span>完整内容将在这里显示</span></div>
      </div>
    </div>
    <AccessibilityPermission v-if="native && pasteFailed" ref="permissionRef" />
    <div class="clipboard-status" aria-live="polite"><span v-if="error || snapshot.error" class="error" role="alert">{{ error || snapshot.error }}</span><span v-else>{{ status || (snapshot.enabled ? (appSettings.clipboard.maxEntries === 0 ? '本地保存 · 条数不限制' : '本地保存 · 最多 ' + appSettings.clipboard.maxEntries + ' 条') + ' · 已加载 ' + matches.length + ' / ' + snapshot.total : '已暂停记录，新复制的内容不会保存') }}</span></div>
    <footer class="clipboard-footer"><span>↑ ↓ 选择 · Enter 粘贴 · Ctrl / ⌘ + S 收藏<span v-if="direct"> · Esc 关闭</span></span><span>{{ shortcutLabel(appSettings.detachShortcut) }} {{ detached ? '再开一个窗口' : '独立窗口' }}</span></footer>
  </section>
</template>

<style scoped>
.page-state { padding: 12px 8px; min-height: 38px; display: flex; justify-content: center; align-items: center; flex-wrap: wrap; gap: 6px; color: var(--muted); font-size: 10px; text-align: center; overflow-wrap: anywhere; }
.image-preview {flex:1;min-height:0;display:flex;align-items:center;justify-content:center;padding:12px;overflow:auto}.image-preview img {max-width:100%;max-height:100%;object-fit:contain}.image-preview span {color:var(--muted);font-size:11px}
.clipboard-workspace { flex: 1; min-height: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line); }
.clipboard-toolbar { display: flex; align-items: center; gap: 12px; padding: 14px 16px 10px; flex: none; }
.history-search { flex: 1; display: flex; align-items: center; gap: 8px; padding: 8px 11px; border: 1px solid var(--line); border-radius: 8px; background: var(--field); }
.history-search > span { color: var(--muted); font-size: 20px; line-height: 1; }.history-search:focus-within { border-color: var(--accent); }
input { width: 100%; border: 0; outline: 0; color: inherit; background: transparent; font-size: 13px; }input::placeholder { color: var(--muted); }
button { border: 1px solid var(--line); border-radius: 6px; background: var(--field); color: inherit; font-size: 11px; padding: 6px 9px; }button:hover:not(:disabled) { background: var(--selected); }
.pause { display: flex; align-items: center; gap: 6px; border: 0; background: transparent; color: var(--muted); white-space: nowrap; }.pause > span { height: 6px; width: 6px; border-radius: 50%; background: #34a375; }.pause > span.paused { background: #d39a43; }
.history-filters { display: flex; align-items: center; gap: 6px; padding: 0 16px 12px; flex: none; }.history-filters > button { border: 0; background: transparent; color: var(--muted); }.history-filters > button.active { color: var(--accent); background: var(--selected); }.history-filters small { font-size: 10px; opacity: 0.8; padding-left: 4px; }.spacer { flex: 1; }
.history-content { flex: 1; min-height: 100px; display: grid; grid-template-columns: 43% 57%; margin: 0 16px; border: 1px solid var(--line); border-radius: 9px; overflow: hidden; background: var(--field); }
.history-list { overflow-y: auto; min-height: 0; padding: 5px; }.history-row { display: flex; align-items: center; gap: 10px; width: 100%; height: 80px; padding: 10px; text-align: left; border: 0; background: transparent; border-radius: 6px; }.history-row.selected { background: var(--selected); }
.source-app-icon { flex: none; width: 32px; height: 32px; object-fit: contain; }
.entry-source { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.entry-source small { font-size: 9px; opacity: 0.7; }
.preview-source { flex: none; display: flex; align-items: center; gap: 6px; padding: 8px 12px 0; color: var(--muted); font-size: 10px; }.preview-source img { width: 16px; height: 16px; object-fit: contain; }
.entry-icon { flex: none; width: 31px; height: 34px; border-radius: 7px; display: grid; place-items: center; color: #5c70a4; background: #e9eef9; font: 600 14px ui-monospace, monospace; }.entry-icon.link { color: #23876a; background: #e0f3ea; }.entry-icon.json { color: #8652b0; background: #eee3fa; }
.entry-content { min-width: 0; display: flex; flex-direction: column; gap: 6px; flex: 1; }.entry-content strong { font-size: 12px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.entry-content > span { font-size: 10px; color: var(--muted); }.favorite-star { color: #c59839; font-size: 13px; }
.history-preview { display: flex; flex-direction: column; min-height: 0; min-width: 0; border-left: 1px solid var(--line); }.preview-heading { display: flex; align-items: center; justify-content: space-between; padding: 10px 12px; border-bottom: 1px solid var(--line); color: var(--muted); font-size: 11px; }.preview-heading button { padding: 4px 7px; border: 0; background: transparent; }.starred { color: #b88929; }
.preview-text { flex: 1; min-height: 0; width: 100%; padding: 15px; border: 0; outline: 0; background: transparent; color: inherit; resize: none; user-select: text; font: 12px/1.8 ui-monospace, 'SFMono-Regular', Menlo, Consolas, monospace; }
.preview-meta { display: flex; justify-content: space-between; gap: 8px; padding: 8px 12px; font-size: 10px; color: var(--muted); }.preview-actions { display: flex; align-items: center; gap: 8px; padding: 8px 12px 12px; }.delete-entry { border: 0; color: var(--muted); background: transparent; }.copy-entry { color: white; background: #6258d6; border-color: #6258d6; padding: 7px 11px; }.copy-entry:hover:not(:disabled) { background: #5348c7; }kbd { font-family: inherit; padding-left: 8px; opacity: 0.7; }
.empty-list { height: 100%; display: flex; align-items: center; justify-content: center; flex-direction: column; gap: 10px; text-align: center; padding: 18px; color: var(--muted); font-size: 11px; }.empty-icon { font-size: 34px; opacity: 0.4; }.empty-list strong { font-size: 13px; font-weight: 500; }.preview-empty { margin: auto; text-align: center; color: var(--muted); font-size: 13px; line-height: 2; }.preview-empty span { font-size: 11px; opacity: 0.8; }
.clipboard-status { flex: none; min-height: 35px; max-height: 80px; overflow-y: auto; padding: 10px 18px; font-size: 11px; color: var(--muted); user-select: text; }.error { color: #c44653; }.clipboard-footer { display: flex; flex-wrap: wrap; gap: 6px; justify-content: space-between; padding: 10px 18px; font-size: 10px; color: var(--muted); border-top: 1px solid var(--line); }
.preview-note, .confirm-clear { flex: none; padding: 5px 16px 10px; color: var(--muted); font-size: 10px; display: flex; align-items: center; flex-wrap: wrap; gap: 7px; }.preview-note button { font-size: 10px; padding: 4px 6px; }.confirm-clear { color: #b77927; }
@media (max-width: 620px) { .history-content { margin: 0 10px; grid-template-columns: 45% 55%; }.clipboard-toolbar { padding: 10px; gap: 6px; }.history-filters { padding: 0 10px 10px; }.history-row { padding: 8px 5px; gap: 6px; }.entry-icon { width: 24px; height: 28px; }.clipboard-footer { padding: 8px 12px; }.entry-content strong { font-size: 11px; } }
@media (prefers-color-scheme: dark) { .error { color: #ff929b; }.entry-icon { background: #2f3850; color: #afbfef; }.entry-icon.link { background: #25463b; color: #8bdbb7; }.entry-icon.json { background: #423355; color: #d2b0ff; } }
</style>
