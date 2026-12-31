<script setup lang="ts">
import { shallowRef, onMounted, onUnmounted, ref, watch, nextTick } from "vue";
import MindMap from "simple-mind-map";
import Export from "simple-mind-map/src/plugins/Export.js";
import Drag from "simple-mind-map/src/plugins/Drag.js";
import KeyboardNavigation from "simple-mind-map/src/plugins/KeyboardNavigation.js";
import RainbowLines from "simple-mind-map/src/plugins/RainbowLines.js";
import MindmapOutline from "./MindmapOutline.vue";
import ProjectSidebar from "./ProjectSidebar.vue";
import {
  cloneDrawing,
  mindmapDocument,
  mindmapShortcut,
} from "../drawing-state";
import { installMindnodeBranches } from "../mindnode-branches";
import { createMindmapMotion } from "../mindmap-motion";
import { useProject } from "../use-project";
import { exportToolFile, importProjectFile } from "../project-api";
import {
  parseProjectFile,
  projectFilename,
  serializeProject,
} from "../project-model";
const props = defineProps<{
  modelValue: string;
  initialState?: Record<string, unknown>;
  detached?: boolean;
}>();
defineEmits<{ "update:modelValue": [value: string] }>();
const library = useProject("mindmap", props.initialState);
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
const sidebar = ref(true);
const outline = ref(true);
const outlineRoot = shallowRef<any>(null);
const layout = ref("logicalStructure");
const theme = ref("default");
const nodeText = ref("");
const nodeCount = ref(1);
let map: any;
let observer: ResizeObserver | undefined;
const active = shallowRef<any[]>([]);
let booting = false;
let disposed = false;
let generation = 0;
let ready = false;
let motion: ReturnType<typeof createMindmapMotion> | undefined;
const branchColors = [
  "#ff9557",
  "#6bccfa",
  "#b755d0",
  "#72c98c",
  "#eb769b",
  "#f0bd55",
];
const mindNodeTheme = {
  backgroundColor: "#efeff4",
  lineStyle: "curve",
  lineWidth: 5,
  nodeUseLineStyle: true,
  rootLineKeepSameInCurve: false,
  rootLineStartPositionKeepSameInCurve: false,
  paddingX: 16,
  paddingY: 8,
  root: {
    fillColor: "#ffffff",
    borderColor: "transparent",
    borderWidth: 0,
    borderRadius: 11,
    color: "#51565f",
    fontFamily: "-apple-system, BlinkMacSystemFont, sans-serif",
    fontSize: 23,
    fontWeight: "bold",
    paddingX: 25,
    paddingY: 16,
  },
  second: {
    fillColor: "transparent",
    borderColor: "transparent",
    borderWidth: 0,
    borderRadius: 12,
    color: "#747781",
    fontFamily: "-apple-system, BlinkMacSystemFont, sans-serif",
    fontSize: 18,
    fontWeight: "normal",
    marginX: 90,
    marginY: 32,
  },
  node: {
    fillColor: "transparent",
    borderColor: "transparent",
    borderWidth: 0,
    color: "#747781",
    fontFamily: "-apple-system, BlinkMacSystemFont, sans-serif",
    fontSize: 16,
    marginX: 65,
    marginY: 18,
  },
};
const themeConfigs: Record<string, any> = {
  default: mindNodeTheme,
  dark: {
    ...mindNodeTheme,
    backgroundColor: "#222636",
    root: {
      ...mindNodeTheme.root,
      fillColor: "#32374c",
      borderColor: "#454d66",
      color: "#eff2f9",
    },
    second: { ...mindNodeTheme.second, color: "#dce2ef" },
    node: { ...mindNodeTheme.node, color: "#c1cadc" },
  },
  classic: { ...mindNodeTheme, lineStyle: "straight", lineWidth: 2 },
  minions: {
    ...mindNodeTheme,
    root: {
      ...mindNodeTheme.root,
      fillColor: "#fff2ce",
      borderColor: "#edc86d",
    },
  },
};
const defaultDocument = () => ({
  layout: "logicalStructure",
  root: { data: { text: "中心主题", expand: true }, children: [] },
  theme: { template: "default", config: mindNodeTheme },
});
function count(node: any): number {
  return node
    ? 1 +
        (node.children ?? []).reduce(
          (sum: number, child: any) => sum + count(child),
          0,
        )
    : 0;
}
function capture() {
  if (!map || booting || !ready) return;
  const data = mindmapDocument(map.getData(true));
  data.theme.template = theme.value;
  nodeCount.value = count(data.root);
  outlineRoot.value = cloneDrawing(data.root);
  library.changed(data);
}
let initialFit = true;
function build() {
  initialFit = true;
  if (!host.value) return;
  booting = true;
  ready = false;
  const version = ++generation;
  motion?.destroy();
  map?.destroy();
  const doc = project.value.document.root
    ? project.value.document
    : defaultDocument();
  active.value = [];
  nodeText.value = "";
  layout.value = doc.layout ?? "logicalStructure";
  theme.value = doc.theme?.template ?? "default";
  map = new MindMap({
    el: host.value,
    data: doc.root,
    layout: layout.value,
    theme: "default",
    themeConfig: themeConfigs[theme.value] ?? mindNodeTheme,
    rainbowLinesConfig: { open: true, colorsList: branchColors },
    newNodeText: "分支主题",
    newChildNodeText: "子主题",
    isShowExpandNum: true,
    enableShortcutOnlyWhenMouseInSvg: false,
    enableAutoEnterTextEditWhenKeydown: true,
    defaultInsertSecondLevelNodeText: "分支主题",
    defaultInsertBelowSecondLevelNodeText: "子主题",
    isEndNodeTextEditOnClickOuter: true,
    customCheckEnableShortcut: () => {
      const element = document.activeElement;
      return (
        element === document.body ||
        Boolean(element?.closest(".mindmap-canvas"))
      );
    },
    errorHandler: (_code: any, cause: any) => {
      error.value = String(cause?.message ?? cause ?? "脑图操作失败。");
    },
  });
  installMindnodeBranches(map);
  const current = map;
  motion = createMindmapMotion(host.value);
  map.keyCommand.removeShortcut("Enter|Tab");
  map.on("data_change", () => {
    if (version === generation && ready) capture();
  });
  map.on("node_active", (_node: any, list: any[]) => {
    if (version !== generation) return;
    active.value = list ?? [];
    nodeText.value = active.value[0]?.getData("text") ?? "";
  });
  nodeCount.value = count(doc.root);
  outlineRoot.value = cloneDrawing(doc.root);
  library.initializeDocument(doc);
  booting = false;
  map.on("node_tree_render_end", () => {
    if (disposed || version !== generation) return;
    if (!ready) {
      ready = true;
      const document = mindmapDocument(current.getData(true));
      document.theme.template = theme.value;
      library.initializeDocument(document);
      outlineRoot.value = cloneDrawing(document.root);
    }
    motion?.update(current);
    if (initialFit) {
      initialFit = false;
      current.view.fit();
    }
  });
  map.resize();
}
function command(name: string) {
  error.value = "";
  if (!ready) return;
  map?.renderer.textEdit.hideEditTextBox();
  if (!map.renderer.activeNodeList.length && map.renderer.root)
    map.execCommand("SET_NODE_ACTIVE", map.renderer.root);
  map?.execCommand(name);
  focus();
}
function editText() {
  if (!active.value.length) return;
  const target = active.value[0];
  const text = nodeText.value;
  map.renderer.textEdit.hideEditTextBox();
  map.execCommand("SET_NODE_TEXT", target, text);
  nodeText.value = text;
  capture();
}
function changeLayout() {
  map?.setLayout(layout.value, true);
  installMindnodeBranches(map);
  map?.render();
  capture();
}
function changeTheme() {
  map?.setTheme("default");
  map?.setThemeConfig(themeConfigs[theme.value]);
  capture();
}
function focus() {
  host.value?.focus();
}
async function run() {
  map?.renderer.textEdit.hideEditTextBox();
  capture();
  return library.flush(true);
}
async function beforeLeave() {
  map?.renderer.textEdit.hideEditTextBox();
  capture();
  return library.flush();
}
async function sample() {
  const doc = defaultDocument();
  (doc.root.children as any[]) = [
    {
      data: { text: "想法" },
      children: [
        { data: { text: "灵感收集" } },
        { data: { text: "问题与机会" } },
      ],
    },
    {
      data: { text: "计划" },
      children: [
        { data: { text: "拆分任务" } },
        { data: { text: "设定里程碑" } },
      ],
    },
    {
      data: { text: "行动" },
      children: [{ data: { text: "今日重点" } }, { data: { text: "下一步" } }],
    },
    {
      data: { text: "复盘" },
      children: [
        { data: { text: "记录成果" } },
        { data: { text: "持续改进" } },
      ],
    },
  ];
  doc.root.data.text = "我的创作计划";
  await library.create(doc);
  library.changed();
}
async function create() {
  await library.create(defaultDocument());
}
async function importFile() {
  try {
    const text = await importProjectFile();
    if (text !== null)
      await library.importValue(parseProjectFile(text, "mindmap"));
  } catch (cause) {
    error.value = String(cause);
  }
}
async function exportProject() {
  try {
    capture();
    if (!(await library.flush())) return;
    const saved = await exportToolFile(
      projectFilename(title.value) + ".jstools",
      serializeProject(project.value),
    );
    if (saved) status.value = "工程文档已导出";
  } catch (cause) {
    error.value = String(cause);
  }
}
async function image(format: "png" | "svg") {
  try {
    motion?.finish();
    const result = await map.export(
      format,
      false,
      projectFilename(title.value),
    );
    if (!result) throw new Error("图片导出失败。");
    const blob = await (await fetch(result)).blob();
    if (await exportToolFile(projectFilename(title.value) + "." + format, blob))
      status.value = "已导出 " + format.toUpperCase() + " 图片";
  } catch (cause) {
    error.value = String(cause);
  }
}
function getState() {
  return { project: cloneDrawing(project.value) };
}
function findNode(id: string) {
  const walk = (node: any): any => {
    if (node?.uid === id) return node;
    for (const child of node?.children ?? []) {
      const found = walk(child);
      if (found) return found;
    }
    return null;
  };
  return walk(map?.renderer.root);
}
function outlineSelect(id: string) {
  const node = findNode(id);
  if (!node) return;
  map.execCommand("SET_NODE_ACTIVE", node);
  map.execCommand("GO_TARGET_NODE", node.uid);
  focus();
}
function outlineTask(id: string, done: boolean) {
  const node = findNode(id);
  if (!node) return;
  map.execCommand("SET_NODE_DATA", node, { jstoolsDone: done });
  capture();
}
async function prepareDetach() {
  if (!ready || !(await beforeLeave())) throw new Error(error.value || "脑图保存未完成。");
  return library.prepareDetach();
}
function nodeKeys(event: KeyboardEvent) {
  if (!map || !ready || event.isComposing) return;
  const editor = map.renderer.textEdit;
  const target = event.target as HTMLElement;
  const editing = Boolean(
    editor.showTextEdit && target?.closest("[contenteditable=true]"),
  );
  const canvas =
    Boolean(target?.closest(".mindmap-canvas")) ||
    editing ||
    (target === document.body && map.renderer.activeNodeList.length > 0);
  if (event.key === "Escape" && editing) {
    event.preventDefault();
    event.stopImmediatePropagation();
    editor.hideEditTextBox();
    capture();
    focus();
    return;
  }

  const commandName = mindmapShortcut(event, canvas, editing);
  if (!commandName) return;
  event.preventDefault();
  event.stopImmediatePropagation();
  editor.hideEditTextBox();
  if (!map.renderer.activeNodeList.length && map.renderer.root)
    map.execCommand("SET_NODE_ACTIVE", map.renderer.root);
  const targetNode = map.renderer.activeNodeList[0];
  map.execCommand(
    commandName === "INSERT_NODE" && targetNode?.isRoot
      ? "INSERT_CHILD_NODE"
      : commandName,
  );
}
function keys(event: KeyboardEvent) {
  if (event.isComposing) return;
  if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s") {
    event.preventDefault();
    event.stopPropagation();
    void run();
  }
  if (event.key === "Escape" && confirmDelete.value) {
    event.preventDefault();
    event.stopPropagation();
    confirmDelete.value = null;
  }
}
onMounted(() => {
  MindMap.usePlugin(Export)
    .usePlugin(Drag)
    .usePlugin(KeyboardNavigation)
    .usePlugin(RainbowLines);
  window.addEventListener("keydown", nodeKeys, true);
  build();
  observer = new ResizeObserver(() => {
    if (!disposed) map?.resize();
  });
  observer.observe(host.value!);
});
watch(
  epoch,
  async () => {
    generation++;
    ready = false;
    await nextTick();
    build();
  },
  { flush: "sync" },
);
watch([sidebar, outline], () => nextTick(() => map?.resize()));
onUnmounted(() => {
  disposed = true;
  generation++;
  ready = false;
  window.removeEventListener("keydown", nodeKeys, true);
  motion?.destroy();
  observer?.disconnect();
  map?.destroy();
});
defineExpose({ focus, run, getState, beforeLeave, prepareDetach });
</script>
<template>
  <section class="drawing-workspace" @keydown="keys">
    <div class="drawing-toolbar">
      <button @click="sidebar = !sidebar" title="显示侧栏">▤</button
      ><button
        @click="
          outline = true;
          sidebar = true;
        "
      >
        大纲</button
      ><button
        @click="
          outline = false;
          sidebar = true;
        "
      >
        工程库</button
      ><input v-model="title" aria-label="脑图工程名称" maxlength="200" /><span
        class="save-indicator"
        >{{
          saving
            ? "保存中…"
            : dirty
              ? "待保存"
              : project.revision
                ? "已保存"
                : "新工程"
        }}</span
      ><span class="spacer" /><button @click="sample">示例脑图</button
      ><button @click="run">保存</button
      ><button @click="library.duplicate">另存副本</button
      ><button @click="importFile">导入工程</button
      ><button @click="exportProject">导出工程</button
      ><button @click="image('png')">PNG 图片</button
      ><button @click="image('svg')">SVG</button>
    </div>
    <div class="drawing-body">
      <MindmapOutline
        v-if="sidebar && outline"
        :root="outlineRoot"
        :selected="active[0]?.uid"
        :colors="branchColors"
        @select="outlineSelect"
        @task="outlineTask"
      /><ProjectSidebar
        v-if="sidebar && !outline"
        :items="rows"
        :active="project.id"
        v-model:query="query"
        @open="library.open"
        @remove="confirmDelete = $event"
        @create="create"
        @refresh="library.refresh"
      />
      <div class="mindmap-main">
        <div class="node-toolbar">
          <button @click="command('INSERT_CHILD_NODE')">
            ＋ 子主题 <kbd>Tab</kbd></button
          ><button @click="command('INSERT_NODE')">
            ＋ 同级 <kbd>Enter</kbd></button
          ><button @click="command('REMOVE_NODE')">删除主题</button
          ><button @click="command('BACK')">↶</button
          ><button @click="command('FORWARD')">↷</button
          ><button @click="map?.view.fit()">适应画布</button
          ><label
            >布局<select v-model="layout" @change="changeLayout">
              <option value="logicalStructure">逻辑结构</option>
              <option value="mindMap">思维导图</option>
              <option value="organizationStructure">组织结构</option>
              <option value="catalogOrganization">目录结构</option>
              <option value="timeline">时间线</option>
              <option value="fishbone">鱼骨图</option>
            </select></label
          ><label
            >主题<select v-model="theme" @change="changeTheme">
              <option value="default">MindNode · 彩色</option>
              <option value="dark">深色</option>
              <option value="classic">经典</option>
              <option value="minions">活力黄</option>
            </select></label
          >
        </div>
        <div
          ref="host"
          class="mindmap-canvas"
          tabindex="0"
          aria-label="脑图画布"
        />
        <div class="node-editor">
          <label>选中主题</label
          ><input
            v-model="nodeText"
            :disabled="!active.length"
            aria-label="主题文本"
            placeholder="点击节点，或双击直接编辑"
            @keydown.enter.stop="editText"
          /><button :disabled="!nodeText" @click="editText">更新</button
          ><small>{{ nodeCount }} 个主题</small>
        </div>
      </div>
    </div>
    <div v-if="confirmDelete" class="drawing-confirm" role="alertdialog">
      删除工程“{{ confirmDelete.title }}”？<button @click="library.remove">
        确认删除</button
      ><button @click="confirmDelete = null">取消</button>
    </div>
    <footer>
      <button v-if="error && project.revision" @click="library.reload">
        读取最新工程</button
      ><span :class="{ error: error }">{{
        error ||
        status ||
        "双击编辑 · Tab 子主题 · Enter 同级 · 拖动节点调整结构"
      }}</span
      ><span
        >⌘ / Ctrl + S 保存 · {{ detached ? "Esc 关闭窗口" : "Esc 返回" }}</span
      >
    </footer>
  </section>
</template>
<style src="../drawing-workspace.css"></style>
<style scoped>
.mindmap-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}
.node-toolbar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
  padding: 8px;
  border-bottom: 1px solid var(--line);
}
.node-toolbar button,
.node-toolbar label {
  font-size: 10px;
}
.node-toolbar label {
  display: flex;
  align-items: center;
  gap: 4px;
  color: var(--muted);
}
.node-toolbar select {
  max-width: 95px;
}
.node-toolbar kbd {
  color: var(--muted);
  font-size: 8px;
}
.mindmap-canvas {
  flex: 1;
  min-height: 180px;
  min-width: 0;
  background: #efeff4;
  touch-action: none;
  outline: none;
  overflow: hidden;
}
.node-editor {
  display: flex;
  align-items: center;
  gap: 7px;
  border-top: 1px solid var(--line);
  padding: 7px 10px;
  font-size: 10px;
}
.node-editor input {
  flex: 1;
  min-width: 0;
}
.node-editor small {
  color: var(--muted);
}
.mindmap-canvas :deep(.smm-line-container path) {
  stroke-linecap: round;
  stroke-linejoin: round;
}
.mindmap-canvas :deep(.smm-node.active .smm-node-shape) {
  filter: drop-shadow(0 2px 3px #7663c71a);
}
</style>
