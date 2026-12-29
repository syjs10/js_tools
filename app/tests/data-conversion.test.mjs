import assert from 'node:assert/strict';
import { test } from 'node:test';
import { mkdtempSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import {
  conversionOperations, convertData, generateGoStruct, generateGoValue, generatePythonValue, goExportedName, jsonToXml,
  parseJson, parsePythonValue, parseGoValue, registerConversion, xmlToJson,
} from '../src/data-conversion.ts';

test('registry preserves six conversions and adds Python and Go values with usable examples', () => {
  assert.deepEqual(conversionOperations.slice(0, 6).map(item => item.id), [
    'json-to-yaml', 'yaml-to-json', 'json-to-go', 'yaml-to-go', 'json-to-xml', 'xml-to-json',
  ]);
  assert.equal(conversionOperations.length, 10);
  for (const [id, output] of [['json-to-python', 'python'], ['json-to-go-value', 'go']]) {
    const operation = conversionOperations.find(item => item.id === id);
    assert.equal(operation.input, 'json');
    assert.equal(operation.output, output);
  }
  for (const operation of conversionOperations) {
    assert.ok(operation.description);
    assert.ok(convertData(operation.id, operation.example).trim(), operation.id);
  }
  const custom = { id: 'test-extension', label: 'Custom', input: 'json', output: 'json', example: '{}', description: 'Extension', convert: input => input.toUpperCase() };
  registerConversion(custom);
  try {
    assert.equal(convertData(custom.id, 'true'), 'TRUE');
    assert.throws(() => registerConversion(custom), /已存在/);
    assert.throws(() => registerConversion({ ...custom, id: '' }), /无效/);
  } finally { conversionOperations.splice(conversionOperations.indexOf(custom), 1); }
  assert.throws(() => convertData('unknown', '{}'), /未知/);
});

test('Python and Go containers round-trip nested JSON without executing source', () => {
  const samples = [
    {}, [], [{ name: '测试 👋', enabled: true, off: false, missing: null, nested: [1, -2, 0.1, 1e-7, {}, []] }],
    JSON.parse('{"__proto__":{"safe":true},"constructor":"value","quote":"line\\nquote\\\"","text":"import os; os.remove(\\\"file\\\")"}'),
    { separators: '\u2028\u2029\ufeff', escapes: '\0\t\r\b\f', pair: '😀' },
  ];
  for (const sample of samples) {
    const input = JSON.stringify(sample);
    assert.deepEqual(JSON.parse(convertData('python-to-json', convertData('json-to-python', input))), sample);
    assert.deepEqual(JSON.parse(convertData('go-value-to-json', convertData('json-to-go-value', input))), sample);
  }
  assert.equal(Object.prototype.safe, undefined);
});

test('Python literals support comments, quotes, raw/triple strings and numeric bases', () => {
  const input = String.raw`{
    # data only
    'on': True, 'off': False, 'nil': None,
    'numbers': [0x10, -0b11, 0o17, 1_000, .5, -2., 1e-7,],
    'raw': r'C:\new\path', 'triple': """first
second""",
    'escapes': '\x41\u4e2d\U0001f600\101\a\v',
  }`;
  assert.deepEqual(JSON.parse(convertData('python-to-json', input)), { on: true, off: false, nil: null, numbers: [16, -3, 15, 1000, .5, -2, 1e-7], raw: String.raw`C:\new\path`, triple: 'first\nsecond', escapes: 'A中😀A\x07\v' });
  assert.equal(convertData('python-to-json', "{'nested': [True]}", { indent: 4 }), '{\n    "nested": [\n        true\n    ]\n}');
});

test('Go literals support typed and elided containers, comments, raw strings and UTF-8 escapes', () => {
  const input = 'map[string]any{\n /* note */ "items": []map[string]int{{"id": 1}, {"id": 2}}, // trailing\n "nil": nil, "typed": []string{"a", "b"}, "bytes": "\\xe4\\xb8\\xad", "raw": `a\r\nb`, "numbers": []float64{0x10, 077, 0b11, 1_000, .5},\n}';
  assert.deepEqual(JSON.parse(convertData('go-value-to-json', input)), { items: [{ id: 1 }, { id: 2 }], nil: null, typed: ['a', 'b'], bytes: '中', raw: 'a\nb', numbers: [16, 63, 3, 1000, .5] });
  assert.deepEqual(JSON.parse(convertData('go-value-to-json', '[]map[string][]int{{"values": {1,2}}, {"values": nil}}')), [{ values: [1, 2] }, { values: null }]);
});

test('reverse conversion rejects executable expressions, non-string keys and mismatched Go types', () => {
  for (const input of ['dict(a=1)', '[x for x in range(3)]', '{"x": __import__("os")}', '{"x": 1 + 2}', '{1: "x"}', '{1, 2}', '(1, 2)', 'data = {}', '{}; print(1)', '{"x": b"bytes"}', '{"x": float("nan")}', '{"x": "\\ud800"}', '{"x": 0.10000000000000001}', '{"x": 9007199254740993}']) assert.throws(() => parsePythonValue(input), input);
  for (const input of ['map[int]string{1:"x"}', '[]any{run()}', '[]any{1+2}', 'var data = []any{}', '[]string{1}', '[]int{0.5}', '[]uint{-1}', '[]int8{128}', '[]bool{nil}', '[]any{"\\xff"}', '[]any{"\\ud800"}', '[]any{9007199254740993}', '[]any{08}', '[]any{}; run()']) assert.throws(() => parseGoValue(input), input);
  for (const parse of [parsePythonValue, parseGoValue]) {
    assert.throws(() => parse('123'), /根节点/);
  }
  assert.throws(() => parsePythonValue('['.repeat(82) + '0' + ']'.repeat(82)), /嵌套过深/);
  assert.throws(() => parseGoValue('[]any{'.repeat(82) + '0' + '}'.repeat(82)), /嵌套过深/);
  assert.throws(() => parseGoValue('[]'.repeat(82) + 'any{}'), /类型嵌套过深/);
  assert.throws(() => parsePythonValue('[' + '0,'.repeat(100_001) + ']'), /节点过多/);
});

test('JSON and YAML conversions preserve data and defend prototype keys', () => {
  const input = '{"name":"中文 👋","flag":true,"off":false,"zero":0,"nil":null,"empty":[],"object":{},"list":[1,2.5,"yes"],"string":"2024-01-01","__proto__":{"safe":true},"constructor":"value"}';
  const yaml = convertData('json-to-yaml', input);
  assert.deepEqual(JSON.parse(convertData('yaml-to-json', yaml)), JSON.parse(input));
  assert.equal(Object.prototype.safe, undefined);
  assert.match(convertData('json-to-yaml', '{"outer":{"inner":1}}', { indent: 4 }), /outer:\n {4}inner:/);
  assert.match(convertData('yaml-to-json', 'outer:\n  inner: 1', { indent: 4 }), /\n {4}"outer"/);
  for (const input of ['null', 'true', '"hello"', '[1,false,null]', '{}', '[]']) {
    assert.deepEqual(JSON.parse(convertData('yaml-to-json', convertData('json-to-yaml', input))), JSON.parse(input));
  }
});

test('numbers fail before integer rounding, decimal rounding, overflow or underflow', () => {
  for (const input of ['9007199254740993', '-9007199254740992', '1e20', '1e400', '1e-400', '0.10000000000000001', '1.234567890123456789', '9007199254740991.1']) {
    for (const id of ['json-to-yaml', 'json-to-go', 'json-to-xml']) assert.throws(() => convertData(id, input), /精度|安全范围/, id + ': ' + input);
    for (const id of ['json-to-python', 'json-to-go-value']) assert.throws(() => convertData(id, '[{"number":' + input + '}]'), /精度|安全范围/, id + ': ' + input);
  }
  for (const input of ['9007199254740991', '-9007199254740991', '0.1', '1.50', '1e3', '1e-7', '5e-324', '-0']) assert.doesNotThrow(() => parseJson(input), input);
  assert.deepEqual(JSON.parse(convertData('yaml-to-json', convertData('json-to-yaml', '{"large":"9007199254740993","escaped":"quote\\\" 1e400","n":2}'))), { large: '9007199254740993', escaped: 'quote" 1e400', n: 2 });
  assert.throws(() => parseJson('0.' + '0'.repeat(129) + '1'), /过长/);
});

test('Python and Go values recursively render containers and primitives with configurable indentation', () => {
  const input = '{"name":"中文 👋","items":[true,false,null,1,-2,0.1,1e-7,{},[]],"nested":{"x":[{"ok":true}]}}';
  const value = parseJson(input);
  const python = convertData('json-to-python', input);
  assert.equal(python, generatePythonValue(value));
  assert.match(python, /"name": "中文 👋"/);
  assert.match(python, /\n {4}True,\n {4}False,\n {4}None,/);
  assert.match(python, /\n {4}1,\n {4}-2,\n {4}0.1,\n {4}1e-7,/);
  assert.match(python, /\n {4}\{\},\n {4}\[\],/);
  assert.match(generatePythonValue(value, { indent: 4 }), /\n {12}\{\n {16}"ok": True,/);
  const go = convertData('json-to-go-value', input);
  assert.equal(go, generateGoValue(value));
  assert.match(go, /^map\[string\]interface\{\}\{/);
  assert.match(go, /"items": \[\]interface\{\}\{/);
  assert.match(go, /\n {4}true,\n {4}false,\n {4}nil,/);
  assert.match(go, /\n {4}map\[string\]interface\{\}\{\},\n {4}\[\]interface\{\}\{\},/);
  assert.match(generateGoValue(value, { indent: 4 }), /\n {12}map\[string\]interface\{\}\{\n {16}"ok": true,/);
  assert.equal(convertData('json-to-go-value', input, { rootGo: 'ignored root' }), go);
  assert.equal(generatePythonValue({}), '{}\n');
  assert.equal(generatePythonValue([]), '[]\n');
  assert.equal(generateGoValue({}), 'map[string]interface{}{}\n');
  assert.equal(generateGoValue([]), '[]interface{}{}\n');
  assert.equal(generatePythonValue([[{}], []]), '[\n  [\n    {},\n  ],\n  [],\n]\n');
  assert.equal(generateGoValue([[{}], []]), '[]interface{}{\n  []interface{}{\n    map[string]interface{}{},\n  },\n  []interface{}{},\n}\n');
});

test('value generators reject primitive roots and enforce existing data and output guards', () => {
  for (const input of ['null', 'true', 'false', '123', '0.1', '"hello"']) {
    for (const id of ['json-to-python', 'json-to-go-value']) assert.throws(() => convertData(id, input), /根节点必须是对象或数组/);
    for (const generate of [generatePythonValue, generateGoValue]) assert.throws(() => generate(JSON.parse(input)), /根节点必须是对象或数组/);
  }
  for (const generate of [generatePythonValue, generateGoValue]) {
    assert.throws(() => generate({ bad: Infinity }), /数字/);
    assert.throws(() => generate({ bad: 9007199254740992 }), /精度/);
    assert.throws(() => generate({ bad: '\ud800' }), /Unicode/);
    assert.throws(() => generate({ '\udc00': true }), /Unicode/);
    const cycle = []; cycle.push(cycle);
    assert.throws(() => generate(cycle), /循环/);
    assert.ok(generate({ text: '\u0000'.repeat(340_000) }).length > 2_000_000);
  }
  for (const id of ['json-to-python', 'json-to-go-value']) {
    for (const input of ['', '   ', '{', '[1,]', '[{"bad":"\\ud800"}]']) assert.throws(() => convertData(id, input));
    assert.throws(() => convertData(id, '['.repeat(82) + '0' + ']'.repeat(82)), /嵌套过深/);
    assert.throws(() => convertData(id, JSON.stringify(Array(100_001).fill(0))), /节点过多/);
  }
});

function literalFixtures() {
  const keys = ['quote"key', "single'quote", 'back\\slash', 'line\nkey', 'nul\u0000key', 'emoji😀', '\u2028key', '\u2029key', '\ufeffkey', '__proto__', 'constructor', ''];
  const value = Object.fromEntries(keys.map(key => [key, key]));
  value.nested = { items: [true, false, null, {}, [], { text: '中文 👋\n\r\t\b\f\u0000\u0001\u001f\\"\'\u2028\u2029\ufeff' }] };
  value.pythonCode = '"); __import__("os").system("echo injected"); #';
  value.goCode = '"},}; func init() { panic("injected") }; var x = "';
  value.numbers = [9007199254740991, -9007199254740991, 0, 0.1, 1.5, 1e-7, 5e-324];
  return [{}, [], value, [value, [null, true, false, {}, []]], [[{}], []]];
}

test('Python literals round-trip through ast.literal_eval with Unicode, escaping and code-like strings', t => {
  const python = process.platform === 'win32' ? 'python' : 'python3';
  const version = spawnSync(python, ['--version'], { encoding: 'utf8', timeout: 10_000 });
  if (version.error?.code === 'ENOENT') { t.skip('Python 3 is not installed'); return; }
  assert.equal(version.status, 0, version.stderr);
  const fixtures = literalFixtures();
  const sources = fixtures.map((value, index) => convertData('json-to-python', JSON.stringify(value), { indent: index % 2 ? 4 : 2 }));
  const script = 'import ast, json, sys\nsources = json.load(sys.stdin)\nprint(json.dumps([ast.literal_eval(source) for source in sources], ensure_ascii=False))\n';
  const run = spawnSync(python, ['-c', script], { input: JSON.stringify(sources), encoding: 'utf8', timeout: 10_000, env: { ...process.env, PYTHONUTF8: '1' } });
  assert.equal(run.status, 0, run.stderr);
  assert.deepEqual(JSON.parse(run.stdout), fixtures);
});

test('Go map and slice expressions compile as variables and preserve literal data when Go is available', t => {
  const version = spawnSync('go', ['version'], { encoding: 'utf8', timeout: 10_000 });
  if (version.error?.code === 'ENOENT') { t.skip('Go is not installed'); return; }
  assert.equal(version.status, 0, version.stderr);
  const directory = mkdtempSync(join(tmpdir(), 'jstools-go-values-'));
  try {
    const fixtures = literalFixtures();
    const declarations = fixtures.map((value, index) => 'var data' + index + ' = ' + convertData('json-to-go-value', JSON.stringify(value), { indent: index % 2 ? 4 : 2 })).join('\n');
    writeFileSync(join(directory, 'values.go'), 'package generated\n' + declarations);
    const compiled = spawnSync('go', ['tool', 'compile', '-o', join(directory, 'values.o'), 'values.go'], { cwd: directory, encoding: 'utf8', timeout: 10_000 });
    assert.equal(compiled.status, 0, compiled.stdout + compiled.stderr + '\n' + declarations);
    const source = 'package main\nimport ("encoding/json"; "fmt")\n' + declarations + '\nfunc main() {\n values := []interface{}{' + fixtures.map((_, index) => 'data' + index).join(',') + '}\n encoded, err := json.Marshal(values)\n if err != nil { panic(err) }\n fmt.Println(string(encoded))\n}\n';
    writeFileSync(join(directory, 'main.go'), source);
    const run = spawnSync('go', ['run', 'main.go'], { cwd: directory, encoding: 'utf8', timeout: 60_000, env: { ...process.env, GOWORK: 'off', GO111MODULE: 'off', GOCACHE: join(directory, 'cache') } });
    assert.equal(run.status, 0, run.stderr + '\n' + source);
    assert.deepEqual(JSON.parse(run.stdout), fixtures);
  } finally { rmSync(directory, { recursive: true, force: true }); }
});

test('Go inference merges array objects, nested arrays, unions, missing and nullable fields', () => {
  const code = convertData('json-to-go', JSON.stringify({
    users: [
      { id: 1, score: 1, email: 'a', active: true, meta: { count: 1 }, any: 'text' },
      { id: 2, score: 1.5, email: null, meta: { flag: true }, any: 1, added: 3 },
    ],
    matrix: [[1, 2], [3.5]], mixed: [1, 'a'], nullable: [1, null], empty: [], nothing: null,
    entries: [[{ x: 1 }], [{ y: true }]],
  }), { rootGo: 'api response' });
  assert.match(code, /^type APIResponse struct/);
  assert.match(code, /Users \[\]APIResponseUsersItem/);
  assert.match(code, /ID int64/);
  assert.match(code, /Score float64/);
  assert.match(code, /Email \*string/);
  assert.match(code, /Active \*bool .*json:"active,omitempty"/);
  assert.match(code, /Added \*int64 .*json:"added,omitempty"/);
  assert.match(code, /Count \*int64/);
  assert.match(code, /Flag \*bool/);
  assert.match(code, /Any interface\{\}/);
  assert.match(code, /Matrix \[\]\[\]float64/);
  assert.match(code, /Mixed \[\]interface\{\}/);
  assert.match(code, /Nullable \[\]\*int64/);
  assert.match(code, /Empty \[\]interface\{\}/);
  assert.match(code, /Nothing interface\{\}/);
  assert.match(code, /Entries \[\]\[\]APIResponseEntriesItemItem/);
  assert.match(code, /X \*int64/);
  assert.match(code, /Y \*bool/);
  assert.match(convertData('yaml-to-go', 'items:\n  - name: Alice\n  - count: 2'), /Name \*string/);
});

test('Go root arrays, scalars, identifiers and name collisions are valid', () => {
  assert.equal(generateGoStruct([]), 'type Root []interface{}\n');
  assert.equal(generateGoStruct([[1], [2]]), 'type Root [][]int64\n');
  assert.equal(generateGoStruct([null, false]), 'type Root []*bool\n');
  assert.equal(generateGoStruct([1, true]), 'type Root []interface{}\n');
  assert.equal(generateGoStruct(null), 'type Root interface{}\n');
  assert.equal(generateGoStruct(1.5), 'type Root float64\n');
  const roots = generateGoStruct([{ a: 1 }, { b: true }], 'result');
  assert.match(roots, /^type Result \[\]ResultItem/);
  assert.match(roots, /A \*int64/);
  assert.match(roots, /B \*bool/);
  const code = generateGoStruct({ 'a-b': { c: {} }, a_b: {}, a: { b_c: {} }, aB: {}, '9value': 1, '': true, type: 'ok', '中文': 1 });
  assert.match(code, /AB RootAB/);
  assert.match(code, /AB2 RootAB2/);
  assert.match(code, /AB3 RootAB3/);
  assert.match(code, /Field9value int64/);
  assert.match(code, /Field bool/);
  assert.match(code, /Type string/);
  assert.match(code, /Field中文 int64/);
  const names = [...code.matchAll(/^type (\S+)/gm)].map(match => match[1]);
  assert.equal(new Set(names).size, names.length);
  for (const value of ['__', '9test', '中文', '²', 'a-b', 'type', 'url', 'ǰ', '𐐨value']) assert.match(goExportedName(value), /^\p{Lu}[\p{L}\p{Nd}]*$/u, value);
  assert.throws(() => generateGoStruct({ bad: Number.NaN }), /数字/);
  const cycle = {}; cycle.self = cycle;
  assert.throws(() => generateGoStruct(cycle), /循环/);
  assert.throws(() => parseJson('{"x":"\\ud800"}'), /Unicode/);
});

test('XML uses one root, repeated nodes, attributes, escaping and string-valued reverse conversion', () => {
  const xml = jsonToXml('{"name":"A<&>\\\"","items":["one","two"],"nil":null,"empty":[],"node":{"@_id":"x&y","#text":"正文"}}');
  assert.match(xml, /^<root>/);
  assert.match(xml, /A&lt;&amp;&gt;/);
  assert.match(xml, /<items>one<\/items>/);
  assert.match(xml, /<items>two<\/items>/);
  assert.match(xml, /<nil><\/nil>/);
  assert.doesNotMatch(xml, /<empty/);
  assert.match(xml, /id="x&amp;y"/);
  const data = JSON.parse(xmlToJson('<root><id>001</id><big>9007199254740993</big><flag>true</flag><items>one</items><items>two</items><node id="x&amp;y">正文</node></root>'));
  assert.deepEqual(data, { root: { id: '001', big: '9007199254740993', flag: 'true', items: ['one', 'two'], node: { '#text': '正文', '@_id': 'x&y' } } });
  assert.match(jsonToXml('[1,2]'), /<item>1<\/item>/);
  assert.equal(jsonToXml('null'), '<root></root>\n');
  assert.match(jsonToXml('true', { xmlRoot: 'data' }), /^<data>true<\/data>/);
  assert.match(jsonToXml('{"a":{"b":1}}', { indent: 4 }), /\n {4}<a>/);
  const nested = jsonToXml('[[1,2],[3]]');
  assert.match(nested, /<item>\s*<item>1<\/item>/);
  assert.doesNotMatch(nested, /<0>|<1>/);
  const mixed = jsonToXml('{"node":{"#text":"before","child":"after"}}');
  assert.deepEqual(JSON.parse(xmlToJson(mixed)), { root: { node: { child: 'after', '#text': 'before' } } });
  const whitespace = jsonToXml(JSON.stringify({ node: { '@_id': 'a\nb\tc\rd', '#text': 'one\rtwo\nthree\tfour' } }));
  assert.match(whitespace, /&#13;/);
  assert.deepEqual(JSON.parse(xmlToJson(whitespace)).root.node, { '@_id': 'a\nb\tc\rd', '#text': 'one\rtwo\nthree\tfour' });
});

test('malformed or unsafe XML fails explicitly', () => {
  for (const input of ['<root>', '<root><a></root>', '<a/><b/>', '<!DOCTYPE root [<!ENTITY x "boom">]><root>&x;</root>', '<root>\u0000</root>']) assert.throws(() => xmlToJson(input), /XML/);
  for (const input of ['{"bad name":1}', '{"9key":1}', '{"#text":{}}', '{"@_id":[]}', '{"good":"\\u0000"}']) assert.throws(() => jsonToXml(input), /XML/);
  assert.throws(() => jsonToXml('{}', { xmlRoot: 'bad root' }), /XML/);
  for (const entity of ['&nope;', '&#0;', '&#xD800;', '&#1114112;', '&unfinished']) assert.throws(() => xmlToJson('<root>' + entity + '</root>'), /XML/);
  assert.deepEqual(JSON.parse(xmlToJson('<root><![CDATA[&nope;]]><!-- &unknown; --></root>')), { root: '&nope;' });
  assert.deepEqual(JSON.parse(xmlToJson('<root>&#x1F600;&#65;</root>')), { root: '😀A' });
});

test('size, depth, node count and extension output limits protect workspaces', () => {
  assert.throws(() => parseJson('['.repeat(82) + '0' + ']'.repeat(82)), /嵌套过深/);
  assert.throws(() => parseJson(JSON.stringify(Array(100_001).fill(0))), /节点过多/);
  for (const input of ['', '   ', '{', 'undefined', '[1,]']) assert.throws(() => convertData('json-to-yaml', input));
  const extension = { id: 'oversized-output', label: 'Large', input: 'json', output: 'json', example: '{}', description: 'Large', convert: () => 'x'.repeat(2_000_001) };
  registerConversion(extension);
  try { assert.equal(convertData(extension.id, '{}').length, 2_000_001); }
  finally { conversionOperations.splice(conversionOperations.indexOf(extension), 1); }
});

test('generated Go compiles and retains escaped tag keys when Go is available', t => {
  const version = spawnSync('go', ['version'], { encoding: 'utf8', timeout: 10_000 });
  if (version.error?.code === 'ENOENT') { t.skip('Go is not installed'); return; }
  assert.equal(version.status, 0, version.stderr);
  const directory = mkdtempSync(join(tmpdir(), 'jstools-go-'));
  try {
    const keys = ['quote"key', 'tick' + String.fromCharCode(96) + 'key', 'line\nkey', 'back\\slash', 'nul\u0000key', 'emoji😀', '\u2028key', 'a-b', 'a_b', ''];
    const value = Object.fromEntries(keys.map((key, index) => [key, index]));
    const structs = generateGoStruct(value, 'tag test');
    const source = 'package main\nimport ("reflect"; "strconv")\n' + structs + '\nfunc main() {\n typ := reflect.TypeOf(TagTest{})\n expected := []string{' + keys.map(key => JSON.stringify(key)).join(',') + '}\n for i, key := range expected {\n  field := typ.Field(i)\n  for _, kind := range []string{"json", "yaml"} {\n   raw := field.Tag.Get(kind)\n   quoted := strconv.Quote(raw)\n   if raw != key { panic(quoted) }\n  }\n }\n}\n';
    writeFileSync(join(directory, 'tags.go'), source);
    const run = spawnSync('go', ['run', 'tags.go'], { cwd: directory, encoding: 'utf8', timeout: 60_000, env: { ...process.env, GOWORK: 'off', GO111MODULE: 'off', GOCACHE: join(directory, 'cache') } });
    assert.equal(run.status, 0, run.stderr + '\n' + source);
    const fixture = { a: [{ id: 1, note: null }, { flag: true, note: 'x' }], b: [[{ 'a-b': 1 }], [{ a_b: true }]], 'a-b': {}, a_b: {} };
    for (const value of [fixture, [fixture], [[fixture]], [1, null], [], null]) {
      writeFileSync(join(directory, 'types.go'), 'package generated\n' + generateGoStruct(value, 'some root'));
      const compiled = spawnSync('go', ['tool', 'compile', '-o', join(directory, 'types.o'), 'types.go'], { cwd: directory, encoding: 'utf8', timeout: 10_000 });
      assert.equal(compiled.status, 0, compiled.stdout + compiled.stderr);
    }
  } finally { rmSync(directory, { recursive: true, force: true }); }
});

test('large documents and generated literals pass the former character limits without truncation', () => {
  const text = '汉'.repeat(1_000_001);
  const input = JSON.stringify({ text });
  assert.deepEqual(parseJson(input), { text });
  for (const id of ['json-to-python', 'json-to-go-value']) {
    const output = convertData(id, input);
    assert.ok(output.includes(text));
    assert.deepEqual(JSON.parse(convertData(id === 'json-to-python' ? 'python-to-json' : 'go-value-to-json', output)), { text });
  }
});
