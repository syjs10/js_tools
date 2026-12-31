import type { DrawingProject } from "./project-model.ts";
/** JSON snapshots detach reactive proxies and keep only portable project data. */
export function cloneDrawing<T>(value: T): T {
  return JSON.parse(JSON.stringify(value));
}
export function mindmapDocument(
  document: Record<string, any>,
): Record<string, any> {
  const value = cloneDrawing(document);
  const visit = (node: any) => {
    if (!node) return;
    if (node.data) delete node.data.isActive;
    for (const child of node.children ?? []) visit(child);
  };
  visit(value.root);
  return value;
}
export function drawingFingerprint(
  project: DrawingProject,
  title = project.title,
): string {
  const document =
    project.kind === "mindmap"
      ? mindmapDocument(project.document)
      : project.document;
  const content =
    project.kind === "mindmap"
      ? { root: document.root, layout: document.layout, theme: document.theme }
      : {
          elements: document.elements ?? [],
          files: document.files ?? {},
          libraryItems: document.libraryItems ?? [],
          appState: document.appState ?? {},
        };
  return JSON.stringify({ title: title.trim() || project.title, content });
}
export function forkDrawing(project: DrawingProject): DrawingProject {
  return {
    ...cloneDrawing(project),
    id: crypto.randomUUID(),
    revision: 0,
    updatedAt: Date.now(),
  };
}
export function mindmapShortcut(
  event: Pick<
    KeyboardEvent,
    | "key"
    | "ctrlKey"
    | "metaKey"
    | "altKey"
    | "shiftKey"
    | "isComposing"
    | "repeat"
  >,
  canvas: boolean,
  _editing: boolean,
): "INSERT_NODE" | "INSERT_CHILD_NODE" | null {
  if (
    !canvas ||
    event.isComposing ||
    event.repeat ||
    event.ctrlKey ||
    event.metaKey ||
    event.altKey ||
    event.shiftKey
  )
    return null;
  if (event.key === "Tab") return "INSERT_CHILD_NODE";
  if (event.key === "Enter") return "INSERT_NODE";
  return null;
}
