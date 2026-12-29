<script setup lang="ts">
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue';
import { REGEX_MAX_MATCHES, REGEX_TIMEOUT_MS, regexFlags, regexFragments, validateRegexRequest, type RegexResult } from '../regex-model';

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const inputRef = ref<HTMLTextAreaElement | null>(null);
const pattern = ref(typeof initial.pattern === 'string' ? initial.pattern : '\\b(?<word>\\w+)\\b');
const initialFlags: unknown[] | null = Array.isArray(initial.selectedFlags) ? Array.from(initial.selectedFlags) : null;
const selectedFlags = ref<string[]>(initialFlags && initialFlags.every((flag): flag is string => typeof flag === 'string' && regexFlags.some(item => item.flag === flag))
  ? [...new Set(initialFlags)] : ['g', 'u']);
const flags = computed(() => regexFlags.filter(item => selectedFlags.value.includes(item.flag)).map(item => item.flag).join(''));
const result = shallowRef<RegexResult | null>(null);
const error = ref('');
const pending = ref(false);
const status = ref('');
const page = ref(0);
const fragments = computed(() => regexFragments(text.value, result.value?.matches ?? []));
const pages = computed(() => Math.max(1, Math.ceil((result.value?.matches.length ?? 0) / 50)));
const rows = computed(() => result.value?.matches.slice(page.value * 50, (page.value + 1) * 50) ?? []);
let worker: Worker | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let timeout: ReturnType<typeof setTimeout> | undefined;
let revision = 0;
let disposed = false;
function focus() { inputRef.value?.focus(); }
function stop() {
  if (timer) clearTimeout(timer);
  if (timeout) clearTimeout(timeout);
  worker?.terminate(); worker = null;
}
function run() {
  stop();
  const id = ++revision;
  result.value = null; error.value = ''; status.value = ''; page.value = 0; pending.value = false;
  const request = { text: text.value, pattern: pattern.value, flags: flags.value };
  try { validateRegexRequest(request); }
  catch (cause) { error.value = cause instanceof Error ? cause.message : String(cause); return; }
  try {
    // There is intentionally no main-thread fallback for untrusted patterns.
    const active = new Worker(new URL('../regex.worker.ts', import.meta.url), { type: 'module' });
    worker = active; pending.value = true;
    active.onmessage = (event: MessageEvent<{ id: number; result: RegexResult }>) => {
      if (disposed || event.data.id !== id || id !== revision) return;
      stop(); pending.value = false;
      if (event.data.result.error) error.value = event.data.result.error;
      else result.value = event.data.result;
    };
    active.onerror = event => {
      event.preventDefault();
      if (disposed || id !== revision) return;
      stop(); pending.value = false; error.value = '正则执行失败，请重试或检查当前环境。';
    };
    timeout = setTimeout(() => {
      if (disposed || id !== revision) return;
      stop(); pending.value = false; result.value = null;
      error.value = `执行超过 ${REGEX_TIMEOUT_MS / 1000} 秒，已取消本次匹配。请简化表达式或缩短输入。`;
    }, REGEX_TIMEOUT_MS);
    active.postMessage({ id, request });
  } catch (cause) { stop(); pending.value = false; error.value = cause instanceof Error ? cause.message : String(cause); }
}
watch([text, pattern, flags], () => {
  stop(); revision++; result.value = null; error.value = ''; status.value = ''; pending.value = true; page.value = 0;
  timer = setTimeout(run, 180);
}, { immediate: true, flush: 'sync' });
async function copy() {
  if (!result.value) return;
  const id = revision;
  // JSON uses null for unmatched numbered groups, retaining array positions.
  try { await navigator.clipboard.writeText(JSON.stringify(result.value.matches, null, 2)); if (!disposed && id === revision) status.value = '已复制匹配结果 JSON'; }
  catch { if (!disposed && id === revision) status.value = '复制失败，请选中匹配结果手动复制。'; }
}
function displayGroup(value: string | undefined) { return value === undefined ? '未参与匹配' : value === '' ? '空字符串' : value; }
function sample() { pattern.value = '(?<name>[A-Za-z]+):\\s*(\\d+)'; selectedFlags.value = ['g', 'u']; text.value = 'Alice: 42\nBob: 18\nCarol: 100'; }
function onKeydown(event: KeyboardEvent) { if (!event.isComposing && (event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); run(); } }
onUnmounted(() => { disposed = true; revision++; stop(); });
function getState(): Record<string, unknown> { return { pattern: pattern.value, selectedFlags: [...selectedFlags.value] }; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="regex-workspace" aria-label="正则表达式工作区" @keydown="onKeydown">
    <div class="toolbar"><strong>RegEx 测试</strong><span class="spacer" /><button type="button" @click="sample">填入示例</button><button type="button" @click="run">运行</button><button type="button" :disabled="!result" @click="copy">复制结果</button><button type="button" :disabled="!text" @click="text = ''; focus()">清空文本</button></div>
    <label class="pattern"><span>/</span><input v-model="pattern" aria-label="正则表达式（不含分隔符）" spellcheck="false" placeholder="输入表达式，不含 / 分隔符" /><span>/{{ flags }}</span></label>
    <div class="flags" role="group" aria-label="正则 flags"><label v-for="item in regexFlags" :key="item.flag"><input v-model="selectedFlags" type="checkbox" :value="item.flag" /><b>{{ item.flag }}</b>{{ item.label }}</label></div>
    <div class="panes">
      <div class="pane"><label for="regex-input" class="heading">测试文本</label><textarea id="regex-input" ref="inputRef" v-model="text" spellcheck="false" placeholder="输入测试文本…" /></div>
      <div class="pane"><div class="heading">匹配高亮 <span>{{ result ? `${result.matches.length}${result.truncated ? '+' : ''} 处匹配` : '—' }}</span></div><div class="highlight" :aria-busy="pending"><template v-if="result"><template v-for="(fragment, index) in fragments" :key="index"><mark v-if="fragment.matched" :class="{ empty: fragment.empty }" :title="`匹配 #${fragment.index + 1}${fragment.empty ? ' · 零宽匹配' : ''}`">{{ fragment.text }}</mark><span v-else>{{ fragment.text }}</span></template><span v-if="!text" class="placeholder">空文本 · 零宽匹配以竖线显示</span></template><span v-else class="placeholder">{{ pending ? '正则执行中…' : '等待有效表达式' }}</span></div></div>
    </div>
    <div v-if="result?.matches.length" class="matches"><div class="heading">匹配与捕获组 <div class="pager"><button type="button" :disabled="page === 0" aria-label="上一页匹配" @click="page--">←</button><span>{{ page + 1 }} / {{ pages }}</span><button type="button" :disabled="page + 1 >= pages" aria-label="下一页匹配" @click="page++">→</button></div></div>
      <div class="match-scroll"><article v-for="(match, index) in rows" :key="page * 50 + index"><div class="match-heading"><b>#{{ page * 50 + index + 1 }}</b><span>位置 [{{ match.index }}, {{ match.end }})</span><code>{{ match.value || '空字符串（零宽）' }}</code></div><div v-if="match.groups.length || Object.keys(match.namedGroups).length" class="groups"><span v-for="(value, groupIndex) in match.groups" :key="groupIndex"><b>${{ groupIndex + 1 }}</b> {{ displayGroup(value) }}</span><span v-for="(value, name) in match.namedGroups" :key="name"><b>{{ name }}</b> {{ displayGroup(value) }}</span></div></article></div>
    </div>
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else-if="result?.truncated">达到匹配或捕获数据上限，结果已截断。</span><span v-else>{{ status || (pending ? '正在匹配…' : result ? `完成 · ${result.matches.length} 处匹配` : '实时测试 JavaScript 正则表达式') }}</span></div>
    <footer><span>本地匹配 · {{ REGEX_TIMEOUT_MS / 1000 }} 秒超时 · 最多 {{ REGEX_MAX_MATCHES }} 处匹配</span><span>位置为 UTF-16 索引 · Ctrl / ⌘ + Enter 运行</span></footer>
  </section>
</template>

<style scoped>
.regex-workspace { flex: 1; min-width: 0; min-height: 0; display: flex; flex-direction: column; overflow: auto; border-top: 1px solid var(--line); }.toolbar { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 14px 16px; }.toolbar strong { font-size: 13px; }.spacer { flex: 1; }button { background: var(--field); border: 1px solid var(--line); border-radius: 6px; color: inherit; padding: 6px 9px; font-size: 11px; }button:hover:not(:disabled) { background: var(--selected); }
.pattern { display: flex; gap: 10px; align-items: center; margin: 0 16px; border: 1px solid var(--line); border-radius: 8px; background: var(--field); padding: 11px 12px; font: 14px/1.5 ui-monospace, monospace; color: var(--accent); }.pattern:focus-within { border-color: var(--accent); }.pattern input { width: 0; flex: 1; border: 0; outline: none; background: transparent; color: inherit; font: inherit; }.flags { display: flex; flex-wrap: wrap; gap: 12px; padding: 12px 18px; }.flags label { display: inline-flex; align-items: center; gap: 5px; font-size: 10px; color: var(--muted); cursor: pointer; }.flags input { accent-color: var(--accent); margin: 0; }.flags b { color: var(--accent); font: 12px ui-monospace, monospace; }
.panes { flex: 1; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; min-height: 160px; margin: 0 16px; }.pane { display: flex; flex-direction: column; min-width: 0; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; }.heading { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 9px 12px; background: var(--field); border-bottom: 1px solid var(--line); font-size: 11px; }.heading > span { color: var(--muted); font-size: 10px; }textarea, .highlight { flex: 1; padding: 12px; background: var(--field); color: inherit; font: 12px/1.9 ui-monospace, monospace; }textarea { resize: none; outline: none; border: 0; width: 100%; box-sizing: border-box; min-height: 130px; }textarea:focus { box-shadow: inset 0 0 0 1px var(--accent); }.highlight { white-space: pre-wrap; overflow-wrap: anywhere; overflow: auto; user-select: text; }.placeholder { color: var(--muted); }mark { background: color-mix(in srgb, var(--accent) 18%, transparent); color: inherit; border-bottom: 2px solid var(--accent); }mark.empty { display: inline-block; height: 1em; border-bottom: 0; border-left: 2px solid var(--accent); vertical-align: middle; }
.matches { margin: 12px 16px 0; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; flex: none; }.pager { display: flex; gap: 7px; align-items: center; color: var(--muted); }.pager button { padding: 2px 7px; }.match-scroll { max-height: 170px; overflow: auto; user-select: text; }article { border-bottom: 1px solid var(--line); padding: 8px 12px; font-size: 11px; }.match-heading { display: flex; align-items: baseline; gap: 10px; flex-wrap: wrap; }.match-heading > b { color: var(--accent); }.match-heading > span { font-size: 10px; color: var(--muted); }code { white-space: pre-wrap; overflow-wrap: anywhere; }.groups { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 7px; }.groups > span { white-space: pre-wrap; overflow-wrap: anywhere; background: var(--selected); padding: 3px 6px; border-radius: 4px; font-size: 10px; }.groups b { color: var(--accent); }.status { padding: 10px 18px; color: var(--muted); font-size: 10px; overflow-wrap: anywhere; }.error { color: #ce5367; }footer { display: flex; justify-content: space-between; gap: 8px; flex-wrap: wrap; border-top: 1px solid var(--line); color: var(--muted); padding: 10px 18px; font-size: 10px; }
@media (max-width: 620px) { .flags { gap: 8px; }.panes { gap: 8px; }.heading { padding: 8px; font-size: 10px; } }
</style>
