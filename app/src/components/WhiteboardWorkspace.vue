<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch, nextTick } from "vue";
import { createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { isTauri } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  Excalidraw,
  MainMenu,
  TTDDialog,
  TTDDialogTrigger,
  exportToBlob,
  exportToSvg,
  serializeAsJSON,
  loadFromBlob,
} from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import type {
  ExcalidrawImperativeAPI,
  ExcalidrawProps,
} from "@excalidraw/excalidraw/types";
import ProjectSidebar from "./ProjectSidebar.vue";
import { useProject } from "../use-project";
import { exportToolFile, importProjectFile } from "../project-api";
import { parseProjectFile, projectFilename } from "../project-model";
import { cloneDrawing } from "../drawing-state";
const props = defineProps<{
  modelValue: string;
  initialState?: Record<string, unknown>;
  detached?: boolean;
}>();
defineEmits<{ "update:modelValue": [value: string] }>();
const library = useProject("whiteboard", props.initialState);
const {
  project,
  title,
  rows,
  query,
  error,
  status,
  dirty,
  saving,
  confirmDelete,
  epoch,
} = library;
const host = ref<HTMLDivElement | null>(null),
  sidebar = ref(false),
  ready = ref(false);
let root: Root | undefined,
  api: ExcalidrawImperativeAPI | undefined,
  observer: ResizeObserver | undefined;
let disposed = false,
  generation = 0,
  lastScene = "",
  libraryItems: any[] = [];
const blankScene = () => ({
  type: "excalidraw",
  version: 2,
  source: "JSTools",
  elements: [],
  files: {},
  appState: { viewBackgroundColor: "#ffffff" },
});
function documentData(elements: any, appState: any, files: any) {
  const document = JSON.parse(
    serializeAsJSON(elements, appState, files, "local"),
  );
  document.libraryItems = cloneDrawing(libraryItems);
  // Preserve editor preferences without serializing transient selections or collaborators.
  for (const key of [
    "theme",
    "gridModeEnabled",
    "objectsSnapModeEnabled",
    "zenModeEnabled",
    "viewModeEnabled",
    "gridSize",
  ])
    if (appState[key] !== undefined) document.appState[key] = appState[key];
  return document;
}
function capture() {
  if (!ready.value || !api) return;
  const next = documentData(
    api.getSceneElementsIncludingDeleted(),
    api.getAppState(),
    api.getFiles(),
  );
  const signature = JSON.stringify(next);
  if (signature !== lastScene) {
    lastScene = signature;
    library.changed(next);
  }
}
function render() {
  if (!host.value || disposed) return;
  const version = ++generation;
  ready.value = false;
  api = undefined;
  root?.unmount();
  const doc: Record<string, any> = cloneDrawing(
    project.value.document.elements ? project.value.document : blankScene(),
  );
  libraryItems = doc.libraryItems ?? [];
  let initialResolved = false;
  const initialData = loadFromBlob(
    new Blob([JSON.stringify(doc)], { type: "application/json" }),
    null,
    null,
  ).then((restored) => {
    initialResolved = true;
    return {
      ...restored,
      appState: { ...doc.appState, ...restored.appState },
      libraryItems,
      scrollToContent: true,
    };
  });
  initialData.catch((cause) => {
    if (version === generation && !disposed)
      error.value = "白板工程恢复失败：" + String(cause);
  });
  root = createRoot(host.value);
  const options: ExcalidrawProps = {
    langCode: "zh-CN",
    initialData,
    excalidrawAPI: (value) => {
      if (version === generation && !disposed) api = value;
    },
    onChange: (elements, state, files) => {
      if (
        disposed ||
        version !== generation ||
        !initialResolved ||
        state.isLoading
      )
        return;
      if (!ready.value) {
        const expected = (doc.elements ?? []).filter(
          (element: any) => !element.isDeleted,
        );
        // Ignore the pre-restoration empty scene, even when React invokes onChange early.
        if (
          expected.some(
            (element: any) =>
              !elements.some((current) => current.id === element.id),
          )
        )
          return;
        ready.value = true;
        const restored = documentData(elements, state, files);
        lastScene = JSON.stringify(restored);
        library.initializeDocument(restored);
        return;
      }
      const next = documentData(elements, state, files),
        signature = JSON.stringify(next);
      if (signature !== lastScene) {
        lastScene = signature;
        library.changed(next);
      }
    },
    onLibraryChange: (items) => {
      if (disposed || version !== generation) return;
      libraryItems = [...cloneDrawing(items)];
      if (ready.value) capture();
    },
    onLinkOpen: (element, event) => {
      if (!element.link || element.link.startsWith("#")) return;
      event.preventDefault();
      void openExternal(element.link);
    },

    handleKeyboardGlobally: false,
    autoFocus: true,
    UIOptions: {
      canvasActions: {
        export: {
          saveFileToDisk: !isTauri(),
          renderCustomUI: isTauri()
            ? () =>
                createElement(
                  "div",
                  { className: "native-export-actions" },
                  createElement(
                    "button",
                    { onClick: () => void image("png") },
                    "保存 PNG",
                  ),
                  createElement(
                    "button",
                    { onClick: () => void image("svg") },
                    "保存 SVG",
                  ),
                )
            : undefined,
        },
      },
    },
  };
  const menu = createElement(
    MainMenu,
    null,
    createElement(MainMenu.Item, {
      onSelect: () => void importFile(),
      children: "打开工程…",
    }),
    createElement(MainMenu.Item, {
      onSelect: () => void exportProject(),
      children: "保存到工程文件…",
    }),
    createElement(MainMenu.DefaultItems.Export),
    createElement(MainMenu.DefaultItems.SaveAsImage),
    createElement(MainMenu.DefaultItems.CommandPalette),
    createElement(MainMenu.DefaultItems.SearchMenu),
    createElement(MainMenu.DefaultItems.Help),
    createElement(MainMenu.DefaultItems.ClearCanvas),
    createElement(MainMenu.Separator),
    createElement(MainMenu.DefaultItems.ToggleTheme),
    createElement(MainMenu.DefaultItems.ChangeCanvasBackground),
    createElement(MainMenu.Item, {
      onSelect: () => {
        sidebar.value = !sidebar.value;
      },
      children: "我的工程",
    }),
    createElement(MainMenu.ItemLink, {
      href: "https://libraries.excalidraw.com/",
      children: "浏览素材库",
    }),
  );
  root.render(
    createElement(
      Excalidraw,
      options,
      menu,
      createElement(TTDDialog, { __fallback: true }),
      createElement(TTDDialogTrigger),
    ),
  );
}
async function openExternal(url: string) {
  try {
    if (isTauri()) await openUrl(url);
    else window.open(url, "_blank", "noopener,noreferrer");
  } catch (cause) {
    error.value = String(cause);
  }
}
function restoreFocus() {
  if (isTauri())
    void import("@tauri-apps/api/window").then(({ getCurrentWindow }) =>
      getCurrentWindow().show(),
    );
}
function focus() {
  if (ready.value)
    host.value?.querySelector<HTMLElement>(".excalidraw")?.focus();
}
async function run() {
  if (!ready.value) {
    error.value = "白板正在恢复工程，请稍后再保存。";
    return false;
  }
  capture();
  return library.flush(true);
}
async function beforeLeave() {
  if (!ready.value) return false;
  capture();
  return library.flush();
}
async function prepareDetach() {
  if (!(await beforeLeave())) throw new Error(error.value || "白板尚未完成初始化。");
  return library.prepareDetach();
}
async function create() {
  await library.create(blankScene());
}
async function importFile() {
  try {
    const text = await importProjectFile();
    if (text !== null)
      await library.importValue(parseProjectFile(text, "whiteboard"));
  } catch (cause) {
    error.value = String(cause);
  } finally {
    restoreFocus();
  }
}
async function exportProject() {
  try {
    if (!(await run())) return;
    if (
      await exportToolFile(
        projectFilename(title.value) + ".excalidraw",
        JSON.stringify(project.value.document, null, 2),
      )
    )
      status.value = "已导出 Excalidraw 工程文档";
  } catch (cause) {
    error.value = String(cause);
  }
}
async function image(format: "png" | "svg") {
  if (!ready.value || !api) return;
  try {
    const options = {
      elements: api.getSceneElements(),
      appState: { ...api.getAppState(), exportBackground: true },
      files: api.getFiles(),
    };
    const result =
      format === "png"
        ? await exportToBlob({ ...options, mimeType: "image/png" })
        : new Blob([(await exportToSvg(options)).outerHTML], {
            type: "image/svg+xml",
          });
    if (
      await exportToolFile(projectFilename(title.value) + "." + format, result)
    )
      status.value = "已导出 " + format.toUpperCase() + " 图片";
  } catch (cause) {
    error.value = String(cause);
  }
}
function getState() {
  return { project: cloneDrawing(project.value) };
}
function keys(event: KeyboardEvent) {
  if (event.isComposing) return;
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    event.stopPropagation();
    void run();
  }
}
function editorKeys(event: KeyboardEvent) {
  if (event.isComposing || event.key !== "Escape") return;
  const target = event.target as HTMLElement;
  const element = host.value?.querySelector(".excalidraw");
  if (
    element &&
    (element.querySelector(".Modal,.dropdown-menu") ||
      target.closest("[contenteditable=true],input,textarea") ||
      (api && Object.keys(api.getAppState().selectedElementIds).length))
  ) {
    event.stopPropagation();
  }
}
onMounted(() => {
  (window as any).EXCALIDRAW_ASSET_PATH = new URL(
    "./excalidraw-assets/",
    document.baseURI,
  ).href;
  render();
  observer = new ResizeObserver(() => api?.refresh());
  observer.observe(host.value!);
});
watch(
  epoch,
  () => {
    ready.value = false;
    generation++;
    void nextTick(render);
  },
  { flush: "sync" },
);
onUnmounted(() => {
  disposed = true;
  generation++;
  observer?.disconnect();
  root?.unmount();
  api = undefined;
});
defineExpose({ focus, run, getState, beforeLeave, prepareDetach });
</script>
<template>
  <section
    class="drawing-workspace whiteboard-workspace"
    @keydown.capture="keys"
  >
    <div class="drawing-toolbar">
      <button @click="sidebar = !sidebar">▤ 我的工程</button
      ><input v-model="title" aria-label="白板工程名称" maxlength="200" /><span
        class="save-indicator"
        >{{
          !ready
            ? "恢复中…"
            : saving
              ? "保存中…"
              : dirty
                ? "待保存"
                : project.revision
                  ? "已保存"
                  : "新工程"
        }}</span
      ><span class="spacer" /><button @click="create" :disabled="!ready">
        新建</button
      ><button @click="run" :disabled="!ready">保存</button
      ><button @click="library.duplicate" :disabled="!ready">另存副本</button
      ><button @click="importFile">导入工程</button
      ><button @click="exportProject" :disabled="!ready">导出工程</button
      ><button @click="image('png')" :disabled="!ready">PNG 图片</button
      ><button @click="image('svg')" :disabled="!ready">SVG</button>
    </div>
    <div class="drawing-body">
      <ProjectSidebar
        v-if="sidebar"
        :items="rows"
        :active="project.id"
        v-model:query="query"
        @open="library.open"
        @remove="confirmDelete = $event"
        @create="create"
        @refresh="library.refresh"
      />
      <div
        ref="host"
        class="excalidraw-host"
        aria-label="白板画布"
        @keydown="editorKeys"
      />
    </div>
    <div v-if="confirmDelete" class="drawing-confirm" role="alertdialog">
      删除工程“{{ confirmDelete.title }}”？<button @click="library.remove">
        确认删除</button
      ><button @click="confirmDelete = null">取消</button>
    </div>
    <footer>
      <button v-if="error && project.revision" @click="library.reload">
        读取最新工程</button
      ><span :class="{ error: !!error }">{{
        error ||
        status ||
        "Excalidraw · 图形、箭头、画笔、文字、图片、框架、素材库与 Mermaid"
      }}</span
      ><span
        >⌘ / Ctrl + S 保存 · {{ detached ? "Esc 关闭窗口" : "Esc 返回" }}</span
      >
    </footer>
  </section>
</template>
<style src="../drawing-workspace.css"></style>
<style scoped>
.excalidraw-host {
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: white;
  position: relative;
}
.excalidraw-host :deep(.excalidraw) {
  --color-primary: #6258d6;
  --color-primary-darker: #5348c7;
}
.excalidraw-host :deep(.App-menu_top) {
  top: 10px;
}
.excalidraw-host :deep(.native-export-actions) {
  display: flex;
  gap: 8px;
  margin-top: 8px;
}
.whiteboard-workspace :deep(.excalidraw .native-export-actions button) {
  border: 1px solid #d0cde1;
  padding: 7px 12px;
  border-radius: 7px;
  background: #ece9f8;
  cursor: pointer;
}
</style>
