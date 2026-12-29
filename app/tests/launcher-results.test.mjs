import assert from 'node:assert/strict';
import { test } from 'node:test';
import { applicationSearchQuery, launcherItemDomId, launcherItemLabel, mergeLauncherItems } from '../src/launcher-model.ts';
import { searchLauncherTools } from '../src/tools.ts';

const app = { id: 'app:/Applications/Chrome.app', kind: 'app', title: 'Chrome', subtitle: '本地应用', url: null, profile: null, score: 1100 };
const bookmark = { id: 'bookmark:Default:1', kind: 'bookmark', title: 'Chrome 文档', subtitle: 'Chrome 书签', url: 'https://example.com', profile: '个人', score: 820 };
const history = { ...bookmark, id: 'history:Default:2', kind: 'history', subtitle: 'Chrome 历史', score: 600 };
test('application lookup is preserved for pinyin and numeric names that also suggest tools', () => {
  for (const input of ['微信', 'weixin', 'wx', 'aida', 'aigo', '2345']) assert.equal(applicationSearchQuery(input), input);
  assert.equal(searchLauncherTools('aida').suggestion.toolId, 'base64');
  assert.equal(searchLauncherTools('2345').suggestion.toolId, 'json');
  assert.equal(applicationSearchQuery('  weixin  '), 'weixin');
  assert.equal(applicationSearchQuery(''), '');
  assert.equal(applicationSearchQuery('微'.repeat(201)), '');
  assert.equal(applicationSearchQuery('🚀'.repeat(200)).length, 400);
});
test('launcher includes the Chrome plugin and apps without Chrome history or bookmarks', () => {
  const merged = mergeLauncherItems(searchLauncherTools('chrome').tools, [history, app, bookmark, app], 'chrome');
  assert.deepEqual(merged.map(item => item.kind), ['tool', 'app']);
  assert.equal(merged[0].tool.id, 'chrome');
  assert.equal(merged[1].id, app.id);
});
test('pasted content keeps recommended tools ahead of local search results', () => {
  const search = searchLauncherTools('https://example.com', true);
  const results = mergeLauncherItems(search.tools, [app, bookmark], 'https://example.com', 'url');
  assert.equal(results[0].kind, 'tool'); assert.equal(results[0].tool.id, 'url');
  assert.equal(results.filter(item => item.kind === 'tool').length, search.tools.length);
  assert.equal(results.some(item => item.kind === 'bookmark'), false);
});
test('result kinds and DOM ids preserve keyboard selection identity', () => {
  assert.equal(launcherItemLabel('app'), '应用'); assert.equal(launcherItemLabel('bookmark'), '书签'); assert.equal(launcherItemLabel('history'), '历史');
  const tool = mergeLauncherItems(searchLauncherTools('json').tools, [], 'json')[0];
  assert.equal(launcherItemDomId(tool), 'tool-json');
  assert.notEqual(launcherItemDomId(bookmark), launcherItemDomId(history));
  assert.equal(launcherItemDomId(app).includes(' '), false);
});
