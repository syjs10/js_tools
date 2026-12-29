<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { Compartment, EditorState } from "@codemirror/state";
import { EditorView, highlightActiveLine, highlightActiveLineGutter, keymap, lineNumbers, placeholder } from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, foldAll, foldGutter, foldKeymap, HighlightStyle, indentOnInput, indentUnit, syntaxHighlighting, unfoldAll } from "@codemirror/language";
import { yaml } from "@codemirror/lang-yaml";
import { yamlEditorLinter } from "../data-conversion";
import { jsonWrapAlignment } from "../json-wrap";
import { linter, lintGutter } from "@codemirror/lint";
import { searchKeymap } from "@codemirror/search";
import { tags } from "@lezer/highlight";

const props = withDefaults(defineProps<{ modelValue: string; wrap?: boolean; indent?: 2 | 4 }>(), { wrap: true, indent: 2 });
const emit = defineEmits<{ 'update:modelValue': [value: string]; format: [] }>();
const host = ref<HTMLDivElement | null>(null);
let editor: EditorView | undefined;
const wrapping = new Compartment();
const indentation = new Compartment();

const highlight = HighlightStyle.define([
  { tag: [tags.string, tags.special(tags.string)], color: "var(--json-string)" },
  { tag: [tags.propertyName, tags.definition(tags.propertyName)], color: "var(--json-key)" },
  { tag: tags.number, color: "var(--json-number)" },
  { tag: tags.bool, color: "var(--json-boolean)", fontWeight: "600" },
  { tag: tags.null, color: "var(--json-null)", fontWeight: "600" },
  { tag: tags.comment, color: "var(--muted)", fontStyle: "italic" },
  { tag: [tags.meta, tags.labelName], color: "var(--json-key)" },
  { tag: tags.punctuation, color: "var(--muted)" },
]);

const theme = EditorView.theme({
  "&": { height: "100%", color: "inherit", backgroundColor: "transparent", fontSize: "13px" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { overflow: "auto", fontFamily: 'ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace', lineHeight: "1.8" },
  ".cm-content": { padding: "12px 0", caretColor: "var(--accent)", minHeight: "100%" },
  ".cm-line": { padding: "0 12px 0 6px" },
  ".cm-gutters": { backgroundColor: "var(--field)", color: "var(--muted)", borderRight: "1px solid var(--line)" },
  ".cm-lineNumbers .cm-gutterElement": { padding: "0 6px 0 12px", minWidth: "36px" },
  ".cm-foldGutter .cm-gutterElement": { cursor: "pointer", padding: "0 4px" },
  ".cm-activeLine, .cm-activeLineGutter": { backgroundColor: "var(--json-active-line)" },
  ".cm-foldPlaceholder": { border: "1px solid var(--line)", borderRadius: "4px", backgroundColor: "var(--selected)", color: "var(--accent)", padding: "0 6px", cursor: "pointer" },
  ".cm-cursor": { borderLeftColor: "var(--accent)" },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": { backgroundColor: "var(--selected)" },
  ".cm-tooltip": { backgroundColor: "var(--surface)", color: "inherit", border: "1px solid var(--line)" },
  ".cm-panels": { backgroundColor: "var(--surface)", color: "inherit" },
  ".cm-search input, .cm-search button": { color: "inherit", backgroundColor: "var(--field)", border: "1px solid var(--line)", borderRadius: "4px" },
});

function replaceContent(value: string) {
  if (!editor || editor.state.doc.toString() === value) return;
  editor.dispatch({
    changes: { from: 0, to: editor.state.doc.length, insert: value },
    selection: { anchor: 0 },
    scrollIntoView: true,
  });
}

function focus() { editor?.focus(); }
function collapseAll() { if (editor) foldAll(editor); }
function expandAll() { if (editor) unfoldAll(editor); }
function selectAll() {
  if (!editor) return;
  editor.dispatch({ selection: { anchor: 0, head: editor.state.doc.length } });
  editor.focus();
}

watch(() => props.modelValue, replaceContent);
watch(() => props.wrap, wrap => { editor?.dispatch({ effects: wrapping.reconfigure(wrap ? [EditorView.lineWrapping, jsonWrapAlignment] : []) }); });

watch(() => props.indent, indent => { editor?.dispatch({ effects: indentation.reconfigure(indentUnit.of(" ".repeat(indent))) }); });

onMounted(() => {
  if (!host.value) return;
  editor = new EditorView({
    parent: host.value,
    state: EditorState.create({
      doc: props.modelValue,
      extensions: [
        wrapping.of(props.wrap ? [EditorView.lineWrapping, jsonWrapAlignment] : []),
        lineNumbers(), highlightActiveLineGutter(), highlightActiveLine(),
        history(), foldGutter(), bracketMatching(), indentOnInput(), indentation.of(indentUnit.of(" ".repeat(props.indent))),
        yaml(), syntaxHighlighting(highlight), linter(yamlEditorLinter, { delay: 400 }), lintGutter(),
        keymap.of([
          { key: "Mod-Enter", run: () => { emit("format"); return true; } },
          { key: "Ctrl-Enter", run: () => { emit("format"); return true; } },
          { key: "Cmd-Enter", run: () => { emit("format"); return true; } },
          indentWithTab, ...defaultKeymap, ...historyKeymap, ...foldKeymap, ...searchKeymap,
        ]),
        placeholder("粘贴或输入 YAML，在此处直接格式化…"),
        EditorView.contentAttributes.of({ "aria-label": "YAML 编辑器", spellcheck: "false" }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) emit('update:modelValue', update.state.doc.toString());
        }),
        theme,
      ],
    }),
  });
});
onUnmounted(() => { editor?.destroy(); editor = undefined; });

defineExpose({ focus, replaceContent, collapseAll, expandAll, selectAll });
</script>

<template>
  <div ref="host" class="yaml-code-editor" />
</template>

<style scoped>
.yaml-code-editor {
  height: 100%; min-height: 0; min-width: 0; overflow: hidden; user-select: text;
  --json-key: #7c3eb4; --json-string: #197953; --json-number: #b65c1b;
  --json-boolean: #245eb4; --json-null: #b14169; --json-active-line: rgba(99, 102, 241, 0.045);
}
@media (prefers-color-scheme: dark) {
  .yaml-code-editor {
    --json-key: #c5a0ff; --json-string: #8cd8ad; --json-number: #f3b37e;
    --json-boolean: #8bb9fc; --json-null: #f596b6; --json-active-line: rgba(167, 154, 255, 0.06);
  }
}
</style>
