import { computed, onMounted, onUnmounted, ref, shallowRef } from "vue";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  deleteProject,
  getProject,
  listProjects,
  saveProject,
} from "./project-api";
import {
  filterProjects,
  newProject,
  type DrawingProject,
  type ProjectKind,
  type ProjectSummary,
} from "./project-model";
export function useProject(
  kind: ProjectKind,
  initial?: Record<string, unknown>,
) {
  const savedInitial = initial?.project as DrawingProject | undefined;
  const project = shallowRef<DrawingProject>(
    savedInitial?.kind === kind &&
      typeof savedInitial.id === "string" &&
      savedInitial.document &&
      Number.isSafeInteger(savedInitial.revision)
      ? structuredClone(savedInitial)
      : newProject(kind),
  );
  const title = ref(project.value.title);
  const items = ref<ProjectSummary[]>([]);
  const query = ref("");
  const error = ref("");
  const status = ref(
    project.value.revision ? "已打开工程" : "新工程 · 编辑后自动保存",
  );
  const dirty = ref(false);
  const saving = ref(false);
  const confirmDelete = ref<ProjectSummary | null>(null);
  const epoch = ref(0);
  const rows = computed(() => filterProjects(items.value, query.value));
  let timer: ReturnType<typeof setTimeout> | undefined;
  let disposed = false;
  let change = 0;
  let pending: Promise<boolean> | undefined;
  let off: (() => void) | undefined;
  let closeOff: (() => void) | undefined;
  async function refresh() {
    try {
      const values = await listProjects(kind);
      if (!disposed) items.value = values;
    } catch (cause) {
      if (!disposed) error.value = String(cause);
    }
  }
  async function flush(): Promise<boolean> {
    if (timer) clearTimeout(timer);
    if (pending) {
      if (!(await pending)) return false;
      if (dirty.value) return flush();
      return true;
    }
    if (!dirty.value) return true;
    const version = change;
    const current = {
      ...project.value,
      title: title.value.trim() || project.value.title,
    };
    saving.value = true;
    status.value = "正在保存…";
    pending = (async () => {
      try {
        const saved = await saveProject(current);
        if (disposed) return true;
        project.value = {
          ...project.value,
          revision: saved.revision,
          updatedAt: saved.updatedAt,
          title: saved.title,
        };
        dirty.value = version !== change;
        error.value = "";
        status.value = dirty.value ? "等待保存…" : "已自动保存";
        void refresh();
        return true;
      } catch (cause) {
        if (!disposed) {
          error.value = String(cause instanceof Error ? cause.message : cause);
          status.value = "保存失败 · 工程仍在当前窗口";
        }
        return false;
      } finally {
        saving.value = false;
        pending = undefined;
      }
    })();
    return pending;
  }
  function changed(document?: Record<string, any>) {
    if (document) project.value = { ...project.value, document };
    change++;
    dirty.value = true;
    status.value = "等待保存…";
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void flush(), 800);
  }
  async function open(item: ProjectSummary) {
    if (!(await flush())) return;
    try {
      const value = await getProject(item.id);
      if (disposed) return;
      project.value = value;
      title.value = value.title;
      dirty.value = false;
      status.value = "已打开工程";
      error.value = "";
      epoch.value++;
    } catch (cause) {
      error.value = String(cause);
    }
  }
  async function create(document: Record<string, any> = {}) {
    if (!(await flush())) return;
    project.value = newProject(kind, document);
    title.value = project.value.title;
    dirty.value = false;
    status.value = "新工程 · 编辑后自动保存";
    error.value = "";
    epoch.value++;
  }
  async function importValue(value: DrawingProject) {
    if (!(await flush())) return;
    project.value = value;
    title.value = value.title;
    epoch.value++;
    changed();
    await flush();
  }
  async function duplicate() {
    if (timer) clearTimeout(timer);
    if (pending) await pending;
    project.value = {
      ...newProject(kind, structuredClone(project.value.document)),
      title: title.value + " 副本",
    };
    title.value = project.value.title;
    error.value = "";
    changed();
    await flush();
  }
  async function remove() {
    const item = confirmDelete.value;
    if (!item) return;
    try {
      await deleteProject(item);
      confirmDelete.value = null;
      if (project.value.id === item.id) {
        if (timer) clearTimeout(timer);
        dirty.value = false;
        await create();
      }
      await refresh();
    } catch (cause) {
      error.value = String(cause);
    }
  }
  function unload(event: BeforeUnloadEvent) {
    if (dirty.value) {
      event.preventDefault();
      event.returnValue = "";
      void flush();
    }
  }
  onMounted(async () => {
    window.addEventListener("beforeunload", unload);
    window.addEventListener("jstools:projects-changed", refresh);
    if (isTauri()) {
      const stop = await listen("projects-changed", refresh);
      if (disposed) stop();
      else off = stop;
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const win = getCurrentWindow();
      if (win.label !== "main") {
        const close = await win.onCloseRequested(async (event) => {
          if (dirty.value || pending) {
            event.preventDefault();
            if (await flush()) await win.destroy();
          }
        });
        if (disposed) close();
        else closeOff = close;
      }
    }
    await refresh();
  });
  onUnmounted(() => {
    if (timer) clearTimeout(timer);
    if (dirty.value) void flush();
    disposed = true;
    off?.();
    closeOff?.();
    window.removeEventListener("beforeunload", unload);
    window.removeEventListener("jstools:projects-changed", refresh);
  });
  return {
    project,
    title,
    items,
    rows,
    query,
    error,
    status,
    dirty,
    saving,
    confirmDelete,
    epoch,
    refresh,
    flush,
    changed,
    open,
    create,
    importValue,
    duplicate,
    remove,
  };
}
