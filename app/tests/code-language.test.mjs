import assert from 'node:assert/strict';
import { test } from 'node:test';
import { classHighlighter, highlightTree } from '@lezer/highlight';
import { codeLanguage } from '../src/code-language.ts';
import { EditorState } from '@codemirror/state';
import { foldable } from '@codemirror/language';

test('Python and Go languages classify generated literals and fold nested containers', () => {
  for (const [language, source, boolean, empty] of [
    ['python', '{\n "name": "中文", "n": 42, "on": True, "nil": None, "list": [1, 2]\n}', 'True', 'None'],
    ['go', 'map[string]interface{}{\n "name": "中文", "n": 42, "on": true, "nil": nil, "list": []int{1, 2},\n}', 'true', 'nil'],
  ]) {
    const support = codeLanguage(language);
    const tree = support.language.parser.parse(source);
    const tokens = [];
    highlightTree(tree, classHighlighter, (from, to, style) => tokens.push({ text: source.slice(from, to), style }));
    assert.ok(tokens.some(token => token.text === '"中文"' && token.style.includes('string')));
    assert.ok(tokens.some(token => token.text === '42' && token.style.includes('number')));
    assert.ok(tokens.some(token => token.text === boolean && token.style.includes('bool')));
    assert.ok(tokens.some(token => token.text === empty && token.style.includes('keyword')));
    assert.ok(tokens.some(token => token.style.includes('punctuation')));
    const state = EditorState.create({ doc: source, extensions: [support] });
    const line = state.doc.line(1);
    const fold = foldable(state, line.from, line.to);
    assert.ok(fold && fold.from < fold.to, language);
  }
});

test('conversion result languages each supply their own parser and highlighting', () => {
  for (const [language, source] of [['json', '{"name": "中文", "n": 1}'], ['yaml', 'name: 中文\nn: 1'], ['xml', '<root><name>中文</name></root>']]) {
    const tokens = [];
    highlightTree(codeLanguage(language).language.parser.parse(source), classHighlighter, (from, to, style) => tokens.push({ from, to, style }));
    assert.ok(tokens.length, language);
  }
});
