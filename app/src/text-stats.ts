export const TEXT_STATS_MAX_LENGTH = 100_000;

export interface TextStats {
  characters: number;
  graphemes: number;
  charactersWithoutWhitespace: number;
  words: number;
  bytes: number;
  lines: number;
  paragraphs: number;
  sentences: number;
  readingSeconds: number;
}

// ES2020's type library predates Segmenter; supported desktop engines provide it.
interface Segment { segment: string; isWordLike?: boolean }
interface Segmenter { segment(text: string): Iterable<Segment> }
type SegmenterConstructor = new (locale?: string, options?: { granularity: 'grapheme' | 'word' | 'sentence' }) => Segmenter;
const SegmenterClass = (Intl as unknown as { Segmenter?: SegmenterConstructor }).Segmenter;
const segmenters = SegmenterClass ? {
  grapheme: new SegmenterClass(undefined, { granularity: 'grapheme' }),
  word: new SegmenterClass(undefined, { granularity: 'word' }),
  sentence: new SegmenterClass(undefined, { granularity: 'sentence' }),
} : null;

export function textStats(text: string, wordsPerMinute = 200): TextStats {
  if (text.length > TEXT_STATS_MAX_LENGTH) throw new RangeError(`文本过长，请控制在 ${TEXT_STATS_MAX_LENGTH.toLocaleString()} 个 UTF-16 单元以内。`);
  if (!Number.isFinite(wordsPerMinute) || wordsPerMinute <= 0) throw new RangeError('阅读速度必须大于 0。');
  if (!segmenters) throw new Error('当前环境不支持 Intl.Segmenter，请升级浏览器或桌面系统。');
  let characters = 0;
  let charactersWithoutWhitespace = 0;
  for (const character of text) {
    characters++;
    if (!/\s/u.test(character)) charactersWithoutWhitespace++;
  }
  let graphemes = 0;
  let words = 0;
  let sentences = 0;
  for (const _segment of segmenters.grapheme.segment(text)) graphemes++;
  for (const segment of segmenters.word.segment(text)) if (segment.isWordLike) words++;
  for (const segment of segmenters.sentence.segment(text)) if (segment.segment.trim()) sentences++;
  const paragraphs = text.split(/(?:\r\n|[\n\r\u2028\u2029])(?:[^\S\r\n\u2028\u2029]*(?:\r\n|[\n\r\u2028\u2029]))+/u).filter(part => part.trim()).length;
  return {
    characters, graphemes, charactersWithoutWhitespace, words,
    bytes: new TextEncoder().encode(text).length,
    lines: text ? text.split(/\r\n|[\r\n\u2028\u2029]/u).length : 0,
    paragraphs, sentences, readingSeconds: Math.ceil(words / wordsPerMinute * 60),
  };
}

export function formatReadingTime(seconds: number): string {
  if (seconds === 0) return '0 秒';
  if (seconds < 60) return `${seconds} 秒`;
  const minutes = Math.floor(seconds / 60);
  return `${minutes} 分钟${seconds % 60 ? ` ${seconds % 60} 秒` : ''}`;
}
