<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch, nextTick } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { formatFileSize } from "../clipboard-model";
interface Item {
  id: number;
  name: string;
  path: string;
  directory: boolean;
  size: number;
  modified: number;
}
interface Status {
  scope: string;
  indexing: boolean;
  restoring: boolean;
  syncing: boolean;
  fullAccess: boolean;
  count: number;
  elapsedMs: number;
  backend: string;
  warning: string | null;
}
const props = defineProps<{
  modelValue: string;
  initialState?: Record<string, unknown>;
  detached?: boolean;
}>();
defineEmits<{ "update:modelValue": [value: string] }>();
const query = ref(
  typeof props.initialState?.query === "string"
    ? props.initialState.query
    : props.modelValue,
);
const kind = ref(
  ["all", "files", "folders"].includes(String(props.initialState?.kind))
    ? String(props.initialState?.kind)
    : "all",
);
const sort = ref(
  ["name", "modified", "size"].includes(String(props.initialState?.sort))
    ? String(props.initialState?.sort)
    : "name",
);
const regexMode = ref(props.initialState?.regexMode === true);
const more = ref<HTMLDivElement | null>(null);
let observer: IntersectionObserver | undefined;
const hasMore = ref(false);
let nextOffset = 0;
function autoLoad() {
  if (!disposed && !loading.value && !error.value && hasMore.value && more.value) {
    const rect = more.value.getBoundingClientRect();
    const table = more.value.closest('.file-table')!.getBoundingClientRect();
    if (rect.top <= table.bottom + 100 && rect.bottom >= table.top) void search(true);
  }
}
const status = ref<Status>({
  scope: "",
  indexing: false,
  restoring: false,
  syncing: false,
  fullAccess: false,
  count: 0,
  elapsedMs: 0,
  backend: "",
  warning: null,
});
const files = ref<Item[]>([]);
const total = ref(0);
const elapsed = ref(0);
const offset = ref(0);
const loading = ref(false);
const restoring = ref(false);
const permissionReady = ref(false);
const fullAccess = ref(false);
let restorePoll: ReturnType<typeof setInterval> | undefined;
const error = ref("");
const input = ref<HTMLInputElement | null>(null);
let timer: ReturnType<typeof setTimeout> | undefined;
let version = 0;
let disposed = false;
let off: (() => void) | undefined;
async function search(append = false) {
  if (append && loading.value) return;
  const current = ++version;
  if (!isTauri()) {
    error.value = "文件索引需要在桌面应用中使用。";
    return;
  }
  loading.value = true;
  error.value = "";
  try {
    const result = await invoke<{
      files: Item[];
      total: number;
      elapsedMs: number;
      status: Status;
    }>("file_search_query", {
      query: query.value,
      kind: kind.value,
      sort: sort.value,
      offset: append ? nextOffset : 0,
      regexMode: regexMode.value,
    });
    if (disposed || current !== version) return;
    nextOffset = (append ? nextOffset : 0) + result.files.length;
    files.value = append ? [...files.value, ...result.files.filter(item => !files.value.some(old => old.id === item.id))] : result.files;
    hasMore.value = result.files.length > 0 && nextOffset < result.total;
    total.value = result.total;
    elapsed.value = result.elapsedMs;
    status.value = result.status;
    if (result.status.count > 0) restoring.value = result.status.restoring;
  } catch (cause) {
    if (current === version) error.value = String(cause);
  } finally {
    if (current === version) { loading.value = false; await nextTick(); autoLoad(); }
  }
}
async function run() {
  if (!isTauri()) return search();
  if (!status.value.scope) return scope();
  try { await invoke("file_index_start"); await search(); } catch (cause) { error.value = String(cause); }
}
function changed() {
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => void search(), 200);
}
watch([query, kind, sort, regexMode], () => {
  version++;
  files.value = [];
  offset.value = 0;
  nextOffset = 0; hasMore.value = false;
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => void search(), 100);
});
const mac = /Mac/.test(navigator.platform);
async function permissions() {
  try { await invoke("file_index_permissions"); } catch (cause) { error.value = String(cause); }
}
async function scope() {
  try {
    await invoke("file_index_scope");
    await search();
  } catch (cause) {
    error.value = String(cause);
  }
}
async function open(item: Item, reveal = false) {
  try {
    await invoke("file_search_open", { id: item.id, reveal });
  } catch (cause) {
    error.value = String(cause);
  }
}
function focus() {
  input.value?.focus();
}
function getState() {
  return { query: query.value, kind: kind.value, sort: sort.value, regexMode: regexMode.value };
}
function scroll(event: Event) {
  const element = event.target as HTMLElement;
  if (
    !error.value && !loading.value &&
    hasMore.value &&
    element.scrollTop + element.clientHeight >= element.scrollHeight - 100
  )
    void search(true);
}
async function refreshPermission() {
  if (!isTauri() || !mac || disposed) return;
  try { fullAccess.value = await invoke<boolean>("file_index_permission_status"); permissionReady.value = true; }
  catch { permissionReady.value = false; }
}
async function pollRestore() {
  if (disposed || !isTauri()) return;
  try {
    const value = await invoke<Status>("file_index_status");
    if (disposed) return;
    status.value = value;
    if (value.count > 0 && !loading.value) await search();
  } catch (cause) { if (!disposed) error.value = String(cause); }
}
onMounted(async () => {
  window.addEventListener("focus", refreshPermission);
  observer = new IntersectionObserver(() => autoLoad(), { root: more.value?.closest('.file-table') ?? null, rootMargin: '100px' });
  if (more.value) observer.observe(more.value);
  if (!isTauri()) { await search(); return; }
  restoring.value = true;
  void refreshPermission();
  restorePoll = setInterval(() => void pollRestore(), 1000);
  try {
    const stop = await listen("file-index-changed", changed);
    if (disposed) { stop(); return; }
    off = stop;
    const value = await invoke<Status>("file_index_ensure");
    if (disposed) return;
    status.value = value;
    await search();
  } catch (cause) {
    if (!disposed) error.value = String(cause);
  } finally {
    if (!disposed) restoring.value = false;
    if (restorePoll) clearInterval(restorePoll);
  }
});
onUnmounted(() => {
  disposed = true;
  window.removeEventListener("focus", refreshPermission);
  version++;
  off?.();
  observer?.disconnect();
  if (restorePoll) clearInterval(restorePoll);
  if (timer) clearTimeout(timer);
});
defineExpose({ focus, run, getState });
</script>
<template>
  <section class="file-search">
    <div class="search-bar">
      <span>⌕</span
      ><input
        ref="input"
        v-model="query"
        aria-label="搜索文件"
        :placeholder="regexMode ? '正则匹配文件名，例如 \\.json$、^report、(png|jpg)$' : '搜索文件名、扩展名、中文或拼音…'"
      /><button class="regex-toggle" :class="{ active: regexMode }" :aria-pressed="regexMode" title="正则模式：按文件名匹配，忽略大小写" @click="regexMode = !regexMode">.*</button><select v-model="kind" aria-label="文件类型筛选">
        <option value="all">全部</option>
        <option value="files">文件</option>
        <option value="folders">文件夹</option></select
      ><select v-model="sort" aria-label="文件排序">
        <option value="name">按名称</option>
        <option value="modified">最近修改</option>
        <option value="size">按大小</option>
      </select>
    </div>
    <div class="index-bar">
      <span
        >{{ restoring ? "正在恢复索引" : status.indexing ? "正在建立索引" : status.syncing ? "正在同步文件变化" : "实时文件索引" }} ·
        {{ status.count.toLocaleString() }} 项</span
      ><small>{{ status.scope || "当前用户目录" }}</small
      ><button @click="scope">选择目录</button
      ><button @click="run" :disabled="restoring || status.indexing || status.syncing">重建索引</button>
    </div>
    <div v-if="!restoring && !status.restoring && (!status.scope || mac && permissionReady && !fullAccess)" class="permission-guide">
      <span>{{ !status.scope ? "先选择需要检索的目录，软件会保存索引并自动更新。" : "文件权限由系统管理；首次选择目录授权，或先开启完全磁盘访问。" }}</span>
      <button v-if="mac && permissionReady && !fullAccess" @click="permissions">打开完全磁盘访问设置</button>
    </div>
    <div class="file-table" @scroll.passive="scroll">
      <div class="table-heading">
        <span>名称</span><span>位置</span><span>大小</span><span>操作</span>
      </div>
      <div v-if="!files.length" class="empty">
        <strong>{{
          restoring
            ? "正在读取已保存索引…"
            : loading
            ? "正在搜索…"
            : status.indexing
              ? "索引建立中，结果会逐步出现"
              : query
                ? "没有找到匹配文件"
                : "建立索引后，全部文件会出现在这里"
        }}</strong>
        <p>按文件名检索 · 支持中文、拼音、多个关键词</p>
      </div>
      <article v-for="file in files" :key="file.id" @dblclick="open(file)">
        <span class="name" :title="file.name"
          ><i>{{ file.directory ? "▰" : "▱" }}</i
          >{{ file.name }}</span
        ><span class="path" :title="file.path">{{ file.path }}</span
        ><span>{{ file.directory ? "—" : formatFileSize(file.size) }}</span>
        <div>
          <button @click="open(file)">打开</button
          ><button @click="open(file, true)">定位</button>
        </div>
      </article>
      <div ref="more" class="more" role="status">
        {{ loading && files.length ? "正在加载…" : hasMore ? "向下滚动自动加载" : files.length ? "已显示全部结果" : "" }}
      </div>
    </div>
    <footer>
      <span :class="{ error: error }">{{
        error || status.warning || status.backend || "本地索引 · 不扫描文件正文"
      }}</span
      ><span>{{ total.toLocaleString() }} 个结果 · {{ elapsed }} ms</span>
    </footer>
  </section>
</template>
<style scoped>
.file-search {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  border-top: 1px solid var(--line);
}
.search-bar {
  display: flex;
  gap: 8px;
  align-items: center;
  margin: 16px 18px 10px;
  padding: 9px 12px;
  background: var(--field);
  border: 1px solid var(--line);
  border-radius: 10px;
}
.search-bar > span {
  font-size: 24px;
  color: var(--muted);
}
.search-bar input {
  flex: 1;
  min-width: 0;
  border: 0;
  background: none;
  color: inherit;
  outline: none;
  font-size: 13px;
}
.search-bar select {
  max-width: 100px;
  font-size: 10px;
  background: var(--surface);
  color: inherit;
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 6px;
}
.index-bar {
  display: flex;
  gap: 8px;
  align-items: center;
  padding: 0 18px 12px;
  font-size: 10px;
  color: var(--muted);
}
.index-bar small {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
button {
  background: var(--field);
  color: inherit;
  border: 1px solid var(--line);
  border-radius: 6px;
  padding: 5px 8px;
  font-size: 10px;
  cursor: pointer;
}
.file-table {
  flex: 1;
  min-height: 0;
  overflow: auto;
  border: 1px solid var(--line);
  border-radius: 9px;
  margin: 0 18px;
  background: var(--field);
}
article,
.table-heading {
  display: grid;
  grid-template-columns: minmax(140px, 1.2fr) minmax(80px, 1.5fr) 70px 95px;
  gap: 12px;
  align-items: center;
  padding: 10px 12px;
  border-bottom: 1px solid var(--line);
  font-size: 11px;
}
article:hover {
  background: var(--selected);
}
.table-heading {
  position: sticky;
  top: 0;
  background: var(--surface);
  color: var(--muted);
  font-size: 10px;
}
.name {
  display: flex;
  gap: 8px;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.name i {
  font-size: 18px;
  color: #9184cf;
  font-style: normal;
}
.path {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--muted);
  font-size: 10px;
}
article > div {
  display: flex;
  gap: 4px;
}
.empty {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-direction: column;
  min-height: 180px;
  color: var(--muted);
  font-size: 12px;
}
.empty p {
  font-size: 10px;
}
.more {
  text-align: center;
  padding: 12px;
}
footer {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 18px;
  font-size: 9px;
  color: var(--muted);
}
.error {
  color: #c44653;
}
</style>

<style scoped>
.regex-toggle { font: 700 16px ui-monospace, monospace; padding: 4px 8px; }
.regex-toggle.active { color: var(--accent); border-color: var(--accent); background: var(--selected); }
.more { color: var(--muted); font-size: 10px; }
</style>

<style scoped>
.permission-guide { display:flex; flex-wrap:wrap; align-items:center; gap:8px; margin:0 18px 10px; padding:10px; border-radius:8px; background:var(--selected); color:var(--muted); font-size:11px; }
.permission-guide label { display:flex; align-items:center; gap:5px; }
</style>
