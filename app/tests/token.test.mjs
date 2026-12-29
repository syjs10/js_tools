import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { Worker } from 'node:worker_threads';
import { assertTokenInput, countTokens, loadTokenRanks, tokenEncodings, tokenFragments, TOKEN_MAX_INPUT_LENGTH } from '../src/token-counter.ts';

test('known exact token IDs distinguish both locally bundled encodings', async () => {
  assert.deepEqual((await countTokens('hello world', 'cl100k_base')).ids, [15339, 1917]);
  assert.deepEqual((await countTokens('hello world', 'o200k_base')).ids, [24912, 2375]);
  assert.deepEqual((await countTokens('Hello, world!', 'cl100k_base')).ids, [9906, 11, 1917, 0]);
  assert.deepEqual((await countTokens('Hello, world!', 'o200k_base')).ids, [13225, 11, 2375, 0]);
});

test('literal special-token strings are ordinary text and never throw or become special IDs', async () => {
  for (const encoding of tokenEncodings) {
    const { default: ranks } = await import(`js-tiktoken/ranks/${encoding}`);
    const specialIds = new Set(Object.values(ranks.special_tokens));
    const input = 'before <|endoftext|> <|fim_prefix|> <|fim_middle|> <|fim_suffix|> <|endofprompt|> after';
    const result = await countTokens(input, encoding);
    assert.ok(result.count > 0);
    assert.ok(result.ids.every(id => !specialIds.has(id)));
    assert.equal(result.fragments.map(fragment => fragment.text).join(''), input);
  }
});

test('multilingual and emoji token bytes round-trip as a whole and fragments retain original text', async () => {
  for (const encoding of tokenEncodings) {
    for (const text of ['你好世界！', '🚀👨‍👩‍👧‍👦🇨🇳', 'e\u0301 café 日本語 العربية', '<script>x</script>\r\n\t', '\u0000\ufeff', 'a\ud800b\udc00']) {
      const result = await countTokens(text, encoding);
      const bytes = Uint8Array.from(result.tokens.flatMap(token => token.bytes));
      assert.deepEqual(bytes, new TextEncoder().encode(text), `${encoding}: ${text}`);
      assert.equal(result.fragments.map(fragment => fragment.text).join(''), text);
      assert.equal(result.count, result.ids.length);
      assert.equal(result.stats.bytes, bytes.length);
      assert.equal(result.stats.characters, Array.from(text).length);
      let offset = 0;
      for (const token of result.tokens) {
        assert.equal(token.byteStart, offset);
        offset += token.bytes.length;
        assert.equal(token.byteEnd, offset);
      }
      for (const fragment of result.fragments) {
        assert.equal(text.slice(fragment.start, fragment.end), fragment.text);
        assert.ok(fragment.tokenEnd > fragment.tokenStart);
        const fragmentBytes = Uint8Array.from(result.tokens.slice(fragment.tokenStart, fragment.tokenEnd).flatMap(token => token.bytes));
        assert.deepEqual(fragmentBytes, new TextEncoder().encode(fragment.text));
      }
    }
  }
});

test('split UTF-8 bytes are grouped rather than decoded as replacement characters', async () => {
  const result = await countTokens('👋', 'cl100k_base');
  assert.ok(result.tokens.length > 1);
  assert.equal(result.fragments.length, 1);
  assert.equal(result.fragments[0].text, '👋');
  assert.equal(result.fragments[0].tokenEnd, result.tokens.length);
  const chinese = await countTokens('世', 'cl100k_base');
  assert.equal(chinese.count, 2);
  assert.equal(chinese.fragments[0].text, '世');
  assert.throws(() => tokenFragments('👋', [{ id: 1, bytes: [0xf0], byteStart: 0, byteEnd: 1 }]), /边界/);
});

test('empty input, limits, unsupported encodings and independent results are predictable', async () => {
  const empty = await countTokens('');
  assert.equal(empty.encoding, 'o200k_base');
  assert.equal(empty.count, 0);
  assert.deepEqual(empty.tokens, []);
  assert.deepEqual(empty.fragments, []);
  await assert.rejects(countTokens('a'.repeat(TOKEN_MAX_INPUT_LENGTH + 1)), RangeError);
  await assert.rejects(countTokens('hello', 'invalid'), RangeError);
  assert.doesNotThrow(() => assertTokenInput('a'.repeat(TOKEN_MAX_INPUT_LENGTH), 'cl100k_base'));
  const first = await countTokens('hello world', 'cl100k_base');
  first.tokens[0].bytes[0] = 0;
  first.ids[0] = -1;
  const second = await countTokens('hello world', 'cl100k_base');
  assert.deepEqual(second.ids, [15339, 1917]);
  assert.equal(second.tokens[0].bytes[0], 104);
  assert.equal(second.stats.words, 2);
});

test('the shared local worker handles token requests and reuses cached encodings', { timeout: 10000 }, async () => {
  const url = new URL('../src/regex.worker.ts', import.meta.url).href;
  const worker = new Worker(`
    const { parentPort } = require('node:worker_threads');
    globalThis.postMessage = value => parentPort.postMessage(value);
    import(${JSON.stringify(url)}).then(() => {
      parentPort.on('message', data => globalThis.onmessage({ data }));
      parentPort.postMessage({ ready: true });
    });
  `, { eval: true });
  const message = () => new Promise((resolve, reject) => { worker.once('message', resolve); worker.once('error', reject); });
  try {
    assert.deepEqual(await message(), { ready: true });
    for (let id = 1; id <= 2; id++) {
      const response = message();
      worker.postMessage({ id, task: 'token', text: 'hello world', encoding: 'cl100k_base', ranks: id === 1 ? await loadTokenRanks('cl100k_base') : undefined });
      const value = await response;
      assert.equal(value.id, id);
      assert.deepEqual(value.result.ids, [15339, 1917]);
    }
    // Warm tokenizer first, then verify slow BPE cannot block the controlling thread.
    let finished = false;
    worker.once('message', () => { finished = true; });
    worker.postMessage({ id: 4, task: 'token', text: '你'.repeat(TOKEN_MAX_INPUT_LENGTH), encoding: 'cl100k_base' });
    await new Promise(resolve => setTimeout(resolve, 200));
    assert.equal(finished, false);
    await worker.terminate();
  } finally { await worker.terminate(); }
});

test('the token worker reports input-limit errors without attempting expensive encoding', { timeout: 10000 }, async () => {
  const url = new URL('../src/regex.worker.ts', import.meta.url).href;
  const worker = new Worker(`
    const { parentPort } = require('node:worker_threads');
    globalThis.postMessage = value => parentPort.postMessage(value);
    import(${JSON.stringify(url)}).then(() => {
      parentPort.on('message', data => globalThis.onmessage({ data }));
      parentPort.postMessage({ ready: true });
    });
  `, { eval: true });
  const message = () => new Promise((resolve, reject) => { worker.once('message', resolve); worker.once('error', reject); });
  try {
    await message();
    const response = message();
    worker.postMessage({ id: 3, task: 'token', text: 'x'.repeat(TOKEN_MAX_INPUT_LENGTH + 1), encoding: 'o200k_base' });
    assert.match((await response).error, /UTF-16/);
  } finally { await worker.terminate(); }
});

test('rank imports use installed package subpaths and the tokenizer performs no remote fetch', async () => {
  const source = await readFile(new URL('../src/token-counter.ts', import.meta.url), 'utf8');
  assert.match(source, /import\('js-tiktoken\/lite'\)/);
  for (const encoding of tokenEncodings) assert.ok(source.includes(`import('js-tiktoken/ranks/${encoding}')`));
  assert.doesNotMatch(source, /\bfetch\s*\(|https?:\/\//);
});
