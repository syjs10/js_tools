import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Text } from '@codemirror/state';
import { Chunk, diff } from '@codemirror/merge';
import { diffStats } from '../src/diff-stats.ts';

function compare(left, right) {
  const a = Text.of(left.split('\n'));
  const b = Text.of(right.split('\n'));
  return diffStats(Chunk.build(a, b), a, b);
}

test('identical and empty texts have no differences', () => {
  for (const value of ['', 'same', '中文 🚀\n\nend\n']) {
    assert.deepEqual(compare(value, value), { chunks: 0, added: 0, removed: 0, precise: true });
  }
});

test('whole document insertion and deletion do not count the empty side as a line', () => {
  assert.deepEqual(compare('', 'hello'), { chunks: 1, added: 1, removed: 0, precise: true });
  assert.deepEqual(compare('hello', ''), { chunks: 1, added: 0, removed: 1, precise: true });
  assert.equal(compare('', 'a\nb').added, 2);
});

test('line insertions at either end exclude unchanged adjacent context', () => {
  assert.equal(compare('a\nb', 'a\nb\nc').added, 1);
  assert.equal(compare('a\nb', 'a\nb\nc').removed, 0);
  assert.equal(compare('a\nb', 'new\na\nb').added, 1);
  assert.equal(compare('a\nb', 'new\na\nb').removed, 0);
  assert.equal(compare('a\nb\nc', 'a\nb').added, 0);
  assert.equal(compare('a\nb\nc', 'a\nb').removed, 1);
});

test('replacement lines and Unicode are counted on both sides', () => {
  assert.deepEqual(compare('name:旧值\nkeep', 'name:新值🚀\nkeep'), { chunks: 1, added: 1, removed: 1, precise: true });
  assert.equal(compare('a\nold\nkeep', 'a\nnew\nmore\nkeep').added, 2);
  assert.equal(compare('a\nold\nkeep', 'a\nnew\nmore\nkeep').removed, 1);
});

test('trailing newline changes are visible and counted', () => {
  assert.equal(compare('same\n', 'same').chunks, 1);
  assert.equal(compare('same\n', 'same').removed, 1);
  assert.equal(compare('same\n', 'same').added, 0);
});

test('diff ranges reconstruct the modified text including whitespace and repeated lines', () => {
  for (const [a, b] of [
    ['a\na\na', 'a\nb\na\na'], ['hello world', 'hello  world'],
    ['中文🚀', '中文🌟'], ['a\nb\nc', 'z\nb\nc\nend'], ['', 'new'],
  ]) {
    let result = a;
    for (const change of [...diff(a, b)].reverse()) {
      result = result.slice(0, change.fromA) + b.slice(change.fromB, change.toB) + result.slice(change.toA);
    }
    assert.equal(result, b);
  }
});
