import assert from "node:assert/strict";
import { test } from "node:test";
import QRCode from "qrcode";
import {
  decodeQrPixels,
  generateQr,
  defaultQrOptions,
} from "../src/qr-model.ts";
import {
  parseProjectFile,
  serializeProject,
  newProject,
  filterProjects,
} from "../src/project-model.ts";
import { tools } from "../src/tools.ts";
import { windowTools } from "../src/tool-document.ts";
test("generated QR pixels round-trip URL, Chinese, emoji and multiline content at all correction levels", async () => {
  for (const text of [
    "https://example.com/测试?q=你好",
    "中文与Emoji 🚀\n第二行",
    "WIFI:T:WPA;S:test;P:12345678;;",
  ])
    for (const level of ["L", "M", "Q", "H"]) {
      const code = QRCode.create(text, { errorCorrectionLevel: level });
      const n = code.modules.size,
        scale = 6,
        width = (n + 8) * scale;
      const pixels = new Uint8ClampedArray(width * width * 4).fill(255);
      for (let y = 0; y < n; y++)
        for (let x = 0; x < n; x++)
          if (code.modules.get(y, x))
            for (let sy = 0; sy < scale; sy++)
              for (let sx = 0; sx < scale; sx++) {
                const i =
                  (((y + 4) * scale + sy) * width + (x + 4) * scale + sx) * 4;
                pixels[i] = pixels[i + 1] = pixels[i + 2] = 0;
              }
      assert.equal(decodeQrPixels(pixels, width, width), text);
    }
  assert.match(
    await generateQr("https://example.com"),
    /^data:image\/png;base64,/,
  );
  assert.equal(
    decodeQrPixels(new Uint8ClampedArray(100 * 100 * 4).fill(255), 100, 100),
    null,
  );
  await assert.rejects(generateQr("x".repeat(10000)), /容量/);
  await assert.rejects(generateQr(""), /输入/);
  await assert.rejects(
    generateQr("hi", { ...defaultQrOptions, margin: 0 }),
    /选项/,
  );
});
test("portable project documents preserve nested maps and Excalidraw scenes with embedded images", () => {
  for (const kind of ["mindmap", "whiteboard"]) {
    const document =
      kind === "mindmap"
        ? {
            root: {
              data: { text: "中心" },
              children: [{ data: { text: "子主题" } }],
            },
            layout: "mindMap",
          }
        : {
            type: "excalidraw",
            version: 2,
            elements: [{ id: "shape-1", type: "rectangle", x: 12, y: 20 }],
            files: { image1: { dataURL: "data:image/png;base64,YQ==" } },
          };
    const original = { ...newProject(kind, document), title: "测试工程" };
    const reopened = parseProjectFile(serializeProject(original), kind);
    assert.deepEqual(reopened.document, document);
    assert.equal(reopened.title, "测试工程");
    assert.notEqual(reopened.id, original.id);
    assert.equal(reopened.revision, 0);
    assert.deepEqual(
      parseProjectFile(JSON.stringify(document), kind).document,
      document,
    );
  }
  assert.throws(() => parseProjectFile("[]", "whiteboard"));
  assert.throws(() => parseProjectFile("{}", "mindmap"));
  assert.throws(() =>
    parseProjectFile(
      serializeProject(newProject("whiteboard", { elements: [] })),
      "mindmap",
    ),
  );
});
test("project catalog filters names and keeps all five new tools available in standalone windows", () => {
  const projects = [
    { id: "a", title: "工具 开发", updatedAt: 1 },
    { id: "b", title: "工具 设计", updatedAt: 2 },
  ];
  assert.deepEqual(
    filterProjects(projects, "工具 开发").map((p) => p.id),
    ["a"],
  );
  for (const id of ["lan", "mindmap", "whiteboard", "qrcode", "file-search"]) {
    assert.ok(tools.find((t) => t.id === id));
    assert.ok(windowTools.includes(id));
  }
});
