import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { mock, test } from 'node:test';
import * as vue from 'vue';
import { compileScript, compileTemplate, parse } from 'vue/compiler-sfc';
import ts from 'typescript';
import * as conversion from '../src/data-conversion.ts';
import * as generators from '../src/generator-model.ts';
import * as markdown from '../src/markdown-model.ts';
import * as regex from '../src/regex-model.ts';
import * as stats from '../src/text-stats.ts';
import * as timestamp from '../src/timestamp-model.ts';
import * as token from '../src/token-counter.ts';
import * as tokenModels from '../src/token-models.ts';
import * as translation from '../src/translation-model.ts';

// Compile and mount the actual components with Vue's runtime. Only platform
// services and editor DOM are stubbed; restoration runs the production setup.
const require = createRequire(import.meta.url);
const names = ['DataConvert', 'WordCount', 'Token', 'Regex', 'Uuid', 'Hash', 'BaseConvert', 'Yaml', 'Markdown', 'Timestamp', 'Translation', 'Chrome'];
const settings = vue.ref({ plugins: { timestamp: { timeZone: 'UTC', unit: 'auto' }, translate: { source: 'auto', target: 'smart', autoTranslate: false }, yaml: { wrap: true } } });
const editor = { setup(_, { expose }) { expose({ focus() {}, replaceContent() {}, selectAll() {} }); return () => null; } };
const modules = {
  '../data-conversion': conversion, '../generator-model': generators,
  '../markdown-model': markdown, '../regex-model': regex, '../text-stats': stats,
  '../timestamp-model': timestamp, '../token-counter': token, '../token-models': tokenModels, './TokenSegments.vue': { default: editor }, '../translation-model': translation,
  '../settings-api': { appSettings: settings },
  '../translation-api': { translateText: async () => { throw new Error('Unexpected translation request'); } },
  '../launcher-api': { searchChromeSources: async () => ({ items: [], warnings: [] }), openLauncherSource: async () => {} },
  '../launcher-model': { launcherItemDomId: item => item.id },
  './JsonEditor.vue': { default: editor }, './YamlEditor.vue': { default: editor }, './CodeEditor.vue': { default: editor },
};
const compiled = new Map(names.map(name => {
  const filename = new URL('../src/components/' + name + 'Workspace.vue', import.meta.url);
  const { descriptor, errors } = parse(readFileSync(filename, 'utf8'), { filename: filename.pathname });
  assert.deepEqual(errors, []);
  const script = compileScript(descriptor, { id: name });
  const template = compileTemplate({ source: descriptor.template.content, filename: filename.pathname, id: name, compilerOptions: { bindingMetadata: script.bindings } });
  assert.deepEqual(template.errors, []);
  const transpile = source => ts.transpileModule(source.replaceAll('import.meta.url', JSON.stringify(filename.href)), { compilerOptions: { target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.CommonJS } }).outputText;
  return [name, { script: transpile(script.content), template: transpile(template.code) }];
}));
function load(name, overrides = {}, template = false) {
  const scopedRequire = id => overrides[id] ?? modules[id] ?? require(id);
  const evaluate = source => {
    const output = { exports: {} };
    new Function('require', 'module', 'exports', source)(scopedRequire, output, output.exports);
    return output.exports;
  };
  const code = compiled.get(name);
  return { ...evaluate(code.script).default, render: template ? evaluate(code.template).render : () => null };
}
function mount(component, text = '', initialState, detached = false) {
  const node = (type, text = '') => ({
    type, tagName: type.toUpperCase(), text, children: [], props: {}, parent: null,
    focus() {}, select() {}, addEventListener() {}, removeEventListener() {},
    get options() { return this.children.filter(child => child.type === 'option'); },
    get multiple() { return Boolean(this.props.multiple); },
  });
  const renderer = vue.createRenderer({
    createElement: type => node(type), createText: text => node('text', text), createComment: text => node('comment', text),
    insert(child, parent, anchor) {
      if (child.parent) child.parent.children.splice(child.parent.children.indexOf(child), 1);
      child.parent = parent;
      const index = anchor ? parent.children.indexOf(anchor) : -1;
      if (index < 0) parent.children.push(child); else parent.children.splice(index, 0, child);
    },
    remove(child) { if (child.parent) child.parent.children.splice(child.parent.children.indexOf(child), 1); },
    setText: (node, text) => { node.text = text; }, setElementText: (node, text) => { node.text = text; node.children = []; },
    parentNode: node => node.parent, nextSibling: node => node.parent?.children[node.parent.children.indexOf(node) + 1] ?? null,
    patchProp: (node, key, _, value) => { node.props[key] = value; },
  });
  const root = node('root');
  const emitted = [];
  let instance;
  const update = value => {
    const vnode = vue.h(component, { modelValue: value, initialState, detached, 'onUpdate:modelValue': next => emitted.push(next) });
    renderer.render(vnode, root); instance = vnode.component;
  };
  update(text);
  return { get state() { return instance.setupState; }, get api() { return instance.exposed; }, update, emitted, root, unmount: () => renderer.render(null, root) };
}
const clone = state => JSON.parse(JSON.stringify(state));
const delay = ms => new Promise(resolve => setTimeout(resolve, ms));

test('all twelve components expose snapshots and their existing focus/run API', () => {
  for (const name of names) {
    const workspace = mount(load(name), '', {});
    let restored;
    try {
      assert.equal(typeof workspace.api.focus, 'function', name);
      if (name !== 'Chrome') assert.equal(typeof workspace.api.run, 'function', name);
      assert.equal(typeof workspace.api.getState, 'function', name);
      assert.deepEqual(clone(workspace.api.getState()), workspace.api.getState(), name);
      restored = mount(load(name), '', clone(workspace.api.getState()));
      assert.deepEqual(restored.api.getState(), workspace.api.getState(), name);
      assert.deepEqual(workspace.emitted, [], name);
      assert.deepEqual(restored.emitted, [], name);
    } finally { workspace.unmount(); restored?.unmount(); }
  }
});

test('data conversion restores operation, root type, and the last result without rerunning', () => {
  const original = mount(load('DataConvert'), '{"id":42}');
  let restored;
  try {
    original.state.operationId = 'json-to-go'; original.state.rootGo = 'Customer'; original.api.run();
    const snapshot = clone(original.api.getState());
    assert.match(snapshot.output, /type Customer struct/);
    restored = mount(load('DataConvert'), '{"id":42}', snapshot);
    assert.deepEqual(restored.api.getState(), snapshot);
    restored.update('{"id":43}'); assert.equal(restored.state.output, '');
    assert.equal(original.state.output, snapshot.output);
    restored.api.run(); assert.match(restored.state.output, /type Customer struct/);
  } finally { original.unmount(); restored?.unmount(); }
});

test('UUID snapshots retain generated values and the last generated version until explicitly run', () => {
  const original = mount(load('Uuid'));
  let restored;
  try {
    original.state.version = 7; original.state.count = 3; original.api.run();
    original.state.uppercase = true; original.state.hyphens = false;
    original.state.version = 4; original.state.count = '';
    const snapshot = clone(original.api.getState());
    const output = original.state.output;
    const secure = mock.method(globalThis.crypto, 'getRandomValues');
    try {
      restored = mount(load('Uuid'), '', snapshot);
      assert.equal(secure.mock.callCount(), 0);
      assert.equal(restored.state.output, output);
      assert.equal(restored.state.generatedVersion, 7);
      snapshot.values[0] = 'invalid';
      const exported = restored.api.getState(); exported.values[0] = 'invalid';
      assert.equal(restored.state.output, output);
      restored.state.count = 2; restored.api.run();
      assert.equal(restored.state.generatedVersion, 4);
      assert.equal(restored.state.values.length, 2);
      assert.notEqual(restored.state.output, output);
      assert.equal(original.state.output, output);
    } finally { secure.mock.restore(); }
  } finally { original.unmount(); restored?.unmount(); }
  const empty = mount(load('Uuid'), '', { values: [] });
  try { assert.deepEqual(empty.state.values, []); } finally { empty.unmount(); }
});

test('regex snapshots copy pattern and flags while the parent owns the input text', () => {
  const original = mount(load('Regex'), 'Alice: 42');
  let restored;
  try {
    original.state.pattern = '(?<name>[A-Za-z]+):\\s*(\\d+)'; original.state.selectedFlags = ['g', 'i'];
    const snapshot = clone(original.api.getState());
    restored = mount(load('Regex'), 'Alice: 42', snapshot);
    assert.deepEqual(restored.api.getState(), snapshot);
    assert.equal(restored.state.text, 'Alice: 42');
    snapshot.selectedFlags.push('s'); restored.api.getState().selectedFlags.push('m');
    assert.deepEqual(restored.state.selectedFlags, ['g', 'i']);
    restored.state.selectedFlags.push('u'); assert.deepEqual(original.state.selectedFlags, ['g', 'i']);
    restored.state.text = 'Bob: 18'; assert.deepEqual(restored.emitted, ['Bob: 18']);
    restored.update('Bob: 18'); assert.equal(restored.state.text, 'Bob: 18');
  } finally { original.unmount(); restored?.unmount(); }
});

test('regex default and restored patterns keep JavaScript regex escapes intact', () => {
  const workspace = mount(load('Regex'), 'Hello world', { pattern: false });
  let restored;
  try {
    const snapshot = clone(workspace.api.getState());
    const slash = String.fromCharCode(92);
    assert.equal(snapshot.pattern, slash + 'b(?<word>' + slash + 'w+)' + slash + 'b');
    restored = mount(load('Regex'), 'Hello world', snapshot);
    const result = regex.runRegex({ text: restored.state.text, pattern: restored.state.pattern, flags: restored.state.flags });
    assert.deepEqual(result.matches.map(match => match.namedGroups.word), ['Hello', 'world']);
  } finally { workspace.unmount(); restored?.unmount(); }
});

test('token encoding and custom integer base restore before recomputing', async () => {
  const tokenWorkspace = mount(load('Token'), '', { encoding: 'cl100k_base', result: { count: 999 } });
  try {
    await tokenWorkspace.api.run();
    assert.equal(tokenWorkspace.state.result.encoding, 'cl100k_base');
    assert.equal(tokenWorkspace.state.result.count, 0);
    assert.deepEqual(tokenWorkspace.api.getState(), { model: 'cl100k_base', encoding: 'cl100k_base' });
  } finally { tokenWorkspace.unmount(); }
  const base = mount(load('BaseConvert'), 'zz', { selectedBase: 'custom', customBase: '36', uppercase: true });
  let restored;
  try {
    restored = mount(load('BaseConvert'), 'zz', clone(base.api.getState()));
    assert.equal(restored.state.converted.result.value, 1295n);
    assert.equal(restored.state.rows[3].value, '50F');
    restored.state.customBase = '16'; restored.update('ff');
    assert.equal(restored.state.rows[3].value, 'FF');
    assert.equal(base.state.converted.result.value, 1295n);
  } finally { base.unmount(); restored?.unmount(); }
});

test('hashes recompute from restored algorithm and case options using the new window text', async () => {
  const first = mount(load('Hash'), 'abc', { algorithm: 'sha256', uppercase: true });
  let restored;
  try {
    await first.api.run();
    restored = mount(load('Hash'), 'abc', clone(first.api.getState()));
    await restored.api.run();
    assert.equal(restored.state.rows.length, 1);
    assert.equal(restored.state.rows[0].value, 'BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD');
    restored.update(''); await restored.api.run();
    assert.equal(restored.state.rows[0].value, 'E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855');
    assert.equal(first.state.input, 'abc');
  } finally { first.unmount(); restored?.unmount(); }
});

test('YAML wrap restores locally; word count, Markdown, and Chrome retain text through props', async () => {
  const originalWorker = globalThis.Worker;
  globalThis.Worker = class {
    terminated = false;
    postMessage(data) { queueMicrotask(() => { if (!this.terminated) this.onmessage?.({ data: { id: data.id, result: stats.textStats(data.text) } }); }); }
    terminate() { this.terminated = true; }
  };
  const yaml = mount(load('Yaml'), 'name: example', { wrap: false });
  const word = mount(load('WordCount'), 'Hello 世界', { stats: { words: 999 } });
  const renders = [];
  const md = mount(load('Markdown', { '../markdown-model': { ...markdown, renderMarkdown: text => { renders.push(text); return markdown.markdownToHtml(text); } } }), '# Fresh', { html: '<p>stale</p>' });
  const chrome = mount(load('Chrome'), 'example');
  try {
    assert.deepEqual(yaml.api.getState(), { wrap: false });
    word.api.run(); await delay(0); assert.equal(word.state.stats.words, 2); assert.deepEqual(word.api.getState(), {});
    md.api.run(); assert.equal(renders.at(-1), '# Fresh'); assert.equal(md.state.html, '<h1>Fresh</h1>\n'); assert.deepEqual(md.api.getState(), {});
    md.update('**New**'); md.api.run(); assert.equal(md.state.html, '<p><strong>New</strong></p>\n');
    assert.equal(chrome.state.query, 'example'); assert.deepEqual(chrome.api.getState(), {});
    chrome.update('updated'); assert.equal(chrome.state.query, 'updated');
    const restored = mount(load('Yaml'), 'name: example', clone(yaml.api.getState()));
    try { restored.state.wrap = true; assert.equal(yaml.state.wrap, false); } finally { restored.unmount(); }
  } finally { yaml.unmount(); word.unmount(); md.unmount(); chrome.unmount(); if (originalWorker) globalThis.Worker = originalWorker; else delete globalThis.Worker; }
});

test('timestamp restores timezone, precision, tab and both calculator modes', () => {
  const snapshot = { zone: 'America/New_York', inputUnit: 'nanoseconds', tab: 'calculator', zoneQuery: 'America', calculatorMode: 'difference', amount: '1.5', shiftUnit: 'hours', direction: -1, end: '2000000000' };
  const workspace = mount(load('Timestamp'), '1000000000', clone(snapshot));
  let restored;
  try {
    assert.deepEqual(workspace.api.getState(), snapshot);
    assert.equal(workspace.state.calculation.difference.nanoseconds, '1000000000');
    restored = mount(load('Timestamp'), '1000000000', clone(workspace.api.getState()));
    restored.state.calculatorMode = 'shift';
    assert.equal(restored.state.calculation.time.nanoseconds, '-5399000000000');
    assert.equal(workspace.state.calculatorMode, 'difference');
    assert.match(restored.state.formatted.standard, /^1969-12-31 19:00:01$/);
  } finally { workspace.unmount(); restored?.unmount(); }
});

test('translation preserves completed results on mount and invalidates on input or language changes', async () => {
  const requests = [];
  const component = load('Translation', { '../translation-api': { translateText: async (text, source, target) => { requests.push({ text, source, target }); return { text: 'new result', detectedLanguage: 'en', targetLanguage: target }; } } });
  const snapshot = { source: 'en', target: 'ja', automatic: true, result: { text: 'こんにちは\n世界', detectedLanguage: 'en', targetLanguage: 'ja' } };
  const original = mount(component, 'Hello\nworld', snapshot);
  let restored;
  try {
    restored = mount(component, 'Hello\nworld', clone(original.api.getState()));
    await delay(760);
    assert.deepEqual(requests, []);
    assert.deepEqual(restored.api.getState(), snapshot);
    snapshot.result.text = 'mutated'; restored.api.getState().result.text = 'mutated';
    assert.equal(restored.state.result.text, 'こんにちは\n世界');
    restored.update('Changed input'); assert.equal(restored.state.result, null);
    await delay(760);
    assert.deepEqual(requests, [{ text: 'Changed input', source: 'en', target: 'ja' }]);
    assert.equal(restored.state.result.text, 'new result');
    assert.equal(original.state.result.text, 'こんにちは\n世界');
    restored.state.target = 'fr'; assert.equal(restored.state.result, null);
  } finally { original.unmount(); restored?.unmount(); }
});

test('malformed snapshot types, enum values, and arrays fall back without unsafe coercion', () => {
  const invalid = {
    operationId: {}, rootGo: [], output: {}, error: {}, status: {}, encoding: 'unknown', pattern: {}, selectedFlags: ['g', 1],
    version: 5, count: Infinity, uppercase: 'yes', hyphens: 0, values: ['invalid-uuid'], generatedVersion: 5,
    algorithm: 'constructor', selectedBase: '37', customBase: {}, wrap: 'false',
    zone: 'invalid/zone', inputUnit: 'minutes', tab: 'missing', zoneQuery: {}, calculatorMode: 'unknown', amount: [], shiftUnit: 'weeks', direction: 0, end: 1,
    source: 'invalid', target: 'auto', automatic: 'yes', result: { text: 'x', detectedLanguage: [], targetLanguage: 'invalid' },
  };
  const expected = {
    DataConvert: { operationId: 'json-to-yaml', rootGo: 'Root', output: '', error: '', status: '' },
    Token: { model: 'GPT-5', encoding: 'o200k_base' }, Regex: { pattern: '\\b(?<word>\\w+)\\b', selectedFlags: ['g', 'u'] },
    Uuid: { version: 4, count: 1, uppercase: false, hyphens: true, generatedVersion: 4, error: '', status: '' },
    Hash: { algorithm: 'all', uppercase: false }, BaseConvert: { selectedBase: '10', customBase: '36', uppercase: false }, Yaml: { wrap: true },
    Timestamp: { zone: 'UTC', inputUnit: 'auto', tab: 'timestamp', zoneQuery: '', calculatorMode: 'shift', amount: '1', shiftUnit: 'days', direction: 1, end: '' },
    Translation: { source: 'auto', target: 'smart', automatic: false, result: null },
  };
  for (const [name, state] of Object.entries(expected)) {
    const workspace = mount(load(name), '', invalid);
    try {
      const actual = workspace.api.getState();
      if (name === 'Uuid') {
        assert.equal(actual.values.length, 1);
        assert.equal(generators.isValidUuid(actual.values[0], 4), true);
        delete actual.values;
      }
      assert.deepEqual(actual, state, name);
    } finally { workspace.unmount(); }
  }
  for (const [name, key, value] of [['Uuid', 'values', new Array(1)], ['Uuid', 'values', [42]], ['Regex', 'selectedFlags', new Array(1)], ['Regex', 'selectedFlags', ['g', 'invalid']]]) {
    const workspace = mount(load(name), '', { [key]: value });
    try {
      if (name === 'Uuid') {
        const values = workspace.api.getState().values;
        assert.equal(values.length, 1);
        assert.equal(generators.isValidUuid(values[0], 4), true);
      } else assert.deepEqual(workspace.api.getState()[key], expected[name][key]);
    } finally { workspace.unmount(); }
  }
});

test('detached footers say Esc closes the window and attached footers retain navigation hints', () => {
  function footerText(node) {
    const text = element => element.text + element.children.map(text).join('');
    return node.type === 'footer' ? text(node) : node.children.map(footerText).join('');
  }
  for (const name of ['Uuid', 'Hash', 'BaseConvert', 'Timestamp', 'Translation', 'Chrome']) {
    for (const detached of [false, true]) {
      const workspace = mount(load(name, {}, true), '', {}, detached);
      try { assert.match(footerText(workspace.root), detached ? /Esc 关闭窗口/ : /Esc 返回/, name); } finally { workspace.unmount(); }
    }
  }
});

test('model switching cancels old workers, ignores stale responses and preserves detached snapshots', async () => {
  const previousWorker = globalThis.Worker; const workers = [];
  globalThis.Worker = class { constructor() { this.terminated = false; workers.push(this); } postMessage(message) { this.message = message; } terminate() { this.terminated = true; } };
  const workspace = mount(load('Token', { '../token-models': { ...tokenModels, loadModelTokenizer: async () => ({ tokenizer: {}, config: {} }) } }), 'hello', { model: 'Qwen3' }, true);
  try {
    await workspace.api.run();
    const first = workers[0]; const stale = first.onmessage; const firstId = first.message.id;
    workspace.state.modelId = 'DeepSeek-V3';
    assert.equal(first.terminated, true);
    await workspace.api.run();
    const second = workers[1];
    stale({ data: { id: firstId, result: { count: 999 } } });
    assert.equal(workspace.state.result, null); assert.equal(workspace.state.pending, true);
    const result = { encoding: 'deepseek-v3', count: 1, ids: [1], tokens: [], fragments: [], stats: stats.textStats('hello') };
    second.onmessage({ data: { id: second.message.id, result } });
    assert.equal(workspace.state.result, result); assert.equal(workspace.state.pending, false);
    assert.deepEqual(workspace.api.getState(), { model: 'DeepSeek-V3', encoding: 'deepseek-v3' });
    await workspace.api.run(); workspace.state.cancel();
    assert.equal(second.terminated, true); assert.equal(workspace.state.pending, false);
    second.onmessage({ data: { id: second.message.id, result } });
    assert.equal(workspace.state.result, null);
  } finally { workspace.unmount(); if (previousWorker === undefined) delete globalThis.Worker; else globalThis.Worker = previousWorker; }
});
