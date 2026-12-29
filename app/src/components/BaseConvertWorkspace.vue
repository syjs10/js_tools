<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { BASE_MAX_INPUT_LENGTH, commonBases, convertBaseInteger } from "../generator-model";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const input = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const selectedBase = ref(typeof initial.selectedBase === "string" && ["2", "8", "10", "16", "custom"].includes(initial.selectedBase) ? initial.selectedBase : "10");
const customBase = ref(typeof initial.customBase === "string" ? initial.customBase : "36");
const uppercase = ref(typeof initial.uppercase === "boolean" ? initial.uppercase : false);
const inputRef = ref<HTMLTextAreaElement | null>(null);
const status = ref("");
const base = computed(() => selectedBase.value === "custom"
  ? /^\d{1,2}$/.test(String(customBase.value)) ? Number(customBase.value) : NaN
  : Number(selectedBase.value));
const converted = computed(() => {
  try { return { result: convertBaseInteger(input.value, base.value, uppercase.value), error: "" }; }
  catch (cause) { return { result: null, error: cause instanceof Error ? cause.message : String(cause) }; }
});
const rows = computed(() => converted.value.result?.rows ?? commonBases.map(item => ({ ...item, value: "" })));
let disposed = false;
let copyVersion = 0;

function focus() { inputRef.value?.focus(); }
function run() {
  if (disposed) return;
  status.value = converted.value.error ? "" : converted.value.result ? "已完成精确换算" : "请输入整数";
  focus();
}
async function copy(value: string, name: string) {
  if (!value || disposed) return;
  const request = ++copyVersion;
  status.value = "";
  try {
    await navigator.clipboard.writeText(value);
    if (!disposed && request === copyVersion) status.value = "已复制" + name + "结果";
  } catch {
    if (!disposed && request === copyVersion) status.value = "复制失败，可选中结果按 Ctrl / ⌘ + C 复制";
  }
}
watch([input, selectedBase, customBase, uppercase], () => { copyVersion++; status.value = ""; }, { flush: "sync" });
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
    event.preventDefault(); event.stopPropagation();
    if (!event.repeat) run();
  }
}
onMounted(focus);
onUnmounted(() => { disposed = true; copyVersion++; });
function getState(): Record<string, unknown> { return { selectedBase: selectedBase.value, customBase: customBase.value, uppercase: uppercase.value }; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="base-workspace" aria-label="整数进制转换工作区" @keydown="onKeydown">
    <div class="base-toolbar"><label class="base-choice"><span>输入进制</span><select v-model="selectedBase" aria-label="输入进制"><option v-for="item in commonBases" :key="item.base" :value="String(item.base)">{{ item.name }} · {{ item.base }}</option><option value="custom">自定义 · 2–36</option></select></label><label v-if="selectedBase === 'custom'" class="custom-base"><span>自定义进制</span><input v-model="customBase" type="number" min="2" max="36" step="1" aria-label="自定义输入进制，2 至 36" :aria-invalid="!Number.isInteger(base) || base < 2 || base > 36" /></label><label class="uppercase-option"><input v-model="uppercase" type="checkbox" />大写结果</label></div>
    <div class="base-content">
      <div class="input-card"><div class="card-heading"><strong>输入整数</strong><span>{{ input.length }} / {{ BASE_MAX_INPUT_LENGTH }} 字符</span><button type="button" :disabled="!input" @click="input = ''; focus()">清空</button></div><textarea ref="inputRef" v-model="input" class="base-input" aria-label="进制转换整数输入" :aria-invalid="Boolean(converted.error)" :aria-describedby="converted.error ? 'base-error' : 'base-note'" placeholder="例如 9007199254740993 或 -255…" spellcheck="false" /><div class="card-bottom">{{ Number.isInteger(base) && base >= 2 && base <= 36 ? base + ' 进制输入' : '选择 2–36 进制' }} · 精确整数换算</div></div>
      <div class="result-card"><div class="card-heading"><strong>转换结果</strong><span>BIN / OCT / DEC / HEX</span></div><div v-for="row in rows" :key="row.base" class="result-row"><div class="row-heading"><strong>{{ row.name }} <small>{{ row.short }}</small></strong><button type="button" :disabled="!row.value" :aria-label="'复制' + row.name + '结果'" @click="copy(row.value, row.name)">复制</button></div><code v-if="row.value" class="base-value">{{ row.value }}</code><span v-else class="empty-result">{{ converted.error ? '请检查输入' : '输入整数后自动换算' }}</span></div></div>
      <p v-if="converted.error" id="base-error" class="error" role="alert">{{ converted.error }}</p>
      <p id="base-note" class="note">支持负数与 2–36 进制。0x / 0b / 0o 前缀需分别选择 16 / 2 / 8 进制。字母不区分大小写，仅支持整数。</p>
    </div>
    <footer><span role="status">{{ status || '本地换算 · BigInt 精确整数' }}</span><span>{{ detached ? 'Esc 关闭窗口' : 'Esc 返回工具列表' }}</span></footer>
  </section>
</template>

<style scoped>
.base-workspace { display: flex; flex: 1; flex-direction: column; min-height: 0; border-top: 1px solid var(--line); background: var(--surface); }.base-toolbar { display: flex; align-items: center; flex-wrap: wrap; gap: 14px; padding: 14px 16px; }.base-choice, .custom-base { display: flex; align-items: center; gap: 8px; color: var(--muted); font-size: 11px; }.base-choice select { min-width: 150px; }.custom-base input { width: 62px; padding: 9px; border: 1px solid var(--line); border-radius: 7px; background: var(--field); color: inherit; font: inherit; }.custom-base input:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }.uppercase-option { display: flex; align-items: center; gap: 6px; margin-left: auto; font-size: 11px; }.uppercase-option input { accent-color: var(--accent); }
button { padding: 5px 9px; border: 1px solid var(--line); border-radius: 6px; color: var(--accent); background: var(--field); font-size: 11px; }button:hover:not(:disabled) { border-color: var(--accent); }button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }button:disabled { opacity: .4; cursor: default; }
.base-content { flex: 1; min-height: 0; overflow-y: auto; padding: 0 16px 12px; }.input-card, .result-card { border: 1px solid var(--line); border-radius: 10px; overflow: hidden; background: var(--field); }.input-card { margin-bottom: 14px; }.input-card:focus-within { border-color: var(--accent); }.card-heading { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--line); font-size: 11px; }.card-heading strong { font-weight: 600; }.card-heading > span { margin-left: auto; color: var(--muted); font-size: 10px; }.card-heading button { border: 0; padding: 3px 7px; background: transparent; }
.base-input { display: block; width: 100%; min-height: 90px; box-sizing: border-box; padding: 12px 14px; border: 0; outline: 0; resize: vertical; background: transparent; color: inherit; font: 12px/1.8 ui-monospace, 'SFMono-Regular', Menlo, monospace; user-select: text; }.base-input::placeholder { color: var(--muted); }.card-bottom { border-top: 1px solid var(--line); padding: 8px 12px; color: var(--muted); font-size: 10px; }.result-row { padding: 12px 14px; border-bottom: 1px solid var(--line); }.result-row:last-child { border-bottom: 0; }.row-heading { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-bottom: 8px; }.row-heading strong { font-size: 11px; font-weight: 500; }.row-heading small { margin-left: 6px; color: var(--muted); font-size: 9px; }.base-value { display: block; overflow-wrap: anywhere; user-select: text; font: 12px/1.8 ui-monospace, 'SFMono-Regular', Menlo, monospace; }.empty-result { color: var(--muted); font-size: 11px; }.note, .error { font-size: 10px; line-height: 1.7; margin: 12px 2px 0; color: var(--muted); }.error { color: #c44653; font-size: 11px; user-select: text; }footer { display: flex; flex: none; justify-content: space-between; gap: 10px; padding: 10px 16px; border-top: 1px solid var(--line); color: var(--muted); font-size: 10px; }
@media (max-width: 620px) { .base-toolbar { padding: 10px; gap: 10px; }.base-content { padding: 0 10px 10px; }.custom-base { flex-wrap: wrap; }.uppercase-option { margin-left: 0; }.card-heading > span { font-size: 9px; } }
</style>
