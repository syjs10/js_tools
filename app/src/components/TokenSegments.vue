<script setup lang="ts">
import { onMounted, onUnmounted, watch, ref } from 'vue';
import { EditorState, StateEffect, StateField } from '@codemirror/state';
import { EditorView, Decoration, type DecorationSet } from '@codemirror/view';
import type { TokenCountResult } from '../token-counter';
import { paintTokenFragments } from '../token-paint';
const props = defineProps<{ text: string; result: TokenCountResult | null; pending: boolean }>();
const host = ref<HTMLDivElement | null>(null);
const progress = ref(0);
let view: EditorView | null = null;
let cancelPaint: (() => void) | undefined;
const addMarks = StateEffect.define<ReturnType<ReturnType<typeof Decoration.mark>['range']>[]>();
const marks = StateField.define<DecorationSet>({ create: () => Decoration.none, update: (value, transaction) => { for (const effect of transaction.effects) if (effect.is(addMarks)) value = value.update({ add: effect.value, sort: true }); return value; }, provide: field => EditorView.decorations.from(field) });
const colors = ['#a79ae8', '#77b7de', '#75bca4', '#d6b06a', '#df91ad', '#96a9df'];
function render() {
  cancelPaint?.(); progress.value = 0;
  if (!view) return;
  view.setState(EditorState.create({ doc: props.text, extensions: [marks, EditorState.lineSeparator.of('\n'), EditorState.readOnly.of(true), EditorView.editable.of(false), EditorView.lineWrapping, EditorView.theme({ '&': { height: '100%', fontSize: '12px' }, '.cm-scroller': { overflow: 'auto', fontFamily: 'ui-monospace, monospace', lineHeight: '2' }, '.cm-content': { padding: '12px', minHeight: '100%' }, '.cm-line': { padding: '0' }, '&.cm-focused': { outline: 'none' } })] }));
  const result = props.result;
  if (!result) return;
  cancelPaint = paintTokenFragments(result.fragments, batch => {
    const ranges = batch.filter(fragment => fragment.end > fragment.start).map(fragment => Decoration.mark({ attributes: { style: 'background: color-mix(in srgb, ' + colors[fragment.tokenStart % colors.length] + ' 26%, transparent); box-shadow: inset 0 -2px ' + colors[fragment.tokenStart % colors.length], title: 'Token ' + (fragment.tokenStart + 1) + '–' + fragment.tokenEnd + ' · ID ' + result.ids.slice(fragment.tokenStart, fragment.tokenEnd).join(', ') } }).range(fragment.start, fragment.end));
    view?.dispatch({ effects: addMarks.of(ranges) });
  }, done => { progress.value = done; });
}
onMounted(() => { view = new EditorView({ parent: host.value! }); render(); });
watch(() => [props.text, props.result], render, { flush: 'post' });
onUnmounted(() => { cancelPaint?.(); view?.destroy(); view = null; });
</script>
<template><div class="token-segments"><div ref="host" class="editor" aria-label="Token 彩色分段" /><div class="paint-status" aria-live="polite">{{ pending ? '正在统计…' : result ? progress < result.fragments.length ? '正在着色 ' + progress.toLocaleString() + ' / ' + result.fragments.length.toLocaleString() : '全部 ' + progress.toLocaleString() + ' 段已着色' : '等待输入' }}</div></div></template>
<style scoped>.token-segments { flex: 1; min-height: 0; display: flex; flex-direction: column; background: var(--field); }.editor { flex: 1; height: 0; min-height: 0; overflow: hidden; }.paint-status { padding: 5px 12px; border-top: 1px solid var(--line); font-size: 9px; color: var(--muted); }</style>
