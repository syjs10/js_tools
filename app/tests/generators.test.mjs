import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { mock, test } from 'node:test';
import * as vue from 'vue';
import { compileScript, parse } from 'vue/compiler-sfc';
import ts from 'typescript';
import * as model from '../src/generator-model.ts';

const {
  BASE_MAX_INPUT_LENGTH, HASH_MAX_INPUT_BYTES, UUID_MAX_BATCH, commonBases,
  computeHash, computeHashes, convertBaseInteger, createUuidGenerator,
  formatBaseInteger, formatUuid, generateUuids, hashAlgorithms,
  isValidUuid, parseBaseInteger, utf8ByteLength, uuidV7Timestamp,
} = model;

test('UUID v4 batches have RFC version and variant bits and secure random bytes', () => {
  const secure = mock.method(globalThis.crypto, 'getRandomValues');
  try {
    const values = generateUuids({ count: UUID_MAX_BATCH });
    assert.equal(values.length, 1000);
    assert.equal(new Set(values).size, 1000);
    assert.equal(secure.mock.callCount(), 1000);
    for (const value of values) {
      assert.match(value, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
      assert.equal(isValidUuid(value, 4), true);
      assert.equal(isValidUuid(value, 7), false);
    }
    const compact = generateUuids({ uppercase: true, hyphens: false })[0];
    assert.match(compact, /^[0-9A-F]{12}4[0-9A-F]{3}[89AB][0-9A-F]{15}$/);
    assert.equal(formatUuid(compact), formatUuid(compact).toLowerCase());
    assert.equal(formatUuid(formatUuid(compact), { uppercase: true, hyphens: false }), compact);
  } finally { secure.mock.restore(); }
});

test('UUID v7 preserves Unix milliseconds and sorts within batches, across runs and clock rollback', () => {
  let time = 1_735_689_600_123;
  const generate = createUuidGenerator(() => time);
  const first = generate({ version: 7, count: 1000 });
  assert.deepEqual([...first].sort(), first);
  assert.equal(new Set(first).size, 1000);
  for (const value of first) {
    assert.equal(isValidUuid(value, 7), true);
    assert.equal(uuidV7Timestamp(value), time);
    assert.match(value, /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  }
  const next = generate({ version: 7 })[0];
  assert.ok(next > first.at(-1));
  time -= 500;
  const rollback = generate({ version: 7 })[0];
  assert.ok(rollback > next);
  assert.equal(uuidV7Timestamp(rollback), 1_735_689_600_123);
  time += 501;
  const later = generate({ version: 7, uppercase: true, hyphens: false })[0];
  assert.equal(uuidV7Timestamp(later), time);
  assert.ok(formatUuid(later) > rollback);
});

test('UUID v7 counter overflow advances logical time while retaining RFC bits', () => {
  const secure = mock.method(globalThis.crypto, 'getRandomValues', bytes => bytes.fill(255));
  try {
    const generate = createUuidGenerator(() => 42);
    const values = generate({ version: 7, count: 3 });
    assert.deepEqual(values.map(uuidV7Timestamp), [42, 43, 44]);
    assert.deepEqual([...values].sort(), values);
    assert.equal(values.every(value => isValidUuid(value, 7)), true);
    const end = createUuidGenerator(() => 0xffffffffffff);
    end({ version: 7 });
    assert.throws(() => end({ version: 7 }), /48 位/);
  } finally { secure.mock.restore(); }
});

test('UUID validation rejects malformed values, unsupported versions and non-RFC variants', () => {
  for (const value of [
    '', '00000000-0000-0000-0000-000000000000',
    '00000000-0000-5000-8000-000000000000', '00000000-0000-4000-c000-000000000000',
    '00000000-0000-7000-7000-000000000000', '000000000000-40008000000000000000',
    ' 00000000-0000-4000-8000-000000000000', '00000000-0000-4000-8000-00000000000z',
  ]) {
    assert.equal(isValidUuid(value), false, value);
    assert.throws(() => formatUuid(value), /UUID/);
  }
  for (const count of [0, -1, 1001, 1.5, NaN, Infinity]) assert.throws(() => generateUuids({ count }), /数量/);
  assert.throws(() => generateUuids({ version: 5 }), /版本/);
  assert.throws(() => uuidV7Timestamp(generateUuids()[0]), /v7/);
  for (const time of [-1, 0.5, NaN, Infinity, 0x1000000000000]) {
    assert.throws(() => createUuidGenerator(() => time)({ version: 7 }), /48 位/);
  }
});

test('all four local WASM digests match known empty and abc vectors', async () => {
  const vectors = [
    ['', [
      'd41d8cd98f00b204e9800998ecf8427e',
      'da39a3ee5e6b4b0d3255bfef95601890afd80709',
      'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855',
      'cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e',
    ]],
    ['abc', [
      '900150983cd24fb0d6963f7d28e17f72',
      'a9993e364706816aba3e25717850c26c9cd0d89d',
      'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad',
      'ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f',
    ]],
  ];
  for (const [text, expected] of vectors) {
    const results = await computeHashes(text);
    assert.deepEqual(results.map(row => row.algorithm), hashAlgorithms.map(item => item.id));
    assert.deepEqual(results.map(row => row.value), expected);
    for (const [index, item] of hashAlgorithms.entries()) {
      assert.equal(await computeHash(text, item.id, { uppercase: true }), expected[index].toUpperCase());
    }
  }
});

test('Unicode uses UTF-8 bytes without trimming or normalizing and concurrent hash state is isolated', async () => {
  assert.equal(utf8ByteLength('你好🌍'), 10);
  assert.equal(utf8ByteLength('é'), 2);
  assert.equal(utf8ByteLength('e\u0301'), 3);
  assert.equal(utf8ByteLength('\ud800'), 3);
  const texts = ['你好，世界🌍\n', ' é\n', 'e\u0301', '\ud800', '\0abc', '🌍'.repeat(100_000)];
  const batches = await Promise.all(texts.map(text => computeHashes(text)));
  batches.forEach((results, index) => {
    assert.equal(utf8ByteLength(texts[index]), Buffer.byteLength(texts[index], 'utf8'));
    for (const row of results) assert.equal(row.value, createHash(row.algorithm).update(texts[index], 'utf8').digest('hex'));
  });
  assert.notEqual(await computeHash('é'), await computeHash('e\u0301'));
});

test('hashes reject unsupported algorithms and oversized UTF-8 input, and cancel before or during work', async () => {
  await assert.rejects(computeHashes('abc', []), /算法/);
  await assert.rejects(computeHash('abc', 'constructor'), /算法/);
  await assert.rejects(computeHash('x'.repeat(HASH_MAX_INPUT_BYTES + 1)), /16 MiB/);
  await assert.rejects(computeHash('🌍'.repeat(HASH_MAX_INPUT_BYTES / 4 + 1)), /16 MiB/);
  const before = new AbortController(); before.abort();
  await assert.rejects(computeHash('abc', 'md5', { signal: before.signal }), { name: 'AbortError' });
  const during = new AbortController();
  const task = computeHashes('x'.repeat(2 * 1024 * 1024), undefined, { signal: during.signal });
  setTimeout(() => during.abort(), 0);
  await assert.rejects(task, { name: 'AbortError' });
  assert.equal(await computeHash('abc', 'md5'), '900150983cd24fb0d6963f7d28e17f72');
});

test('integer conversion defaults to decimal and preserves signed values and optional matching prefixes', () => {
  assert.equal(parseBaseInteger(' \n '), null);
  assert.equal(convertBaseInteger(''), null);
  assert.equal(parseBaseInteger('10'), 10n);
  for (const [text, base, expected] of [
    [' -255 ', 10, -255n], ['+000255', 10, 255n], ['-0', 10, 0n],
    ['-0XfF', 16, -255n], ['+0b101', 2, 5n], ['0O777', 8, 511n],
    ['FF', 16, 255n], ['zZ', 36, 1295n], ['101', 2, 5n],
  ]) assert.equal(parseBaseInteger(text, base), expected, text);
  const result = convertBaseInteger('-255', 10, true);
  assert.equal(result.value, -255n);
  assert.deepEqual(result.rows.map(row => row.base), [2, 8, 10, 16]);
  assert.deepEqual(result.rows.map(row => row.value), ['-11111111', '-377', '-255', '-FF']);
  assert.deepEqual(convertBaseInteger('-0').rows.map(row => row.value), ['0', '0', '0', '0']);
});

test('very large integers round-trip exactly across all bases without Number rounding', () => {
  const exact = 9007199254740993n;
  assert.equal(parseBaseInteger(String(exact)), exact);
  assert.equal(convertBaseInteger(String(exact)).rows[3].value, '20000000000001');
  const huge = (1n << 8192n) + (1n << 4096n) + exact;
  for (let base = 2; base <= 36; base++) {
    const value = base <= 4 ? (1n << 4000n) + exact : huge;
    for (const signed of [value, -value]) {
      const encoded = formatBaseInteger(signed, base, true);
      assert.equal(parseBaseInteger(encoded, base), signed, 'base ' + base);
    }
  }
  const atLimit = '9'.repeat(BASE_MAX_INPUT_LENGTH);
  assert.equal(parseBaseInteger(atLimit), BigInt(atLimit));
});

test('base parsing reports invalid digits, numeric syntax, base range, prefix mismatch and size limits', () => {
  for (const base of [1, 37, 2.5, NaN, Infinity]) {
    assert.throws(() => parseBaseInteger('10', base), /2–36/);
    assert.throws(() => formatBaseInteger(1n, base), /2–36/);
  }
  for (const text of ['-', '+', '0x', '-0b', '+0o']) {
    const base = /x/i.test(text) ? 16 : /b/i.test(text) ? 2 : /o/i.test(text) ? 8 : 10;
    assert.throws(() => parseBaseInteger(text, base), /必须包含数字/);
  }
  for (const [text, base] of [['102', 2], ['8', 8], ['g', 16], ['z', 35], ['hello', 10], ['1.5', 10], ['1e3', 10], ['1_000', 10], ['1 0', 10], ['--1', 10], ['１２', 10], ['∞', 36], ['K', 36]]) {
    assert.throws(() => parseBaseInteger(text, base), /不是有效.*进制数字/, text);
  }
  for (const text of ['0xff', '-0b10', '+0o17']) assert.throws(() => parseBaseInteger(text), /前缀.*明确选择/);
  assert.throws(() => parseBaseInteger('0b11', 16), /当前为 16 进制/);
  assert.throws(() => parseBaseInteger('0xff', 36), /前缀/);
  assert.throws(() => parseBaseInteger('0'.repeat(BASE_MAX_INPUT_LENGTH + 1)), /输入过长/);
  assert.throws(() => parseBaseInteger(' '.repeat(BASE_MAX_INPUT_LENGTH + 1)), /输入过长/);
});

// Mount real setup scripts to exercise reactive options, watchers and disposal
// without a browser or extra testing dependencies.
const require = createRequire(import.meta.url);
function loadWorkspace(name, overrides = {}) {
  const filename = new URL('../src/components/' + name + '.vue', import.meta.url);
  const { descriptor, errors } = parse(readFileSync(filename, 'utf8'), { filename: filename.pathname });
  assert.deepEqual(errors, []);
  const script = compileScript(descriptor, { id: name });
  const compiled = ts.transpileModule(script.content, { compilerOptions: { target: ts.ScriptTarget.ES2020, module: ts.ModuleKind.CommonJS } }).outputText;
  const output = { exports: {} };
  const scopedRequire = id => id === '../generator-model' ? { ...model, ...overrides } : require(id);
  new Function('require', 'module', 'exports', compiled)(scopedRequire, output, output.exports);
  return { ...output.exports.default, render: () => null };
}
function mountWorkspace(component, text = '') {
  const renderer = vue.createRenderer({
    createElement: () => ({}), createText: text => ({ text }), createComment: text => ({ text }),
    insert: () => {}, remove: () => {}, setText: () => {}, setElementText: () => {},
    parentNode: () => null, nextSibling: () => null, patchProp: () => {},
  });
  const root = {};
  let instance;
  const emitted = [];
  const update = value => {
    const vnode = vue.h(component, { modelValue: value, 'onUpdate:modelValue': next => emitted.push(next) });
    renderer.render(vnode, root); instance = vnode.component;
  };
  update(text);
  return { get state() { return instance.setupState; }, get api() { return instance.exposed; }, update, emitted, unmount: () => renderer.render(null, root) };
}

test('UUID batch/format options and base custom-input options react locally; text updates emit to the parent', () => {
  const uuid = mountWorkspace(loadWorkspace('UuidWorkspace'));
  try {
    assert.equal(typeof uuid.api.focus, 'function'); assert.equal(typeof uuid.api.run, 'function');
    assert.equal(uuid.state.values.length, 1);
    uuid.state.count = 3; uuid.api.run();
    assert.equal(uuid.state.values.length, 3);
    uuid.state.uppercase = true; uuid.state.hyphens = false;
    assert.match(uuid.state.output, /^[0-9A-F]{32}\n[0-9A-F]{32}\n[0-9A-F]{32}$/);
    uuid.state.count = 0; uuid.api.run(); assert.match(uuid.state.error, /数量/);
    assert.deepEqual(uuid.emitted, []);
  } finally { uuid.unmount(); }
  const base = mountWorkspace(loadWorkspace('BaseConvertWorkspace'), '9007199254740993');
  try {
    assert.equal(typeof base.api.focus, 'function'); assert.equal(typeof base.api.run, 'function');
    assert.equal(base.state.converted.result.value, 9007199254740993n);
    base.state.input = '255'; assert.deepEqual(base.emitted, ['255']);
    base.update('zz'); base.state.selectedBase = 'custom'; base.state.customBase = '36';
    assert.equal(base.state.converted.result.value, 1295n);
    base.state.customBase = '1e1'; assert.match(base.state.converted.error, /2–36/);
    base.state.customBase = '16'; base.update('ff'); base.state.uppercase = true;
    assert.equal(base.state.rows[3].value, 'FF');
    assert.deepEqual(base.emitted, ['255']);
  } finally { base.unmount(); }
});

test('Hash workspace aborts stale requests and ignores stale results and errors, including after unmount', async () => {
  const pending = [];
  const hash = mountWorkspace(loadWorkspace('HashWorkspace', {
    computeHashes: (text, algorithms, options) => new Promise((resolve, reject) => pending.push({ text, algorithms, options, resolve, reject })),
  }), 'first');
  const state = hash.state;
  try {
    assert.equal(typeof hash.api.focus, 'function'); assert.equal(typeof hash.api.run, 'function');
    assert.equal(state.busy, true);
    assert.deepEqual(pending[0].algorithms, hashAlgorithms.map(item => item.id));
    state.input = 'emitted'; assert.deepEqual(hash.emitted, ['emitted']);
    hash.update('你好🌍');
    assert.equal(pending[0].options.signal.aborted, true);
    assert.equal(state.byteCount, 10);
    state.algorithm = 'sha256';
    const current = hash.api.run();
    assert.deepEqual(pending[1].algorithms, ['sha256']);
    pending[1].resolve([{ algorithm: 'sha256', value: 'abcdef' }]); await current;
    pending[0].resolve([{ algorithm: 'md5', value: 'stale' }]); await Promise.resolve();
    assert.deepEqual(state.results, [{ algorithm: 'sha256', value: 'abcdef' }]);
    state.uppercase = true; assert.equal(state.rows[0].value, 'ABCDEF');
    const stale = hash.api.run(); const fresh = hash.api.run();
    pending[2].reject(new Error('stale error')); await stale;
    assert.equal(state.error, ''); assert.equal(state.busy, true);
    pending[3].resolve([{ algorithm: 'sha256', value: 'fresh' }]); await fresh;
    const cancelled = hash.api.run(); state.cancel();
    assert.equal(pending[4].options.signal.aborted, true);
    pending[4].resolve([{ algorithm: 'sha256', value: 'cancelled' }]); await cancelled;
    assert.deepEqual(state.results, []); assert.equal(state.busy, false);
    const disposed = hash.api.run(); hash.unmount();
    assert.equal(pending[5].options.signal.aborted, true);
    pending[5].resolve([{ algorithm: 'sha256', value: 'unmounted' }]); await disposed;
    assert.deepEqual(state.results, []); assert.equal(state.busy, false); assert.equal(state.error, '');
  } finally { hash.unmount(); }
});
