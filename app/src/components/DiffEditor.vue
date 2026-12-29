<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { Compartment } from "@codemirror/state";
import { EditorView, highlightActiveLine, keymap, lineNumbers, placeholder } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { searchKeymap } from "@codemirror/search";
import { MergeView } from "@codemirror/merge";
import { diffStats, type DiffStats } from "../diff-stats";

const props = defineProps<{ left: string; right: string; collapse: boolean; wrap: boolean }>();
const emit = defineEmits<{
  'update:left': [value: string];
  'update:right': [value: string];
  stats: [value: DiffStats];
  navigate: [index: number];
}>();
const host = ref<HTMLDivElement | null>(null);
let merge: MergeView | undefined;
let currentIndex = -1;
const wrapping = new Compartment();

const theme = EditorView.theme({
  "&": { color: "inherit", backgroundColor: "transparent", fontSize: "12px", minHeight: "100%" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: 'ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace', lineHeight: "1.9" },
  ".cm-content": { padding: "12px 0", caretColor: "var(--accent)", minHeight: "220px" },
  ".cm-line": { padding: "0 12px 0 6px" },
  ".cm-gutters": { backgroundColor: "var(--field)", color: "var(--muted)", borderRight: "1px solid var(--line)" },
  ".cm-lineNumbers .cm-gutterElement": { minWidth: "32px", padding: "0 7px 0 10px", fontSize: "11px" },
  ".cm-cursor": { borderLeftColor: "var(--accent)" },
  ".cm-activeLine": { backgroundColor: "var(--diff-active)" },
  ".cm-panels, .cm-tooltip": { backgroundColor: "var(--surface)", color: "inherit", borderColor: "var(--line)" },
  ".cm-search input, .cm-search button": { color: "inherit", backgroundColor: "var(--field)", border: "1px solid var(--line)", borderRadius: "4px" },
});

function publishStats() {
  if (!merge) return;
  emit("stats", diffStats(merge.chunks, merge.a.state.doc, merge.b.state.doc));
}

function extensions(side: "left" | "right") {
  return [
    lineNumbers(), history(), highlightActiveLine(),
    keymap.of([indentWithTab, ...defaultKeymap, ...historyKeymap, ...searchKeymap]),
    placeholder(side === "left" ? "粘贴原始文本…" : "粘贴修改后的文本…"),
    EditorView.contentAttributes.of({ "aria-label": side === "left" ? "原始文本" : "修改后文本", spellcheck: "false" }),
    EditorView.updateListener.of((update) => {
      if (update.docChanged) {
        if (side === "left") emit("update:left", update.state.doc.toString());
        else emit("update:right", update.state.doc.toString());
        currentIndex = -1;
        emit("navigate", currentIndex);
        publishStats();
      }
    }),
    wrapping.of(props.wrap ? EditorView.lineWrapping : []), theme,
  ];
}

function createMerge() {
  if (!host.value) return;
  merge?.destroy();
  merge = new MergeView({
    parent: host.value,
    a: { doc: props.left, extensions: extensions("left") },
    b: { doc: props.right, extensions: extensions("right") },
    gutter: true, highlightChanges: true,
    collapseUnchanged: props.collapse ? { margin: 3, minSize: 6 } : undefined,
    diffConfig: { scanLimit: 2000, timeout: 100 },
  });
  currentIndex = -1;
  emit("navigate", currentIndex);
  publishStats();
}

function replace(view: EditorView | undefined, text: string) {
  if (!view || view.state.doc.toString() === text) return;
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
}
watch(() => props.left, (text) => replace(merge?.a, text));
watch(() => props.right, (text) => replace(merge?.b, text));
watch(() => props.collapse, (collapse) => merge?.reconfigure({ collapseUnchanged: collapse ? { margin: 3, minSize: 6 } : undefined }));
watch(() => props.wrap, (wrap) => {
  for (const view of merge ? [merge.a, merge.b] : []) {
    view.dispatch({ effects: wrapping.reconfigure(wrap ? EditorView.lineWrapping : []) });
  }
});

function focus() { merge?.a.focus(); }
function navigate(direction: number) {
  if (!merge?.chunks.length) return;
  currentIndex = currentIndex < 0 ? (direction > 0 ? 0 : merge.chunks.length - 1)
    : (currentIndex + direction + merge.chunks.length) % merge.chunks.length;
  const chunk = merge.chunks[currentIndex]!;
  for (const [view, from] of [[merge.a, chunk.fromA], [merge.b, chunk.fromB]] as const) {
    const position = Math.min(from, view.state.doc.length);
    view.dispatch({ selection: { anchor: position }, effects: EditorView.scrollIntoView(position, { y: "center" }) });
  }
  emit("navigate", currentIndex);
}
onMounted(createMerge);
onUnmounted(() => { merge?.destroy(); merge = undefined; });
defineExpose({ focus, navigate });
</script>

<template><div ref="host" class="diff-editor" /></template>

<style scoped>
.diff-editor { height: 100%; min-height: 0; overflow: hidden; user-select: text; }
.diff-editor :deep(.cm-mergeView) { height: 100%; overflow: auto; background: var(--field); }
.diff-editor :deep(.cm-mergeViewEditors) { min-height: 100%; }
.diff-editor :deep(.cm-mergeViewEditor) { min-width: 0; width: 50%; }
.diff-editor :deep(.cm-mergeViewEditor + .cm-mergeViewEditor) { border-left: 1px solid var(--line); }
.diff-editor :deep(.cm-merge-a .cm-changedLine) { background: var(--diff-delete-line); }
.diff-editor :deep(.cm-merge-b .cm-changedLine) { background: var(--diff-add-line); }
.diff-editor :deep(.cm-merge-a .cm-changedText) { background: var(--diff-delete-text); text-decoration: none; border-radius: 2px; }
.diff-editor :deep(.cm-merge-b .cm-changedText) { background: var(--diff-add-text); text-decoration: none; border-radius: 2px; }
.diff-editor :deep(.cm-merge-a .cm-changedLineGutter) { background: var(--diff-delete-line); border-left: 3px solid var(--diff-delete); }
.diff-editor :deep(.cm-merge-b .cm-changedLineGutter) { background: var(--diff-add-line); border-left: 3px solid var(--diff-add); }
.diff-editor :deep(.cm-collapsedLines) { background: var(--surface); color: var(--muted); border: 1px dashed var(--line); padding: 5px 12px; font-size: 11px; }
</style>
