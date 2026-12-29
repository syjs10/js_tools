<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { openLauncherSource, searchChromeSources } from "../launcher-api";
import { launcherItemDomId, type LauncherSourceItem } from "../launcher-model";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const query = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const inputRef = ref<HTMLInputElement | null>(null);
const items = ref<LauncherSourceItem[]>([]);
const warnings = ref<string[]>([]);
const loading = ref(false);
const opening = ref(false);
const error = ref("");
const selectedIndex = ref(0);
const selected = computed(() => items.value[selectedIndex.value]);
let version = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
let disposed = false;

function focus() { inputRef.value?.focus(); }
function schedule() {
  const request = ++version;
  if (timer) clearTimeout(timer);
  items.value = []; warnings.value = []; error.value = ""; selectedIndex.value = 0; loading.value = false;
  const text = query.value.trim();
  if (!text) return;
  if (Array.from(text).length > 200) { error.value = "搜索内容最多 200 个字符。"; return; }
  loading.value = true;
  timer = setTimeout(() => { void search(text, request); }, 180);
}
async function search(text: string, request: number) {
  try {
    const response = await searchChromeSources(text);
    if (disposed || request !== version) return;
    items.value = response.items.filter(item => item.kind === 'bookmark' || item.kind === 'history');
    warnings.value = response.warnings;
  } catch (cause) { if (!disposed && request === version) error.value = String(cause); }
  finally { if (!disposed && request === version) loading.value = false; }
}
async function open(item: LauncherSourceItem) {
  if (opening.value) return;
  opening.value = true; error.value = "";
  try { await openLauncherSource(item.id); }
  catch (cause) { if (!disposed) error.value = String(cause); }
  finally { if (!disposed) opening.value = false; }
}
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing || event.altKey || event.metaKey || event.ctrlKey) return;
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault(); event.stopPropagation();
    if (items.value.length) selectedIndex.value = (selectedIndex.value + (event.key === 'ArrowDown' ? 1 : -1) + items.value.length) % items.value.length;
  } else if (event.key === 'Enter') {
    event.preventDefault(); event.stopPropagation();
    if (selected.value && !event.repeat) void open(selected.value);
  }
}
watch(query, schedule, { immediate: true, flush: 'sync' });
watch(selectedIndex, async () => {
  await nextTick();
  if (selected.value) document.getElementById(launcherItemDomId(selected.value))?.scrollIntoView({ block: 'nearest' });
});
onMounted(focus);
onUnmounted(() => { disposed = true; version++; if (timer) clearTimeout(timer); });
function getState(): Record<string, unknown> { return {}; }
defineExpose({ focus, getState });
</script>

<template>
  <section class="chrome-workspace" aria-label="Chrome 搜索插件" @keydown="onKeydown">
    <div class="chrome-search">
      <span class="chrome-symbol" aria-hidden="true">◎</span>
      <input ref="inputRef" v-model="query" aria-label="搜索 Chrome 历史和书签" placeholder="搜索网页标题、网址或书签文件夹…" role="combobox" aria-autocomplete="list" aria-expanded="true" aria-controls="chrome-results" :aria-activedescendant="selected ? launcherItemDomId(selected) : undefined" autocomplete="off" spellcheck="false" />
      <button v-if="query" type="button" aria-label="清空 Chrome 搜索" @click="query = ''; focus()">×</button>
    </div>
    <div class="results-heading"><span>书签与浏览历史</span><span>{{ loading ? '正在搜索…' : items.length + ' 个结果' }}</span></div>
    <div id="chrome-results" class="chrome-results" role="listbox" aria-label="Chrome 检索结果" :aria-busy="loading">
      <button v-for="(item, index) in items" :id="launcherItemDomId(item)" :key="item.id" type="button" class="chrome-row" :class="{ selected: index === selectedIndex }" role="option" :aria-selected="index === selectedIndex" :disabled="opening" @mouseenter="selectedIndex = index" @focus="selectedIndex = index" @click="open(item)">
        <span class="result-icon" :class="item.kind" aria-hidden="true">{{ item.kind === 'bookmark' ? '☆' : '◷' }}</span>
        <span class="result-info"><strong>{{ item.title }}</strong><span :title="item.url ?? ''">{{ item.url }}</span><small>{{ [item.profile, item.subtitle].filter(Boolean).join(' · ') }}</small></span>
        <span class="result-kind">{{ item.kind === 'bookmark' ? '书签' : '历史' }}</span><span v-if="index === selectedIndex" class="enter-hint" aria-hidden="true">↵</span>
      </button>
      <div v-if="!items.length" class="chrome-empty" role="status"><span class="empty-symbol" aria-hidden="true">◎</span><strong>{{ loading ? '正在搜索 Chrome' : query.trim() ? '没有找到匹配的网页' : '搜索 Chrome 历史和书签' }}</strong><span>{{ loading ? '请稍候…' : query.trim() ? '试试网页标题、网址或其他关键词' : '输入关键词后搜索，选中结果在对应 Chrome 配置中打开' }}</span></div>
    </div>
    <div v-if="error || warnings.length" class="chrome-message" :class="{ error }" role="status">{{ error || warnings.join(' ') }}<button v-if="query.trim() && !loading" type="button" @click="schedule">重试</button></div>
    <footer><span>↑ ↓ 选择 · Enter 打开 · {{ detached ? 'Esc 关闭窗口' : 'Esc 返回' }}</span><span>本地检索 · Chrome</span></footer>
  </section>
</template>

<style scoped>
.chrome-workspace { display: flex; flex: 1; min-height: 0; flex-direction: column; border-top: 1px solid var(--line); }
.chrome-search { display: flex; align-items: center; gap: 12px; margin: 16px 16px 10px; padding: 10px 12px; border: 1px solid var(--line); border-radius: 10px; background: var(--field); }
.chrome-search:focus-within { border-color: var(--accent); }.chrome-symbol { font-size: 24px; color: var(--accent); }.chrome-search input { flex: 1; min-width: 0; outline: 0; border: 0; background: transparent; color: inherit; font-size: 14px; }.chrome-search input::placeholder { color: var(--muted); }.chrome-search button { border: 0; border-radius: 5px; background: transparent; color: var(--muted); font-size: 20px; padding: 0 5px; }
.results-heading { display: flex; justify-content: space-between; padding: 0 20px 10px; font-size: 11px; color: var(--muted); }.chrome-results { flex: 1; min-height: 0; overflow-y: auto; padding: 0 8px 8px; }.chrome-row { display: flex; align-items: center; gap: 12px; width: 100%; border: 0; border-radius: 9px; background: transparent; color: inherit; padding: 12px; text-align: left; }.chrome-row.selected { background: var(--selected); }.result-icon { display: grid; place-items: center; flex: none; width: 36px; height: 36px; border-radius: 9px; font-size: 24px; }.bookmark { color: #ad7828; background: #fff0d3; }.history { color: #217f6b; background: #e0f1ed; }.result-info { display: flex; flex: 1; min-width: 0; flex-direction: column; gap: 5px; }.result-info strong { font-size: 13px; font-weight: 600; }.result-info span { font-size: 11px; color: var(--muted); }.result-info small { font-size: 10px; color: var(--muted); }.result-info > * { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.result-kind { flex: none; font-size: 10px; color: var(--muted); }.enter-hint { width: 15px; color: var(--accent); font-size: 20px; }.chrome-empty { height: 100%; min-height: 150px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; padding: 24px; text-align: center; color: var(--muted); font-size: 11px; }.chrome-empty strong { font-size: 14px; font-weight: 500; }.empty-symbol { font-size: 42px; color: var(--accent); opacity: .4; }.chrome-message { display: flex; align-items: center; gap: 12px; padding: 10px 18px; flex: none; font-size: 11px; color: var(--muted); user-select: text; }.chrome-message.error { color: #c44653; }.chrome-message button { border: 0; border-radius: 5px; padding: 4px 8px; background: var(--selected); color: var(--accent); font-size: 11px; }footer { display: flex; justify-content: space-between; gap: 10px; padding: 10px 18px; border-top: 1px solid var(--line); color: var(--muted); font-size: 10px; flex: none; }
</style>
