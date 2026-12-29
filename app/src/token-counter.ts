import type { Tiktoken, TiktokenBPE } from 'js-tiktoken/lite';
import { textStats, type TextStats } from './text-stats.ts';

export const TOKEN_MAX_INPUT_LENGTH = 8_000;
export const TOKEN_TIMEOUT_MS = 5_000;
export const tokenEncodings = ['o200k_base', 'cl100k_base'] as const;
export type TokenEncoding = typeof tokenEncodings[number];
export interface TokenPiece { id: number; bytes: number[]; byteStart: number; byteEnd: number }
export interface TokenFragment { text: string; start: number; end: number; tokenStart: number; tokenEnd: number }
export interface TokenCountResult {
  encoding: TokenEncoding; ids: number[]; count: number;
  tokens: TokenPiece[]; fragments: TokenFragment[]; stats: TextStats;
}
export interface LocalTokenEncoder { encoder: Tiktoken; base64Tokens: string[]; bytes: Map<number, number[]> }
const encoders = new Map<TokenEncoding, Promise<LocalTokenEncoder>>();

export function assertTokenInput(text: string, encoding: TokenEncoding): void {
  if (!tokenEncodings.includes(encoding)) throw new RangeError('不支持的 Token 编码。');
  if (text.length > TOKEN_MAX_INPUT_LENGTH) throw new RangeError(`为保持界面响应，请将文本控制在 ${TOKEN_MAX_INPUT_LENGTH.toLocaleString()} 个 UTF-16 单元以内。`);
}

export async function loadTokenRanks(encoding: TokenEncoding): Promise<TiktokenBPE> {
  if (!tokenEncodings.includes(encoding)) throw new RangeError('不支持的 Token 编码。');
  const { default: ranks } = await (encoding === 'o200k_base' ? import('js-tiktoken/ranks/o200k_base') : import('js-tiktoken/ranks/cl100k_base'));
  return ranks;
}

export function createTokenEncoder(encoder: Tiktoken, ranks: TiktokenBPE): LocalTokenEncoder {
  // Read the package's bundled rank format, never internal tokenizer fields.
  const base64Tokens: string[] = [];
  for (const line of ranks.bpe_ranks.split('\n')) {
    if (!line) continue;
    const [, offset, ...tokens] = line.split(' ');
    for (let index = 0; index < tokens.length; index++) base64Tokens[Number(offset) + index] = tokens[index]!;
  }
  return { encoder, base64Tokens, bytes: new Map<number, number[]>() };
}

async function localEncoder(encoding: TokenEncoding): Promise<LocalTokenEncoder> {
  let pending = encoders.get(encoding);
  if (!pending) {
    pending = (async () => {
      const [{ Tiktoken: Encoder }, ranks] = await Promise.all([
        import('js-tiktoken/lite'),
        loadTokenRanks(encoding),
      ]);
      return createTokenEncoder(new Encoder(ranks), ranks);
    })();
    encoders.set(encoding, pending);
    void pending.catch(() => { encoders.delete(encoding); });
  }
  return pending;
}

/** Group tokens until a complete UTF-8 character boundary; never decode individual tokens. */
export function tokenFragments(text: string, tokens: readonly TokenPiece[]): TokenFragment[] {
  const boundaries = new Map<number, number>([[0, 0]]);
  const encoder = new TextEncoder();
  let byteOffset = 0;
  let characterOffset = 0;
  for (const character of text) {
    byteOffset += encoder.encode(character).length;
    characterOffset += character.length;
    boundaries.set(byteOffset, characterOffset);
  }
  const fragments: TokenFragment[] = [];
  let start = 0;
  let tokenStart = 0;
  for (let index = 0; index < tokens.length; index++) {
    const end = boundaries.get(tokens[index]!.byteEnd);
    if (end === undefined) continue;
    fragments.push({ text: text.slice(start, end), start, end, tokenStart, tokenEnd: index + 1 });
    start = end;
    tokenStart = index + 1;
  }
  if (start !== text.length || tokenStart !== tokens.length) throw new Error('Token 字节边界与原文不一致。');
  return fragments;
}

export async function countTokens(text: string, encoding: TokenEncoding = 'o200k_base'): Promise<TokenCountResult> {
  assertTokenInput(text, encoding);
  if (!text) return { encoding, ids: [], count: 0, tokens: [], fragments: [], stats: textStats(text) };
  const local = await localEncoder(encoding);
  return countTokensWithEncoder(text, encoding, local);
}

/** Synchronous core for the worker, whose ranks arrive from a lazy local app import. */
export function countTokensWithEncoder(text: string, encoding: TokenEncoding, local: LocalTokenEncoder): TokenCountResult {
  assertTokenInput(text, encoding);
  const stats = textStats(text);
  // Both lists empty means literal special-token strings are ordinary text.
  const ids = local.encoder.encode(text, [], []);
  let byteStart = 0;
  const tokens = ids.map(id => {
    let bytes = local.bytes.get(id);
    if (!bytes) {
      const base64 = local.base64Tokens[id];
      if (base64 === undefined) throw new Error(`找不到 Token ${id} 的本地字节。`);
      bytes = Array.from(atob(base64), character => character.charCodeAt(0));
      local.bytes.set(id, bytes);
    }
    const byteEnd = byteStart + bytes.length;
    const token = { id, bytes: [...bytes], byteStart, byteEnd };
    byteStart = byteEnd;
    return token;
  });
  return { encoding, ids, count: ids.length, tokens, fragments: tokenFragments(text, tokens), stats };
}
