import { computed, onMounted, onUnmounted, ref, shallowRef, watch } from "vue";
import { isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  deleteProject,
  getProject,
  listProjects,
  saveProject,
} from "./project-api.ts";
import {
  filterProjects,
  newProject,
  type DrawingProject,
  type ProjectKind,
  type ProjectSummary,
} from "./project-model.ts";
import {
  cloneDrawing,
  drawingFingerprint,
  forkDrawing,
} from "./drawing-state.ts";
export function useProject(
  kind: ProjectKind,
  initial?: Record<string, unknown>,
) {
  const value = initial?.project as DrawingProject | undefined;
  const project = shallowRef<DrawingProject>(
    value?.kind === kind &&
      typeof value.id === "string" &&
      value.document &&
      Number.isSafeInteger(value.revision)
      ? cloneDrawing(value)
      : newProject(kind),
  );
  const title = ref(project.value.title),
    items = ref<ProjectSummary[]>([]),
    query = ref(""),
    error = ref(""),
    status = ref(
      project.value.revision ? "已打开工程" : "新工程 · 编辑后自动保存",
    );
  const dirty = ref(false),
    saving = ref(false),
    confirmDelete = ref<ProjectSummary | null>(null),
    epoch = ref(0);
  const rows = computed(() => filterProjects(items.value, query.value));
  let baseline = drawingFingerprint(project.value),
    muted = false,
    disposed = false,
    pending: Promise<boolean> | undefined,
    timer: ReturnType<typeof setTimeout> | undefined;
  let off: (() => void) | undefined, closeOff: (() => void) | undefined;
  async function refresh() {
    try {
      const list = await listProjects(kind);
      if (!disposed) items.value = list;
    } catch (cause) {
      if (!disposed) error.value = String(cause);
    }
  }
  function initializeDocument(document: Record<string, any>) {
    project.value = { ...project.value, document: cloneDrawing(document) };
    if (!dirty.value) baseline = drawingFingerprint(project.value, title.value);
  }
  function changed(document?: Record<string, any>) {
    if (disposed || muted) return;
    if (document)
      project.value = { ...project.value, document: cloneDrawing(document) };
    dirty.value = drawingFingerprint(project.value, title.value) !== baseline;
    if (timer) clearTimeout(timer);
    if (dirty.value) {
      status.value = "等待保存…";
      timer = setTimeout(() => void flush(), 800);
    }
  }
  async function flush(force = false): Promise<boolean> {
    if (force && !project.value.revision) dirty.value = true;
    if (timer) clearTimeout(timer);
    if (pending) {
      if (!(await pending)) return false;
      return dirty.value ? flush() : true;
    }
    if (!dirty.value) return true;
    const current = cloneDrawing({
      ...project.value,
      title: title.value.trim() || project.value.title,
    });
    const fingerprint = drawingFingerprint(current);
    saving.value = true;
    status.value = "正在保存…";
    pending = (async () => {
      try {
        const saved = await saveProject(current);
        if (disposed) return true;
        if (project.value.id !== current.id) return true;
        project.value = {
          ...project.value,
          revision: saved.revision,
          updatedAt: saved.updatedAt,
          title: saved.title,
        };
        baseline = fingerprint;
        dirty.value =
          drawingFingerprint(project.value, title.value) !== baseline;
        error.value = "";
        status.value = dirty.value ? "等待保存…" : "已自动保存";
        void refresh();
        return true;
      } catch (cause) {
        if (!disposed) {
          error.value = String(cause instanceof Error ? cause.message : cause);
          status.value = "保存失败 · 可另存副本";
        }
        return false;
      } finally {
        saving.value = false;
        pending = undefined;
      }
    })();
    const success = await pending;
    if (success && dirty.value && !disposed) return flush();
    return success;
  }
  function replace(value: DrawingProject) {
    muted = true;
    if (timer) clearTimeout(timer);
    project.value = cloneDrawing(value);
    title.value = value.title;
    baseline = drawingFingerprint(project.value);
    dirty.value = false;
    error.value = "";
    epoch.value++;
    muted = false;
  }
  async function open(item: ProjectSummary) {
    if (!(await flush())) return;
    try {
      const value = await getProject(item.id);
      if (!disposed) {
        replace(value);
        status.value = "已打开工程";
      }
    } catch (cause) {
      error.value = String(cause);
    }
  }
  async function reload() {
    try {
      if (pending) await pending;
      const value = await getProject(project.value.id);
      if (!disposed) {
        replace(value);
        status.value = "已读取最新工程";
      }
    } catch (cause) {
      error.value = String(cause);
    }
  }
  async function create(document: Record<string, any> = {}) {
    if (!(await flush())) return;
    replace(newProject(kind, document));
    status.value = "新工程 · 编辑后自动保存";
  }
  async function importValue(value: DrawingProject) {
    if (!(await flush())) return;
    replace(value);
    baseline = "";
    changed();
    await flush();
  }
  async function duplicate() {
    if (timer) clearTimeout(timer);
    if (pending) await pending;
    const copy = forkDrawing({
      ...project.value,
      title: title.value + " 副本",
    });
    replace(copy);
    baseline = "";
    changed();
    await flush();
  }
  async function prepareDetach() {
    if (!(await flush()))
      throw new Error(error.value || "工程尚未保存，无法打开独立窗口。");
    return { project: forkDrawing({ ...project.value, title: title.value }) };
  }
  async function remove() {
    const item = confirmDelete.value;
    if (!item) return;
    try {
      if (pending && !(await pending)) return;
      await deleteProject(item);
      confirmDelete.value = null;
      if (project.value.id === item.id) {
        replace(newProject(kind));
        status.value = "新工程 · 编辑后自动保存";
      }
      await refresh();
    } catch (cause) {
      error.value = String(cause);
    }
  }
  watch(title, () => changed(), { flush: "sync" });
  function unload(event: BeforeUnloadEvent) {
    if (dirty.value || pending) {
      event.preventDefault();
      event.returnValue = "";
      void flush();
    }
  }
  onMounted(async () => {
    window.addEventListener("beforeunload", unload);
    window.addEventListener("jstools:projects-changed", refresh);
    if (isTauri()) {
      try {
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
      } catch (cause) {
        error.value = "工程同步监听失败：" + String(cause);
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
    initializeDocument,
    open,
    reload,
    create,
    importValue,
    duplicate,
    remove,
    prepareDetach,
  };
}
