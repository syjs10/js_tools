<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import { isTauri } from '@tauri-apps/api/core';
import { openUrl } from '@tauri-apps/plugin-opener';
import { MARKDOWN_MAX_INPUT_LENGTH, markdownLinkUrl, renderMarkdown } from '../markdown-model';

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const inputRef = ref<HTMLTextAreaElement | null>(null);
const html = ref('');
const error = ref('');
const status = ref('');
const pending = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;
let revision = 0;
let disposed = false;
function focus() { inputRef.value?.focus(); }
function run() {
  if (timer) clearTimeout(timer);
  revision++; pending.value = false; html.value = ''; error.value = ''; status.value = '';
  try { html.value = renderMarkdown(text.value); }
  catch (cause) { error.value = cause instanceof Error ? cause.message : String(cause); }
}
watch(text, () => {
  revision++; if (timer) clearTimeout(timer);
  html.value = ''; error.value = ''; status.value = ''; pending.value = true;
  timer = setTimeout(run, 160);
}, { immediate: true, flush: 'sync' });
async function copyHtml() {
  // Re-render through the sanitizer so stale previews can never be copied.
  run();
  if (error.value) return;
  const version = revision;
  try { await navigator.clipboard.writeText(html.value); if (!disposed && version === revision) status.value = '已复制 HTML'; }
  catch { if (!disposed && version === revision) status.value = '复制失败，请检查剪贴板权限。'; }
}
async function onPreviewClick(event: MouseEvent) {
  const target = event.target instanceof Element ? event.target.closest('a') : null;
  if (!target) return;
  event.preventDefault(); event.stopPropagation();
  if (event.type === 'auxclick' && event.button !== 1) return;
  const url = markdownLinkUrl(target.getAttribute('href') ?? '');
  if (!url) return;
  const version = revision;
  try {
    if (isTauri()) await openUrl(url);
    else window.open(url, '_blank', 'noopener,noreferrer');
  } catch { if (!disposed && version === revision) status.value = '无法打开链接，请复制链接后在浏览器打开。'; }
}
function onPreviewContextMenu(event: MouseEvent) { if (event.target instanceof Element && event.target.closest('a')) event.preventDefault(); }
function sample() { text.value = '# Markdown 预览\n\n所有内容在本机处理。**加粗**、*强调*、~~删除线~~。\n\n| 工具 | 状态 |\n| --- | --- |\n| Markdown | Ready |\n\n- [x] GFM 表格与任务列表\n- [ ] 写下你的想法\n\n```js\nconsole.log("Hello, 世界!");\n```\n\n[在浏览器打开](https://example.com)\n\n![图片不会加载](https://example.com/image.png)'; }
function onKeydown(event: KeyboardEvent) { if (!event.isComposing && (event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); run(); } }
onUnmounted(() => { disposed = true; revision++; if (timer) clearTimeout(timer); });
function getState(): Record<string, unknown> { return {}; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="markdown-workspace" aria-label="Markdown 工作区" @keydown="onKeydown">
    <div class="toolbar"><strong>Markdown <small>实时预览</small></strong><span class="spacer" /><button type="button" @click="sample">填入示例</button><button type="button" @click="run">预览</button><button type="button" :disabled="!text || !!error" @click="copyHtml">复制 HTML</button><button type="button" :disabled="!text" @click="text = ''; focus()">清空</button></div>
    <div class="panes"><div class="pane"><label for="markdown-input" class="heading">Markdown 源码 <small>GFM</small></label><textarea id="markdown-input" ref="inputRef" v-model="text" spellcheck="false" placeholder="# 写下你的想法\n\n支持表格、代码块和任务列表…" /></div><div class="pane"><div class="heading">预览 <small>实时显示</small></div><div class="preview-scroll" :aria-busy="pending" @click="onPreviewClick" @auxclick="onPreviewClick" @contextmenu="onPreviewContextMenu"><div v-if="html" class="markdown-body" v-html="html" /><div v-else class="placeholder">{{ pending ? '正在渲染…' : error ? '无法显示预览，请检查输入。' : '在左侧输入 Markdown，预览将在这里显示。' }}</div></div></div></div>
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || '原始 HTML 以文本显示；图片不加载；HTTP(S) 链接在外部浏览器打开。' }}</span></div>
    <footer><span>本地预览 · 支持表格、代码块与任务列表</span><span>最多 {{ MARKDOWN_MAX_INPUT_LENGTH.toLocaleString() }} UTF-16 单元 · Ctrl / ⌘ + Enter 预览</span></footer>
  </section>
</template>

<style scoped>
.markdown-workspace { flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line); overflow: auto; }.toolbar { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; padding: 14px 16px; }.toolbar strong { font-size: 13px; }.toolbar small { font-size: 10px; color: var(--muted); font-weight: 400; margin-left: 5px; }.spacer { flex: 1; }button { background: var(--field); border: 1px solid var(--line); border-radius: 6px; color: inherit; padding: 6px 9px; font-size: 11px; }button:hover:not(:disabled) { background: var(--selected); }
.panes { flex: 1; min-height: 230px; min-width: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; margin: 0 16px; }.pane { display: flex; flex-direction: column; min-width: 0; min-height: 0; overflow: hidden; border: 1px solid var(--line); border-radius: 9px; background: var(--field); }.heading { display: flex; align-items: center; justify-content: space-between; padding: 10px 12px; border-bottom: 1px solid var(--line); font-size: 11px; }.heading small { color: var(--muted); font-size: 10px; }textarea { flex: 1; min-height: 200px; box-sizing: border-box; resize: none; width: 100%; padding: 14px; border: 0; outline: none; background: transparent; color: inherit; font: 12px/1.8 ui-monospace, monospace; }textarea:focus { box-shadow: inset 0 0 0 1px var(--accent); }.preview-scroll { flex: 1; min-height: 0; padding: 16px; overflow: auto; user-select: text; }.placeholder { color: var(--muted); font-size: 12px; line-height: 1.8; }.markdown-body { color: inherit; font-size: 13px; line-height: 1.8; overflow-wrap: anywhere; }.markdown-body :deep(> :first-child) { margin-top: 0; }.markdown-body :deep(h1) { font-size: 25px; line-height: 1.35; }.markdown-body :deep(h2) { font-size: 20px; line-height: 1.4; }.markdown-body :deep(h3) { font-size: 17px; }.markdown-body :deep(h1), .markdown-body :deep(h2) { border-bottom: 1px solid var(--line); padding-bottom: 8px; }.markdown-body :deep(a) { color: var(--accent); text-underline-offset: 3px; }.markdown-body :deep(blockquote) { margin-left: 0; padding-left: 12px; border-left: 3px solid var(--accent); color: var(--muted); }.markdown-body :deep(pre) { background: var(--selected); border: 1px solid var(--line); border-radius: 7px; padding: 12px; overflow: auto; }.markdown-body :deep(code) { font: 11px/1.7 ui-monospace, monospace; white-space: pre-wrap; }.markdown-body :deep(:not(pre) > code) { background: var(--selected); border-radius: 4px; padding: 2px 4px; }.markdown-body :deep(table) { display: block; max-width: 100%; overflow: auto; border-collapse: collapse; font-size: 12px; }.markdown-body :deep(th), .markdown-body :deep(td) { border: 1px solid var(--line); padding: 6px 10px; }.markdown-body :deep(th) { background: var(--selected); }.markdown-body :deep(input) { accent-color: var(--accent); margin-right: 5px; }.markdown-body :deep(hr) { border: 0; border-top: 1px solid var(--line); margin: 18px 0; }.markdown-body :deep(ul), .markdown-body :deep(ol) { padding-left: 22px; }
.status { padding: 10px 18px; font-size: 10px; color: var(--muted); overflow-wrap: anywhere; }.error { color: #ce5367; }footer { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; border-top: 1px solid var(--line); color: var(--muted); padding: 10px 18px; font-size: 10px; }
@media (max-width: 620px) { .panes { gap: 8px; }.preview-scroll { padding: 12px; }.heading { padding: 8px; } }
</style>
