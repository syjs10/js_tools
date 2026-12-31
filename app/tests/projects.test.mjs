import assert from "node:assert/strict";
import { test } from "node:test";
import "fake-indexeddb/auto";
import { newProject } from "../src/project-model.ts";
import {
  saveProject,
  getProject,
  listProjects,
  deleteProject,
} from "../src/project-api.ts";
globalThis.window = new EventTarget();
test("actual IndexedDB project library persists and detects stale edits and deletes", async () => {
  const initial = newProject("mindmap", {
    root: { data: { text: "原始工程" } },
  });
  const first = await saveProject(initial);
  assert.equal(first.revision, 1);
  assert.deepEqual((await getProject(first.id)).document, initial.document);
  assert.ok((await listProjects("mindmap")).find((p) => p.id === first.id));
  const second = await saveProject({ ...first, title: "已更新工程" });
  assert.equal(second.revision, 2);
  await assert.rejects(
    saveProject({ ...first, title: "过期更新" }),
    /其他窗口/,
  );
  await assert.rejects(deleteProject(first), /变化/);
  assert.equal((await getProject(first.id)).title, "已更新工程");
  await deleteProject(second);
  await assert.rejects(getProject(second.id), /删除/);
  await assert.rejects(saveProject(second), /其他窗口/);
});
