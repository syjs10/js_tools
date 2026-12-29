<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import { appSettings } from "../settings-api";
import { formatYaml } from "../data-conversion";
import YamlEditor from "./YamlEditor.vue";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const editorRef = ref<InstanceType<typeof YamlEditor> | null>(null);
const indent = computed<2 | 4>(() => Number(appSettings.value.plugins.yaml?.indent ?? 2) === 4 ? 4 : 2);
const wrap = ref(typeof initial.wrap === "boolean" ? initial.wrap : Boolean(appSettings.value.plugins.yaml?.wrap ?? true));
watch(() => appSettings.value.plugins.yaml?.wrap, value => { wrap.value = Boolean(value ?? true); });
const characterCount = computed(() => Array.from(text.value).length);
const lineCount = computed(() => text.value.split("\n").length);
const error = ref("");
const status = ref("");
let revision = 0;
watch(() => props.modelValue, () => { revision++; error.value = ""; status.value = ""; }, { flush: "sync" });
function focus() { editorRef.value?.focus(); }
async function run() {
  error.value = "";
  status.value = "";
  try {
    const result = formatYaml(text.value, { indent: indent.value });
    editorRef.value?.replaceContent(result);
    text.value = result;
    await nextTick();
    status.value = "已格式化，保留注释与锚点";
    focus();
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : "格式化失败，请检查 YAML 内容。";
    focus();
  }
}
async function example() {
  const sample = '# JSTools 配置\nname: JSTools # 应用名称\nserver:\n  host: localhost\n  port: 8080\ndefaults: &defaults\n  retries: 3\n  enabled: true\nprofiles:\n  - name: local\n    config: *defaults\nmessage: |\n  你好，JSTools！\n  注释与多行文本会被保留。\n';
  editorRef.value?.replaceContent(sample);
  text.value = sample;
  await nextTick();
  await run();
}
function clear() {
  editorRef.value?.replaceContent("");
  text.value = "";
  error.value = "";
  status.value = "";
  focus();
}
async function copy() {
  const version = revision;
  const content = text.value;
  status.value = "";
  try {
    if (!navigator.clipboard?.writeText) throw new Error("Clipboard unavailable");
    await navigator.clipboard.writeText(content);
    if (version === revision) status.value = "已复制完整 YAML";
  } catch {
    if (version !== revision) return;
    editorRef.value?.selectAll();
    let copied = false;
    try { copied = document.execCommand("copy"); } catch { /* Selection remains available for manual copy. */ }
    status.value = copied ? "已复制完整 YAML" : "已选中完整 YAML，请按 Ctrl / ⌘ + C 复制";
  }
}
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
    event.preventDefault();
    event.stopPropagation();
    void run();
  }
}
function getState(): Record<string, unknown> { return { wrap: wrap.value }; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="yaml-workspace" aria-label="YAML 工作区" @keydown="onKeydown">
    <div class="toolbar" role="toolbar" aria-label="YAML 操作">
      <button class="primary" type="button" @click="run">格式化</button>
      <span class="divider" />
      <button type="button" :disabled="!text" @click="editorRef?.collapseAll()">全部折叠</button>
      <button type="button" :disabled="!text" @click="editorRef?.expandAll()">全部展开</button>
      <button type="button" :class="{ active: wrap }" :aria-pressed="wrap" title="长行自动折行，不改变内容" @click="wrap = !wrap">自动折行</button>
      <span class="spacer" />
      <span class="indent-hint">{{ indent }} 空格缩进</span>
    </div>
    <div class="heading">
      <span>YAML <span class="document-hint">· 直接编辑，保留注释</span></span>
      <div class="actions">
        <button type="button" @click="example">填入示例</button>
        <button type="button" :disabled="!text" @click="clear">清空</button>
        <button type="button" :disabled="!text" @click="copy">复制 YAML</button>
      </div>
    </div>
    <div class="editor-container" :class="{ 'has-error': error }">
      <YamlEditor ref="editorRef" v-model="text" :wrap="wrap" :indent="indent" @format="run" />
    </div>
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || '支持语法高亮、节点折叠、语法检查、撤销与搜索' }}</span></div>
    <footer><span>{{ lineCount }} 行 · {{ characterCount }} 字符</span><span>Ctrl / ⌘ + Enter 格式化 · Ctrl / ⌘ + F 搜索</span></footer>
  </section>
</template>

<style scoped>
.yaml-workspace { flex: 1; display: flex; flex-direction: column; min-height: 0; min-width: 0; border-top: 1px solid var(--line, #d5d5df); background: var(--surface); }
.toolbar { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 12px 16px; }
button { color: inherit; border: 1px solid var(--line, #d5d5df); border-radius: 6px; background: var(--field); font-size: 12px; padding: 6px 10px; white-space: nowrap; cursor: pointer; }
button:hover:not(:disabled) { background: var(--selected, #e9e7fb); }
button:disabled { opacity: .45; cursor: default; }
button:focus-visible { outline: 2px solid var(--accent, #6258d6); outline-offset: 2px; }
button.active { color: var(--accent, #6258d6); background: var(--selected, #e9e7fb); border-color: var(--accent, #6258d6); }
button.primary { border-color: var(--accent, #6258d6); background: var(--accent, #6258d6); color: #fff; }
.divider { width: 1px; height: 18px; background: var(--line, #d5d5df); margin: 0 4px; }
.spacer { flex: 1; }
.indent-hint { color: var(--muted, #737380); font-size: 10px; }
.heading { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 0 16px; padding: 8px 12px; border: 1px solid var(--line, #d5d5df); border-bottom: 0; border-radius: 8px 8px 0 0; color: var(--muted, #737380); font-size: 11px; background: var(--field); }
.document-hint { opacity: .85; }
.actions { display: flex; gap: 4px; }
.actions button { border: 0; background: transparent; color: var(--accent, #6258d6); padding: 3px 6px; font-size: 11px; }
.editor-container { flex: 1; min-height: 60px; min-width: 0; overflow: hidden; margin: 0 16px; border: 1px solid var(--line, #d5d5df); border-radius: 0 0 8px 8px; background: var(--field); }
.editor-container:focus-within { border-color: var(--accent, #6258d6); }
.editor-container.has-error { border-color: #d45b64; }
.status { flex: none; min-height: 16px; max-height: 90px; overflow: auto; padding: 10px 18px; color: var(--muted, #737380); font-size: 11px; line-height: 1.5; user-select: text; overflow-wrap: anywhere; }
.error { color: #c44653; }
footer { flex: none; display: flex; justify-content: space-between; gap: 12px; padding: 10px 18px; border-top: 1px solid var(--line, #d5d5df); color: var(--muted, #737380); font-size: 11px; }
@media (prefers-color-scheme: dark) { .error { color: #ff929b; } }
@media (max-width: 620px) { .toolbar { padding: 10px; gap: 4px; } .toolbar button { padding: 6px 8px; font-size: 11px; } .divider { margin: 0 1px; } .document-hint { display: none; } .heading, .editor-container { margin: 0 10px; } footer { flex-wrap: wrap; padding: 8px 12px; gap: 4px; font-size: 10px; } }
</style>
