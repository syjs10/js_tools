import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { Worker } from 'node:worker_threads';
import { createModelEncoder, countTokensWithModel } from '../src/model-token-counter.ts';
import { getTokenModel, restoreTokenModel, tokenModels, localTokenizerIds } from '../src/token-models.ts';
import { paintTokenFragments } from '../src/token-paint.ts';
import { countTokens } from '../src/token-counter.ts';
const fixtures = JSON.parse(await readFile(new URL('./fixtures/token-reference.json', import.meta.url), 'utf8'));
const dataFor = async id => ({ tokenizer: JSON.parse(await readFile(new URL('../src/tokenizers/' + id + '.json', import.meta.url), 'utf8')), config: { clean_up_tokenization_spaces: false } });

test('model names map to verified encodings and proprietary models explicitly identify estimates', () => {
  for (const name of ['GPT-5', 'GPT-4.1', 'GPT-4o', 'o1', 'o3', 'o4 mini']) assert.equal(getTokenModel(name).tokenizer, 'o200k_base');
  for (const name of ['GPT-4', 'GPT-4 Turbo', 'GPT-3.5 Turbo', 'text-embedding-3-large']) assert.equal(getTokenModel(name).tokenizer, 'cl100k_base');
  for (const name of ['Qwen3', 'DeepSeek-V4', 'GLM-4.5', 'Kimi-K2-Instruct', 'Llama 3.1', 'Mistral-7B v0.3', 'Hunyuan-7B-Instruct']) assert.equal(getTokenModel(name).accuracy, 'exact');
  for (const name of ['Claude Sonnet', 'Gemini Pro', 'Doubao Pro', 'ERNIE 4.5', 'qwen-plus', 'moonshot-v1']) {
    const model = getTokenModel(name); assert.equal(model.accuracy, 'estimate'); assert.match(model.label, /估算/); assert.ok(model.note);
  }
  assert.equal(new Set(tokenModels.map(model => model.id)).size, tokenModels.length);
  assert.equal(restoreTokenModel({ encoding: 'cl100k_base' }).id, 'cl100k_base');
  assert.equal(restoreTokenModel({ model: 'Qwen3', encoding: 'cl100k_base' }).id, 'Qwen3');
  assert.equal(restoreTokenModel({ model: 'unknown' }).id, 'GPT-5');
});

for (const id of localTokenizerIds) test(id + ': token IDs match official Python/Rust reference fixtures and coloring retains all input', async () => {
  const local = createModelEncoder(id, await dataFor(id));
  for (const fixture of fixtures.filter(item => item.tokenizer === id)) {
    const result = countTokensWithModel(fixture.text, local);
    assert.deepEqual(result.ids, fixture.ids, JSON.stringify(fixture.text));
    assert.equal(result.count, fixture.ids.length);
    assert.equal(result.fragments.map(fragment => fragment.text).join(''), fixture.text);
    assert.equal(result.encoding, id);
    for (const fragment of result.fragments) assert.equal(fixture.text.slice(fragment.start, fragment.end), fragment.text);
    const target = id.startsWith('qwen') ? fixture.text.normalize('NFC') : fixture.text;
    assert.deepEqual(Uint8Array.from(result.tokens.flatMap(token => token.bytes)), new TextEncoder().encode(target));
  }
});

test('NFC normalization groups changed graphemes without modifying original text', async () => {
  const local = createModelEncoder('qwen3', await dataFor('qwen3'));
  const text = 'e\u0301 A\u030a 👨‍👩‍👧‍👦';
  const result = countTokensWithModel(text, local);
  assert.equal(result.normalized, true);
  assert.equal(result.fragments.map(fragment => fragment.text).join(''), text);
  assert.notEqual(new TextDecoder().decode(Uint8Array.from(result.tokens.flatMap(token => token.bytes))), text);
});

test('incremental coloring covers more than 400 fragments, yields between batches and cancels old paint', async () => {
  const result = await countTokens('hello world!\n'.repeat(2000), 'cl100k_base');
  assert.ok(result.fragments.length > 4000);
  const queue = new Map(); let id = 0; let batches = 0; const painted = []; const progress = [];
  const schedule = callback => { queue.set(++id, callback); return id; };
  const unschedule = id => queue.delete(id);
  paintTokenFragments(result.fragments, batch => { assert.ok(batch.length <= 500); painted.push(...batch); batches++; }, done => progress.push(done), schedule, unschedule);
  assert.equal(painted.length, 0);
  while (queue.size) { const [id, callback] = queue.entries().next().value; queue.delete(id); callback(); }
  assert.ok(batches > 8);
  assert.deepEqual(painted, result.fragments);
  assert.equal(progress.at(-1), result.fragments.length);
  let appended = 0;
  const cancel = paintTokenFragments(result.fragments, batch => appended += batch.length, () => {}, schedule, unschedule);
  const [firstId, first] = queue.entries().next().value; queue.delete(firstId); first(); cancel();
  assert.equal(appended, 500); assert.equal(queue.size, 0);
});

test('the dedicated token worker handles official model data and reuses its local encoder', { timeout: 15000 }, async () => {
  const url = new URL('../src/token.worker.ts', import.meta.url).href;
  const worker = new Worker(    'const { parentPort } = require("node:worker_threads"); globalThis.postMessage = value => parentPort.postMessage(value);' +
    'import(' + JSON.stringify(url) + ').then(() => { parentPort.on("message", data => globalThis.onmessage({ data })); parentPort.postMessage({ready:true}); });', { eval: true });
  const message = () => new Promise((resolve, reject) => { worker.once('message', resolve); worker.once('error', reject); });
  try {
    await message();
    for (let id = 1; id <= 2; id++) {
      const response = message();
      worker.postMessage({ id, text: 'hello world', encoding: 'qwen3', data: id === 1 ? await dataFor('qwen3') : undefined });
      const value = await response;
      assert.equal(value.id, id); assert.deepEqual(value.result.ids, [14990, 1879]);
    }
  } finally { await worker.terminate(); }
});
