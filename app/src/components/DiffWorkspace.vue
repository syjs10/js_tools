<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { appSettings } from "../settings-api";
import { shortcutLabel } from "../settings-model";
import DiffEditor from "./DiffEditor.vue";
import type { DiffStats } from "../diff-stats";

const props = withDefaults(defineProps<{ left: string; right: string; detached?: boolean }>(), { detached: false });
const emit = defineEmits<{ 'update:left': [value: string]; 'update:right': [value: string] }>();
const leftText = computed({ get: () => props.left, set: (value) => emit('update:left', value) });
const rightText = computed({ get: () => props.right, set: (value) => emit('update:right', value) });
const editorRef = ref<InstanceType<typeof DiffEditor> | null>(null);
const collapse = ref(Boolean(appSettings.value.plugins.diff?.collapse ?? false));
const wrap = ref(Boolean(appSettings.value.plugins.diff?.wrap ?? true));
watch(() => appSettings.value.plugins.diff, value => { collapse.value = Boolean(value?.collapse ?? false); wrap.value = Boolean(value?.wrap ?? true); });
const stats = ref<DiffStats>({ chunks: 0, added: 0, removed: 0, precise: true });
const currentIndex = ref(-1);
const empty = computed(() => !props.left && !props.right);
const leftLines = computed(() => props.left ? props.left.split('\n').length : 0);
const rightLines = computed(() => props.right ? props.right.split('\n').length : 0);

function swap() {
  const previous = props.left;
  emit('update:left', props.right);
  emit('update:right', previous);
}
function clear() { emit('update:left', ''); emit('update:right', ''); editorRef.value?.focus(); }
function sample() {
  emit('update:left', '{\n  "name": "JSTools",\n  "version": "0.1.0",\n  "tools": [\n    "JSON",\n    "Base64",\n    "URL"\n  ],\n  "theme": "light",\n  "offline": true\n}');
  emit('update:right', '{\n  "name": "JSTools",\n  "version": "0.2.0",\n  "tools": [\n    "JSON",\n    "Base64",\n    "URL",\n    "Text Diff"\n  ],\n  "theme": "system",\n  "offline": true\n}');
}
function focus() { editorRef.value?.focus(); }
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === 'F7') {
    event.preventDefault();
    event.stopPropagation();
    editorRef.value?.navigate(event.shiftKey ? -1 : 1);
  }
}
defineExpose({ focus });
</script>

<template>
  <section class="diff-workspace" aria-label="文本 Diff 工作区" @keydown="onKeydown">
    <div class="diff-toolbar" role="toolbar" aria-label="文本比对操作">
      <div class="live-badge"><span />实时比对</div>
      <span class="toolbar-divider" />
      <label class="toggle"><input v-model="collapse" type="checkbox" />折叠相同内容</label>
      <label class="toggle"><input v-model="wrap" type="checkbox" />自动换行</label>
      <span class="spacer" />
      <button type="button" @click="sample">填入示例</button>
      <button type="button" :disabled="empty" @click="swap">交换 ⇄</button>
      <button type="button" :disabled="empty" @click="clear">清空</button>
    </div>

    <div class="diff-summary" aria-live="polite">
      <div class="summary-counts">
        <strong v-if="empty">粘贴两份文本，查看变化</strong>
        <strong v-else-if="!stats.chunks" class="identical">✓ 两侧文本一致</strong>
        <strong v-else>{{ stats.chunks }} 处差异</strong>
        <span class="stat added">+ {{ stats.added }} 行</span>
        <span class="stat removed">− {{ stats.removed }} 行</span>
      </div>
      <div class="navigation">
        <span v-if="stats.chunks">{{ currentIndex < 0 ? '—' : currentIndex + 1 }} / {{ stats.chunks }}</span>
        <button type="button" :disabled="!stats.chunks" aria-label="上一处差异" title="上一处差异（Shift+F7）" @click="editorRef?.navigate(-1)">↑</button>
        <button type="button" :disabled="!stats.chunks" aria-label="下一处差异" title="下一处差异（F7）" @click="editorRef?.navigate(1)">↓</button>
      </div>
    </div>

    <div class="comparison">
      <div class="column-headings">
        <div><span class="side-label"><span class="side-dot original" />原始文本 <small>Original</small></span><span>{{ leftLines }} 行</span></div>
        <div><span class="side-label"><span class="side-dot modified" />修改后文本 <small>Modified</small></span><span>{{ rightLines }} 行</span></div>
      </div>
      <div class="comparison-editor">
        <DiffEditor ref="editorRef" v-model:left="leftText" v-model:right="rightText" :collapse="collapse" :wrap="wrap" @stats="stats = $event" @navigate="currentIndex = $event" />
      </div>
    </div>

    <div class="diff-legend">
      <span><i class="legend-color deleted" />删除 / 原内容</span>
      <span><i class="legend-color inserted" />新增 / 新内容</span>
      <span class="legend-hint">深色标记为行内变化</span>
      <span v-if="!stats.precise" class="approximate" role="status">文本差异较大，已使用快速比对</span>
    </div>
    <footer class="diff-footer">
      <span>F7 / Shift + F7 跳转差异</span>
      <span>{{ shortcutLabel(appSettings.detachShortcut) }} {{ detached ? '再开一个窗口' : '独立窗口' }}</span>
      <span v-if="detached">本地比对 · 可调整窗口大小</span>
    </footer>
  </section>
</template>

<style scoped>
.diff-workspace {
  flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line);
  --diff-add: #23865a; --diff-delete: #c94c61;
  --diff-add-line: #edf8f1; --diff-delete-line: #fff0f2;
  --diff-add-text: #bde8cb; --diff-delete-text: #f9c4cc;
  --diff-active: rgba(98, 88, 214, 0.035);
}
.diff-toolbar { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 10px; padding: 14px 16px 10px; }
.live-badge { display: flex; align-items: center; gap: 6px; color: var(--muted); font-size: 11px; }
.live-badge > span { width: 6px; height: 6px; border-radius: 50%; background: #38a478; }
.toolbar-divider { height: 14px; width: 1px; background: var(--line); }
.toggle { display: inline-flex; align-items: center; gap: 5px; color: var(--muted); font-size: 11px; cursor: pointer; }
input { accent-color: var(--accent); margin: 0; }
.spacer { flex: 1; }
button { color: inherit; border: 1px solid var(--line); border-radius: 6px; background: var(--field); font-size: 11px; padding: 6px 9px; }
button:hover:not(:disabled) { background: var(--selected); }
.diff-summary { flex: none; display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 8px 18px 14px; }
.summary-counts { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
.summary-counts strong { font-size: 13px; font-weight: 600; }
.identical { color: var(--diff-add); }
.stat { border-radius: 5px; padding: 3px 7px; font-size: 11px; font-variant-numeric: tabular-nums; }
.added { color: var(--diff-add); background: var(--diff-add-line); }
.removed { color: var(--diff-delete); background: var(--diff-delete-line); }
.navigation { display: flex; gap: 5px; align-items: center; color: var(--muted); font-size: 11px; }
.navigation > span { padding-right: 5px; font-variant-numeric: tabular-nums; }
.navigation button { width: 27px; height: 27px; padding: 0; font-size: 16px; }
.comparison { flex: 1; min-height: 100px; min-width: 0; display: flex; flex-direction: column; margin: 0 16px; border: 1px solid var(--line); border-radius: 9px; overflow: hidden; }
.column-headings { flex: none; display: grid; grid-template-columns: 1fr 1fr; background: var(--field); border-bottom: 1px solid var(--line); }
.column-headings > div { display: flex; justify-content: space-between; align-items: center; padding: 11px 12px; gap: 6px; color: var(--muted); font-size: 10px; }
.column-headings > div + div { border-left: 1px solid var(--line); }
.side-label { display: flex; align-items: center; gap: 7px; color: inherit; font-size: 12px; font-weight: 600; }
.side-label small { font-size: 9px; font-weight: 400; opacity: 0.8; }
.side-dot { width: 7px; height: 7px; border-radius: 50%; }
.side-dot.original { background: var(--diff-delete); }
.side-dot.modified { background: var(--diff-add); }
.comparison-editor { flex: 1; min-height: 0; min-width: 0; }
.diff-legend { flex: none; display: flex; flex-wrap: wrap; align-items: center; gap: 14px; padding: 12px 18px; font-size: 10px; color: var(--muted); }
.diff-legend > span { display: inline-flex; align-items: center; gap: 5px; }
.legend-color { width: 10px; height: 10px; display: inline-block; border-radius: 3px; }
.deleted { background: var(--diff-delete-text); }.inserted { background: var(--diff-add-text); }
.legend-hint { margin-left: auto; }.approximate { color: #b9791a; }
.diff-footer { flex: none; display: flex; flex-wrap: wrap; justify-content: space-between; gap: 6px; padding: 10px 18px; border-top: 1px solid var(--line); color: var(--muted); font-size: 10px; }
@media (prefers-color-scheme: dark) {
  .diff-workspace { --diff-add: #79d5a0; --diff-delete: #f496a5; --diff-add-line: #203a2e; --diff-delete-line: #43272f; --diff-add-text: #2e6247; --diff-delete-text: #743b4b; --diff-active: rgba(167, 154, 255, 0.04); }
}
@media (max-width: 620px) { .diff-toolbar { gap: 8px; padding: 10px; }.comparison { margin: 0 10px; }.side-label small, .live-badge, .toolbar-divider { display: none; }.column-headings > div { padding: 9px 8px; }.diff-summary { padding: 8px 12px 10px; }.diff-legend { padding: 10px 12px; gap: 8px; } }
</style>
