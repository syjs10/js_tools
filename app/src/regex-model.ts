export const REGEX_MAX_MATCHES = 1_000;
export const REGEX_MAX_INPUT_LENGTH = 100_000;
export const REGEX_MAX_PATTERN_LENGTH = 2_000;
export const REGEX_TIMEOUT_MS = 1_000;
export const regexFlags = [
  { flag: 'g', label: '全部匹配' }, { flag: 'i', label: '忽略大小写' },
  { flag: 'm', label: '多行' }, { flag: 's', label: '点匹配换行' },
  { flag: 'u', label: 'Unicode' }, { flag: 'y', label: '粘连' },
] as const;
export interface RegexRequest { text: string; pattern: string; flags: string; maxMatches?: number }
export interface RegexMatch { value: string; index: number; end: number; groups: (string | undefined)[]; namedGroups: Record<string, string | undefined> }
export interface RegexResult { matches: RegexMatch[]; error: string; truncated: boolean }
export interface RegexFragment { text: string; matched: boolean; index: number; empty: boolean }

export function validateRegexRequest(request: RegexRequest): void {
  if (request.text.length > REGEX_MAX_INPUT_LENGTH) throw new RangeError(`文本过长，最多 ${REGEX_MAX_INPUT_LENGTH.toLocaleString()} 个 UTF-16 单元。`);
  if (request.pattern.length > REGEX_MAX_PATTERN_LENGTH) throw new RangeError(`正则表达式过长，最多 ${REGEX_MAX_PATTERN_LENGTH} 个 UTF-16 单元。`);
  if (/[^gimsuy]/u.test(request.flags)) throw new SyntaxError('无效 flags，仅支持 g、i、m、s、u、y。');
  if (new Set(request.flags).size !== request.flags.length) throw new SyntaxError('无效 flags，不能重复。');
  if (request.maxMatches !== undefined && (!Number.isInteger(request.maxMatches) || request.maxMatches < 1 || request.maxMatches > REGEX_MAX_MATCHES)) throw new RangeError(`匹配上限必须为 1–${REGEX_MAX_MATCHES}。`);
}

export function advanceRegexIndex(text: string, index: number, unicode: boolean): number {
  if (!unicode || index + 1 >= text.length) return index + 1;
  const first = text.charCodeAt(index);
  const second = text.charCodeAt(index + 1);
  return index + (first >= 0xd800 && first <= 0xdbff && second >= 0xdc00 && second <= 0xdfff ? 2 : 1);
}

/** Pure synchronous evaluator. Untrusted patterns must call this inside a terminable worker. */
export function runRegex(request: RegexRequest): RegexResult {
  try {
    validateRegexRequest(request);
    const regex = new RegExp(request.pattern, request.flags);
    const limit = request.maxMatches ?? REGEX_MAX_MATCHES;
    const matches: RegexMatch[] = [];
    let capturedCharacters = 0;
    while (true) {
      const match = regex.exec(request.text);
      if (!match) return { matches, error: '', truncated: false };
      capturedCharacters += match.reduce((count, value) => count + (value?.length ?? 0), 0);
      if (matches.length === limit || capturedCharacters > 500_000) return { matches, error: '', truncated: true };
      matches.push({ value: match[0], index: match.index, end: match.index + match[0].length, groups: match.slice(1), namedGroups: { ...match.groups } });
      if (!regex.global) return { matches, error: '', truncated: false };
      if (!match[0].length) regex.lastIndex = advanceRegexIndex(request.text, regex.lastIndex, regex.unicode);
    }
  } catch (cause) {
    return { matches: [], error: cause instanceof Error ? cause.message : String(cause), truncated: false };
  }
}

export function regexFragments(text: string, matches: readonly RegexMatch[]): RegexFragment[] {
  const fragments: RegexFragment[] = [];
  let cursor = 0;
  for (const [index, match] of matches.entries()) {
    if (match.index > cursor) fragments.push({ text: text.slice(cursor, match.index), matched: false, index: -1, empty: false });
    fragments.push({ text: text.slice(match.index, match.end), matched: true, index, empty: match.index === match.end });
    cursor = match.end;
  }
  if (cursor < text.length) fragments.push({ text: text.slice(cursor), matched: false, index: -1, empty: false });
  return fragments;
}
