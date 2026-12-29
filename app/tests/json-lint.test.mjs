import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EditorState } from '@codemirror/state';
import { jsonEditorLinter } from '../src/json-lint.ts';

test('empty and whitespace-only JSON editors have no automatic syntax errors', async () => {
  for (const doc of ['', '  ', '\n\t\r\n']) {
    assert.deepEqual(await jsonEditorLinter({ state: EditorState.create({ doc }) }), []);
  }
});
test('nonempty JSON still reports malformed syntax and accepts valid values', async () => {
  for (const doc of ['{}', '[1,true]', 'null', '""', '  {"name":"中文"}  ']) {
    assert.deepEqual(await jsonEditorLinter({ state: EditorState.create({ doc }) }), []);
  }
  for (const doc of ['{', '{"name":}', 'invalid']) {
    const errors = await jsonEditorLinter({ state: EditorState.create({ doc }) });
    assert.equal(errors.length, 1);
    assert.equal(errors[0].severity, 'error');
  }
});
