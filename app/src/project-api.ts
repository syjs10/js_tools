import { invoke, isTauri } from "@tauri-apps/api/core";
import type {
  DrawingProject,
  ProjectKind,
  ProjectSummary,
} from "./project-model";
let pendingDatabase: Promise<IDBDatabase> | undefined;
function database(): Promise<IDBDatabase> {
  return (pendingDatabase ??= new Promise((resolve, reject) => {
    const request = indexedDB.open("jstools-projects", 1);
    request.onupgradeneeded = () =>
      request.result.createObjectStore("projects", { keyPath: "id" });
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  }));
}
async function transaction<T>(
  mode: IDBTransactionMode,
  operation: (
    store: IDBObjectStore,
    resolve: (value: T) => void,
    reject: (reason: unknown) => void,
  ) => void,
): Promise<T> {
  const db = await database();
  return new Promise((resolve, reject) => {
    const tx = db.transaction("projects", mode);
    let value: T;
    tx.oncomplete = () => resolve(value);
    tx.onerror = () => reject(tx.error);
    tx.onabort = () => reject(tx.error ?? new Error("工程保存已中止。"));
    operation(
      tx.objectStore("projects"),
      (result) => (value = result),
      (reason) => {
        reject(reason);
        tx.abort();
      },
    );
  });
}
export async function listProjects(
  kind: ProjectKind,
): Promise<ProjectSummary[]> {
  if (isTauri()) return invoke("project_list", { kind });
  return transaction("readonly", (store, resolve, reject) => {
    const req = store.getAll();
    req.onsuccess = () =>
      resolve(
        req.result
          .filter((p) => p.kind === kind)
          .map(({ document: _, ...summary }) => summary),
      );
    req.onerror = () => reject(req.error);
  });
}
export async function getProject(id: string): Promise<DrawingProject> {
  if (isTauri()) return invoke("project_get", { id });
  return transaction("readonly", (store, resolve, reject) => {
    const req = store.get(id);
    req.onsuccess = () =>
      req.result ? resolve(req.result) : reject(new Error("工程已删除。"));
  });
}
export async function saveProject(
  project: DrawingProject,
): Promise<DrawingProject> {
  if (isTauri()) return invoke("project_save", { project });
  const saved = await transaction<DrawingProject>(
    "readwrite",
    (store, resolve, reject) => {
      const req = store.get(project.id);
      req.onsuccess = () => {
        const previous = req.result;
        if (
          previous
            ? previous.revision !== project.revision ||
              previous.kind !== project.kind
            : project.revision !== 0
        ) {
          reject(
            new Error("工程已在其他窗口修改或删除，请重新打开或另存为新工程。"),
          );
          return;
        }
        const next = {
          ...project,
          revision: project.revision + 1,
          updatedAt: Date.now(),
        };
        store.put(next);
        resolve(next);
      };
    },
  );
  window.dispatchEvent(new Event("jstools:projects-changed"));
  return saved;
}
export async function deleteProject(project: ProjectSummary): Promise<void> {
  if (isTauri())
    return invoke("project_delete", {
      id: project.id,
      revision: project.revision,
    });
  await transaction("readwrite", (store, resolve, reject) => {
    const req = store.get(project.id);
    req.onsuccess = () => {
      if (req.result?.revision !== project.revision) {
        reject(new Error("工程已发生变化，请刷新。"));
        return;
      }
      store.delete(project.id);
      resolve(undefined);
    };
  });
  window.dispatchEvent(new Event("jstools:projects-changed"));
}
export async function exportToolFile(
  name: string,
  data: Blob | string,
): Promise<boolean> {
  const text = typeof data === "string" ? data : await blobDataUrl(data);
  if (isTauri())
    return (
      (await invoke<string | null>("export_tool_file", {
        name,
        data: text,
      })) !== null
    );
  const blob =
    typeof data === "string"
      ? new Blob([data], {
          type: name.endsWith(".svg") ? "image/svg+xml" : "application/json",
        })
      : data;
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return true;
}
export function blobDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}
export async function importProjectFile(): Promise<string | null> {
  if (isTauri()) return invoke("import_project_file");
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".jstools,.excalidraw,.json,.smm";
    input.onchange = async () =>
      resolve(input.files?.[0] ? await input.files[0].text() : null);
    input.oncancel = () => resolve(null);
    input.click();
  });
}
