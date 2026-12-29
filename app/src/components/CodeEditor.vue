<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { Compartment, EditorState } from "@codemirror/state";
import { EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, placeholder } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, foldAll, foldGutter, foldKeymap, HighlightStyle, indentOnInput, indentUnit, syntaxHighlighting, unfoldAll } from "@codemirror/language";
import { searchKeymap } from "@codemirror/search";
import { tags } from "@lezer/highlight";
import { codeLanguage, type CodeLanguage } from "../code-language";
import { jsonWrapAlignment } from "../json-wrap";

const props = withDefaults(defineProps<{ modelValue: string; language: CodeLanguage; readonly?: boolean; label?: string; wrap?: boolean }>(), { wrap: true, readonly: false, label: "代码编辑器" });
const emit = defineEmits<{ 'update:modelValue': [value: string]; format: [] }>();
const host = ref<HTMLDivElement | null>(null);
let editor: EditorView | undefined;
const language = new Compartment();
const wrapping = new Compartment();
const editable = new Compartment();
const attributes = new Compartment();
const highlight = HighlightStyle.define([
  { tag: [tags.string, tags.special(tags.string)], color: "var(--code-string)" },
  { tag: [tags.propertyName, tags.definition(tags.propertyName)], color: "var(--code-key)" },
  { tag: tags.number, color: "var(--code-number)" },
  { tag: [tags.bool, tags.keyword], color: "var(--code-keyword)", fontWeight: "600" },
  { tag: tags.null, color: "var(--code-null)", fontWeight: "600" },
  { tag: tags.comment, color: "var(--muted)", fontStyle: "italic" },
  { tag: [tags.meta, tags.labelName, tags.typeName, tags.className, tags.tagName], color: "var(--code-key)" },
  { tag: tags.variableName, color: "var(--code-variable)" },
  { tag: [tags.punctuation, tags.operator], color: "var(--muted)" },
]);
const theme = EditorView.theme({
  "&": { height: "100%", color: "inherit", backgroundColor: "transparent", fontSize: "13px" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { overflow: "auto", fontFamily: 'ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace', lineHeight: "1.8" },
  ".cm-content": { padding: "12px 0", caretColor: "var(--accent)", minHeight: "100%" },
  ".cm-line": { padding: "0 12px 0 6px" },
  ".cm-gutters": { backgroundColor: "var(--field)", color: "var(--muted)", borderRight: "1px solid var(--line)" },
  ".cm-lineNumbers .cm-gutterElement": { padding: "0 6px 0 12px", minWidth: "28px" },
  ".cm-foldGutter .cm-gutterElement": { cursor: "pointer", padding: "0 4px" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "var(--code-active-line)" },
  ".cm-foldPlaceholder": { border: "1px solid var(--line)", borderRadius: "4px", backgroundColor: "var(--selected)", color: "var(--accent)", padding: "0 6px", cursor: "pointer" },
  ".cm-cursor": { borderLeftColor: "var(--accent)" },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": { backgroundColor: "var(--selected)" },
  ".cm-tooltip, .cm-panels": { backgroundColor: "var(--surface)", color: "inherit", border: "1px solid var(--line)" },
  ".cm-search input, .cm-search button": { color: "inherit", backgroundColor: "var(--field)", border: "1px solid var(--line)", borderRadius: "4px" },
});
function replaceContent(value: string) {
  if (!editor || editor.state.doc.toString() === value) return;
  editor.dispatch({ changes: { from: 0, to: editor.state.doc.length, insert: value }, selection: { anchor: 0 }, scrollIntoView: true });
}
function focus() { editor?.focus(); }
function selectAll() { if (editor) { editor.dispatch({ selection: { anchor: 0, head: editor.state.doc.length } }); editor.focus(); } }
function collapseAll() { if (editor) foldAll(editor); }
function expandAll() { if (editor) unfoldAll(editor); }
const wrapExtensions = () => props.wrap ? [EditorView.lineWrapping, jsonWrapAlignment] : [];
const editableExtensions = () => [EditorState.readOnly.of(props.readonly), EditorView.editable.of(!props.readonly)];
const contentAttributes = () => EditorView.contentAttributes.of({ "aria-label": props.label, spellcheck: "false", tabindex: "0" });
watch(() => props.modelValue, replaceContent);
watch(() => props.language, value => { editor?.dispatch({ effects: language.reconfigure(codeLanguage(value)) }); });
watch(() => props.wrap, () => { editor?.dispatch({ effects: wrapping.reconfigure(wrapExtensions()) }); });
watch(() => props.readonly, () => { editor?.dispatch({ effects: editable.reconfigure(editableExtensions()) }); });
watch(() => props.label, () => { editor?.dispatch({ effects: attributes.reconfigure(contentAttributes()) }); });
onMounted(() => {
  if (!host.value) return;
  editor = new EditorView({ parent: host.value, state: EditorState.create({ doc: props.modelValue, extensions: [
    language.of(codeLanguage(props.language)), syntaxHighlighting(highlight),
    wrapping.of(wrapExtensions()), editable.of(editableExtensions()), attributes.of(contentAttributes()),
    lineNumbers(), highlightActiveLineGutter(), highlightActiveLine(), history(), foldGutter(), bracketMatching(), indentOnInput(), indentUnit.of("  "),
    keymap.of([
      { key: "Mod-Enter", run: () => { emit("format"); return true; } },
      { key: "Ctrl-Enter", run: () => { emit("format"); return true; } },
      indentWithTab, ...defaultKeymap, ...historyKeymap, ...foldKeymap, ...searchKeymap,
    ]),
    placeholder(props.readonly ? "转换结果显示在这里…" : "粘贴或输入代码字面量…"),
    EditorView.updateListener.of(update => { if (update.docChanged && !props.readonly) emit('update:modelValue', update.state.doc.toString()); }), theme,
  ] }) });
});
onUnmounted(() => { editor?.destroy(); editor = undefined; });
defineExpose({ focus, replaceContent, selectAll, collapseAll, expandAll });
</script>
<template><div ref="host" class="code-editor" /></template>
<style scoped>
.code-editor { height: 100%; min-height: 0; min-width: 0; overflow: hidden; user-select: text; --code-key: #7c3eb4; --code-string: #197953; --code-number: #b65c1b; --code-keyword: #245eb4; --code-null: #b14169; --code-variable: #415a77; --code-active-line: rgba(99, 102, 241, .045); }
@media (prefers-color-scheme: dark) { .code-editor { --code-key: #c5a0ff; --code-string: #8cd8ad; --code-number: #f3b37e; --code-keyword: #8bb9fc; --code-null: #f596b6; --code-variable: #c2d5ee; --code-active-line: rgba(167, 154, 255, .06); } }
</style>
