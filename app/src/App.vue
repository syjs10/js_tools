<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { appSettings, loadSettings, openSettings } from "./settings-api";
import { getRecentClipboardInput } from "./clipboard-api";
import { openLauncherSource, searchLauncherSources } from "./launcher-api";
import { applicationSearchQuery, launcherItemDomId, launcherItemLabel, mergeLauncherItems, type LauncherItem, type LauncherSourceItem } from "./launcher-model";
import { shortcutLabel } from "./settings-model";
import { listen } from "@tauri-apps/api/event";
import { convertInput, pasteSearchInput, searchInputDisplay, searchLauncherTools, searchTools, type Tool } from "./tools";
import { detachedWindowTool, isDetachShortcut, isWindowTool } from "./tool-document";
import { openToolWindow, takeToolWindowDocument } from "./tool-window";
import { tools } from './tools';
import { enabledTools, parseToolUsage, recentTools, recordToolUsage } from './tool-catalog';
import ToolIcon from './components/ToolIcon.vue';

const SettingsPanel = defineAsyncComponent(() => import("./components/SettingsPanel.vue"));
const settingsWindow = new URLSearchParams(window.location.search).get("settings") === "1";
const JsonWorkspace = defineAsyncComponent(() => import("./components/JsonWorkspace.vue"));
const DiffWorkspace = defineAsyncComponent(() => import("./components/DiffWorkspace.vue"));
const ClipboardWorkspace = defineAsyncComponent(() => import("./components/ClipboardWorkspace.vue"));
const TranslationWorkspace = defineAsyncComponent(() => import("./components/TranslationWorkspace.vue"));
const ChromeWorkspace = defineAsyncComponent(() => import("./components/ChromeWorkspace.vue"));
const TimestampWorkspace = defineAsyncComponent(() => import("./components/TimestampWorkspace.vue"));
const DataConvertWorkspace = defineAsyncComponent(() => import('./components/DataConvertWorkspace.vue'));
const WordCountWorkspace = defineAsyncComponent(() => import('./components/WordCountWorkspace.vue'));
const TokenWorkspace = defineAsyncComponent(() => import('./components/TokenWorkspace.vue'));
const RegexWorkspace = defineAsyncComponent(() => import('./components/RegexWorkspace.vue'));
const UuidWorkspace = defineAsyncComponent(() => import('./components/UuidWorkspace.vue'));
const HashWorkspace = defineAsyncComponent(() => import('./components/HashWorkspace.vue'));
const BaseConvertWorkspace = defineAsyncComponent(() => import('./components/BaseConvertWorkspace.vue'));
const YamlWorkspace = defineAsyncComponent(() => import('./components/YamlWorkspace.vue'));
const MarkdownWorkspace = defineAsyncComponent(() => import('./components/MarkdownWorkspace.vue'));
const MemeWorkspace = defineAsyncComponent(() => import('./components/MemeWorkspace.vue'));
const TodoWorkspace = defineAsyncComponent(() => import('./components/TodoWorkspace.vue'));
const LanWorkspace = defineAsyncComponent(() => import('./components/LanWorkspace.vue'));
const MindmapWorkspace = defineAsyncComponent(() => import('./components/MindmapWorkspace.vue'));
const WhiteboardWorkspace = defineAsyncComponent(() => import('./components/WhiteboardWorkspace.vue'));
const QrWorkspace = defineAsyncComponent(() => import('./components/QrWorkspace.vue'));
const FileSearchWorkspace = defineAsyncComponent(() => import('./components/FileSearchWorkspace.vue'));
const pluginComponents = { 'file-search': FileSearchWorkspace, lan: LanWorkspace, mindmap: MindmapWorkspace, whiteboard: WhiteboardWorkspace, qrcode: QrWorkspace, meme: MemeWorkspace, todo: TodoWorkspace, 'data-convert': DataConvertWorkspace, 'word-count': WordCountWorkspace, 'token-count': TokenWorkspace, regex: RegexWorkspace, uuid: UuidWorkspace, hash: HashWorkspace, 'base-convert': BaseConvertWorkspace, yaml: YamlWorkspace, markdown: MarkdownWorkspace };
const pluginComponent = computed(() => { const id = detachedTool ?? activeTool.value?.id; return id ? pluginComponents[id as keyof typeof pluginComponents] : undefined; });
const pluginWorkspaceRef = ref<{ focus(): void; run(): void; getState(): Record<string,unknown>; beforeLeave?(): Promise<boolean>; prepareDetach?(): Promise<Record<string,unknown>> } | null>(null);
const workspaceState = ref<Record<string,unknown>>({});
const detachedName = computed(() => tools.find(tool => tool.id === detachedTool)?.name ?? '工具');
const usageKey = 'jstools:tool-usage';
const usage = ref(parseToolUsage(localStorage.getItem(usageKey)));
const expandRecent = ref(false);

const keyword = ref("");
const pastedContent = ref<string | null>(null);
const autoFormatJson = ref(false);
const inputRef = ref<HTMLInputElement | null>(null);
const editorRef = ref<HTMLTextAreaElement | null>(null);
const outputRef = ref<HTMLTextAreaElement | null>(null);
const jsonWorkspaceRef = ref<InstanceType<typeof JsonWorkspace> | null>(null);
const diffWorkspaceRef = ref<InstanceType<typeof DiffWorkspace> | null>(null);
const clipboardWorkspaceRef = ref<InstanceType<typeof ClipboardWorkspace> | null>(null);
const translationWorkspaceRef = ref<InstanceType<typeof TranslationWorkspace> | null>(null);
const chromeWorkspaceRef = ref<InstanceType<typeof ChromeWorkspace> | null>(null);
const timestampWorkspaceRef = ref<InstanceType<typeof TimestampWorkspace> | null>(null);
const detachedTool = detachedWindowTool(window.location.search);
const detached = detachedTool !== null;
const detachedLoading = ref(detached);
const detachedError = ref("");
const expanded = ref(false);
const selectedIndex = ref(0);
const activeTool = ref<Tool | null>(null);
const openedDirectly = ref(false);
const operationId = ref("");
const source = ref("");
const diffLeft = ref("");
const diffRight = ref("");
const openingWindow = ref(false);
const output = ref("");
const hasResult = ref(false);
const error = ref("");
const copyStatus = ref("");
const windowError = ref("");
const sourceItems = ref<LauncherSourceItem[]>([]);
const searchWarnings = ref<string[]>([]);
const searchLoading = ref(false);
const openingSource = ref(false);
const failedSourceIcons = ref(new Set<string>());
let sourceVersion = 0;
let sourceTimer: ReturnType<typeof setTimeout> | undefined;
let selectionMoved = false;
const native = isTauri();
let unlistenFocus: (() => void) | undefined;
let unlistenSettings: (() => void) | undefined;
let unlistenLauncher: (() => void) | undefined;
let unlistenClipboard: (() => void) | undefined;
let unlistenHeight: (() => void) | undefined;
let unlistenShown: (() => void) | undefined;
let importVersion = 0;
let searchEditVersion = 0;
let autoImported = false;
const launcherHeight = ref(60);
let disposed = false;
let copyVersion = 0;
function refreshSettings() { void loadSettings().catch(cause => { windowError.value = String(cause); }); }
function onSettingsStorage(event: StorageEvent) { if (event.key === "jstools:settings") refreshSettings(); else if (event.key === usageKey) usage.value = parseToolUsage(event.newValue); }
watch(() => appSettings.value.disabledTools, disabled => { if (activeTool.value && disabled.includes(activeTool.value.id)) void backToSearch(); selectedIndex.value = 0; });
function onLauncherDrag(event: MouseEvent) {
  if (!native || event.button !== 0 || !(event.target instanceof HTMLElement)) return;
  if (event.target.closest('button, input, textarea, select, a') || !event.target.closest('[data-tauri-drag-region]')) return;
  event.preventDefault(); event.stopPropagation();
  // Disable activation corrections before the native drag starts, so they never fight the mouse.
  void invoke('launcher_drag_started').then(() => getCurrentWindow().startDragging()).catch(cause => { windowError.value = String(cause); });
}

const searchContent = computed(() => pastedContent.value ?? keyword.value);
const catalog = computed(() => enabledTools(tools, appSettings.value.disabledTools));
const recent = computed(() => recentTools(catalog.value, usage.value));
const visibleRecent = computed(() => expandRecent.value ? recent.value : recent.value.slice(0, 8));
const showHome = computed(() => !searchContent.value.trim());
const launcherSearch = computed(() => {
  const result = searchLauncherTools(searchContent.value, pastedContent.value !== null);
  const available = enabledTools(result.tools, appSettings.value.disabledTools);
  return { ...result, tools: available, suggestion: available.some(tool => tool.id === result.suggestion?.toolId) ? result.suggestion : null };
});
const matches = computed(() => showHome.value
  ? [...visibleRecent.value.map(tool => ({ id: 'recent:' + tool.id, kind: 'tool' as const, title: tool.name, subtitle: tool.description, score: 500, tool })), ...catalog.value.map(tool => ({ id: 'tool:' + tool.id, kind: 'tool' as const, title: tool.name, subtitle: tool.description, score: 500, tool }))]
  : mergeLauncherItems(launcherSearch.value.tools, sourceItems.value, keyword.value, launcherSearch.value.suggestion?.toolId));
function homeToolIndex(tool: Tool, recent = false) { return matches.value.findIndex(item => item.id === (recent ? 'recent:' : 'tool:') + tool.id); }
function itemDomId(item: LauncherItem) { return item.id.startsWith('recent:') ? 'recent-' + launcherItemDomId(item) : launcherItemDomId(item); }
function moveHomeSelection(key: string): boolean {
  const current = matches.value[selectedIndex.value];
  const origin = current && document.getElementById(itemDomId(current))?.getBoundingClientRect();
  if (!origin) return false;
  const vertical = key === 'ArrowDown' || key === 'ArrowUp';
  const forward = key === 'ArrowDown' || key === 'ArrowRight';
  const x = origin.x + origin.width / 2, y = origin.y + origin.height / 2;
  const candidates = matches.value.flatMap((item, index) => {
    if (index === selectedIndex.value) return [];
    const rect = document.getElementById(itemDomId(item))?.getBoundingClientRect(); if (!rect) return [];
    const dx = rect.x + rect.width / 2 - x, dy = rect.y + rect.height / 2 - y;
    const along = vertical ? dy : dx, across = vertical ? dx : dy;
    if ((forward ? along : -along) <= 1 || !vertical && Math.abs(across) > origin.height / 2) return [];
    return [{ index, score: Math.abs(along) + Math.abs(across) * 4 }];
  }).sort((a,b) => a.score - b.score);
  if (candidates[0]) selectedIndex.value = candidates[0].index;
  return true;
}
const externalQuery = computed(() => !activeTool.value && !settingsWindow && !detached ? applicationSearchQuery(keyword.value) : "");
const operation = computed(() => activeTool.value?.operations.find((item) => item.id === operationId.value));
const windowHeight = computed(() => activeTool.value ? 640 : expanded.value && showHome.value ? Math.min(640, 60 + 38 + (visibleRecent.value.length ? Math.ceil(visibleRecent.value.length / 8) * 98 : 48) + 38 + Math.ceil(catalog.value.length / 8) * 98 + 48) : expanded.value
  ? Math.min(640, 60 + 32 + Math.max(matches.value.length * 64, 96) + 36)
  : 60);
const outputLength = computed(() => Array.from(output.value).length);

watch(keyword, value => {
  if (pastedContent.value !== null && searchInputDisplay(pastedContent.value) !== value) pastedContent.value = null;
  selectedIndex.value = 0;
  selectionMoved = false;
});
watch(externalQuery, query => {
  const version = ++sourceVersion;
  if (sourceTimer) clearTimeout(sourceTimer);
  sourceItems.value = []; searchWarnings.value = []; searchLoading.value = Boolean(native && query);
  if (!native || !query) return;
  sourceTimer = setTimeout(async () => {
    try {
      const response = await searchLauncherSources(query);
      if (disposed || version !== sourceVersion) return;
      const selected = selectionMoved ? matches.value[selectedIndex.value]?.id : null;
      sourceItems.value = response.items; searchWarnings.value = response.warnings;
      selectedIndex.value = selected ? Math.max(0, matches.value.findIndex(item => item.id === selected)) : 0;
    } catch (cause) { if (!disposed && version === sourceVersion) searchWarnings.value = [String(cause)]; }
    finally { if (!disposed && version === sourceVersion) searchLoading.value = false; }
  }, 180);
}, { immediate: true });
watch(selectedIndex, async () => {
  if (activeTool.value) return;
  await nextTick();
  const item = matches.value[selectedIndex.value];
  if (item) document.getElementById(itemDomId(item))?.scrollIntoView({ block: 'nearest' });
});
watch(pastedContent, () => { selectedIndex.value = 0; });
window.addEventListener("blur", cancelRecentImport);
function cancelRecentImport() { importVersion += 1; }

function onSearchPaste(event: ClipboardEvent) {
  const input = inputRef.value;
  const text = event.clipboardData?.getData("text/plain");
  if (!input || !text) return;
  searchEditVersion += 1; autoImported = false;
  event.preventDefault();
  const start = input.selectionStart ?? keyword.value.length;
  const end = input.selectionEnd ?? start;
  const content = pasteSearchInput(searchContent.value, text, start, end);
  keyword.value = searchInputDisplay(content);
  pastedContent.value = content;
  expanded.value = true;
  selectedIndex.value = 0;
  void nextTick(() => { const caret = start + searchInputDisplay(text).length; input.setSelectionRange(caret, caret); });
}
function onSearchEdit() { searchEditVersion += 1; autoImported = false; }
async function importRecentClipboard() {
  const version = ++importVersion;
  const edited = searchEditVersion;
  try {
    const text = await getRecentClipboardInput();
    if (disposed || version !== importVersion || edited !== searchEditVersion) return;
    if (text !== null) {
      keyword.value = searchInputDisplay(text);
      pastedContent.value = text;
      autoImported = true;
      selectedIndex.value = 0;
      await backToSearch();
      inputRef.value?.select();
    } else if (autoImported) {
      keyword.value = ""; pastedContent.value = null; autoImported = false;
    }
  } catch (cause) { if (!disposed && version === importVersion) windowError.value = String(cause); }
}
watch([source, operationId], resetResult, { flush: "sync" });
watch(windowHeight, async (height) => {
  if (!native || detached) return;
  try {
    await invoke("set_launcher_height", { height });
    windowError.value = "";
  } catch {
    windowError.value = "窗口尺寸调整失败，请重启应用后重试。";
  }
});

function resetResult() {
  output.value = "";
  hasResult.value = false;
  error.value = "";
  copyStatus.value = "";
  copyVersion += 1;
}

async function focusCurrentInput() {
  await nextTick();
  if (detachedTool === "clipboard" || activeTool.value?.id === "clipboard") clipboardWorkspaceRef.value?.focus();
  else if (detachedTool === "diff" || activeTool.value?.id === "diff") diffWorkspaceRef.value?.focus();
  else if (detachedTool === "json" || activeTool.value?.id === "json") jsonWorkspaceRef.value?.focus();
  else if (detachedTool === 'translate' || activeTool.value?.id === "translate") translationWorkspaceRef.value?.focus();
  else if (detachedTool === 'chrome' || activeTool.value?.id === "chrome") chromeWorkspaceRef.value?.focus();
  else if (detachedTool === 'timestamp' || activeTool.value?.id === "timestamp") timestampWorkspaceRef.value?.focus();
  else if (pluginComponent.value) pluginWorkspaceRef.value?.focus();
  else if (activeTool.value) editorRef.value?.focus();
  else inputRef.value?.focus();
}

async function openTool(tool: Tool, direct = false) {
  if (appSettings.value.disabledTools.includes(tool.id)) { windowError.value = '该工具已关闭，请在设置 → 工具管理中开启。'; return; }
  usage.value = recordToolUsage(usage.value, tool.id);
  try { localStorage.setItem(usageKey, JSON.stringify(usage.value)); } catch { /* Tool opening remains available when storage is full. */ }
  importVersion += 1;
  const content = !direct && !activeTool.value && launcherSearch.value.content ? searchContent.value : "";
  const suggestion = content ? launcherSearch.value.suggestion : null;
  openedDirectly.value = direct;
  activeTool.value = tool;
  workspaceState.value = {};
  operationId.value = suggestion?.toolId === tool.id ? suggestion.operationId : String(appSettings.value.plugins[tool.id]?.operation ?? tool.operations[0]?.id ?? "");
  source.value = content;
  autoFormatJson.value = tool.id === "json" && Boolean(content.trim());
  diffLeft.value = tool.id === "diff" ? content : "";
  diffRight.value = "";
  resetResult();
  await focusCurrentInput();
}

async function backToSearch() {
  if (pluginWorkspaceRef.value?.beforeLeave && !await pluginWorkspaceRef.value.beforeLeave()) return;
  openedDirectly.value = false;
  activeTool.value = null;
  source.value = "";
  resetResult();
  expanded.value = true;
  await focusCurrentInput();
}
function selectLauncherItem(index: number) { selectedIndex.value = index; selectionMoved = true; }
async function openResult(item: LauncherItem) {
  if (item.kind === "tool") { await openTool(item.tool); return; }
  if (openingSource.value) return;
  importVersion += 1; openingSource.value = true; windowError.value = "";
  try { await openLauncherSource(item.id); }
  catch (cause) { windowError.value = cause instanceof Error ? cause.message : String(cause); }
  finally { openingSource.value = false; }
}

function runTool() {
  if (pluginComponent.value) { pluginWorkspaceRef.value?.run(); return; }
  if (["diff", "clipboard", "chrome"].includes(activeTool.value?.id ?? "")) return;
  if (activeTool.value?.id === "json") {
    void jsonWorkspaceRef.value?.run();
    return;
  }
  if (activeTool.value?.id === "translate") { void translationWorkspaceRef.value?.run(); return; }
  if (activeTool.value?.id === "timestamp") { timestampWorkspaceRef.value?.run(); return; }
  if (!operation.value) return;
  resetResult();
  try {
    output.value = convertInput(operation.value, source.value);
    hasResult.value = true;
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : "处理失败，请检查输入内容。";
  }
}

async function loadExample() {
  if (!operation.value) return;
  source.value = operation.value.example;
  runTool();
  await focusCurrentInput();
}

async function clearSource() {
  source.value = "";
  resetResult();
  await focusCurrentInput();
}

async function copyResult() {
  if (!hasResult.value) return;
  const version = ++copyVersion;
  copyStatus.value = "";
  try {
    if (!navigator.clipboard?.writeText) throw new Error("Clipboard unavailable");
    await navigator.clipboard.writeText(output.value);
    if (version === copyVersion) copyStatus.value = "已复制";
  } catch {
    if (version !== copyVersion) return;
    outputRef.value?.focus();
    outputRef.value?.select();
    let copied = false;
    try { copied = document.execCommand("copy"); } catch { /* 保留结果选区供手动复制。 */ }
    copyStatus.value = copied ? "已复制" : "已选中结果，请按 Ctrl/Cmd+C 复制";
  }
}

async function hideLauncher() {
  importVersion += 1;
  if (native) {
    try { await invoke("hide_launcher"); }
    catch { windowError.value = "隐藏窗口失败，请使用唤醒快捷键重试。"; }
  } else {
    activeTool.value = null;
    expanded.value = false;
    inputRef.value?.blur();
  }
}

function onWindowShortcut(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  if (
    !event.isComposing &&
    event.key === "Escape" &&
    openedDirectly.value &&
    activeTool.value?.id === "clipboard"
  ) {
    event.preventDefault();
    event.stopPropagation();
    void hideLauncher();
    return;
  }
  if (!isDetachShortcut(event, appSettings.value.detachShortcut)) return;
  const tool = detachedTool ?? activeTool.value?.id;
  if (!isWindowTool(tool)) return;
  event.preventDefault();
  event.stopPropagation();
  if (openingWindow.value || detachedLoading.value) return;
  openingWindow.value = true;
  windowError.value = "";
  void (async () => {
    const state = pluginWorkspaceRef.value?.prepareDetach
      ? await pluginWorkspaceRef.value.prepareDetach()
      : (pluginWorkspaceRef.value?.getState?.() ??
        (tool === "timestamp"
          ? timestampWorkspaceRef.value?.getState?.()
          : tool === "translate"
            ? translationWorkspaceRef.value?.getState?.()
            : tool === "chrome"
              ? chromeWorkspaceRef.value?.getState?.()
              : undefined) ?? { operationId: operationId.value });
    const document =
      tool === "clipboard"
        ? ({ tool } as const)
        : tool === "diff"
          ? ({ tool, left: diffLeft.value, right: diffRight.value } as const)
          : { tool, text: source.value, state };
    await openToolWindow(document);
  })()
    .catch((cause) => {
      windowError.value =
        cause instanceof Error ? cause.message : "独立窗口打开失败，请重试。";
    })
    .finally(() => {
      openingWindow.value = false;
    });
}

function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === "Escape" && detached) {
    if (
      document.querySelector(".excalidraw .Modal, .excalidraw .dropdown-menu")
    )
      return;
    event.preventDefault();
    event.stopPropagation();
    void (async () => {
      if (
        pluginWorkspaceRef.value?.beforeLeave &&
        !(await pluginWorkspaceRef.value.beforeLeave())
      )
        return;
      if (native)
        await getCurrentWindow()
          .close()
          .catch((cause) => {
            detachedError.value = String(cause);
          });
      else window.close();
    })();
    return;
  }
  if (event.key === "Escape") {
    event.preventDefault();
    if (activeTool.value) void backToSearch();
    else void hideLauncher();
    return;
  }
  if (activeTool.value) {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      runTool();
    }
    return;
  }
  if (event.target !== inputRef.value) return;
  if (event.key === "ArrowDown" || event.key === "ArrowUp" || showHome.value && ['ArrowLeft','ArrowRight'].includes(event.key)) {
    event.preventDefault();
    expanded.value = true;
    const count = matches.value.length;
    selectionMoved = true;
    if (showHome.value && moveHomeSelection(event.key)) return;
    const columns = window.innerWidth > 720 ? 8 : window.innerWidth > 520 ? 6 : 4;
    const step = showHome.value && ['ArrowDown','ArrowUp'].includes(event.key) ? columns : 1;
    if (count) selectedIndex.value = (selectedIndex.value + (event.key === "ArrowDown" || event.key === 'ArrowRight' ? step : -step) + count) % count;
  } else if (event.key === "Enter") {
    event.preventDefault();
    const item = matches.value[selectedIndex.value];
    if (item && !event.repeat) void openResult(item);
  }
}

onMounted(async () => {
  window.addEventListener("storage", onSettingsStorage);
  window.addEventListener("jstools-settings-changed", refreshSettings);
  await loadSettings().catch(cause => { windowError.value = String(cause); });
  if (settingsWindow) return;
  if (native) {
    const heightListener = await listen<number>("launcher-height-changed", ({ payload }) => { launcherHeight.value = payload; });
    if (disposed) heightListener(); else unlistenHeight = heightListener;
    const off = await listen("settings-changed", refreshSettings);
    if (disposed) off(); else unlistenSettings = off;
  }
  if (detached) {
    try {
      const document = await takeToolWindowDocument();
      if (document.tool !== detachedTool) throw new Error("窗口类型与内容不匹配。");
      if (document.tool === "diff") { diffLeft.value = document.left; diffRight.value = document.right; }
      else if (document.tool !== 'clipboard') { source.value = document.text; workspaceState.value = document.state ?? {}; operationId.value = String(workspaceState.value.operationId ?? tools.find(tool => tool.id === detachedTool)?.operations[0]?.id ?? ''); }
      activeTool.value = tools.find(tool => tool.id === detachedTool) ?? null;
    }
    catch (cause) { detachedError.value = cause instanceof Error ? cause.message : "读取初始内容失败。"; }
    detachedLoading.value = false;
    await focusCurrentInput();
    return;
  }
  await focusCurrentInput();
  if (!native) { void importRecentClipboard(); return; }
  try {
    const shown = await listen("launcher-shown", () => { void importRecentClipboard(); });
    if (disposed) shown(); else unlistenShown = shown;
    unlistenLauncher = await listen("open-launcher", () => { void backToSearch(); });
    const off = await listen("open-clipboard", () => {
      importVersion += 1;
      const tool = searchTools("clipboard")[0];
      if (tool) void openTool(tool, true);
    });
    if (disposed) off(); else unlistenClipboard = off;
    const unlisten = await getCurrentWindow().onFocusChanged(({ payload }) => {
      if (payload) void focusCurrentInput();
    });
    if (disposed) unlisten();
    else unlistenFocus = unlisten;
    await invoke("launcher_ready");
  } catch {
    windowError.value = "窗口焦点监听失败，可点击输入区域继续使用。";
  }
});
onUnmounted(() => { disposed = true; importVersion += 1; sourceVersion += 1; if (sourceTimer) clearTimeout(sourceTimer); unlistenShown?.(); unlistenHeight?.(); unlistenFocus?.(); unlistenClipboard?.(); unlistenSettings?.(); unlistenLauncher?.(); window.removeEventListener("blur", cancelRecentImport); window.removeEventListener("storage", onSettingsStorage); window.removeEventListener("jstools-settings-changed", refreshSettings); });
</script>

<template>
  <SettingsPanel v-if="settingsWindow" />
  <main v-else-if="detached" class="standalone" @keydown.capture="onWindowShortcut" @keydown="onKeydown">
    <header class="standalone-header"><div class="logo">JS</div><h1>{{ detachedName }}</h1><span class="header-hint">{{ shortcutLabel(appSettings.detachShortcut) }} 再开一个窗口</span></header>
    <p v-if="detachedError" class="detached-error" role="alert">{{ detachedError }}</p>
    <p v-if="detachedLoading" class="loading" role="status">正在载入内容…</p>
    <ClipboardWorkspace v-else-if="detachedTool === 'clipboard'" ref="clipboardWorkspaceRef" detached @vue:mounted="focusCurrentInput" />
    <DiffWorkspace v-else-if="detachedTool === 'diff'" ref="diffWorkspaceRef" v-model:left="diffLeft" v-model:right="diffRight" detached @vue:mounted="focusCurrentInput" />
    <JsonWorkspace v-else-if="detachedTool === 'json'" ref="jsonWorkspaceRef" v-model="source" detached @vue:mounted="focusCurrentInput" />
    <TranslationWorkspace v-else-if="detachedTool === 'translate'" ref="translationWorkspaceRef" v-model="source" :initial-state="workspaceState" detached @vue:mounted="focusCurrentInput" />
    <ChromeWorkspace v-else-if="detachedTool === 'chrome'" ref="chromeWorkspaceRef" v-model="source" :initial-state="workspaceState" detached @vue:mounted="focusCurrentInput" />
    <TimestampWorkspace v-else-if="detachedTool === 'timestamp'" ref="timestampWorkspaceRef" v-model="source" :initial-state="workspaceState" detached @vue:mounted="focusCurrentInput" />
    <component :is="pluginComponent" v-else-if="pluginComponent && !detachedError" ref="pluginWorkspaceRef" v-model="source" :initial-state="workspaceState" detached @vue:mounted="focusCurrentInput" />
    <section v-else-if="activeTool && !detachedError" class="workspace" :aria-label="activeTool.name">
      <div class="toolbar">
        <label class="operation-label" for="operation">操作</label>
        <select id="operation" v-model="operationId">
          <option v-for="item in activeTool.operations" :key="item.id" :value="item.id">{{ item.label }}</option>
        </select>
        <span class="toolbar-spacer" />
        <button class="text-button" type="button" @click="loadExample">填入示例</button>
        <button class="text-button" type="button" :disabled="!source && !hasResult && !error" @click="clearSource">清空</button>
      </div>
      <p v-if="activeTool.id === 'timestamp'" class="tool-note">日期未指定时区时按本地时区转换；使用 Z 表示 UTC，或附加 +08:00 等偏移。</p>
      <p v-else class="tool-note">{{ activeTool.description }}。内容仅在当前设备处理。</p>
      <div class="editors">
        <div class="editor-pane">
          <label class="pane-heading" for="source"><span>输入</span><span>{{ Array.from(source).length }} 字符</span></label>
          <textarea id="source" ref="editorRef" v-model="source" :placeholder="operation?.placeholder" spellcheck="false" />
        </div>
        <div class="editor-pane" :class="{ 'has-error': error }">
          <label class="pane-heading" for="output"><span>结果</span><span>{{ outputLength }} 字符</span></label>
          <textarea id="output" ref="outputRef" :value="output" readonly placeholder="处理后的结果会显示在这里" spellcheck="false" />
        </div>
      </div>
      <div class="result-status" aria-live="polite">
        <span v-if="error" class="error" role="alert">{{ error }}</span>
        <span v-else-if="copyStatus">{{ copyStatus }}</span>
        <span v-else-if="hasResult" class="success">处理完成</span>
      </div>
      <div class="actions">
        <span class="shortcut-hint">Ctrl / ⌘ + Enter 处理</span>
        <button class="secondary-button" type="button" :disabled="!hasResult" @click="copyResult">复制结果</button>
        <button class="primary-button" type="button" @click="runTool">{{ operation?.label ?? '处理' }}</button>
      </div>
      <footer class="footer workspace-footer"><span>Esc 关闭窗口</span><span>JSTools</span></footer>
    </section>
    <div v-if="windowError" class="window-error" role="alert">{{ windowError }}</div>
  </main>
  <main v-else class="launcher" :style="{ height: (native ? launcherHeight : windowHeight) + 'px' }" @keydown.capture="onWindowShortcut" @keydown="onKeydown">
    <header class="search-bar" data-tauri-drag-region @mousedown.capture="onLauncherDrag">
      <div class="logo" data-tauri-drag-region>JS</div>
      <template v-if="activeTool">
        <button class="back-button" type="button" aria-label="返回工具搜索" :title="openedDirectly ? '返回工具搜索' : '返回搜索（Esc）'" @click="backToSearch">←</button>
        <h1 data-tauri-drag-region>{{ activeTool.name }}</h1><span class="detach-label">{{ shortcutLabel(appSettings.detachShortcut) }} 独立窗口</span>
        <button class="settings-button" type="button" aria-label="打开设置" title="设置" @click="openSettings().catch(cause => windowError = String(cause))">⚙</button>
      </template>
      <template v-else>
        <input
          ref="inputRef" v-model="keyword" class="search" type="text"
          placeholder="搜索应用、工具，或粘贴内容…"
          aria-label="搜索工具" role="combobox" aria-autocomplete="list"
          :aria-expanded="expanded" aria-controls="tool-list"
          :aria-activedescendant="expanded && matches[selectedIndex] ? itemDomId(matches[selectedIndex]!) : undefined"
          autocomplete="off" spellcheck="false" @focus="expanded = true" @paste="onSearchPaste" @input="onSearchEdit"
        />
        <button class="settings-button" type="button" aria-label="打开设置" title="设置" @click="openSettings().catch(cause => windowError = String(cause))">⚙</button><kbd class="header-hint">esc</kbd>
      </template>
    </header>

    <template v-if="!activeTool && expanded && showHome">
      <div id="tool-list" class="catalog-home" role="listbox" aria-label="工具面板">
        <section class="catalog-section" aria-label="最近使用的工具"><div class="catalog-heading"><h2>最近使用</h2><button v-if="recent.length > 8" type="button" @click="expandRecent = !expandRecent">{{ expandRecent ? '收起' : '展开' }} ({{ recent.length }})</button><span v-else>{{ recent.length }} 个工具</span></div>
          <div v-if="visibleRecent.length" class="catalog-grid"><button v-for="tool in visibleRecent" :id="'recent-tool-' + tool.id" :key="tool.id" type="button" class="catalog-tile" role="option" :aria-selected="selectedIndex === homeToolIndex(tool, true)" :class="{ selected: selectedIndex === homeToolIndex(tool, true) }" :title="tool.description" @mouseenter="selectLauncherItem(homeToolIndex(tool, true))" @focus="selectLauncherItem(homeToolIndex(tool, true))" @click="openTool(tool)"><ToolIcon :tool="tool" /><span>{{ tool.name }}</span></button></div>
          <div v-else class="catalog-empty">打开工具后，会按最近使用时间显示在这里。</div>
        </section>
        <section class="catalog-section" aria-label="全部工具"><div class="catalog-heading"><h2>全部工具</h2><span>{{ catalog.length }} 个已开启</span></div><div class="catalog-grid"><button v-for="tool in catalog" :id="'tool-' + tool.id" :key="tool.id" type="button" class="catalog-tile" role="option" :aria-selected="selectedIndex === homeToolIndex(tool)" :class="{ selected: selectedIndex === homeToolIndex(tool) }" :title="tool.description" @mouseenter="selectLauncherItem(homeToolIndex(tool))" @focus="selectLauncherItem(homeToolIndex(tool))" @click="openTool(tool)"><ToolIcon :tool="tool" /><span>{{ tool.name }}</span></button></div><div v-if="!catalog.length" class="catalog-empty">工具已全部关闭，可在设置 → 工具管理中开启。</div></section>
      </div>
      <footer class="footer"><span>方向键选择 · Enter 打开 · Esc 关闭</span><button class="catalog-settings" type="button" @click="openSettings().catch(cause => windowError = String(cause))">管理工具</button></footer>
    </template>
    <template v-else-if="!activeTool && expanded">
      <div class="list-heading">
        <span>{{ launcherSearch.suggestion ? '识别为 ' + launcherSearch.suggestion.label + ' · Enter 打开推荐工具' : launcherSearch.content ? '选择工具处理粘贴内容' : keyword.trim() ? '搜索结果' : '常用工具' }}</span>
        <span>{{ searchLoading ? '正在检索…' : matches.length + ' 个结果' }}</span>
      </div>
      <div id="tool-list" class="tool-list" role="listbox" aria-label="可用工具">
        <button
          v-for="(item, index) in matches" :id="launcherItemDomId(item)" :key="item.id"
          class="tool-row" :class="{ selected: selectedIndex === index }"
          role="option" :aria-selected="selectedIndex === index" type="button"
          :disabled="openingSource" @mouseenter="selectLauncherItem(index)" @focus="selectLauncherItem(index)" @click="openResult(item)"
        >
          <img v-if="item.kind !== 'tool' && item.icon && !failedSourceIcons.has(item.id)" class="application-icon" :src="item.icon" :alt="item.title + ' 图标'" @error="failedSourceIcons.add(item.id)" />
          <ToolIcon v-else-if="item.kind === 'tool'" :tool="item.tool" small /><span v-else class="tool-icon icon-app" aria-hidden="true">{{ item.title.slice(0, 1) }}</span>
          <span class="tool-info"><strong>{{ item.title }}<small v-if="item.kind === 'tool' && launcherSearch.suggestion?.toolId === item.tool.id" class="recommendation">推荐</small></strong><span>{{ item.kind === 'tool' ? item.subtitle : [item.subtitle, item.profile, item.url].filter(Boolean).join(' · ') }}</span></span>
          <small class="source-label">{{ launcherItemLabel(item.kind) }}</small>
          <span v-if="selectedIndex === index" class="enter-hint" aria-hidden="true">↵</span>
        </button>
        <div v-if="!matches.length" class="empty-state" role="status">
          <strong>{{ searchLoading ? '正在检索本地内容…' : '没有找到匹配的结果' }}</strong>
          <span>搜索应用或工具名称；搜索 Chrome 后进入插件检索历史和书签。</span>
        </div>
      </div>
      <div v-if="searchWarnings.length" class="source-warning" role="status">{{ searchWarnings.join(' ') }}</div>
      <footer class="footer"><span>↑ ↓ 选择 · Enter 打开</span><span>{{ shortcutLabel(appSettings.wakeShortcut) }} 唤起</span></footer>
    </template>

    <ClipboardWorkspace v-if="activeTool?.id === 'clipboard'" ref="clipboardWorkspaceRef" :direct="openedDirectly" @vue:mounted="focusCurrentInput" />
    <JsonWorkspace v-else-if="activeTool?.id === 'json'" ref="jsonWorkspaceRef" v-model="source" :auto-format="autoFormatJson" @vue:mounted="focusCurrentInput" />
    <TranslationWorkspace v-else-if="activeTool?.id === 'translate'" ref="translationWorkspaceRef" v-model="source" @vue:mounted="focusCurrentInput" />
    <ChromeWorkspace v-else-if="activeTool?.id === 'chrome'" ref="chromeWorkspaceRef" v-model="source" @vue:mounted="focusCurrentInput" />
    <TimestampWorkspace v-else-if="activeTool?.id === 'timestamp'" ref="timestampWorkspaceRef" v-model="source" @vue:mounted="focusCurrentInput" />
    <component :is="pluginComponent" v-else-if="pluginComponent" ref="pluginWorkspaceRef" v-model="source" @vue:mounted="focusCurrentInput" />
    <DiffWorkspace v-else-if="activeTool?.id === 'diff'" ref="diffWorkspaceRef" v-model:left="diffLeft" v-model:right="diffRight" @vue:mounted="focusCurrentInput" />
    <section v-else-if="activeTool" class="workspace" :aria-label="activeTool.name">
      <div class="toolbar">
        <label class="operation-label" for="operation">操作</label>
        <select id="operation" v-model="operationId">
          <option v-for="item in activeTool.operations" :key="item.id" :value="item.id">{{ item.label }}</option>
        </select>
        <span class="toolbar-spacer" />
        <button class="text-button" type="button" @click="loadExample">填入示例</button>
        <button class="text-button" type="button" :disabled="!source && !hasResult && !error" @click="clearSource">清空</button>
      </div>
      <p v-if="activeTool.id === 'timestamp'" class="tool-note">日期未指定时区时按本地时区转换；使用 Z 表示 UTC，或附加 +08:00 等偏移。</p>
      <p v-else class="tool-note">{{ activeTool.description }}。内容仅在当前设备处理。</p>
      <div class="editors">
        <div class="editor-pane">
          <label class="pane-heading" for="source"><span>输入</span><span>{{ Array.from(source).length }} 字符</span></label>
          <textarea id="source" ref="editorRef" v-model="source" :placeholder="operation?.placeholder" spellcheck="false" />
        </div>
        <div class="editor-pane" :class="{ 'has-error': error }">
          <label class="pane-heading" for="output"><span>结果</span><span>{{ outputLength }} 字符</span></label>
          <textarea id="output" ref="outputRef" :value="output" readonly placeholder="处理后的结果会显示在这里" spellcheck="false" />
        </div>
      </div>
      <div class="result-status" aria-live="polite">
        <span v-if="error" class="error" role="alert">{{ error }}</span>
        <span v-else-if="copyStatus">{{ copyStatus }}</span>
        <span v-else-if="hasResult" class="success">处理完成</span>
      </div>
      <div class="actions">
        <span class="shortcut-hint">Ctrl / ⌘ + Enter 处理</span>
        <button class="secondary-button" type="button" :disabled="!hasResult" @click="copyResult">复制结果</button>
        <button class="primary-button" type="button" @click="runTool">{{ operation?.label ?? '处理' }}</button>
      </div>
      <footer class="footer workspace-footer"><span>Esc 返回工具列表</span><span>JSTools</span></footer>
    </section>
    <div v-if="windowError" class="window-error" role="alert">{{ windowError }}</div>
  </main>
</template>

<style>
:root {
  font-family: -apple-system, "SF Pro SC", "PingFang SC", "Microsoft YaHei", system-ui, sans-serif;
  color: #202335; background: transparent; font-synthesis: none;
  --surface: rgba(249, 250, 253, 0.96); --muted: #74798d;
  --line: rgba(75, 84, 115, 0.13); --selected: #eaeaff;
  --field: rgba(255, 255, 255, 0.86); --accent: #6258d6;
}
* { box-sizing: border-box; }
html, body, #app { margin: 0; padding: 0; height: 100%; background: transparent; overflow: hidden; }
body { user-select: none; }
button, input, select, textarea { font: inherit; }
button { cursor: pointer; }
button:disabled { opacity: 0.4; cursor: default; }
button:focus-visible, select:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
input, textarea { user-select: text; }
@media (prefers-color-scheme: dark) {
  :root {
    color-scheme: dark; color: #edf0fa;
    --surface: rgba(29, 31, 42, 0.97); --muted: #a1a7bc;
    --line: rgba(192, 198, 225, 0.13); --selected: #353351;
    --field: rgba(21, 23, 32, 0.8); --accent: #a79aff;
  }
}
</style>

<style scoped>
.detach-label { margin-left: auto; color: var(--muted); font-size: 10px; white-space: nowrap; }.standalone-header h1 { flex: 1; }.standalone .workspace { min-height: 0; }
.catalog-home { flex: 1; min-height: 0; overflow-y: auto; padding: 0 14px 12px; border-top: 1px solid var(--line); }.catalog-heading { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 40px; padding: 10px 5px 7px; }.catalog-heading h2 { margin: 0; font-size: 13px; font-weight: 650; }.catalog-heading > span, .catalog-heading button { color: var(--muted); font-size: 10px; }.catalog-heading button { border: 0; background: transparent; padding: 3px 5px; }.catalog-grid { display: grid; grid-template-columns: repeat(8,minmax(0,1fr)); gap: 6px; }.catalog-tile { display: flex; flex-direction: column; align-items: center; justify-content: flex-start; gap: 10px; min-height: 94px; padding: 10px 3px 8px; border: 1px solid transparent; border-radius: 10px; background: transparent; color: inherit; }.catalog-tile.selected, .catalog-tile:hover { background: var(--selected); }.catalog-tile:focus-visible { border-color: var(--accent); }.catalog-tile > span:last-child { width: 100%; font-size: 11px; line-height: 1.4; text-align: center; overflow-wrap: anywhere; }.catalog-empty { padding: 10px 6px 16px; color: var(--muted); font-size: 11px; }.catalog-settings { border: 0; background: transparent; color: var(--accent); font-size: 11px; padding: 4px 0; }
@media (max-width:720px) { .catalog-grid { grid-template-columns: repeat(6,minmax(0,1fr)); } }
@media (max-width:520px) { .catalog-grid { grid-template-columns: repeat(4,minmax(0,1fr)); } }
.settings-button { flex: none; border: 0; padding: 4px 8px; border-radius: 6px; background: transparent; color: var(--muted); font-size: 18px; }.settings-button:hover { background: var(--selected); }
.launcher {
  position: relative; display: flex; flex-direction: column; max-height: 100dvh;
  background: var(--surface); border: 1px solid var(--line); border-radius: 12px; overflow: hidden;
}
.standalone { display: flex; flex-direction: column; width: 100%; height: 100dvh; background: var(--surface); overflow: hidden; }
.standalone-header { flex: none; display: flex; align-items: center; gap: 12px; padding: 12px 18px; }
.detached-error, .loading { margin: 0; padding: 12px 18px; font-size: 12px; color: var(--muted); user-select: text; }
.detached-error { color: #c44653; }
.search-bar { height: 59px; flex: none; display: flex; align-items: center; gap: 12px; padding: 0 16px; }
.logo { flex: none; width: 30px; height: 30px; border-radius: 8px; display: grid; place-items: center; font-size: 13px; font-weight: 750; letter-spacing: -0.5px; color: #fff; background: linear-gradient(135deg, #6366f1, #8b5cf6); }
.search { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; color: inherit; font-size: 17px; caret-color: var(--accent); }
.search::placeholder { color: var(--muted); font-size: 16px; }
.header-hint { flex: none; margin-left: auto; color: var(--muted); font-size: 11px; font-family: inherit; }
kbd.header-hint { border: 1px solid var(--line); border-radius: 5px; padding: 2px 5px; }
h1 { margin: 0; font-size: 17px; font-weight: 600; }
.back-button { background: transparent; border: 0; border-radius: 6px; color: var(--muted); font-size: 21px; padding: 3px 8px; }
.back-button:hover { background: var(--selected); color: var(--accent); }
.list-heading { height: 32px; flex: none; display: flex; justify-content: space-between; align-items: center; padding: 0 20px; border-top: 1px solid var(--line); color: var(--muted); font-size: 11px; }
.tool-list { flex: 1; min-height: 0; overflow-y: auto; }
.tool-row { width: calc(100% - 16px); height: 64px; margin: 0 8px; display: flex; align-items: center; gap: 12px; padding: 0 12px; border: 0; border-radius: 8px; background: transparent; color: inherit; text-align: left; }
.tool-row.selected { background: var(--selected); }
.tool-icon { flex: none; width: 36px; height: 36px; display: grid; place-items: center; border-radius: 9px; font-size: 17px; font-weight: 650; font-family: ui-monospace, monospace; color: #6456d3; background: #e4e0ff; }
.icon-base64 { color: #157867; background: #d9f3ec; font-size: 14px; }
.icon-url { color: #b9791a; background: #fff0d3; }
.icon-timestamp { color: #356ec4; background: #e0edff; font-size: 25px; }
.icon-diff { color: #bd5876; background: #fbe3ee; font-size: 24px; }
.icon-clipboard { color: #b27a32; background: #fff0d8; font-size: 23px; }
.tool-info { display: flex; min-width: 0; flex-direction: column; gap: 5px; }
.tool-info strong { font-size: 14px; font-weight: 600; }
.application-icon { width: 36px; height: 36px; object-fit: contain; flex: none; }
.recommendation { margin-left: 8px; padding: 2px 6px; border-radius: 4px; color: var(--accent); background: var(--selected); font-size: 10px; font-weight: 500; vertical-align: middle; }
.tool-info > span { color: var(--muted); font-size: 12px; }
.tool-info { flex: 1; }.tool-info strong, .tool-info > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.source-label { flex: none; color: var(--muted); font-size: 10px; }.source-warning { padding: 6px 18px; color: var(--muted); font-size: 10px; line-height: 1.5; flex: none; }.icon-app { background: #e4edff; color: #3d6daf; }.icon-bookmark { background: #fff0d3; color: #b9791a; }.icon-history { background: #e0f1ed; color: #217f6b; }
.enter-hint { margin-left: auto; color: var(--accent); font-size: 19px; }
.empty-state { min-height: 96px; display: flex; flex-direction: column; justify-content: center; align-items: center; gap: 8px; font-size: 12px; color: var(--muted); padding: 12px; text-align: center; }
.empty-state strong { color: inherit; font-weight: 500; font-size: 14px; }
.footer { height: 36px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 20px; border-top: 1px solid var(--line); color: var(--muted); font-size: 11px; }
.workspace { flex: 1; min-height: 0; display: flex; flex-direction: column; border-top: 1px solid var(--line); }
.toolbar { flex: none; display: flex; align-items: center; gap: 10px; padding: 16px 20px 8px; }
.operation-label { color: var(--muted); font-size: 12px; }
select { min-width: 140px; height: 32px; padding: 0 28px 0 10px; border: 1px solid var(--line); border-radius: 6px; background: var(--field); color: inherit; font-size: 12px; }
.toolbar-spacer { flex: 1; }
.text-button { border: 0; background: transparent; color: var(--accent); font-size: 12px; padding: 6px 8px; border-radius: 5px; }
.text-button:hover:not(:disabled) { background: var(--selected); }
.tool-note { flex: none; margin: 0; padding: 2px 20px 14px; font-size: 11px; line-height: 1.6; color: var(--muted); }
.editors { flex: 1; min-height: 80px; display: grid; grid-template-columns: 1fr 1fr; gap: 12px; padding: 0 20px; }
.editor-pane { min-height: 0; min-width: 0; display: flex; flex-direction: column; overflow: hidden; border: 1px solid var(--line); border-radius: 8px; background: var(--field); }
.editor-pane:focus-within { border-color: var(--accent); }
.editor-pane.has-error { border-color: #d45b64; }
.pane-heading { height: 36px; flex: none; display: flex; justify-content: space-between; align-items: center; padding: 0 12px; border-bottom: 1px solid var(--line); color: var(--muted); font-size: 11px; }
textarea { width: 100%; flex: 1; min-height: 0; resize: none; border: 0; outline: 0; padding: 12px; background: transparent; color: inherit; font: 12px/1.75 ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace; tab-size: 2; }
textarea::placeholder { color: var(--muted); opacity: 0.8; }
.result-status { flex: none; min-height: 34px; max-height: 82px; overflow-y: auto; padding: 8px 20px 4px; font-size: 12px; color: var(--muted); user-select: text; overflow-wrap: anywhere; }
.error { color: #c44653; }
.success { color: #25806d; }
.actions { flex: none; display: flex; align-items: center; gap: 10px; padding: 4px 20px 16px; }
.shortcut-hint { margin-right: auto; color: var(--muted); font-size: 11px; }
.primary-button, .secondary-button { height: 34px; padding: 0 16px; border: 1px solid var(--line); border-radius: 6px; font-size: 12px; }
.primary-button { border-color: #6258d6; background: #6258d6; color: #fff; }
.primary-button:hover { background: #5348c7; }
.secondary-button { background: var(--field); color: inherit; }
.secondary-button:hover:not(:disabled) { background: var(--selected); }
.window-error { position: absolute; bottom: 0; left: 0; right: 0; padding: 6px 12px; font-size: 11px; background: #fff0d3; color: #9b5414; }
@media (prefers-color-scheme: dark) { .error { color: #ff929b; } .success { color: #6ad6b8; } }
@media (max-width: 560px) {
  .search-bar { padding: 0 12px; gap: 8px; }
  .search::placeholder { font-size: 13px; }
  .toolbar { padding: 12px 12px 8px; gap: 5px; }
  .tool-note { padding: 2px 12px 10px; }
  .editors { padding: 0 12px; grid-template-columns: 1fr; grid-template-rows: 1fr 1fr; gap: 8px; }
  .actions { padding: 4px 12px 12px; }
  .shortcut-hint { font-size: 10px; }
  .primary-button, .secondary-button { padding: 0 10px; }
  .footer { padding: 0 12px; }
}
</style>
