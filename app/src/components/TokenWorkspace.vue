<script setup lang="ts">
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue';
import { loadTokenRanks, tokenEncodings, type TokenCountResult, type TokenEncoding } from '../token-counter';
import { textStats } from '../text-stats';
import { loadModelTokenizer, tokenModelGroups, restoreTokenModel, getTokenModel, type LocalTokenizerId, type ModelTokenizer } from '../token-models';
import TokenSegments from './TokenSegments.vue';
import { isTauri } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const inputRef = ref<HTMLTextAreaElement | null>(null);
const modelId = ref(restoreTokenModel(initial).id);
const selectedModel = computed(() => getTokenModel(modelId.value));
const encoding = computed(() => selectedModel.value.tokenizer);
const result = shallowRef<TokenCountResult | null>(null);
const pending = ref(false);
const error = ref('');
const status = ref('');
const page = ref(0);
let timer: ReturnType<typeof setTimeout> | undefined;
let worker: Worker | null = null;
let workerBusy = false;
const workerEncodings = new Set<ModelTokenizer>();
let revision = 0;
let disposed = false;
const pages = computed(() => Math.max(1, Math.ceil((result.value?.count ?? 0) / 100)));
const rows = computed(() => result.value?.tokens.slice(page.value * 100, (page.value + 1) * 100) ?? []);
function hex(bytes: readonly number[]) { return bytes.map(byte => byte.toString(16).padStart(2, '0')).join(' '); }
function focus() { inputRef.value?.focus(); }
function stopWorker() {
  worker?.terminate(); worker = null;
  workerBusy = false;
  workerEncodings.clear();
}
function cancel() { revision++; if (timer) clearTimeout(timer); stopWorker(); pending.value = false; status.value = '已取消统计'; }
async function run() {
  if (timer) clearTimeout(timer);
  if (workerBusy) stopWorker();
  const version = ++revision;
  const source = text.value;
  const selected = encoding.value;
  error.value = ''; status.value = ''; result.value = null; page.value = 0;
  if (!source) {
    result.value = { encoding: selected, ids: [], count: 0, tokens: [], fragments: [], stats: textStats('') };
    pending.value = false; return;
  }
  try {
    pending.value = true;
    // Import the selected local rank chunk on the app side: Vite's default
    // worker format would otherwise inline both dynamic imports into its bundle.
    const isTiktoken = tokenEncodings.includes(selected as TokenEncoding);
    const ranks = !workerEncodings.has(selected) && isTiktoken ? await loadTokenRanks(selected as TokenEncoding) : undefined;
    const data = !workerEncodings.has(selected) && !isTiktoken ? await loadModelTokenizer(selected as LocalTokenizerId) : undefined;
    if (disposed || version !== revision) return;
    const active = worker ?? new Worker(new URL('../token.worker.ts', import.meta.url), { type: 'module' });
    worker = active; workerBusy = true; pending.value = true;
    active.onmessage = (event: MessageEvent<{ id: number; result?: TokenCountResult; error?: string }>) => {
      if (disposed || event.data.id !== version || version !== revision) return;
      workerBusy = false; pending.value = false;
      if (event.data.error) { error.value = event.data.error; stopWorker(); }
      else result.value = event.data.result ?? null;
    };
    active.onerror = event => {
      event.preventDefault();
      if (disposed || version !== revision) return;
      stopWorker(); pending.value = false; error.value = '本地分词无法运行，请重试或检查当前环境。';
    };
    active.postMessage({ id: version, text: source, encoding: selected, ranks, data });
    if (!workerEncodings.has(selected) && workerEncodings.size >= 2) workerEncodings.delete(workerEncodings.values().next().value!);
    workerEncodings.add(selected);
  } catch (cause) { if (disposed || version !== revision) return; stopWorker(); pending.value = false; error.value = cause instanceof Error ? cause.message : String(cause); }
}
watch([text, modelId], () => {
  if (workerBusy) stopWorker();
  revision++; if (timer) clearTimeout(timer);
  result.value = null; error.value = ''; status.value = ''; pending.value = true; page.value = 0;
  timer = setTimeout(() => { void run(); }, 180);
}, { immediate: true, flush: 'sync' });
async function copyIds() {
  if (!result.value) return;
  const version = revision;
  try { await navigator.clipboard.writeText(JSON.stringify(result.value.ids)); if (!disposed && version === revision) status.value = '已复制全部 Token ID'; }
  catch { if (!disposed && version === revision) status.value = '复制失败，请选中 Token ID 手动复制。'; }
}
async function openSource() { try { if (isTauri()) await openUrl(selectedModel.value.source); else window.open(selectedModel.value.source, '_blank', 'noopener,noreferrer'); } catch { status.value = '无法打开词表来源：' + selectedModel.value.source; } }
function onKeydown(event: KeyboardEvent) { if (!event.isComposing && (event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); void run(); } }
onUnmounted(() => { disposed = true; revision++; if (timer) clearTimeout(timer); stopWorker(); });
function getState(): Record<string, unknown> { return { model: modelId.value, encoding: encoding.value }; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="token-workspace" aria-label="Token 统计工作区" @keydown="onKeydown">
    <div class="toolbar">
      <label>模型 <select v-model="modelId" aria-label="Token 模型"><optgroup v-for="group in tokenModelGroups" :key="group.provider" :label="group.provider"><option v-for="model in group.models" :key="model.id" :value="model.id">{{ model.label }}</option></optgroup></select></label>
      <button type="button" @click="run()">统计</button><button type="button" @click="openSource">词表来源</button><button v-if="pending" type="button" @click="cancel()">取消</button><span class="spacer" />
      <button type="button" @click="text = 'Hello, 世界 👋! <|endoftext|>'">填入示例</button>
      <button type="button" :disabled="!result" @click="copyIds">复制 Token ID</button>
      <button type="button" :disabled="!text" @click="text = ''; focus()">清空</button>
    </div>
    <div class="metrics" :aria-busy="pending">
      <div class="primary"><span>Tokens</span><strong>{{ result?.count.toLocaleString() ?? '—' }}</strong></div>
      <div><span>字符 / 码点</span><strong>{{ result?.stats.characters.toLocaleString() ?? '—' }}</strong></div>
      <div><span>词数</span><strong>{{ result?.stats.words.toLocaleString() ?? '—' }}</strong></div>
      <div><span>UTF-8 字节</span><strong>{{ result?.stats.bytes.toLocaleString() ?? '—' }}</strong></div>
    </div>
    <p class="note">{{ selectedModel.accuracy === 'exact' ? '官方词表 · 精确统计纯文本' : '参考词表 · 估算结果' }} · {{ encoding }}。不包含角色、聊天模板、图片或工具调用开销。<span v-if="selectedModel.note">{{ selectedModel.note }}</span></p>
    <div class="panes">
      <div class="pane"><label for="token-input" class="heading">输入文本 <small>本地编码 · 不发送内容</small></label><textarea id="token-input" ref="inputRef" v-model="text" spellcheck="false" placeholder="输入文本，按所选模型计算 Token…" /></div>
      <div class="pane"><div class="heading">Token 分段 <small>悬停查看 Token ID</small></div>
        <TokenSegments :text="text" :result="result" :pending="pending" />
      </div>
    </div>
    <p class="note">完整输入分批着色，无长度或分段上限；跨 Token 的 UTF-8 字符合并显示。<span v-if="result?.normalized">当前词表执行 NFC 规范化；着色仍显示原文，字节明细对应规范化后的文本。</span></p>
    <div v-if="result?.count" class="token-table">
      <div class="heading">Token 字节明细 <div class="pager"><button type="button" :disabled="page === 0" aria-label="上一页 Token" @click="page--">←</button><span>{{ page + 1 }} / {{ pages }}</span><button type="button" :disabled="page + 1 >= pages" aria-label="下一页 Token" @click="page++">→</button></div></div>
      <div class="table-scroll"><table><thead><tr><th>序号</th><th>Token ID</th><th>字节位置</th><th>UTF-8 十六进制</th></tr></thead><tbody><tr v-for="(token, index) in rows" :key="page * 100 + index"><td>{{ page * 100 + index + 1 }}</td><td>{{ token.id }}</td><td>[{{ token.byteStart }}, {{ token.byteEnd }})</td><td class="bytes">{{ hex(token.bytes) }}</td></tr></tbody></table></div>
    </div>
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || (pending ? '正在统计…' : selectedModel.accuracy === 'exact' ? '精确统计 · 本地分词' : '估算 · 参考词表') }}</span></div>
    <footer><span>本地分词 · 输入长度不限</span><span>Ctrl / ⌘ + Enter 统计</span></footer>
  </section>
</template>

<style scoped>
.token-workspace { flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; overflow: auto; border-top: 1px solid var(--line); }.toolbar { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 14px 16px; }.toolbar label { display: flex; align-items: center; gap: 8px; font-size: 11px; color: var(--muted); }.toolbar select { max-width: 210px; background: var(--field); color: inherit; border: 1px solid var(--line); border-radius: 6px; padding: 6px 8px; }.spacer { flex: 1; }button { background: var(--field); border: 1px solid var(--line); color: inherit; border-radius: 6px; padding: 6px 9px; font-size: 11px; }button:hover:not(:disabled) { background: var(--selected); }
.metrics { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin: 0 16px; }.metrics > div { border: 1px solid var(--line); border-radius: 9px; padding: 12px; background: var(--field); display: flex; flex-direction: column; gap: 7px; }.metrics span { color: var(--muted); font-size: 11px; }.metrics strong { font-size: 24px; font-variant-numeric: tabular-nums; }.metrics .primary { border-color: var(--accent); }.primary strong { color: var(--accent); }.note { margin: 10px 18px; font-size: 10px; color: var(--muted); line-height: 1.6; }
.panes { flex: 1; min-height: 170px; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin: 0 16px; }.pane { display: flex; flex-direction: column; min-width: 0; overflow: hidden; border: 1px solid var(--line); border-radius: 8px; }.heading { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; padding: 9px 12px; background: var(--field); border-bottom: 1px solid var(--line); font-size: 11px; }.heading small { font-size: 9px; color: var(--muted); }textarea { flex: 1; min-height: 140px; padding: 12px; background: var(--field); color: inherit; font: 12px/2 ui-monospace, monospace; }textarea { resize: none; outline: none; border: 0; width: 100%; box-sizing: border-box; }textarea:focus { box-shadow: inset 0 0 0 1px var(--accent); }
.token-table { margin: 0 16px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; flex: none; }.pager { display: flex; align-items: center; gap: 7px; color: var(--muted); }.pager button { padding: 2px 7px; }.table-scroll { max-height: 150px; overflow: auto; }table { width: 100%; border-collapse: collapse; text-align: left; font: 10px/1.5 ui-monospace, monospace; user-select: text; }th, td { border-bottom: 1px solid var(--line); padding: 5px 10px; }th { color: var(--muted); background: var(--field); position: sticky; top: 0; }.bytes { overflow-wrap: anywhere; max-width: 260px; }.status { padding: 10px 18px; color: var(--muted); font-size: 10px; }.error { color: #ce5367; }footer { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; border-top: 1px solid var(--line); color: var(--muted); padding: 10px 18px; font-size: 10px; }
@media (max-width: 620px) { .metrics { grid-template-columns: repeat(2, minmax(0, 1fr)); }.metrics strong { font-size: 20px; }.heading small { display: none; } }
</style>
