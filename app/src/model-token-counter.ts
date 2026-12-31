import { Tokenizer } from '@huggingface/tokenizers';
import { Tiktoken } from 'js-tiktoken/lite';
import { createTokenEncoder, countTokensWithEncoder, tokenFragments, type LocalTokenEncoder, type TokenCountResult, type TokenPiece } from './token-counter.ts';
import type { LocalTokenizerId, TokenizerData } from './token-models.ts';
import { textStats } from './text-stats.ts';

export interface ModelEncoder { id: LocalTokenizerId; tokenizer?: Tokenizer; tiktoken?: LocalTokenEncoder; nfc: boolean; metaspace: boolean; added: Set<number> }
export function createModelEncoder(id: LocalTokenizerId, data: TokenizerData): ModelEncoder {
  if (id === 'kimi') {
    const ranks = data.tokenizer as unknown as ConstructorParameters<typeof Tiktoken>[0];
    return { id, tiktoken: createTokenEncoder(new Tiktoken(ranks), ranks), nfc: false, metaspace: false, added: new Set() };
  }
  return { id, tokenizer: new Tokenizer(data.tokenizer, data.config), nfc: data.tokenizer.normalizer?.type === 'NFC', metaspace: id === 'mistral', added: new Set((data.tokenizer.added_tokens ?? []).map((token: { id: number }) => token.id)) };
}
const byteDecoder = new Map<string, number>();
const originalBytes = [...Array.from({ length: 94 }, (_, index) => index + 33), ...Array.from({ length: 12 }, (_, index) => index + 161), ...Array.from({ length: 82 }, (_, index) => index + 174)];
let extra = 256;
for (let byte = 0; byte < 256; byte++) byteDecoder.set(String.fromCodePoint(originalBytes.includes(byte) ? byte : extra++), byte);
function tokenBytes(token: string, id: number, local: ModelEncoder): number[] {
  if (local.added.has(id)) return Array.from(new TextEncoder().encode(token));
  if (local.metaspace) {
    const fallback = /^<0x([0-9A-F]{2})>$/.exec(token);
    return fallback ? [parseInt(fallback[1]!, 16)] : Array.from(new TextEncoder().encode(token.replace(/▁/g, ' ')));
  }
  return Array.from(token, character => {
    const byte = byteDecoder.get(character); if (byte === undefined) throw new Error('模型 Token 的字节解码失败。'); return byte;
  });
}
/** Map NFC byte boundaries back to original UTF-16 offsets, grouping changed graphemes. */
function originalFragments(original: string, normalized: string, tokens: TokenPiece[]) {
  if (original === normalized) return tokenFragments(original, tokens);
  const offsets = new Map<number, number>([[0, 0]]);
  const segmenter = new (Intl as any).Segmenter(undefined, { granularity: 'grapheme' });
  let byteOffset = 0;
  for (const part of segmenter.segment(original) as Iterable<{ segment: string; index: number }>) {
    const source = part.segment; const target = source.normalize('NFC');
    if (source === target) {
      let characterOffset = part.index;
      for (const character of target) { byteOffset += new TextEncoder().encode(character).length; characterOffset += character.length; offsets.set(byteOffset, characterOffset); }
    } else { byteOffset += new TextEncoder().encode(target).length; offsets.set(byteOffset, part.index + source.length); }
  }
  let start = 0; let tokenStart = 0;
  const fragments = [];
  for (let index = 0; index < tokens.length; index++) {
    const end = offsets.get(tokens[index]!.byteEnd); if (end === undefined) continue;
    fragments.push({ text: original.slice(start, end), start, end, tokenStart, tokenEnd: index + 1 }); start = end; tokenStart = index + 1;
  }
  if (start !== original.length || tokenStart !== tokens.length) throw new Error('规范化文本的 Token 边界与原文不一致。');
  return fragments;
}
export function countTokensWithModel(text: string, local: ModelEncoder): TokenCountResult {
  if (local.tiktoken) return { ...countTokensWithEncoder(text, 'o200k_base', local.tiktoken), encoding: local.id };
  const encoded = local.tokenizer!.encode(text, { add_special_tokens: false, truncation: false });
  const normalized = local.nfc ? text.normalize('NFC') : text;
  const bytes = encoded.tokens.map((token, index) => tokenBytes(token, encoded.ids[index]!, local));
  const expected = new TextEncoder().encode(normalized);
  // SentencePiece's initial metaspace is synthetic and is not an input byte.
  if (local.metaspace && bytes.reduce((sum, item) => sum + item.length, 0) === expected.length + 1 && bytes[0]?.[0] === 32) bytes[0]!.shift();
  let byteStart = 0;
  const tokens = encoded.ids.map((id, index) => { const raw = bytes[index]!; const token = { id, bytes: raw, byteStart, byteEnd: byteStart + raw.length }; byteStart = token.byteEnd; return token; });
  let offset = 0;
  for (const token of tokens) for (const byte of token.bytes) if (byte !== expected[offset++]) throw new Error('词表解码与原文不一致，无法显示可靠的 Token 分段。');
  if (offset !== expected.length) throw new Error('模型 Token 字节长度与原文不一致。');
  return { encoding: local.id, ids: encoded.ids, count: encoded.ids.length, tokens, fragments: originalFragments(text, normalized, tokens), stats: textStats(text), normalized: text !== normalized };
}
