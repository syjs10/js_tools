import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { Worker } from 'node:worker_threads';
import { formatReadingTime, textStats, TEXT_STATS_MAX_LENGTH } from '../src/text-stats.ts';
import { advanceRegexIndex, regexFragments, runRegex, REGEX_MAX_MATCHES } from '../src/regex-model.ts';
import { MARKDOWN_MAX_INPUT_LENGTH, markdownLinkUrl, markdownSanitizeConfig, markdownToHtml, renderMarkdown, sanitizeMarkdownHtml } from '../src/markdown-model.ts';

test('empty and whitespace-only documents have defined word, line and paragraph counts', () => {
  assert.deepEqual(textStats(''), { characters: 0, graphemes: 0, charactersWithoutWhitespace: 0, words: 0, bytes: 0, lines: 0, paragraphs: 0, sentences: 0, readingSeconds: 0 });
  const whitespace = textStats(' \t\r\n\r\n');
  assert.equal(whitespace.characters, 6);
  assert.equal(whitespace.charactersWithoutWhitespace, 0);
  assert.equal(whitespace.words, 0);
  assert.equal(whitespace.paragraphs, 0);
  assert.equal(whitespace.sentences, 0);
  assert.equal(whitespace.lines, 3);
});

test('Unicode code points, graphemes, bytes, CJK words and emoji are distinct metrics', () => {
  const value = 'e\u0301 👨‍👩‍👧‍👦 🇨🇳';
  const stats = textStats(value);
  assert.equal(stats.characters, 13);
  assert.equal(stats.graphemes, 5);
  assert.equal(stats.charactersWithoutWhitespace, 11);
  assert.equal(stats.bytes, Buffer.byteLength(value));
  assert.equal(stats.words, 1);
  assert.equal(textStats('你好世界').words, 2);
  assert.equal(textStats('hello 世界 123').words, 3);
  assert.equal(textStats('👋🚀').words, 0);
  assert.equal(textStats('👋🚀').graphemes, 2);
});

test('line endings, blank-line paragraphs and sentence boundaries support mixed languages', () => {
  const stats = textStats('Hello world. Next sentence!\r\n\t\r\n你好。世界！\r\n');
  assert.equal(stats.lines, 4);
  assert.equal(stats.paragraphs, 2);
  assert.equal(stats.sentences, 4);
  assert.equal(textStats('a\rb\u2028c\n').lines, 4);
  assert.equal(textStats('a\n\n\n b\n\n').paragraphs, 2);
  assert.equal(textStats('a\n b').paragraphs, 1);
});

test('reading time uses a documented speed and bounded text fails before segmentation', () => {
  assert.equal(textStats('word '.repeat(200)).readingSeconds, 60);
  assert.equal(textStats('word '.repeat(200), 100).readingSeconds, 120);
  assert.equal(formatReadingTime(0), '0 秒');
  assert.equal(formatReadingTime(1), '1 秒');
  assert.equal(formatReadingTime(61), '1 分钟 1 秒');
  assert.throws(() => textStats('x'.repeat(TEXT_STATS_MAX_LENGTH + 1)), RangeError);
  for (const speed of [0, -1, Infinity, NaN]) assert.throws(() => textStats('words', speed), RangeError);
});

test('regex groups preserve values, unmatched groups and UTF-16 positions', () => {
  const result = runRegex({ text: '🚀 Alice: 42 Bob: ', pattern: '(?<name>[A-Za-z]+): (\\d+)?', flags: 'gu' });
  assert.equal(result.error, '');
  assert.deepEqual(result.matches, [
    { value: 'Alice: 42', index: 3, end: 12, groups: ['Alice', '42'], namedGroups: { name: 'Alice' } },
    { value: 'Bob: ', index: 13, end: 18, groups: ['Bob', undefined], namedGroups: { name: 'Bob' } },
  ]);
  const emptyGroup = runRegex({ text: 'a', pattern: '(a)()', flags: '' }).matches[0];
  assert.deepEqual(emptyGroup.groups, ['a', '']);
  assert.equal(runRegex({ text: 'a a', pattern: 'a', flags: '' }).matches.length, 1);
});

test('zero-width matching advances through Unicode without skipping the end boundary', () => {
  for (const [flags, indices] of [['g', [0, 1, 2, 3]], ['gu', [0, 2, 3]]]) {
    const result = runRegex({ text: '🚀a', pattern: '(?:)', flags });
    assert.deepEqual(result.matches.map(match => match.index), indices);
    assert.ok(result.matches.every(match => match.value === '' && match.end === match.index));
    assert.equal(result.truncated, false);
  }
  assert.equal(runRegex({ text: '', pattern: '^$', flags: 'gu' }).matches.length, 1);
  assert.equal(advanceRegexIndex('🚀a', 0, true), 2);
  assert.equal(advanceRegexIndex('🚀a', 0, false), 1);
  assert.equal(advanceRegexIndex('a', 1, true), 2);
  assert.deepEqual(runRegex({ text: 'a\nb', pattern: '^|$', flags: 'gm' }).matches.map(match => match.index), [0, 1, 2, 3]);
});

test('global, case-insensitive, multiline, dotall, unicode and sticky flags obey JS semantics', () => {
  assert.equal(runRegex({ text: 'A a', pattern: 'a', flags: 'gi' }).matches.length, 2);
  assert.equal(runRegex({ text: 'a\nb', pattern: '^b', flags: 'm' }).matches[0].index, 2);
  assert.equal(runRegex({ text: 'a\nb', pattern: 'a.b', flags: 's' }).matches[0].value, 'a\nb');
  assert.equal(runRegex({ text: '🚀', pattern: '.', flags: 'gu' }).matches.length, 1);
  assert.equal(runRegex({ text: 'aa ba', pattern: 'a', flags: 'gy' }).matches.length, 2);
  assert.equal(runRegex({ text: 'ba', pattern: 'a', flags: 'y' }).matches.length, 0);
});

test('invalid patterns and flags yield fresh empty results, and all-match collection is bounded', () => {
  for (const [pattern, flags] of [['[', 'g'], ['x', 'gg'], ['x', 'z'], ['x', 'd']]) {
    const result = runRegex({ text: 'xxx', pattern, flags });
    assert.ok(result.error);
    assert.deepEqual(result.matches, []);
    assert.equal(result.truncated, false);
  }
  const request = { text: 'a'.repeat(REGEX_MAX_MATCHES), pattern: 'a', flags: 'g' };
  assert.equal(runRegex(request).truncated, false);
  const limited = runRegex({ ...request, text: request.text + 'a' });
  assert.equal(limited.matches.length, REGEX_MAX_MATCHES);
  assert.equal(limited.truncated, true);
  assert.equal(runRegex({ text: 'abc', pattern: '', flags: 'gu', maxMatches: 2 }).truncated, true);
  for (const maxMatches of [0, 1.5, 1001]) assert.ok(runRegex({ ...request, maxMatches }).error);
  assert.ok(runRegex({ ...request, text: 'a'.repeat(100001) }).error);
  assert.ok(runRegex({ ...request, pattern: 'a'.repeat(2001) }).error);
});

test('highlight fragments preserve text, expose zero-width matches, and never generate HTML', () => {
  for (const [text, pattern] of [['<script>🚀</script>', 'script'], ['🚀a', '(?:)'], ['no matches', 'z']]) {
    const result = runRegex({ text, pattern, flags: 'gu' });
    const fragments = regexFragments(text, result.matches);
    assert.equal(fragments.map(fragment => fragment.text).join(''), text);
    assert.equal(fragments.filter(fragment => fragment.matched).length, result.matches.length);
    assert.equal(fragments.filter(fragment => fragment.empty).length, result.matches.filter(match => !match.value).length);
  }
});

function modelWorker() {
  const url = new URL('../src/regex.worker.ts', import.meta.url).href;
  const worker = new Worker(`
    const { parentPort } = require('node:worker_threads');
    globalThis.postMessage = message => parentPort.postMessage(message);
    import(${JSON.stringify(url)}).then(() => {
      parentPort.on('message', data => globalThis.onmessage({ data }));
      parentPort.postMessage({ ready: true });
    }).catch(error => { throw error; });
  `, { eval: true });
  return worker;
}
function nextMessage(worker) {
  return new Promise((resolve, reject) => { worker.once('message', resolve); worker.once('error', reject); });
}

test('the actual worker can be terminated during catastrophic backtracking and a fresh worker recovers', { timeout: 10000 }, async () => {
  const blocked = modelWorker();
  try {
    assert.deepEqual(await nextMessage(blocked), { ready: true });
    const message = nextMessage(blocked);
    blocked.postMessage({ id: 1, request: { text: 'a'.repeat(5000) + '!', pattern: '(a+)+$', flags: 'g' } });
    const outcome = await Promise.race([message.then(() => 'finished'), new Promise(resolve => setTimeout(() => resolve('timed out'), 200))]);
    assert.equal(outcome, 'timed out');
  } finally { await blocked.terminate(); }
  const recovered = modelWorker();
  try {
    await nextMessage(recovered);
    const message = nextMessage(recovered);
    recovered.postMessage({ id: 2, request: { text: 'abc', pattern: 'b', flags: 'g' } });
    const response = await message;
    assert.equal(response.id, 2);
    assert.equal(response.result.matches[0].index, 1);
  } finally { await recovered.terminate(); }
});

test('Markdown generates GFM tables, fenced code, tasks, emphasis and safe links', () => {
  const html = markdownToHtml('# Title\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n- [x] complete\n- [ ] pending\n\n```js\nconst x = "<tag>";\n```\n\n**bold** ~~old~~ [link](https://example.com/?a=1&b=2)');
  for (const fragment of ['<h1>Title</h1>', '<table>', '<th>A</th>', '<td>2</td>', 'checked="" disabled="" type="checkbox"', '<pre><code', '&lt;tag&gt;', '<strong>bold</strong>', '<del>old</del>', 'href="https://example.com/?a=1&amp;b=2"']) assert.ok(html.includes(fragment), fragment);
});

test('Markdown structure never generates loadable images, executable raw HTML or unsafe hrefs', () => {
  const attacks = [
    '<script>alert(1)</script>', '<img src="https://example.com/track" onerror="alert(1)">',
    '<iframe src="https://example.com"></iframe>', '<svg onload="alert(1)"></svg>',
    '<a href="javascript:alert(1)" onclick="alert(1)">bad</a>',
    '<style>body{background:url(https://example.com/track)}</style>',
    '![tracking](https://example.com/track)', '[bad](javascript:alert%281%29)',
    '[data](data:text/html;base64,PHNjcmlwdD4=)', '[file](file:///etc/passwd)', '[relative](/settings)',
  ];
  for (const attack of attacks) {
    const html = markdownToHtml(attack);
    assert.doesNotMatch(html, /<(?:script|img|iframe|svg|style|object|embed|audio|video)\b/i, attack);
    assert.doesNotMatch(html, /<[^>]+\s(?:on\w+|src|srcset|style)=/i, attack);
    assert.doesNotMatch(html, /href="(?:javascript|data|file):/i, attack);
  }
  assert.match(markdownToHtml('![<tag>](https://example.com/image.png)'), /&lt;tag&gt;/);
});

test('external link normalization accepts only absolute HTTP(S) URLs', () => {
  assert.equal(markdownLinkUrl('https://example.com/path?x=1#part'), 'https://example.com/path?x=1#part');
  assert.equal(markdownLinkUrl('HTTP://EXAMPLE.COM'), 'http://example.com/');
  for (const value of ['javascript:alert(1)', 'data:text/html,test', 'file:///tmp/a', '//example.com', '/path', '#part', 'mailto:a@b.com', ' https://example.com', 'https://exa\nmple.com', 'https://', 'https:\\example.com']) assert.equal(markdownLinkUrl(value), null, value);
});

test('sanitizer policy explicitly excludes remote resources, dangerous attributes and DOM clobbering', () => {
  for (const tag of ['table', 'thead', 'tbody', 'tr', 'th', 'td', 'pre', 'code', 'input']) assert.ok(markdownSanitizeConfig.ALLOWED_TAGS.includes(tag));
  for (const tag of ['img', 'iframe', 'script', 'style', 'svg', 'form', 'object', 'embed']) assert.ok(!markdownSanitizeConfig.ALLOWED_TAGS.includes(tag));
  for (const attribute of ['src', 'srcset', 'style', 'onerror', 'onclick', 'id', 'name']) assert.ok(!markdownSanitizeConfig.ALLOWED_ATTR.includes(attribute));
  assert.equal(markdownSanitizeConfig.ALLOW_DATA_ATTR, false);
  assert.equal(markdownSanitizeConfig.ALLOW_UNKNOWN_PROTOCOLS, false);
  for (const url of ['javascript:alert(1)', 'data:text/html,a', 'file:///a', '//example.com']) assert.equal(markdownSanitizeConfig.ALLOWED_URI_REGEXP.test(url), false);
  // Node has no DOM: never substitute a string-based sanitizer or expose unsafe HTML.
  assert.throws(() => sanitizeMarkdownHtml('<p>hello</p>'), /DOMPurify/);
  assert.throws(() => renderMarkdown('hello'), /DOMPurify/);
  assert.throws(() => markdownToHtml('x'.repeat(MARKDOWN_MAX_INPUT_LENGTH + 1)), RangeError);
});

test('all assigned components compile with the shared v-model and focus/run interface', async () => {
  const { parse, compileScript, compileTemplate } = await import('vue/compiler-sfc');
  for (const name of ['WordCountWorkspace', 'TokenWorkspace', 'RegexWorkspace', 'MarkdownWorkspace']) {
    const filename = new URL(`../src/components/${name}.vue`, import.meta.url);
    const source = await readFile(filename, 'utf8');
    const { descriptor, errors } = parse(source, { filename: filename.pathname });
    assert.deepEqual(errors, []);
    const script = compileScript(descriptor, { id: name });
    const template = compileTemplate({ source: descriptor.template.content, filename: filename.pathname, id: name, compilerOptions: { bindingMetadata: script.bindings } });
    assert.deepEqual(template.errors, []);
    assert.match(script.content, /emits: \["update:modelValue"\]/);
    assert.match(script.content, /__expose\(\{ focus, run, getState \}\)/);
  }
});
