import assert from 'node:assert/strict';
import { test } from 'node:test';
import { detectInputTool, pasteSearchInput, searchInputDisplay, searchLauncherTools, tools } from '../src/tools.ts';

test('JSON content wins over embedded URL and Base64 strings and preserves primitive values', () => {
  for (const input of [' {"url":"https://example.com","text":"aGVsbG8="} ', '[1,true]', 'null', 'false', '42', '"hello"', '{"incomplete":']) {
    assert.equal(detectInputTool(input)?.toolId, 'json');
  }
  assert.equal(detectInputTool(JSON.stringify('{"name":"JSTools"}')).operationId, 'unescape');
});

test('URL content selects encode or decode for actual links and percent encoded values', () => {
  for (const input of ['https://example.com/path?q=1', 'http://localhost:1420', 'www.example.com/docs', 'file:///tmp/report.txt']) {
    assert.equal(detectInputTool(input)?.toolId, 'url');
    assert.equal(detectInputTool(input)?.operationId, 'encode');
  }
  for (const input of ['%E4%BD%A0%E5%A5%BD', 'https://example.com?q=%7B%22a%22%3A1%7D']) {
    assert.equal(detectInputTool(input)?.operationId, 'decode');
  }
  for (const input of ['100% done', '%GG', '%E0%A4', 'https://example.com two words']) assert.equal(detectInputTool(input), null);
});

test('Base64 recommendations validate canonical UTF-8 text and select decode', () => {
  for (const input of ['aGVsbG8=', 'aGVsbG8', '5L2g5aW9', 'eyJuYW1lIjoiSlNUb29scyJ9', ' aGVs\nbG8= ']) {
    assert.deepEqual(detectInputTool(input), { toolId: 'base64', operationId: 'decode', label: 'Base64' });
  }
  for (const input of ['JSON', 'base64', 'diff', 'hello', 'AB==', '/w==', 'AAAA', 'a===']) assert.equal(detectInputTool(input), null);
});

test('content ranks just the recommended tool first and keeps other tools in existing order', () => {
  const normal = tools.filter(tool => tool.id !== 'clipboard').map(tool => tool.id);
  for (const [input, recommended] of [['{"a":1}', 'json'], ['aGVsbG8=', 'base64'], ['https://example.com', 'url']]) {
    const result = searchLauncherTools(input, true);
    assert.equal(result.tools[0].id, recommended);
    assert.deepEqual(result.tools.slice(1).map(tool => tool.id), normal.filter(id => id !== recommended));
    assert.equal(result.content, true);
    assert.equal(result.suggestion.toolId, recommended);
  }
});

test('clipboard is hidden in launcher searches while ordinary name filtering still works', () => {
  assert.equal(searchLauncherTools('').tools.length, tools.length - 1);
  assert.deepEqual(searchLauncherTools('json').tools.map(tool => tool.id), ['data-convert', 'json']);
  assert.deepEqual(searchLauncherTools('编码').tools.map(tool => tool.id), ['base64', 'url']);
  assert.deepEqual(searchLauncherTools('剪贴板').tools, []);
  assert.deepEqual(searchLauncherTools('unknown-tool').tools, []);
  const pasted = searchLauncherTools('普通中文文本', true);
  assert.equal(pasted.tools.length, tools.length - 1);
  assert.equal(pasted.suggestion, null);
  assert.equal(pasted.content, true);
});

test('Chrome search is an explicit plugin found by browser history and bookmark names', () => {
  for (const input of ['chrome', 'Chrome', '谷歌', '浏览器', '书签', '历史', 'bookmark']) {
    assert.equal(searchLauncherTools(input).tools.some(tool => tool.id === 'chrome'), true);
  }
  assert.deepEqual(tools.find(tool => tool.id === 'chrome').operations, []);
});

test('multiline pasted documents keep exact original text through insertion and replacement', () => {
  const document = '{\r\n  "name": "中文 🚀",\n  "path": "C:\\\\tools"\n}\n';
  assert.equal(pasteSearchInput('', document, 0, 0), document);
  assert.equal(searchInputDisplay(document), document.replace(/[\r\n]/g, ''));
  assert.equal(pasteSearchInput('json', document, 0, 4), document);
  assert.equal(pasteSearchInput('abc\ndef', 'XYZ\n', 3, 6), 'abcXYZ\n');
  assert.equal(pasteSearchInput('abc', '\nXYZ', 1, 1), 'a\nXYZbc');
});
