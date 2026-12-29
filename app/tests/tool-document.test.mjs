import assert from 'node:assert/strict';
import { test } from 'node:test';
import { detachedWindowTool, isDetachShortcut, parseToolDocument, windowTools } from '../src/tool-document.ts';

test('every tool supports detached routes and independent state snapshots', () => {
  for (const tool of windowTools) {
    assert.equal(detachedWindowTool('?tool='+tool+'&detached=1'),tool);
    assert.equal(detachedWindowTool('?tool='+tool),null);
    if (tool === 'diff' || tool === 'clipboard') continue;
    const document = { tool, text: '中文🚀\n', state: { operationId:'yaml-to-go',pattern:'(?<id>\\d+)',values:['keep this UUID'],nested:{enabled:true} } };
    const parsed = parseToolDocument(JSON.parse(JSON.stringify(document)));
    assert.deepEqual(parsed,document);
    parsed.state.nested.enabled=false;
    assert.equal(document.state.nested.enabled,true);
  }
});

test('window payloads preserve JSON and both Diff texts exactly', () => {
  for (const document of [{ tool: 'json', text: ' {"中文":"🚀"}\n' }, { tool: 'diff', left: 'before\n\n', right: 'after\t🚀\n' }]) {
    assert.deepEqual(parseToolDocument(JSON.parse(JSON.stringify(document))), document);
  }
});

test('window payloads reject missing sides and unsupported tools', () => {
  for (const value of [null, '', { tool: 'diff', left: 'a' }, { tool: 'json', text: 42 }, { tool: 'shell', text: 'a' },{tool:'yaml',text:'',state:[]},{tool:'hash',text:'',state:null}]) {
    assert.throws(() => parseToolDocument(value), /窗口内容无效/);
  }
});

test('normal tool entry does not activate independent window mode', () => {
  assert.equal(detachedWindowTool('?tool=diff'), null);
  assert.equal(detachedWindowTool(''), null);
  assert.equal(detachedWindowTool('?tool=diff&detached=1'), 'diff');
  assert.equal(detachedWindowTool('?tool=json&detached=1'), 'json');
  assert.equal(detachedWindowTool('?tool=unknown&detached=1'), null);
});

test('detaching requires the full shortcut and ignores composition and key repeats', () => {
  const event = { key: 'Enter', ctrlKey: true, metaKey: false, shiftKey: true, altKey: false, isComposing: false, repeat: false };
  assert.equal(isDetachShortcut(event), true);
  assert.equal(isDetachShortcut({ ...event, ctrlKey: false, metaKey: true }), true);
  for (const change of [{ shiftKey: false }, { ctrlKey: false }, { key: 'a' }, { altKey: true }, { isComposing: true }, { repeat: true }]) {
    assert.equal(isDetachShortcut({ ...event, ...change }), false);
  }
});

test('configured detach shortcuts require exact modifiers and physical key codes', () => {
  const event = { key: 'n', code: 'KeyN', ctrlKey: false, metaKey: true, shiftKey: true, altKey: false, isComposing: false, repeat: false };
  assert.equal(isDetachShortcut(event, 'Super+Shift+KeyN'), true);
  assert.equal(isDetachShortcut({ ...event, key: 'N' }, 'Super+Shift+KeyN'), true);
  for (const change of [{ ctrlKey: true }, { altKey: true }, { shiftKey: false }, { code: 'KeyM' }, { repeat: true }, { isComposing: true }]) {
    assert.equal(isDetachShortcut({ ...event, ...change }, 'Super+Shift+KeyN'), false);
  }
  assert.equal(isDetachShortcut({ ...event, metaKey: false, altKey: true, shiftKey: false }, 'Alt+KeyN'), true);
  assert.equal(isDetachShortcut(event, 'KeyN'), false);
});
