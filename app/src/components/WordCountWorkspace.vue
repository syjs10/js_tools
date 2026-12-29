<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue';
import { formatReadingTime, textStats } from '../text-stats';

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const text = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const inputRef = ref<HTMLTextAreaElement | null>(null);
const stats = ref(textStats(''));
const error = ref('');
const pending = ref(false);
let timer: ReturnType<typeof setTimeout> | undefined;
const cards = computed(() => [
  { label: '字符', value: stats.value.characters, hint: 'Unicode 码点 · 包含空格与 Emoji' },
  { label: '字素 / 感知字符', value: stats.value.graphemes, hint: '组合字符与 Emoji 序列算一个' },
  { label: '词数', value: stats.value.words, hint: 'Unicode 分词 · 支持中文' },
  { label: 'UTF-8 字节', value: stats.value.bytes, hint: '文本编码后的大小' },
  { label: '非空白字符', value: stats.value.charactersWithoutWhitespace, hint: '排除空格、制表符与换行' },
  { label: '行数', value: stats.value.lines, hint: '含空行与末尾换行产生的行' },
  { label: '段落', value: stats.value.paragraphs, hint: '以空白行分隔 · 忽略空段落' },
  { label: '句子', value: stats.value.sentences, hint: 'Unicode 分词 · 识别句子边界' },
]);
function focus() { inputRef.value?.focus(); }
let worker: Worker | null = null;
let revision = 0;
let disposed = false;
function cancel() {
  revision++; if (timer) clearTimeout(timer);
  worker?.terminate(); worker = null; pending.value = false;
}
function run() {
  cancel(); const version = revision;
  error.value = ''; stats.value = textStats('');
  if (!text.value) return;
  pending.value = true;
  try {
    const active = new Worker(new URL('../text-stats.worker.ts', import.meta.url), { type: 'module' });
    worker = active;
    active.onmessage = ({ data }) => {
      if (disposed || version !== revision || data.id !== version) return;
      pending.value = false;
      if (data.error) error.value = data.error; else stats.value = data.result;
      active.terminate(); worker = null;
    };
    active.onerror = event => { event.preventDefault(); if (disposed || version !== revision) return; cancel(); error.value = '本地统计无法运行，请重试。'; };
    active.postMessage({ id: version, text: text.value });
  } catch (cause) { cancel(); error.value = cause instanceof Error ? cause.message : String(cause); }
}
watch(text, () => {
  cancel();
  error.value = ''; pending.value = true;
  timer = setTimeout(run, 120);
}, { immediate: true, flush: 'sync' });
function onKeydown(event: KeyboardEvent) {
  if (!event.isComposing && (event.metaKey || event.ctrlKey) && event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); run(); }
}
onUnmounted(() => { disposed = true; cancel(); });
function getState(): Record<string, unknown> { return {}; }
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="word-workspace" aria-label="字数统计工作区" @keydown="onKeydown">
    <div class="toolbar">
      <strong>字数统计 <small>Word count</small></strong>
      <span class="spacer" /><button v-if="pending" type="button" @click="cancel()">取消统计</button>
      <button type="button" @click="text = 'Hello, 世界！👨‍👩‍👧‍👦\n\n每一个想法，都从文字开始。'">填入示例</button>
      <button type="button" :disabled="!text" @click="text = ''; focus()">清空</button>
    </div>
    <div class="cards" :aria-busy="pending">
      <div v-for="card in cards" :key="card.label" class="card">
        <span>{{ card.label }}</span><strong>{{ pending || error ? '—' : card.value.toLocaleString() }}</strong><small>{{ card.hint }}</small>
      </div>
    </div>
    <div class="reading"><span>预计阅读时间</span><strong>{{ pending || error ? '—' : formatReadingTime(stats.readingSeconds) }}</strong><small>按每分钟 200 词估算</small></div>
    <label class="editor-label" for="word-count-input">输入文本 <span>实时统计 · 内容保留在本机</span></label>
    <textarea id="word-count-input" ref="inputRef" v-model="text" spellcheck="false" placeholder="粘贴或输入文本，查看字符、词数与阅读时间…" />
    <div class="status" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ pending ? '正在统计…' : '空文本计为 0；字素包括空格、换行与完整 Emoji。' }}</span></div>
    <footer><span>本地处理 · Unicode 分词</span><span>输入长度不限 · Ctrl / ⌘ + Enter 统计</span></footer>
  </section>
</template>

<style scoped>
.word-workspace { flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line); overflow: auto; }
.toolbar { display: flex; align-items: center; gap: 8px; padding: 14px 16px; flex-wrap: wrap; }.toolbar strong { font-size: 13px; }.toolbar small { margin-left: 6px; color: var(--muted); font-size: 10px; font-weight: 400; }.spacer { flex: 1; }
button { background: var(--field); border: 1px solid var(--line); border-radius: 6px; color: inherit; padding: 6px 10px; font-size: 11px; }button:hover:not(:disabled) { background: var(--selected); }
.cards { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 10px; margin: 0 16px; }.card { display: flex; flex-direction: column; gap: 7px; padding: 13px; background: var(--field); border: 1px solid var(--line); border-radius: 9px; }.card > span { color: var(--muted); font-size: 11px; }.card strong { font-size: 25px; font-weight: 600; font-variant-numeric: tabular-nums; }.card small { font-size: 9px; color: var(--muted); line-height: 1.5; }
.reading { display: flex; align-items: center; gap: 12px; padding: 12px 16px; font-size: 11px; }.reading > span, .reading small { color: var(--muted); }.reading strong { color: var(--accent); font-size: 13px; }.reading small { margin-left: auto; font-size: 10px; }
.editor-label { display: flex; justify-content: space-between; padding: 9px 12px; margin: 0 16px; background: var(--field); border: 1px solid var(--line); border-radius: 8px 8px 0 0; font-size: 11px; }.editor-label span { color: var(--muted); font-size: 10px; }
textarea { flex: 1; min-height: 120px; width: calc(100% - 32px); box-sizing: border-box; resize: none; margin: 0 16px; padding: 14px; background: var(--field); color: inherit; border: 1px solid var(--line); border-top: 0; border-radius: 0 0 8px 8px; outline: none; font: 13px/1.8 ui-monospace, monospace; }textarea:focus { border-color: var(--accent); }
.status { padding: 10px 18px; color: var(--muted); font-size: 10px; }.error { color: #ce5367; }footer { display: flex; justify-content: space-between; gap: 8px; flex-wrap: wrap; border-top: 1px solid var(--line); color: var(--muted); padding: 10px 18px; font-size: 10px; }
@media (max-width: 650px) { .cards { grid-template-columns: repeat(2, minmax(0, 1fr)); }.card { padding: 10px; }.card strong { font-size: 21px; }.editor-label span { display: none; } }
</style>
