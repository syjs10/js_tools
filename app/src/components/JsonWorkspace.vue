<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { appSettings } from "../settings-api";
import { shortcutLabel } from "../settings-model";
import JsonEditor from "./JsonEditor.vue";
import { convertInput, tools } from "../tools";

const props = withDefaults(defineProps<{ modelValue: string; detached?: boolean; autoFormat?: boolean }>(), { detached: false, autoFormat: false });
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const editorRef = ref<InstanceType<typeof JsonEditor> | null>(null);
const text = computed({ get: () => props.modelValue, set: (value) => emit('update:modelValue', value) });
const characterCount = computed(() => Array.from(text.value).length);
const lineCount = computed(() => text.value.split(String.fromCharCode(10)).length);
const error = ref("");
const status = ref("");
const wrap = ref(Boolean(appSettings.value.plugins.json?.wrap ?? true));
watch(() => appSettings.value.plugins.json?.wrap, value => { wrap.value = Boolean(value ?? true); });
const jsonTool = tools.find((tool) => tool.id === "json")!;
let revision = 0;

watch(() => props.modelValue, () => {
  error.value = "";
  status.value = "";
  revision += 1;
}, { flush: "sync" });

function focus() { editorRef.value?.focus(); }

async function transform(operationId = "format") {
  error.value = "";
  status.value = "";
  if (!text.value.trim()) { error.value = "请先输入 JSON 内容。"; focus(); return; }
  const operation = jsonTool.operations.find((item) => item.id === operationId)!;
  try {
    const converted = convertInput(operation, text.value);
    const result = operationId === "format" ? JSON.stringify(JSON.parse(converted), null, Number(appSettings.value.plugins.json?.indent ?? 2)) : converted;
    editorRef.value?.replaceContent(result);
    text.value = result;
    await nextTick();
    const messages: Record<string, string> = {
      format: "已格式化，可点击行号旁的箭头折叠节点",
      minify: "已压缩",
      escape: "已压缩并转义为 JSON 字符串",
      unescape: "已反转义",
    };
    status.value = messages[operationId] ?? "处理完成";
    focus();
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : "处理失败，请检查 JSON 内容。";
  }
}

async function loadExample() {
  const example = jsonTool.operations[0]!.example;
  editorRef.value?.replaceContent(example);
  text.value = example;
  await nextTick();
  await transform();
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
    if (version === revision) status.value = "已复制完整 JSON";
  } catch {
    if (version !== revision) return;
    editorRef.value?.selectAll();
    let copied = false;
    try { copied = document.execCommand("copy"); } catch { /* 保持选区供手动复制。 */ }
    status.value = copied ? "已复制完整 JSON" : "已选中完整 JSON，请按 Ctrl/Cmd+C 复制";
  }
}

function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
    event.preventDefault();
    event.stopPropagation();
    void transform();
  }
}

defineExpose({ focus, run: transform });
onMounted(() => { if (props.autoFormat && text.value.trim()) void transform(); });
</script>

<template>
  <section class="json-workspace" aria-label="JSON 工作区" @keydown="onKeydown">
    <div class="json-toolbar" role="toolbar" aria-label="JSON 操作">
      <button class="format-button" type="button" @click="transform()">格式化</button>
      <button type="button" @click="transform('minify')">压缩</button>
      <button type="button" title="先压缩 JSON，再转为带引号的 JSON 字符串" @click="transform('escape')">转义</button>
      <button type="button" title="还原 JSON 字符串中的引号、换行和反斜杠" @click="transform('unescape')">反转义</button>
      <span class="divider" />
      <button type="button" :disabled="!text" @click="editorRef?.collapseAll()">全部折叠</button>
      <button type="button" :disabled="!text" @click="editorRef?.expandAll()">全部展开</button>
      <button type="button" :class="{ 'wrap-active': wrap }" :aria-pressed="wrap" title="长行自动折行，不改变内容" @click="wrap = !wrap">自动折行</button>
      <span class="toolbar-spacer" />
      <span class="detach-hint">{{ shortcutLabel(appSettings.detachShortcut) }} {{ detached ? '再开一个窗口' : '独立窗口' }}</span>
    </div>
    <div class="document-heading">
      <span>JSON <span class="document-hint">· 直接编辑，原地格式化</span></span>
      <div class="document-actions">
        <button type="button" @click="loadExample">填入示例</button>
        <button type="button" :disabled="!text" @click="clear">清空</button>
        <button type="button" :disabled="!text" @click="copy">复制 JSON</button>
      </div>
    </div>
    <div class="editor-container" :class="{ 'has-error': error }">
      <JsonEditor ref="editorRef" v-model="text" :wrap="wrap" @format="transform()" />
    </div>
    <div class="json-status" aria-live="polite">
      <span v-if="error" class="error" role="alert">{{ error }}</span>
      <span v-else>{{ status || '支持语法高亮、节点折叠、撤销与搜索' }}</span>
    </div>
    <footer class="json-footer">
      <span>{{ lineCount }} 行 · {{ characterCount }} 字符</span>
      <span>Ctrl / ⌘ + Enter 格式化 · Ctrl / ⌘ + F 搜索</span>
    </footer>
  </section>
</template>

<style scoped>
.json-workspace { flex: 1; display: flex; flex-direction: column; min-height: 0; min-width: 0; border-top: 1px solid var(--line); }
.json-toolbar { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 12px 16px; }
button { color: inherit; border: 1px solid var(--line); border-radius: 6px; background: var(--field); font-size: 12px; padding: 6px 10px; white-space: nowrap; }
button:hover:not(:disabled) { background: var(--selected); }
.wrap-active { color: var(--accent); background: var(--selected); border-color: var(--accent); }
.format-button { border-color: #6258d6; background: #6258d6; color: #fff; }
.format-button:hover { background: #5348c7; }
.divider { width: 1px; height: 18px; background: var(--line); margin: 0 4px; }
.toolbar-spacer { flex: 1; }
.detach-hint { color: var(--muted); font-size: 10px; }
.document-heading { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 8px; margin: 0 16px; padding: 8px 12px; border: 1px solid var(--line); border-bottom: 0; border-radius: 8px 8px 0 0; color: var(--muted); font-size: 11px; background: var(--field); }
.document-hint { opacity: 0.85; }
.document-actions { display: flex; gap: 4px; }
.document-actions button { border: 0; background: transparent; color: var(--accent); padding: 3px 6px; font-size: 11px; }
.editor-container { flex: 1; min-height: 60px; min-width: 0; overflow: hidden; margin: 0 16px; border: 1px solid var(--line); border-radius: 0 0 8px 8px; background: var(--field); }
.editor-container:focus-within { border-color: var(--accent); }
.editor-container.has-error { border-color: #d45b64; }
.json-status { flex: none; min-height: 36px; max-height: 90px; overflow-y: auto; padding: 10px 18px; color: var(--muted); font-size: 11px; line-height: 1.5; user-select: text; overflow-wrap: anywhere; }
.error { color: #c44653; }
.json-footer { flex: none; display: flex; justify-content: space-between; gap: 12px; padding: 10px 18px; border-top: 1px solid var(--line); color: var(--muted); font-size: 11px; }
@media (prefers-color-scheme: dark) { .error { color: #ff929b; } }
@media (max-width: 620px) {
  .json-toolbar { padding: 10px; gap: 4px; }
  .json-toolbar button { padding: 6px 8px; font-size: 11px; }
  .divider { margin: 0 1px; }
  .document-hint { display: none; }
  .document-heading, .editor-container { margin: 0 10px; }
  .json-footer { flex-wrap: wrap; padding: 8px 12px; gap: 4px; font-size: 10px; }
}
</style>
