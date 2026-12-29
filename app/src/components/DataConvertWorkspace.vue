<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { conversionOperations, convertData } from "../data-conversion";
import JsonEditor from "./JsonEditor.vue";
import YamlEditor from "./YamlEditor.vue";
import CodeEditor from "./CodeEditor.vue";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const operationId = ref(conversionOperations.find(item => item.id === initial.operationId)?.id ?? conversionOperations[0]!.id);
const operation = computed(() => conversionOperations.find(item => item.id === operationId.value) ?? conversionOperations[0]!);
const outputLabel = computed(() => operation.value.id === "json-to-go-value" ? "Go map / slice" : operation.value.output === "go" ? "Go struct" : operation.value.output === "python" ? "Python dict / list" : operation.value.output.toUpperCase());
const rootGo = ref(typeof initial.rootGo === "string" ? initial.rootGo : "Root");
const output = ref(typeof initial.output === "string" ? initial.output : "");
const error = ref(typeof initial.error === "string" ? initial.error : "");
const status = ref(typeof initial.status === "string" ? initial.status : "");
const inputRef = ref<InstanceType<typeof JsonEditor> | InstanceType<typeof YamlEditor> | null>(null);
const codeInput = ref<InstanceType<typeof CodeEditor> | null>(null);
const outputRef = ref<InstanceType<typeof CodeEditor> | null>(null);
let revision = 0;
watch([() => props.modelValue, operationId, rootGo], () => {
  revision++;
  output.value = "";
  error.value = "";
  status.value = "";
}, { flush: "sync" });
function focus() { if (operation.value.input === "json" || operation.value.input === "yaml") inputRef.value?.focus(); else codeInput.value?.focus(); }
function run() {
  error.value = "";
  status.value = "";
  output.value = "";
  try {
    output.value = convertData(operation.value.id, text.value, { rootGo: rootGo.value });
    status.value = "转换完成";
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : "转换失败，请检查输入。";
    focus();
  }
}
async function example() {
  text.value = operation.value.example;
  await nextTick();
  run();
  focus();
}
function clear() {
  text.value = "";
  inputRef.value?.replaceContent("");
  codeInput.value?.replaceContent("");
  output.value = "";
  error.value = "";
  status.value = "";
  focus();
}
async function copy() {
  const version = revision;
  const content = output.value;
  status.value = "";
  try {
    if (!navigator.clipboard?.writeText) throw new Error("Clipboard unavailable");
    await navigator.clipboard.writeText(content);
    if (version === revision && output.value === content) status.value = "已复制转换结果";
  } catch {
    if (version !== revision || output.value !== content) return;
    outputRef.value?.selectAll();
    let copied = false;
    try { copied = document.execCommand("copy"); } catch { /* Selection remains available for manual copy. */ }
    status.value = copied ? "已复制转换结果" : "已选中结果，请按 Ctrl / ⌘ + C 复制";
  }
}
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    event.stopPropagation();
    run();
  }
}
function getState(): Record<string, unknown> {
  return { operationId: operationId.value, rootGo: rootGo.value, output: output.value, error: error.value, status: status.value };
}
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="convert-workspace" aria-label="数据转换工作区" @keydown="onKeydown">
    <div class="toolbar" role="toolbar" aria-label="数据转换操作">
      <label>转换方式
        <select v-model="operationId" aria-label="转换方式">
          <option v-for="item in conversionOperations" :key="item.id" :value="item.id">{{ item.label }}</option>
        </select>
      </label>
      <label v-if="operation.id === 'json-to-go' || operation.id === 'yaml-to-go'">根类型名 <input v-model="rootGo" maxlength="128" placeholder="Root" aria-label="Go 根类型名" /></label>
      <button type="button" class="primary" @click="run">转换</button>
      <span class="spacer" />
      <button type="button" @click="example">填入示例</button>
      <button type="button" :disabled="!text && !output" @click="clear">清空</button>
      <button type="button" :disabled="!output" @click="copy">复制结果</button>
    </div>
    <p class="description">{{ operation.description }}</p>
    <div class="panes">
      <div class="pane">
        <div class="heading"><strong>{{ operation.input.toUpperCase() }} 输入</strong><span>{{ text.length }} 字符</span></div>
        <div class="editor" :class="{ 'has-error': error }">
          <JsonEditor v-if="operation.input === 'json'" ref="inputRef" v-model="text" @format="run" />
          <YamlEditor v-else-if="operation.input === 'yaml'" ref="inputRef" v-model="text" @format="run" />
          <CodeEditor v-else ref="codeInput" v-model="text" :language="operation.input" :label="operation.input === 'python' ? 'Python 输入' : operation.input === 'go' ? 'Go 输入' : 'XML 输入'" @format="run" />
        </div>
      </div>
      <div class="pane">
        <div class="heading"><strong>{{ outputLabel }} 结果</strong><span>{{ output.length }} 字符</span></div>
        <div class="editor"><CodeEditor ref="outputRef" :model-value="output" :language="operation.output" readonly label="转换结果" @format="run" /></div>
      </div>
    </div>
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || '编辑输入后点击转换' }}</span></div>
    <footer>Ctrl / ⌘ + Enter 转换 · 所有转换在本地完成</footer>
  </section>
</template>

<style scoped>
.convert-workspace { flex: 1; display: flex; flex-direction: column; min-width: 0; min-height: 0; background: var(--surface); border-top: 1px solid var(--line, #d5d5df); }
.toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 12px 16px; }
label { display: inline-flex; align-items: center; gap: 6px; color: var(--muted, #737380); font-size: 12px; }
button, select, input { color: inherit; background: var(--field); border: 1px solid var(--line, #d5d5df); border-radius: 6px; padding: 6px 9px; font-size: 12px; }
input { width: 120px; }
button { cursor: pointer; white-space: nowrap; }
button:disabled { cursor: default; opacity: .45; }
button:hover:not(:disabled) { background: var(--selected, #e9e7fb); }
button.primary { background: var(--accent, #6258d6); border-color: var(--accent, #6258d6); color: #fff; }
button:focus-visible, select:focus-visible, input:focus-visible { outline: 2px solid var(--accent, #6258d6); outline-offset: 2px; }
.spacer { flex: 1; }
.description { margin: 0; padding: 0 16px 12px; color: var(--muted, #737380); font-size: 11px; line-height: 1.6; }
.panes { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); flex: 1; min-height: 100px; gap: 12px; margin: 0 16px; }
.pane { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
.heading { display: flex; justify-content: space-between; gap: 8px; padding: 10px 12px; background: var(--field); border: 1px solid var(--line, #d5d5df); border-bottom: 0; border-radius: 8px 8px 0 0; font-size: 11px; color: var(--muted, #737380); }
.editor { flex: 1; min-width: 0; min-height: 60px; overflow: hidden; background: var(--field); border: 1px solid var(--line, #d5d5df); border-radius: 0 0 8px 8px; }
.editor:focus-within { border-color: var(--accent, #6258d6); }
.editor.has-error { border-color: #d45b64; }
textarea { display: block; width: 100%; height: 100%; box-sizing: border-box; resize: none; border: 0; outline: none; padding: 12px; color: inherit; background: transparent; font: 13px/1.8 ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace; tab-size: 2; }
.status { min-height: 16px; max-height: 90px; overflow: auto; padding: 10px 18px; font-size: 11px; line-height: 1.5; color: var(--muted, #737380); overflow-wrap: anywhere; user-select: text; }
.error { color: #c44653; }
footer { padding: 10px 18px; border-top: 1px solid var(--line, #d5d5df); color: var(--muted, #737380); font-size: 11px; }
@media (prefers-color-scheme: dark) { .error { color: #ff929b; } }
@media (max-width: 620px) { .toolbar { padding: 10px; } .panes { gap: 8px; margin: 0 10px; } .description { padding: 0 10px 10px; } label { flex-wrap: wrap; } }
</style>
