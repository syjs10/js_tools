import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EditorState } from '@codemirror/state';
import { yaml, yamlLanguage } from '@codemirror/lang-yaml';
import { foldable, syntaxTree } from '@codemirror/language';
import { formatYaml, parseYaml, yamlDiagnostics, yamlEditorLinter, convertData, MAX_ALIAS_COUNT, MAX_INPUT_LENGTH } from '../src/data-conversion.ts';
import { jsonWrapIndent } from '../src/json-wrap.ts';

const source = '# header\nname: \'JSTools\' # inline\ndefaults: &defaults\n    host: localhost\n    retries: 3\nprofiles:\n    - name: local\n      config: *defaults\nmessage: |\n    first line\n    second line\n# footer\n';

test('YAML formatter keeps comments, scalar styles, block strings, anchors and aliases', () => {
  const formatted = formatYaml(source);
  for (const token of ['# header', '# inline', '# footer', "'JSTools'", '&defaults', '*defaults', 'message: |']) assert.ok(formatted.includes(token), token);
  assert.match(formatted, /defaults: &defaults\n {2}host:/);
  assert.equal(formatYaml(formatted), formatted);
  assert.deepEqual(JSON.parse(convertData('yaml-to-json', formatted)), JSON.parse(convertData('yaml-to-json', source)));
  const four = formatYaml(source, { indent: 4 });
  assert.match(four, /defaults: &defaults\n {4}host:/);
  assert.equal(formatYaml(four, { indent: 4 }), four);
  assert.match(formatYaml('# comment only\n'), /# comment only/);
  assert.equal(formatYaml('large: 9007199254740993'), 'large: 9007199254740993\n');
});

test('conversion expands aliases, discards comments and preserves quoted YAML strings', () => {
  const json = convertData('yaml-to-json', '# comment\nbase: &base {value: 2}\ncopy: *base\nstring: "yes"\ndate: 2024-01-01\n');
  assert.deepEqual(JSON.parse(json), { base: { value: 2 }, copy: { value: 2 }, string: 'yes', date: '2024-01-01' });
  assert.doesNotMatch(json, /comment|&base|\*base/);
  assert.deepEqual(JSON.parse(convertData('yaml-to-json', '"1": value')), { '1': 'value' });
  assert.throws(() => parseYaml('1: value'), /字符串映射键/);
  assert.throws(() => parseYaml('? [a,b]\n: value'), /字符串映射键/);
});

test('duplicate keys, invalid YAML, unknown tags and multiple documents are rejected', () => {
  for (const input of ['a: 1\na: 2', '{a: 1, a: 2}', 'a: [1,', 'a:\n\tb: 1', 'a: !unsupported value', '---\na: 1\n---\nb: 2']) {
    assert.throws(() => formatYaml(input), undefined, input);
    assert.throws(() => convertData('yaml-to-json', input), undefined, input);
    const errors = yamlDiagnostics(input);
    assert.equal(errors.length, 1, input);
    assert.equal(errors[0].severity, 'error');
    assert.ok(errors[0].from >= 0 && errors[0].to <= input.length);
  }
  assert.ok(yamlDiagnostics('a: 1\na: 2')[0].from >= 5);
});

test('alias amplification, cyclic and unknown aliases, depth and size limits are enforced', () => {
  const aliases = 'a: &a value\nb: [' + Array(MAX_ALIAS_COUNT + 1).fill('*a').join(',') + ']';
  const bomb = 'a: &a [x,x,x,x,x,x,x,x,x,x]\nb: &b [*a,*a,*a,*a,*a,*a,*a,*a,*a,*a]\nc: [*b,*b,*b,*b,*b,*b,*b,*b,*b,*b]';
  for (const input of [aliases, bomb, 'a: &a [*a]', 'a: *missing']) {
    assert.throws(() => formatYaml(input), /alias|Alias|别名|引用/);
    assert.throws(() => parseYaml(input), /alias|Alias|别名|引用/);
    assert.equal(yamlDiagnostics(input).length, 1);
  }
  assert.throws(() => formatYaml(' '.repeat(MAX_INPUT_LENGTH + 1)), /输入过长/);
  assert.throws(() => formatYaml('['.repeat(82) + '0' + ']'.repeat(82)), /嵌套过深/);
});

test('YAML to JSON rejects unsafe numbers, non-finite values and imprecise decimals', () => {
  for (const input of ['n: 9007199254740993', 'n: 0xffffffffffffffff', 'n: .inf', 'n: -.inf', 'n: .nan', 'n: 1e400', 'n: 0.10000000000000001']) assert.throws(() => parseYaml(input), /数字|整数|精度|安全/);
  assert.deepEqual(JSON.parse(convertData('yaml-to-json', 'n: "9007199254740993"\nf: 0.1')), { n: '9007199254740993', f: 0.1 });
  assert.throws(() => formatYaml('n: 0.10000000000000001'), /精度/);
  assert.deepEqual(JSON.parse(convertData('yaml-to-json', '%YAML 1.1\n---\n"n": 1_000.5')), { n: 1000.5 });
  assert.throws(() => formatYaml('n: 1e400'), /精度|安全/);
});

test('empty editors are quiet; live linter reports parse errors with bounded positions', async () => {
  for (const doc of ['', '  ', '\n\t\r\n', '# comment\n', '{}', '[1,true]', source]) assert.deepEqual(await yamlEditorLinter({ state: EditorState.create({ doc }) }), []);
  for (const doc of ['a: [', 'a: 1\na: 2', 'a: *missing']) {
    const errors = await yamlEditorLinter({ state: EditorState.create({ doc }) });
    assert.equal(errors.length, 1);
    assert.equal(errors[0].severity, 'error');
  }
  for (const doc of ['', '  ']) assert.throws(() => formatYaml(doc), /先输入/);
});

test('installed YAML language supports nested folding and general whitespace wrap alignment', () => {
  const doc = 'root:\n  child:\n    key: value\n  list:\n    - one\n    - two\n';
  const state = EditorState.create({ doc, extensions: [yaml()] });
  assert.ok(syntaxTree(state).length > 0);
  assert.ok(yamlLanguage);
  assert.ok(foldable(state, 0, doc.indexOf('\n')));
  assert.equal(jsonWrapIndent('    key: a long YAML value', 4), 4);
  assert.equal(jsonWrapIndent('\t  key: value', 4), 6);
  assert.equal(jsonWrapIndent('   ', 4), 0);
});
