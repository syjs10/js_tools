import assert from 'node:assert/strict';
import { test } from 'node:test';
import { defaultSettings, migrateDefaultShortcuts, forever, retentionOptions, shortcutFromEvent, shortcutLabel, validateSettings } from '../src/settings-model.ts';
import { filterClipboard } from '../src/clipboard-model.ts';

test('timestamp settings accept IANA time zones and precise input units', () => {
  const value = defaultSettings();
  for (const timeZone of ['system', 'UTC', 'Asia/Shanghai', 'America/New_York']) {
    for (const unit of ['auto', 'seconds', 'milliseconds', 'nanoseconds']) {
      value.plugins.timestamp = { timeZone, unit };
      assert.equal(validateSettings(value), null);
    }
  }
  for (const timeZone of ['', 'Unknown/Zone', 123]) {
    value.plugins.timestamp = { timeZone }; assert.match(validateSettings(value), /时区/);
  }
  value.plugins.timestamp = { unit: 'microseconds' }; assert.match(validateSettings(value), /单位/);
});

test('shortcut recorder supports modifiers and rejects bare keys, composition and repeats', () => {
  const event = { code: 'KeyV', ctrlKey: false, altKey: true, metaKey: false, shiftKey: false, isComposing: false, repeat: false };
  assert.equal(shortcutFromEvent(event), 'Alt+KeyV');
  assert.equal(shortcutFromEvent({ ...event, altKey: false, metaKey: true, shiftKey: true }), 'Super+Shift+KeyV');
  for (const change of [{ altKey: false }, { code: 'AltLeft' }, { isComposing: true }, { repeat: true }]) assert.equal(shortcutFromEvent({ ...event, ...change }), null);
  assert.equal(shortcutLabel('Super+Shift+KeyV'), '⌘ + Shift + V');
});
test('settings validate separate wake shortcuts and retention choices', () => {
  const value = defaultSettings();
  assert.equal(value.autostart, false);
  value.autostart = true;
  assert.equal(validateSettings(value), null);
  value.clipboard.shortcut = value.wakeShortcut;
  assert.match(validateSettings(value), /不能相同/);
  value.clipboard.shortcut = 'Alt+KeyV';
  for (const option of retentionOptions) { value.clipboard.retention.image = option.value; assert.equal(validateSettings(value), null); }
  assert.equal(forever, 4294967295);
  value.clipboard.retention.image = 2;
  assert.match(validateSettings(value), /保存时间/);
});
test('autostart requires a boolean setting', () => {
  assert.match(validateSettings({ ...defaultSettings(), autostart: 'yes' }), /开机启动/);
  assert.equal(validateSettings({ ...defaultSettings(), autostart: true }), null);
});

test('clipboard capacity supports custom limits and unlimited with integer validation', () => {
  const value = defaultSettings();
  assert.equal(value.clipboard.maxEntries, 200);
  for (const limit of [0, 1, 50, 500, 1000000]) {
    value.clipboard.maxEntries = limit;
    assert.equal(validateSettings(value), null);
  }
  for (const limit of [-1, 1.5, 1000001, NaN, Infinity, '200', undefined]) {
    value.clipboard.maxEntries = limit;
    assert.match(validateSettings(value), /最多条数/);
  }
});

test('independent window shortcut defaults and validation keep wake keys separate', () => {
  const value = defaultSettings();
  assert.equal(value.detachShortcut, 'CmdOrCtrl+Shift+Enter');
  for (const shortcut of ['Super+Shift+KeyN', 'Ctrl+Alt+Digit2', 'Alt+F8']) {
    value.detachShortcut = shortcut; assert.equal(validateSettings(value), null);
  }
  for (const shortcut of ['', 'KeyN', 'Shift+KeyN', 'Super+Super+KeyN', 'Alt+Unknown']) {
    value.detachShortcut = shortcut; assert.match(validateSettings(value), /独立窗口快捷键/);
  }
  value.detachShortcut = value.wakeShortcut;
  assert.match(validateSettings(value), /不能.*相同/);
});
test('media filters distinguish actual images and file references from text', () => {
  const entries = [
    { id: 1, text: 'PNG 图片', kind: 'image', favorite: false },
    { id: 2, text: '/tmp/a.png', kind: 'file', favorite: false },
    { id: 3, text: 'https://example.com/image.png', kind: 'text', favorite: false },
  ];
  assert.deepEqual(filterClipboard(entries, '', 'images').map(entry => entry.id), [1]);
  assert.deepEqual(filterClipboard(entries, '', 'files').map(entry => entry.id), [2]);
  assert.deepEqual(filterClipboard(entries, '', 'links').map(entry => entry.id), [3]);
});

test('new default wake bindings upgrade legacy defaults without overriding custom shortcuts', () => {
  const defaults = defaultSettings();
  assert.equal(defaults.wakeShortcut, 'Alt+Space');
  assert.equal(defaults.clipboard.shortcut, 'CmdOrCtrl+Shift+KeyV');
  const legacy = { ...defaults, wakeShortcut: 'Alt+KeyT', clipboard: { ...defaults.clipboard, shortcut: 'Alt+KeyV' } };
  assert.equal(migrateDefaultShortcuts(legacy), true);
  assert.deepEqual(legacy, defaults);
  assert.equal(migrateDefaultShortcuts(legacy), false);
  const custom = { ...defaults, wakeShortcut: 'Super+KeyJ', clipboard: { ...defaults.clipboard, shortcut: 'Super+Shift+KeyK' } };
  const before = structuredClone(custom);
  assert.equal(migrateDefaultShortcuts(custom), false);
  assert.deepEqual(custom, before);
  legacy.wakeShortcut = 'Alt+KeyT'; legacy.clipboard.shortcut = 'Super+KeyK';
  assert.equal(migrateDefaultShortcuts(legacy), true);
  assert.equal(legacy.clipboard.shortcut, 'Super+KeyK');
});
test('default migration keeps conflicting custom bindings intact', () => {
  const value = defaultSettings(); value.wakeShortcut = 'Alt+KeyT'; value.clipboard.shortcut = 'Alt+Space';
  assert.equal(migrateDefaultShortcuts(value), false);
  assert.equal(validateSettings(value), null);
});
