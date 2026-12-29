import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clipboardEntryTitle, clipboardFileNames, clipboardKind, clipboardPage, clipboardTime, clipboardTitle, filterClipboard, formatFileSize, recentClipboardText } from '../src/clipboard-model.ts';
import { detachedWindowTool, parseToolDocument } from '../src/tool-document.ts';

const entries = [
  { id: 1, text: '你好 JSTools\n第二行', copiedAt: 1000, favorite: false, copyCount: 1 },
  { id: 2, text: 'https://example.com/docs', copiedAt: 900, favorite: true, copyCount: 2 },
  { id: 3, text: '{"ready":true}', copiedAt: 800, favorite: true, copyCount: 1 },
];

test('recent clipboard input includes only current nonempty text copied within one minute', () => {
  const entry = { ...entries[0], text: '{\n"a":1\n}', copiedAt: 100000 };
  assert.equal(recentClipboardText(entry, 100000), entry.text);
  assert.equal(recentClipboardText(entry, 160000), entry.text);
  assert.equal(recentClipboardText(entry, 160001), null);
  assert.equal(recentClipboardText(entry, 99999), null);
  assert.equal(recentClipboardText(undefined), null);
  assert.equal(recentClipboardText({ ...entry, text: ' \n ' }, 100000), null);
  for (const kind of ['image', 'file']) assert.equal(recentClipboardText({ ...entry, kind }, 100000), null);
});

test('clipboard search matches Chinese and multiple case-insensitive terms without changing order', () => {
  assert.deepEqual(filterClipboard(entries, '你好 jstools', 'all').map(entry => entry.id), [1]);
  assert.deepEqual(filterClipboard(entries, '   ', 'all').map(entry => entry.id), [1, 2, 3]);
  assert.deepEqual(filterClipboard(entries, '第二行', 'all').map(entry => entry.id), [1]);
  assert.deepEqual(filterClipboard(entries, 'absent', 'all'), []);
});
test('clipboard filters combine favorites and links with full-text search', () => {
  assert.deepEqual(filterClipboard(entries, '', 'favorites').map(entry => entry.id), [2, 3]);
  assert.deepEqual(filterClipboard(entries, 'example', 'links').map(entry => entry.id), [2]);
  assert.deepEqual(filterClipboard(entries, '你好', 'favorites'), []);
});
test('clipboard classification and title preserve text and reject malformed JSON', () => {
  assert.equal(clipboardKind(' https://example.com/path?q=1 '), '链接');
  assert.equal(clipboardKind('https://example.com two words'), '文本');
  assert.equal(clipboardKind('{"a":1}'), 'JSON');
  assert.equal(clipboardKind('[1,true]'), 'JSON');
  assert.equal(clipboardKind('{bad}'), '文本');
  assert.equal(clipboardTitle('\n\r\n  hello  \nsecond'), 'hello');
  assert.equal(clipboardTime(60000, 60000), '刚刚');
  assert.equal(clipboardTime(0, 120000), '2 分钟前');
  assert.equal(clipboardTime(0, 7200000), '2 小时前');
});
test('independent clipboard windows share history instead of sending private content in payloads', () => {
  assert.deepEqual(parseToolDocument({ tool: 'clipboard' }), { tool: 'clipboard' });
  assert.equal(detachedWindowTool('?tool=clipboard'), null);
  assert.equal(detachedWindowTool('?tool=clipboard&detached=1'), 'clipboard');
});

test('clipboard search includes application names and preserves original text', () => {
  const sourced = entries.map((entry) => ({ ...entry, sourceApp: { name: entry.id === 1 ? 'Visual Studio Code' : 'Chrome', inferred: true } }));
  assert.deepEqual(filterClipboard(sourced, 'code 你好', 'all').map(entry => entry.id), [1]);
  assert.deepEqual(filterClipboard(sourced, 'chrome', 'all').map(entry => entry.id), [2, 3]);
  assert.equal(sourced[0].text, entries[0].text);
});

test('file history titles use names for Unix, Windows and multiple files', () => {
  const file = { ...entries[0], kind: 'file', text: '/Users/name/Documents/report.pdf\nC:\\Users\\name\\图片.png' };
  assert.deepEqual(clipboardFileNames(file), ['report.pdf', '图片.png']);
  assert.equal(clipboardEntryTitle(file), 'report.pdf 等 2 个文件');
  assert.equal(clipboardEntryTitle({ ...file, text: '/tmp/code.ts' }), 'code.ts');
  assert.equal(clipboardEntryTitle(entries[0]), '你好 JSTools');
  assert.equal(formatFileSize(512), '512 B');
  assert.equal(formatFileSize(1024), '1.0 KB');
  assert.equal(formatFileSize(1048576), '1.0 MB');
});

test('clipboard loads 50 entries per page without repeats and ends at the final page', () => {
  const history = Array.from({ length: 125 }, (_, id) => ({ ...entries[0], id, text: 'record ' + id }));
  const request = { query: '', filter: 'all', offset: 0, limit: 50 };
  const first = clipboardPage(history, request, 7);
  const second = clipboardPage(history, { ...request, offset: 50, revision: first.revision }, 7);
  const last = clipboardPage(history, { ...request, offset: 100, revision: second.revision }, 7);
  assert.equal(first.total, 125);
  assert.deepEqual([first.entries.length, second.entries.length, last.entries.length], [50, 50, 25]);
  assert.deepEqual([first.hasMore, second.hasMore, last.hasMore], [true, true, false]);
  assert.deepEqual([...first.entries, ...second.entries, ...last.entries].map(entry => entry.id), history.map(entry => entry.id));
  assert.equal(clipboardPage(history, { ...request, limit: 500 }, 7).entries.length, 50);
});

test('pagination searches the entire history and resets when its revision changes', () => {
  const history = Array.from({ length: 125 }, (_, id) => ({ ...entries[0], id, text: 'record ' + id, favorite: id >= 100 }));
  const request = { query: '', filter: 'all', offset: 0, limit: 50 };
  assert.deepEqual(clipboardPage(history, { ...request, query: 'record 124' }, 1).entries.map(entry => entry.id), [124]);
  const favorites = clipboardPage(history, { ...request, filter: 'favorites' }, 1);
  assert.equal(favorites.total, 25);
  assert.equal(favorites.hasMore, false);
  const reset = clipboardPage(history, { ...request, offset: 50, revision: 1 }, 2);
  assert.equal(reset.reset, true);
  assert.equal(reset.entries[0].id, 0);
  assert.equal(reset.revision, 2);
});

test('file search matches filenames and source apps without directory matches', () => {
  const file = { ...entries[0], kind: 'file', text: '/Users/private-folder/report.pdf', sourceApp: { name: 'Finder' } };
  assert.deepEqual(filterClipboard([file], 'finder report', 'files'), [file]);
  assert.deepEqual(filterClipboard([file], 'private-folder', 'files'), []);
});
