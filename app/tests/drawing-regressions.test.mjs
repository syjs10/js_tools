import assert from "node:assert/strict";
import { test } from "node:test";
import { reactive, createRenderer, nextTick } from "vue";
import "fake-indexeddb/auto";
import {
  cloneDrawing,
  forkDrawing,
  mindmapDocument,
  mindmapShortcut,
  drawingFingerprint,
} from "../src/drawing-state.ts";
import { newProject } from "../src/project-model.ts";
import { useProject } from "../src/use-project.ts";
import { listProjects, getProject, saveProject } from "../src/project-api.ts";
globalThis.window = new EventTarget();
function mount(kind, initial) {
  let api;
  const renderer = createRenderer({
    createElement: () => ({}),
    createText: () => ({}),
    createComment: () => ({}),
    insert() {},
    remove() {},
    setText() {},
    setElementText() {},
    parentNode: () => null,
    nextSibling: () => null,
    patchProp() {},
  });
  const root = {};
  const component = {
    setup() {
      api = useProject(kind, initial);
      return () => null;
    },
  };
  renderer.render(
    {
      __v_isVNode: true,
      type: component,
      props: {},
      children: null,
      shapeFlag: 4,
      el: null,
      anchor: null,
      key: null,
      ref: null,
      patchFlag: 0,
      component: null,
      appContext: null,
    },
    root,
  );
  return { api, unmount: () => renderer.render(null, root) };
}
const blankMap = () => ({
  root: { data: { text: "中心主题", uid: "root" }, children: [] },
  layout: "logicalStructure",
  theme: { template: "default" },
  view: { scale: 1 },
});
test("reactive drawing snapshots serialize safely and each independent window forks a distinct portable project", () => {
  const original = reactive({
    ...newProject("mindmap", blankMap()),
    revision: 2,
  });
  const snapshot = cloneDrawing(original);
  assert.doesNotThrow(() => structuredClone(snapshot));
  const a = forkDrawing(original),
    b = forkDrawing(original);
  assert.notEqual(a.id, b.id);
  assert.notEqual(a.id, original.id);
  assert.equal(a.revision, 0);
  a.document.root.data.text = "new";
  assert.equal(original.document.root.data.text, "中心主题");
});
test("mindmap Enter adds a sibling, Tab adds a child, composition/modifiers/input do not insert nodes", () => {
  const event = {
    key: "Enter",
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    isComposing: false,
    repeat: false,
  };
  assert.equal(mindmapShortcut(event, true, false), "INSERT_NODE");
  assert.equal(
    mindmapShortcut({ ...event, key: "Tab" }, true, false),
    "INSERT_CHILD_NODE",
  );
  assert.equal(
    mindmapShortcut({ ...event, key: "Tab" }, true, true),
    "INSERT_CHILD_NODE",
  );
  assert.equal(mindmapShortcut(event, true, true), "INSERT_NODE");
  assert.equal(mindmapShortcut(event, false, false), null);
  for (const change of [
    { ctrlKey: true },
    { metaKey: true },
    { altKey: true },
    { shiftKey: true },
    { isComposing: true },
    { repeat: true },
  ])
    assert.equal(mindmapShortcut({ ...event, ...change }, true, false), null);
});
test("selection and view changes keep the mindmap content fingerprint unchanged", () => {
  const a = newProject("mindmap", blankMap());
  const b = cloneDrawing(a);
  b.document.root.data.isActive = true;
  b.document.view.scale = 2;
  assert.equal(drawingFingerprint(a), drawingFingerprint(b));
  assert.equal(mindmapDocument(b.document).root.data.isActive, undefined);
  b.document.root.data.text = "changed";
  assert.notEqual(drawingFingerprint(a), drawingFingerprint(b));
});
test("mount, initialize, create, switch and unmount never create empty project records", async () => {
  for (const kind of ["mindmap", "whiteboard"]) {
    const before = (await listProjects(kind)).length;
    const workspace = mount(kind);
    const api = workspace.api;
    const blank =
      kind === "mindmap"
        ? blankMap()
        : {
            type: "excalidraw",
            elements: [],
            files: {},
            appState: { viewBackgroundColor: "#fff" },
          };
    api.initializeDocument(blank);
    api.changed(cloneDrawing(blank));
    await api.flush();
    assert.equal(api.dirty.value, false);
    await api.create(blank);
    api.initializeDocument(blank);
    await nextTick();
    await api.flush();
    workspace.unmount();
    await new Promise((resolve) => setTimeout(resolve, 850));
    assert.equal((await listProjects(kind)).length, before, kind);
  }
});
test("opening multiple independent blank drawing snapshots never creates library entries", async () => {
  for (const kind of ["mindmap", "whiteboard"]) {
    const before = (await listProjects(kind)).length;
    const source = mount(kind);
    source.api.initializeDocument(kind === "mindmap" ? blankMap() : { type: "excalidraw", elements: [], files: {}, appState: { viewBackgroundColor: "#fff" } });
    for (let i = 0; i < 3; i++) {
      const state = await source.api.prepareDetach();
      const detached = mount(kind, reactive(state));
      detached.api.initializeDocument(state.project.document);
      await detached.api.flush();
      detached.unmount();
    }
    source.unmount();
    assert.equal((await listProjects(kind)).length, before);
  }
});
test("opening a saved project and its reactive independent snapshot preserves content without an automatic new record", async () => {
  const saved = await saveProject({
    ...newProject("mindmap", blankMap()),
    title: "saved-" + crypto.randomUUID(),
  });
  const before = (await listProjects("mindmap")).length;
  const workspace = mount("mindmap");
  await workspace.api.open(saved);
  workspace.api.initializeDocument(blankMap());
  await nextTick();
  assert.equal(workspace.api.dirty.value, false);
  await workspace.api.flush();
  assert.equal((await listProjects("mindmap")).length, before);
  const state = await workspace.api.prepareDetach();
  const copy = mount("mindmap", reactive(state));
  copy.api.initializeDocument(state.project.document);
  assert.equal(copy.api.dirty.value, false);
  copy.api.changed({
    ...blankMap(),
    root: { data: { text: "独立修改", uid: "root" }, children: [] },
  });
  assert.equal(await copy.api.flush(), true);
  assert.equal(
    (await getProject(saved.id)).document.root.data.text,
    "中心主题",
  );
  assert.equal(
    (await getProject(copy.api.project.value.id)).document.root.data.text,
    "独立修改",
  );
  copy.unmount();
  workspace.unmount();
});
test("explicit save retains an intentionally blank project once and repeated flushes do not increase revisions", async () => {
  const workspace = mount("whiteboard");
  const api = workspace.api;
  api.initializeDocument({
    type: "excalidraw",
    elements: [],
    files: {},
    appState: { viewBackgroundColor: "#fff" },
  });
  assert.equal(await api.flush(true), true);
  const revision = api.project.value.revision;
  assert.equal(revision, 1);
  for (let i = 0; i < 5; i++) {
    api.changed(cloneDrawing(api.project.value.document));
    await api.flush();
  }
  assert.equal(api.project.value.revision, revision);
  workspace.unmount();
});

test("MindNode branches keep short joins, a mostly straight body and support both growth directions", async () => {
  const { mindnodeBranchPath } = await import("../src/mindnode-branches.ts");
  const right = mindnodeBranchPath(0, 0, 120, 80);
  assert.match(right, /L.*Q.*L.*Q.*L/);
  assert.doesNotMatch(right, / C /);
  assert.ok(!/NaN|Infinity/.test(right));
  assert.match(mindnodeBranchPath(120, 80, 0, 0), /^M 120,80/);
  assert.equal(mindnodeBranchPath(0, 10, 100, 10), "M 0,10 L 100,10");
});
