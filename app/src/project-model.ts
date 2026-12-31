export type ProjectKind = "mindmap" | "whiteboard";
export interface DrawingProject {
  id: string;
  kind: ProjectKind;
  title: string;
  document: Record<string, any>;
  revision: number;
  updatedAt: number;
}
export type ProjectSummary = Omit<DrawingProject, "document">;
export function newProject(
  kind: ProjectKind,
  document: Record<string, any> = {},
): DrawingProject {
  return {
    id: crypto.randomUUID(),
    kind,
    title: kind === "mindmap" ? "未命名脑图" : "未命名白板",
    document,
    revision: 0,
    updatedAt: Date.now(),
  };
}
export function parseProjectFile(
  text: string,
  kind: ProjectKind,
): DrawingProject {
  const value = JSON.parse(text);
  if (!value || typeof value !== "object" || Array.isArray(value))
    throw new Error("工程文档格式无效。");
  const document = value.type === "jstools-project" ? value.document : value;
  if (
    value.type === "jstools-project" &&
    (value.kind !== kind || value.version !== 1)
  )
    throw new Error("请选择对应工具的工程文档。");
  if (kind === "mindmap" && !document.root?.data && !document.data)
    throw new Error("脑图工程缺少主题节点。");
  if (
    kind === "whiteboard" &&
    (!Array.isArray(document.elements) ||
      (document.type && document.type !== "excalidraw"))
  )
    throw new Error("白板工程格式无效。");
  const project = newProject(
    kind,
    kind === "mindmap" && document.data ? { root: document } : document,
  );
  if (typeof value.title === "string" && value.title.trim())
    project.title = value.title.slice(0, 200);
  return project;
}
export function serializeProject(project: DrawingProject): string {
  return JSON.stringify(
    {
      type: "jstools-project",
      version: 1,
      kind: project.kind,
      title: project.title,
      document: project.document,
    },
    null,
    2,
  );
}
export function filterProjects(
  projects: ProjectSummary[],
  query: string,
): ProjectSummary[] {
  const terms = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return projects
    .filter((project) =>
      terms.every((term) => project.title.toLowerCase().includes(term)),
    )
    .sort((a, b) => b.updatedAt - a.updatedAt);
}
export function projectFilename(title: string): string {
  return (
    title
      .replace(/[\\/:*?"<>|\x00-\x1f]/g, "_")
      .trim()
      .slice(0, 100) || "工程"
  );
}
