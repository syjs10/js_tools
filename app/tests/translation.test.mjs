import assert from 'node:assert/strict';
import { test } from 'node:test';
import { languageName, parseGooglePageResponse, parseTranslationResponse, smartTranslationTarget, validateTranslation } from '../src/translation-model.ts';
import { defaultSettings, validateSettings } from '../src/settings-model.ts';

test('smart translation targets English for Chinese and Chinese for other input', () => {
  assert.equal(smartTranslationTarget('你好世界'), 'en');
  assert.equal(smartTranslationTarget('修复 JSON 工具'), 'en');
  assert.equal(smartTranslationTarget('Hello world'), 'zh-CN');
  assert.equal(smartTranslationTarget('こんにちは'), 'zh-CN');
  assert.equal(languageName('zh'), '简体中文');
});
test('translation preserves all output segments and reports bad responses', () => {
  assert.deepEqual(parseTranslationResponse([[['你好', 'Hello'], ['\n世界', 'world']], null, 'en'], 'zh-CN'), { text: '你好\n世界', detectedLanguage: 'en', targetLanguage: 'zh-CN' });
  for (const response of [null, {}, [[], null, 'en'], [[['']]]]) assert.throws(() => parseTranslationResponse(response, 'en'), /返回/);
});
test('translation validates nonempty input, Unicode character limits and language choices', () => {
  assert.equal(validateTranslation('Hello', 'auto', 'smart'), null);
  assert.equal(validateTranslation('🚀'.repeat(5000), 'en', 'zh-CN'), null);
  assert.match(validateTranslation('🚀'.repeat(5001), 'en', 'zh-CN'), /5000/);
  assert.match(validateTranslation(' \n ', 'auto', 'en'), /先输入/);
  assert.match(validateTranslation('Hello', 'unknown', 'en'), /语言/);
  assert.match(validateTranslation('Hello', 'en', 'auto'), /语言/);
});
test('JSON wrap and translation settings validate persistent defaults', () => {
  const settings = defaultSettings();
  settings.plugins.json = { wrap: true, indent: 4 };
  settings.plugins.translate = { source: 'auto', target: 'smart', autoTranslate: false };
  assert.equal(validateSettings(settings), null);
  settings.plugins.json.wrap = 'yes'; assert.match(validateSettings(settings), /折行/);
  settings.plugins.json.wrap = false;
  settings.plugins.translate.target = 'auto'; assert.match(validateSettings(settings), /语言/);
  settings.plugins.translate.target = 'ja';
  settings.plugins.translate.autoTranslate = 'yes'; assert.match(validateSettings(settings), /自动翻译/);
});
test('compact Google responses preserve detected language and text', () => {
  assert.deepEqual(parseTranslationResponse([['你好', 'en']], 'zh-CN'), { text: '你好', detectedLanguage: 'en', targetLanguage: 'zh-CN' });
  assert.deepEqual(parseTranslationResponse(['hello', 'world'], 'en'), { text: 'hello\nworld', detectedLanguage: null, targetLanguage: 'en' });
});
test('Google page RPC accepts framed responses and preserves line breaks', () => {
  const payload = [null, [[[null, null, null, null, null, [['你好'], ['\n世界']]]]], 'en'];
  const response = JSON.stringify([['wrb.fr', 'MkEWBc', JSON.stringify(payload)], ['di', 33]]);
  assert.deepEqual(parseGooglePageResponse(")]}'\n\n" + response.length + '\n' + response, 'zh-CN'), { text: '你好\n世界', detectedLanguage: 'en', targetLanguage: 'zh-CN' });
  assert.throws(() => parseGooglePageResponse('429 Too Many Requests', 'en'), /无法识别/);
  assert.throws(() => parseGooglePageResponse(JSON.stringify([['wrb.fr', 'MkEWBc', '[]']]), 'en'), /译文/);
});
