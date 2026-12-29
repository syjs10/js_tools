import { jsonParseLinter } from "@codemirror/lang-json";
import type { LintSource } from "@codemirror/lint";

const parse = jsonParseLinter();
export const jsonEditorLinter: LintSource = view => view.state.doc.toString().trim() ? parse(view) : [];
