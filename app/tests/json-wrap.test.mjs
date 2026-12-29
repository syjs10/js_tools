import assert from 'node:assert/strict';
import { test } from 'node:test';
import { jsonWrapIndent } from '../src/json-wrap.ts';

test('JSON wrap alignment follows each line indentation including nested levels', () => {
  const document = '{\n  "outer": {\n    "message": "long text"\n  }\n}';
  assert.deepEqual(document.split('\n').map(line => jsonWrapIndent(line, 4)), [0, 2, 4, 2, 0]);
  assert.equal(jsonWrapIndent('        "nested": true', 4), 8);
  assert.equal(jsonWrapIndent('  "message": "  spaces inside the value"', 4), 2);
});

test('JSON wrap alignment uses tab stops and ignores whitespace-only lines', () => {
  assert.equal(jsonWrapIndent('\t"name": "value"', 4), 4);
  assert.equal(jsonWrapIndent(' \t  "name": "value"', 4), 6);
  assert.equal(jsonWrapIndent('\t\t"name": "value"', 8), 16);
  for (const text of ['', '   ', '\t', ' \t ']) assert.equal(jsonWrapIndent(text, 4), 0);
});
