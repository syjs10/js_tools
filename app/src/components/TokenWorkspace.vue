<script setup lang="ts">
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue';
import { assertTokenInput, loadTokenRanks, TOKEN_MAX_INPUT_LENGTH, TOKEN_TIMEOUT_MS, tokenEncodings, type TokenCountResult, type TokenEncoding } from '../token-counter';
import { textStats } from '../text-stats';

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const inputRef = ref<HTMLTextAreaElement | null>(null);
const encoding = ref<TokenEncoding>(tokenEncodings.find(item => item === initial.encoding) ?? 'o200k_base');
const result = shallowRef<TokenCountResult | null>(null);
const pending = ref(false);
const error = ref('');
const status = ref('');
const page = ref(0);
const colors = ['#a79ae8', '#77b7de', '#75bca4', '#d6b06a', '#df91ad', '#96a9df'];
let timer: ReturnType<typeof setTimeout> | undefined;
let timeout: ReturnType<typeof setTimeout> | undefined;
let worker: Worker | null = null;
let workerBusy = false;
const workerEncodings = new Set<TokenEncoding>();
let revision = 0;
let disposed = false;
const fragments = computed(() => result.value?.fragments.slice(0, 400) ?? []);
const tail = computed(() => { const last = fragments.value[fragments.value.length - 1]; return result.value ? text.value.slice(last?.end ?? 0) : ''; });
const pages = computed(() => Math.max(1, Math.ceil((result.value?.count ?? 0) / 100)));
const rows = computed(() => result.value?.tokens.slice(page.value * 100, (page.value + 1) * 100) ?? []);
function hex(bytes: readonly number[]) { return bytes.map(byte => byte.toString(16).padStart(2, '0')).join(' '); }
function fragmentTitle(tokenStart: number, tokenEnd: number) { return result.value?.tokens.slice(tokenStart, tokenEnd).map(token => `ID ${token.id} · UTF-8 ${hex(token.bytes)}`).join('\n') ?? ''; }
function focus() { inputRef.value?.focus(); }
function stopWorker() {
  if (timeout) clearTimeout(timeout);
  worker?.terminate(); worker = null;
  workerBusy = false;
  workerEncodings.clear();
}
async function run() {
  if (timer) clearTimeout(timer);
  if (workerBusy) stopWorker();
  const version = ++revision;
  const source = text.value;
  const selected = encoding.value;
  error.value = ''; status.value = ''; result.value = null; page.value = 0;
  try { assertTokenInput(source, selected); }
  catch (cause) { pending.value = false; error.value = cause instanceof Error ? cause.message : String(cause); return; }
  if (!source) {
    result.value = { encoding: selected, ids: [], count: 0, tokens: [], fragments: [], stats: textStats('') };
    pending.value = false; return;
  }
  try {
    pending.value = true;
    // Import the selected local rank chunk on the app side: Vite's default
    // worker format would otherwise inline both dynamic imports into its bundle.
    const ranks = workerEncodings.has(selected) ? undefined : await loadTokenRanks(selected);
    if (disposed || version !== revision) return;
    const active = worker ?? new Worker(new URL('../regex.worker.ts', import.meta.url), { type: 'module' });
    worker = active; workerBusy = true; pending.value = true;
    active.onmessage = (event: MessageEvent<{ id: number; result?: TokenCountResult; error?: string }>) => {
      if (disposed || event.data.id !== version || version !== revision) return;
      if (timeout) clearTimeout(timeout);
      workerBusy = false; pending.value = false;
      if (event.data.error) error.value = event.data.error;
      else result.value = event.data.result ?? null;
    };
    active.onerror = event => {
      event.preventDefault();
      if (disposed || version !== revision) return;
      stopWorker(); pending.value = false; error.value = '本地分词无法运行，请重试或检查当前环境。';
    };
    timeout = setTimeout(() => {
      if (disposed || version !== revision) return;
      stopWorker(); pending.value = false;
      error.value = `编码超过 ${TOKEN_TIMEOUT_MS / 1000} 秒，已取消本次分词。请缩短文本后重试，尤其是连续无空格的长文本。`;
    }, TOKEN_TIMEOUT_MS);
    active.postMessage({ id: version, task: 'token', text: source, encoding: selected, ranks });
    workerEncodings.add(selected);
  } catch (cause) { if (disposed || version !== revision) return; stopWorker(); pending.value = false; error.value = cause instanceof Error ? cause.message : String(cause); }
}
watch([text, encoding], () => {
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
function onKeydown(event: KeyboardEvent) { if (!event.isComposing && (event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); void run(); } }
onUnmounted(() => { disposed = true; revision++; if (timer) clearTimeout(timer); stopWorker(); });
function getState(): Record<string, unknown> { return { encoding: encoding.value }; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="token-workspace" aria-label="Token 统计工作区" @keydown="onKeydown">
    <div class="toolbar">
      <label>编码 <select v-model="encoding" aria-label="Token 编码"><option v-for="item in tokenEncodings" :key="item" :value="item">{{ item }}</option></select></label>
      <button type="button" @click="run()">统计</button><span class="spacer" />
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
    <p class="note">精确统计纯文本，不包含聊天消息封装、角色或工具调用开销。特殊 Token 字面量按普通文本编码。</p>
    <div class="panes">
      <div class="pane"><label for="token-input" class="heading">输入文本 <small>本地编码 · 不发送内容</small></label><textarea id="token-input" ref="inputRef" v-model="text" spellcheck="false" placeholder="输入文本，查看精确 Token 数…" /></div>
      <div class="pane"><div class="heading">Token 分段 <small>悬停查看 ID 与字节</small></div>
        <div class="segments" :aria-busy="pending"><template v-if="result"><span v-for="fragment in fragments" :key="fragment.tokenStart" :style="{ '--token-color': colors[fragment.tokenStart % colors.length] }" :title="fragmentTitle(fragment.tokenStart, fragment.tokenEnd)" class="fragment">{{ fragment.text }}</span><span>{{ tail }}</span><span v-if="!text" class="placeholder">输入为空 · 0 Tokens</span></template><span v-else class="placeholder">{{ pending ? '正在加载本地编码并统计…' : '等待有效输入' }}</span></div>
      </div>
    </div>
    <p class="note">UTF-8 字符跨多个 Token 时合并着色，完整保留原文；前 400 个分段着色，其余原文正常显示。</p>
    <div v-if="result?.count" class="token-table">
      <div class="heading">Token 字节明细 <div class="pager"><button type="button" :disabled="page === 0" aria-label="上一页 Token" @click="page--">←</button><span>{{ page + 1 }} / {{ pages }}</span><button type="button" :disabled="page + 1 >= pages" aria-label="下一页 Token" @click="page++">→</button></div></div>
      <div class="table-scroll"><table><thead><tr><th>序号</th><th>Token ID</th><th>字节位置</th><th>UTF-8 十六进制</th></tr></thead><tbody><tr v-for="(token, index) in rows" :key="page * 100 + index"><td>{{ page * 100 + index + 1 }}</td><td>{{ token.id }}</td><td>[{{ token.byteStart }}, {{ token.byteEnd }})</td><td class="bytes">{{ hex(token.bytes) }}</td></tr></tbody></table></div>
    </div>
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || (pending ? '正在统计…' : '精确统计 · 本地分词') }}</span></div>
    <footer><span>本地分词 · 超时可重试</span><span>最多 {{ TOKEN_MAX_INPUT_LENGTH.toLocaleString() }} UTF-16 单元</span></footer>
  </section>
</template>

<style scoped>
.token-workspace { flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; overflow: auto; border-top: 1px solid var(--line); }.toolbar { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 14px 16px; }.toolbar label { display: flex; align-items: center; gap: 8px; font-size: 11px; color: var(--muted); }.spacer { flex: 1; }button { background: var(--field); border: 1px solid var(--line); color: inherit; border-radius: 6px; padding: 6px 9px; font-size: 11px; }button:hover:not(:disabled) { background: var(--selected); }
.metrics { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin: 0 16px; }.metrics > div { border: 1px solid var(--line); border-radius: 9px; padding: 12px; background: var(--field); display: flex; flex-direction: column; gap: 7px; }.metrics span { color: var(--muted); font-size: 11px; }.metrics strong { font-size: 24px; font-variant-numeric: tabular-nums; }.metrics .primary { border-color: var(--accent); }.primary strong { color: var(--accent); }.note { margin: 10px 18px; font-size: 10px; color: var(--muted); line-height: 1.6; }
.panes { flex: 1; min-height: 170px; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin: 0 16px; }.pane { display: flex; flex-direction: column; min-width: 0; overflow: hidden; border: 1px solid var(--line); border-radius: 8px; }.heading { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; padding: 9px 12px; background: var(--field); border-bottom: 1px solid var(--line); font-size: 11px; }.heading small { font-size: 9px; color: var(--muted); }textarea, .segments { flex: 1; min-height: 140px; padding: 12px; background: var(--field); color: inherit; font: 12px/2 ui-monospace, monospace; }textarea { resize: none; outline: none; border: 0; width: 100%; box-sizing: border-box; }textarea:focus { box-shadow: inset 0 0 0 1px var(--accent); }.segments { white-space: pre-wrap; overflow-wrap: anywhere; overflow: auto; user-select: text; }.fragment { background: color-mix(in srgb, var(--token-color) 26%, transparent); box-shadow: inset 0 -2px var(--token-color); }.placeholder { color: var(--muted); }
.token-table { margin: 0 16px; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; flex: none; }.pager { display: flex; align-items: center; gap: 7px; color: var(--muted); }.pager button { padding: 2px 7px; }.table-scroll { max-height: 150px; overflow: auto; }table { width: 100%; border-collapse: collapse; text-align: left; font: 10px/1.5 ui-monospace, monospace; user-select: text; }th, td { border-bottom: 1px solid var(--line); padding: 5px 10px; }th { color: var(--muted); background: var(--field); position: sticky; top: 0; }.bytes { overflow-wrap: anywhere; max-width: 260px; }.status { padding: 10px 18px; color: var(--muted); font-size: 10px; }.error { color: #ce5367; }footer { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; border-top: 1px solid var(--line); color: var(--muted); padding: 10px 18px; font-size: 10px; }
@media (max-width: 620px) { .metrics { grid-template-columns: repeat(2, minmax(0, 1fr)); }.metrics strong { font-size: 20px; }.heading small { display: none; } }
</style>
