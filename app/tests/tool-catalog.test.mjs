import assert from 'node:assert/strict';
import { test } from 'node:test';
import { tools } from '../src/tools.ts';
import { enabledTools, parseToolUsage, recentTools, recordToolUsage } from '../src/tool-catalog.ts';
import { defaultSettings, validateSettings } from '../src/settings-model.ts';
test('all tools default to enabled and disabled tools disappear from catalog and recents', () => {
  const settings = defaultSettings(); assert.deepEqual(settings.disabledTools, []);
  assert.equal(enabledTools(tools).length, tools.length);
  const available = enabledTools(tools, ['json','hash']);
  assert.equal(available.some(tool => tool.id === 'json' || tool.id === 'hash'), false);
  assert.deepEqual(recentTools(available, [{id:'json',usedAt:20,count:1},{id:'diff',usedAt:10,count:1}]).map(tool=>tool.id), ['diff']);
});
test('recent tools are unique and ordered by last use instead of frequency', () => {
  let usage = recordToolUsage([], 'json', 10); usage = recordToolUsage(usage, 'json', 20); usage = recordToolUsage(usage, 'hash', 30);
  assert.deepEqual(recentTools(tools,usage).map(tool=>tool.id), ['hash','json']);
  usage = recordToolUsage(usage,'json',40); assert.deepEqual(usage.map(item=>item.id), ['json','hash']); assert.equal(usage[0].count,3);
  assert.deepEqual(parseToolUsage(JSON.stringify(usage)),usage);
});
test('broken recent usage cannot break startup and tool settings survive old defaults', () => {
  for(const value of [null,'invalid','{}','null']) assert.deepEqual(parseToolUsage(value),[]);
  assert.deepEqual(parseToolUsage('[{"id":"json","usedAt":1,"count":1},{"id":"json","usedAt":2,"count":1},{"id":"diff","usedAt":3,"count":0}]').map(item=>item.id),['json']);
  assert.equal(validateSettings({...defaultSettings(),disabledTools:['json','hash']}),null);
  assert.match(validateSettings({...defaultSettings(),disabledTools:['json','json']}),/工具/);
});
