<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch, nextTick } from "vue";
import { createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import {
  Excalidraw,
  exportToBlob,
  exportToSvg,
  serializeAsJSON,
} from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import ProjectSidebar from "./ProjectSidebar.vue";
import { useProject } from "../use-project";
import { exportToolFile, importProjectFile } from "../project-api";
import { parseProjectFile, projectFilename } from "../project-model";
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
const host = ref<HTMLDivElement | null>(null);
const sidebar = ref(false);
let root: Root | undefined;
let api: ExcalidrawImperativeAPI | undefined;
let disposed = false;
let lastScene = "";
let initializing = false;
function documentData(elements: any, appState: any, files: any) {
  const json = serializeAsJSON(elements, appState, files, "local");
  return JSON.parse(json);
}
function capture() {
  if (api)
    library.changed(
      documentData(
        api.getSceneElementsIncludingDeleted(),
        api.getAppState(),
        api.getFiles(),
      ),
    );
}
function render() {
  if (!host.value) return;
  initializing = true;
  api = undefined;
  lastScene = JSON.stringify(project.value.document);
  root?.unmount();
  root = createRoot(host.value);
  const doc = project.value.document;
  root.render(
    createElement(Excalidraw, {
      langCode: "zh-CN",
      initialData: {
        ...doc,
        appState: {
          ...doc.appState,
          theme: "light",
          viewBackgroundColor: doc.appState?.viewBackgroundColor ?? "#ffffff",
        },
        scrollToContent: true,
      },
      excalidrawAPI: (value: ExcalidrawImperativeAPI) => {
        api = value;
      },
      onChange: (elements: any, state: any, files: any) => {
        if (disposed) return;
        const next = documentData(elements, state, files);
        const serialized = JSON.stringify(next);
        if (initializing) {
          initializing = false;
          project.value = { ...project.value, document: next };
          lastScene = serialized;
          return;
        }
        if (serialized !== lastScene) {
          lastScene = serialized;
          library.changed(next);
        }
      },
      handleKeyboardGlobally: false,
      autoFocus: true,
      UIOptions: {
        canvasActions: {
          saveToActiveFile: false,
          loadScene: false,
          export: false,
          saveAsImage: false,
          toggleTheme: false,
        },
      },
      renderTopRightUI: () => null,
    }),
  );
}
function focus() {
  host.value?.querySelector<HTMLElement>(".excalidraw")?.focus();
}
async function run() {
  capture();
  return library.flush();
}
async function beforeLeave() {
  capture();
  return library.flush();
}
async function create() {
  await library.create({
    type: "excalidraw",
    version: 2,
    source: "JSTools",
    elements: [],
    appState: { viewBackgroundColor: "#ffffff" },
    files: {},
  });
}
async function importFile() {
  try {
    const text = await importProjectFile();
    if (text !== null)
      await library.importValue(parseProjectFile(text, "whiteboard"));
  } catch (cause) {
    error.value = String(cause);
  }
}
async function exportProject() {
  try {
    capture();
    if (!(await library.flush())) return;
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
  if (!api) return;
  try {
    const options = {
      elements: api.getSceneElementsIncludingDeleted(),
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
  capture();
  return { project: structuredClone(project.value) };
}
function keys(event: KeyboardEvent) {
  if (event.isComposing) return;
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    event.stopPropagation();
    void run();
  }
  if (
    event.key === "Escape" &&
    (host.value?.querySelector(".dialog") || confirmDelete.value)
  ) {
    event.stopPropagation();
    if (confirmDelete.value) {
      event.preventDefault();
      confirmDelete.value = null;
    }
  }
}
onMounted(() => {
  (window as any).EXCALIDRAW_ASSET_PATH = new URL(
    "./excalidraw-assets/",
    document.baseURI,
  ).href;
  render();
});
watch(epoch, async () => {
  await nextTick();
  render();
});
watch(title, () => library.changed());
onUnmounted(() => {
  disposed = true;
  root?.unmount();
});
defineExpose({ focus, run, getState, beforeLeave });
</script>
<template>
  <section class="drawing-workspace" @keydown.capture="keys">
    <div class="drawing-toolbar">
      <button @click="sidebar = !sidebar" title="显示工程库">▤ 我的工程</button
      ><input v-model="title" aria-label="白板工程名称" maxlength="200" /><span
        class="save-indicator"
        >{{ saving ? "保存中…" : dirty ? "待保存" : project.revision ? "已保存" : "新工程" }}</span
      ><span class="spacer" /><button @click="create">新建</button
      ><button @click="run">保存</button
      ><button @click="library.duplicate">另存副本</button
      ><button @click="importFile">导入工程</button
      ><button @click="exportProject">导出工程</button
      ><button @click="image('png')">PNG 图片</button
      ><button @click="image('svg')">SVG</button>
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
      <div ref="host" class="excalidraw-host" aria-label="白板画布" />
    </div>
    <div v-if="confirmDelete" class="drawing-confirm" role="alertdialog">
      删除工程“{{ confirmDelete.title }}”？<button @click="library.remove">
        确认删除</button
      ><button @click="confirmDelete = null">取消</button>
    </div>
    <footer>
      <span :class="{ error: error }">{{
        error ||
        status ||
        "手绘白板 · 图形、箭头、自由画笔、文字、图片 · 自动保存到工程库"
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
  min-height: 200px;
  background: white;
}
.excalidraw-host :deep(.excalidraw) {
  --color-primary: #6258d6;
  --color-primary-darker: #5348c7;
}
.excalidraw-host :deep(.App-menu_top) {
  top: 10px;
}
</style>
