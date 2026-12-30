import assert from 'node:assert/strict';
import { test } from 'node:test';
import { convertInput, searchTools, tools } from '../src/tools.ts';

function convert(toolId, operationId, input) {
  const tool = tools.find((item) => item.id === toolId);
  const operation = tool?.operations.find((item) => item.id === operationId);
  assert.ok(operation, `Missing operation: ${toolId}/${operationId}`);
  return convertInput(operation, input);
}

test('search supports Chinese, case-insensitive English and multiple terms', () => {
  assert.equal(searchTools('  ').length, tools.length);
  assert.deepEqual(searchTools('JSON 格式化').map((item) => item.id), ['json']);
  assert.deepEqual(searchTools('BASE64').map((item) => item.id), ['base64']);
  assert.deepEqual(searchTools('日期').map((item) => item.id), ['todo', 'timestamp']);
  assert.deepEqual(searchTools('编码').map((item) => item.id), ['base64', 'url']);
  assert.deepEqual(searchTools('unknown-tool'), []);
  assert.deepEqual(searchTools('diff').map((item) => item.id), ['diff']);
  assert.deepEqual(searchTools('文本 比对').map((item) => item.id), ['diff']);
  assert.deepEqual(searchTools('剪贴板').map((item) => item.id), ['clipboard']);
  assert.deepEqual(searchTools('翻译').map(item => item.id), ['translate']);
});

test('all shipped examples produce a result', () => {
  for (const tool of tools) {
    for (const operation of tool.operations) {
      assert.equal(typeof convertInput(operation, operation.example), 'string');
    }
  }
});

test('JSON formats and compresses objects and primitive values', () => {
  assert.equal(convert('json', 'format', '{"a":1,"b":[true,null]}'), `{
  "a": 1,
  "b": [
    true,
    null
  ]
}`);
  assert.equal(convert('json', 'minify', '{ "a": 1 }'), '{"a":1}');
  assert.equal(convert('json', 'format', 'false'), 'false');
  assert.equal(convert('json', 'format', 'null'), 'null');
});

test('JSON syntax errors and empty inputs are reported', () => {
  assert.throws(() => convert('json', 'format', '{"a":}'), /JSON 格式错误/);
  assert.throws(() => convert('json', 'format', '   '), /JSON 格式错误/);
  for (const tool of tools) {
    for (const operation of tool.operations) {
      assert.throws(() => convertInput(operation, ''), /请先输入/);
    }
  }
});

test('JSON escape minifies formatting while preserving quotes, paths, controls and Unicode', () => {
  const content = String.raw`{
    "message": "你好 🚀",
    "path": "C:\\tools",
    "text": "line 1\nline 2\t\"quoted\""
  }`;
  const compact = String.raw`{"message":"你好 🚀","path":"C:\\tools","text":"line 1\nline 2\t\"quoted\""}`;
  const escaped = convert('json', 'escape', content);
  assert.equal(escaped, JSON.stringify(compact));
  assert.equal(convert('json', 'unescape', escaped), compact);
  assert.equal(convert('json', 'unescape', escaped.slice(1, -1)), compact);
});

test('JSON escape removes layout whitespace and preserves whitespace in string values', () => {
  assert.equal(convert('json', 'escape', '{\n  "a": 1\n}'), '"{\\"a\\":1}"');
  assert.equal(convert('json', 'unescape', convert('json', 'escape', ' { "text": " a  b " } ')), '{"text":" a  b "}');
  for (const value of ['null', 'true', '42', '" a  b "']) {
    assert.equal(convert('json', 'unescape', convert('json', 'escape', '  ' + value + '  ')), value);
  }
});

test('JSON escape reports syntax errors instead of escaping invalid JSON', () => {
  for (const value of ['{"a":}', 'plain text', '   ', '{"a":1,}']) {
    assert.throws(() => convert('json', 'escape', value), /JSON 格式错误/);
  }
});

test('JSON unescape supports Unicode escapes and one layer at a time', () => {
  assert.equal(convert('json', 'unescape', '"\\u4f60\\u597d\\nworld"'), '你好\nworld');
  assert.equal(convert('json', 'unescape', '{\\"ready\\":true}'), '{"ready":true}');
  const original = '{"ready":true}';
  const once = convert('json', 'escape', original);
  const twice = convert('json', 'escape', once);
  assert.equal(convert('json', 'unescape', twice), once);
  assert.equal(convert('json', 'format', convert('json', 'unescape', once)), '{\n  "ready": true\n}');
});

test('JSON unescape rejects invalid escapes and incomplete quoted strings', () => {
  for (const input of ['"\\x41"', '"\\q"', '"\\uZZZZ"', '"unterminated', '{"ready":true}', 'text\\']) {
    assert.throws(() => convert('json', 'unescape', input), /反转义失败/);
  }
});

test('JSON tool can be found by escape and unescape keywords', () => {
  assert.deepEqual(searchTools('反转义').map((item) => item.id), ['json']);
  assert.deepEqual(searchTools('unescape').map((item) => item.id), ['json']);
});

test('Base64 round-trips Unicode, whitespace and large text', () => {
  for (const value of ['你好，JSTools 👋', String.fromCharCode(0xfeff) + 'UTF-8', ' \n\t ', 'abc', '中文🚀'.repeat(30000)]) {
    const encoded = convert('base64', 'encode', value);
    assert.equal(encoded, Buffer.from(value, 'utf8').toString('base64'));
    assert.equal(convert('base64', 'decode', encoded), value);
  }
});

test('Base64 accepts wrapped and unpadded standard encoding', () => {
  assert.equal(convert('base64', 'decode', ` Y W
Jj `), 'abc');
  assert.equal(convert('base64', 'decode', 'YQ'), 'a');
  assert.equal(convert('base64', 'decode', 'YWI'), 'ab');
});

test('Base64 rejects malformed padding, noncanonical bits and binary output', () => {
  for (const value of ['A', 'a===', '=abc', 'YQ=', 'YQ===', '%%%=', 'YR==', 'YWJ=', '   ']) {
    assert.throws(() => convert('base64', 'decode', value), /Base64/);
  }
  assert.throws(() => convert('base64', 'decode', '/w=='), /UTF-8/);
});

test('URL parameters round-trip Unicode and reserved characters', () => {
  const value = '工具合集 & a=b+c / ?#';
  assert.equal(convert('url', 'encode', value), '%E5%B7%A5%E5%85%B7%E5%90%88%E9%9B%86%20%26%20a%3Db%2Bc%20%2F%20%3F%23');
  assert.equal(convert('url', 'decode', convert('url', 'encode', value)), value);
  assert.equal(convert('url', 'decode', 'a+b%20c'), 'a+b c');
  assert.throws(() => convert('url', 'decode', '%E4%ZZ'), /URL 编码无效/);
});

test('seconds and milliseconds are explicit, including zero and negative values', () => {
  assert.match(convert('timestamp', 'seconds-to-date', '1704067200'), /2024-01-01T00:00:00.000Z/);
  assert.match(convert('timestamp', 'milliseconds-to-date', '1704067200123'), /2024-01-01T00:00:00.123Z/);
  assert.match(convert('timestamp', 'seconds-to-date', '0'), /1970-01-01T00:00:00.000Z/);
  assert.match(convert('timestamp', 'seconds-to-date', '-1'), /1969-12-31T23:59:59.000Z/);
  for (const value of ['2024-01-01', '1.5', '1e9', 'NaN', '9007199254740992', '8640000000000001']) {
    assert.throws(() => convert('timestamp', 'milliseconds-to-date', value));
  }
});

test('date conversion honors UTC, offsets and millisecond precision', () => {
  assert.equal(convert('timestamp', 'date-to-seconds', '2024-01-01T00:00:00Z'), '1704067200');
  assert.equal(convert('timestamp', 'date-to-seconds', '2024-01-01T08:00:00+08:00'), '1704067200');
  assert.equal(convert('timestamp', 'date-to-milliseconds', '2024-01-01T00:00:00.123Z'), '1704067200123');
  assert.equal(convert('timestamp', 'date-to-seconds', '1969-12-31T23:59:59.999Z'), '-1');
  assert.equal(convert('timestamp', 'date-to-seconds', '2024-02-29T00:00:00Z'), '1709164800');
});

test('date conversion rejects nonexistent calendar values and invalid offsets', () => {
  for (const value of ['2023-02-29T00:00:00Z', '2024-02-30T00:00:00Z', '2024-04-31T00:00:00Z',
    '1900-02-29T00:00:00Z', '2024-00-01T00:00:00Z', '2024-01-00T00:00:00Z',
    '2024-01-01T24:00:00Z', '2024-01-01T00:60:00Z', '2024-01-01T00:00:60Z',
    '2024-01-01T00:00:00+24:00', '1704067200', '01/02/2024', '']) {
    assert.throws(() => convert('timestamp', 'date-to-seconds', value));
  }
});

test('local dates use the local timezone and reject skipped daylight saving time', () => {
  const previous = process.env.TZ;
  try {
    process.env.TZ = 'Asia/Shanghai';
    assert.equal(convert('timestamp', 'date-to-seconds', '2024-01-01 08:00:00'), '1704067200');
    process.env.TZ = 'America/New_York';
    assert.throws(() => convert('timestamp', 'date-to-seconds', '2024-03-10 02:30:00'), /本地时区不存在/);
    assert.equal(convert('timestamp', 'date-to-seconds', '2024-01-01 00:00:00'), '1704085200');
  } finally {
    if (previous === undefined) delete process.env.TZ;
    else process.env.TZ = previous;
  }
});
