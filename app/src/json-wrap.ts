import { countColumn } from "@codemirror/state";
import { Decoration, ViewPlugin, type DecorationSet, type EditorView, type ViewUpdate } from "@codemirror/view";

export function jsonWrapIndent(text: string, tabSize: number): number {
  const whitespace = /^[ \t]*/.exec(text)![0];
  return whitespace.length === text.length ? 0 : countColumn(whitespace, tabSize);
}

function indentDecorations(view: EditorView): DecorationSet {
  const lines = new Map<number, number>();
  for (const { from, to } of view.visibleRanges) {
    let line = view.state.doc.lineAt(from);
    while (line.from <= to) {
      const indent = jsonWrapIndent(line.text, view.state.tabSize);
      if (indent) lines.set(line.from, indent);
      if (line.to === view.state.doc.length) break;
      line = view.state.doc.lineAt(line.to + 1);
    }
  }
  return Decoration.set([...lines].sort(([a], [b]) => a - b).map(([from, indent]) =>
    Decoration.line({ attributes: { style: "padding-left: calc(6px + " + indent + "ch); text-indent: -" + indent + "ch;" } }).range(from)));
}

// The first visual line retains its real whitespace; wrapped lines start at that same indentation.
export const jsonWrapAlignment = ViewPlugin.fromClass(class {
  decorations: DecorationSet;
  constructor(view: EditorView) { this.decorations = indentDecorations(view); }
  update(update: ViewUpdate) {
    if (update.docChanged || update.viewportChanged || update.startState.tabSize !== update.state.tabSize) {
      this.decorations = indentDecorations(update.view);
    }
  }
}, { decorations: value => value.decorations });
