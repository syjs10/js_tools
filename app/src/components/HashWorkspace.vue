<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { computeHashes, hashAlgorithms, HASH_MAX_INPUT_BYTES, utf8ByteLength, type HashAlgorithm, type HashResult } from "../generator-model";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const input = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const algorithm = ref<HashAlgorithm | "all">(hashAlgorithms.find(item => item.id === initial.algorithm)?.id ?? "all");
const uppercase = ref(typeof initial.uppercase === "boolean" ? initial.uppercase : false);
const results = ref<HashResult[]>([]);
const busy = ref(false);
const error = ref("");
const status = ref("");
const inputRef = ref<HTMLTextAreaElement | null>(null);
const byteCount = computed(() => utf8ByteLength(input.value));
const selected = computed(() => hashAlgorithms.filter(item => algorithm.value === "all" || item.id === algorithm.value));
const rows = computed(() => selected.value.map(item => {
  const value = results.value.find(result => result.algorithm === item.id)?.value ?? "";
  return { ...item, value: uppercase.value ? value.toUpperCase() : value };
}));
let disposed = false;
let version = 0;
let copyVersion = 0;
let controller: AbortController | undefined;
let timer: ReturnType<typeof setTimeout> | undefined;

function focus() { inputRef.value?.focus(); }
function invalidate() {
  version++; copyVersion++;
  controller?.abort(); controller = undefined;
  if (timer !== undefined) clearTimeout(timer);
  timer = undefined;
  busy.value = false; results.value = []; error.value = ""; status.value = "";
}
function schedule() {
  invalidate();
  if (!disposed) timer = setTimeout(() => { void run(); }, 180);
}
async function run() {
  if (disposed) return;
  invalidate();
  const request = version;
  const abort = new AbortController();
  controller = abort;
  busy.value = true;
  try {
    const next = await computeHashes(input.value, selected.value.map(item => item.id), { signal: abort.signal });
    if (!disposed && request === version && !abort.signal.aborted) results.value = next;
  } catch (cause) {
    if (!disposed && request === version && !abort.signal.aborted) error.value = cause instanceof Error ? cause.message : String(cause);
  } finally {
    if (!disposed && request === version) { busy.value = false; controller = undefined; }
  }
}
function cancel() { invalidate(); status.value = "已取消摘要计算"; }
async function copy(value: string, name: string) {
  if (!value || disposed) return;
  const request = ++copyVersion;
  status.value = "";
  try {
    await navigator.clipboard.writeText(value);
    if (!disposed && request === copyVersion) status.value = "已复制 " + name + " 摘要";
  } catch {
    if (!disposed && request === copyVersion) status.value = "复制失败，可选中摘要按 Ctrl / ⌘ + C 复制";
  }
}
watch([input, algorithm], schedule, { flush: "sync" });
watch(uppercase, () => { copyVersion++; status.value = ""; }, { flush: "sync" });
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
    event.preventDefault(); event.stopPropagation();
    if (!event.repeat) void run();
  }
}
onMounted(() => { focus(); void run(); });
onUnmounted(() => { disposed = true; invalidate(); });
function getState(): Record<string, unknown> { return { algorithm: algorithm.value, uppercase: uppercase.value }; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="hash-workspace" aria-label="文本摘要工作区" @keydown="onKeydown">
    <div class="hash-toolbar">
      <label class="algorithm-field"><span>摘要算法</span><select v-model="algorithm" aria-label="摘要算法"><option value="all">同时计算四种摘要</option><option v-for="item in hashAlgorithms" :key="item.id" :value="item.id">{{ item.name }}</option></select></label>
      <label class="uppercase-option"><input v-model="uppercase" type="checkbox" />大写结果</label>
      <button v-if="busy" type="button" @click="cancel">取消</button><button class="primary" type="button" @click="run">{{ busy ? '重新计算' : '计算摘要' }}</button>
    </div>
    <div class="hash-panels">
      <div class="input-card"><div class="card-heading"><strong>输入文本</strong><span>{{ byteCount.toLocaleString() }} 字节 · UTF-8</span><button type="button" :disabled="!input" @click="input = ''; focus()">清空</button></div><textarea ref="inputRef" v-model="input" class="hash-input" aria-label="摘要输入文本" :aria-invalid="Boolean(error)" :aria-describedby="error ? 'hash-error' : undefined" placeholder="输入或粘贴文本，自动计算摘要…" spellcheck="false" /><div class="card-bottom">保留空格与换行 · 空文本也可计算</div></div>
      <div class="result-panel" :aria-busy="busy" aria-label="摘要结果">
        <article v-for="row in rows" :key="row.id" class="hash-card"><div class="card-heading"><strong>{{ row.name }}</strong><span>{{ row.bits }} 位摘要</span><button type="button" :disabled="!row.value" :aria-label="'复制 ' + row.name + ' 摘要'" @click="copy(row.value, row.name)">复制</button></div><code v-if="row.value" class="hash-value">{{ row.value }}</code><div v-else class="empty-result">{{ busy ? '正在计算…' : error ? '请检查输入' : '等待计算' }}</div></article>
      </div>
    </div>
    <div class="hash-message" aria-live="polite"><span v-if="error" id="hash-error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || (busy ? '正在本地计算摘要…' : '本地文本摘要工具 · MD5 / SHA-1 / SHA-256 / SHA-512') }}</span></div>
    <footer><span>Ctrl / ⌘ + Enter 计算 · 上限 {{ HASH_MAX_INPUT_BYTES / 1024 / 1024 }} MiB</span><span>{{ detached ? 'Esc 关闭窗口' : 'Esc 返回工具列表' }}</span></footer>
  </section>
</template>

<style scoped>
.hash-workspace { display: flex; flex: 1; flex-direction: column; min-height: 0; border-top: 1px solid var(--line); background: var(--surface); }.hash-toolbar { display: flex; align-items: center; flex-wrap: wrap; gap: 12px; padding: 14px 16px; }.algorithm-field { display: flex; align-items: center; flex: 1; flex-wrap: wrap; gap: 9px; font-size: 11px; color: var(--muted); }.algorithm-field select { min-width: 170px; color: inherit; }.uppercase-option { display: flex; align-items: center; gap: 6px; font-size: 11px; white-space: nowrap; }.uppercase-option input { accent-color: var(--accent); }
button { padding: 7px 10px; border: 1px solid var(--line); border-radius: 7px; color: inherit; background: var(--field); font-size: 11px; }button:hover:not(:disabled) { border-color: var(--accent); }button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }button:disabled { opacity: .4; cursor: default; }.primary { color: var(--accent); border-color: var(--accent); font-weight: 600; }
.hash-panels { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 14px; flex: 1; min-height: 0; padding: 0 16px; }.input-card, .hash-card { min-width: 0; border: 1px solid var(--line); border-radius: 10px; background: var(--field); overflow: hidden; }.input-card { display: flex; flex-direction: column; min-height: 160px; }.input-card:focus-within { border-color: var(--accent); }.card-heading { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--line); font-size: 11px; }.card-heading strong { font-weight: 600; }.card-heading span { margin-left: auto; color: var(--muted); font-size: 10px; }.card-heading button { padding: 3px 7px; background: transparent; color: var(--accent); border: 0; }
.hash-input { flex: 1; min-height: 0; width: 100%; box-sizing: border-box; resize: none; border: 0; outline: 0; padding: 14px; background: transparent; color: inherit; font: 12px/1.9 ui-monospace, 'SFMono-Regular', Menlo, monospace; user-select: text; }.hash-input::placeholder { color: var(--muted); }.card-bottom { padding: 9px 12px; color: var(--muted); font-size: 10px; border-top: 1px solid var(--line); }.result-panel { display: flex; flex-direction: column; gap: 10px; overflow-y: auto; min-height: 0; }.hash-card { flex: none; }.hash-value { display: block; padding: 14px; font: 12px/1.8 ui-monospace, 'SFMono-Regular', Menlo, monospace; overflow-wrap: anywhere; user-select: text; }.empty-result { padding: 14px; font-size: 11px; color: var(--muted); }.hash-message { flex: none; min-height: 16px; padding: 10px 16px; color: var(--muted); font-size: 10px; line-height: 1.6; }.error { color: #c44653; user-select: text; }footer { display: flex; flex: none; justify-content: space-between; gap: 10px; padding: 10px 16px; border-top: 1px solid var(--line); color: var(--muted); font-size: 10px; }
@media (max-width: 620px) { .hash-toolbar { padding: 10px; gap: 8px; }.hash-panels { grid-template-columns: 1fr; padding: 0 10px; overflow-y: auto; gap: 10px; }.input-card { min-height: 180px; }.hash-input { min-height: 120px; }.result-panel { overflow: visible; }.hash-message { padding: 8px 12px; } }
</style>
