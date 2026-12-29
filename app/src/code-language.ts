import { json } from "@codemirror/lang-json";
import { yaml } from "@codemirror/lang-yaml";
import { xml } from "@codemirror/lang-xml";
import { python } from "@codemirror/lang-python";
import { go } from "@codemirror/lang-go";
import type { LanguageSupport } from "@codemirror/language";

export type CodeLanguage = "json" | "yaml" | "xml" | "python" | "go";
export function codeLanguage(language: CodeLanguage): LanguageSupport {
  switch (language) {
    case "json": return json();
    case "yaml": return yaml();
    case "xml": return xml();
    case "python": return python();
    case "go": return go();
  }
}
