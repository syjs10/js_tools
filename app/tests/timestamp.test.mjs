import assert from 'node:assert/strict';
import { test } from 'node:test';
import {
  defaultTimeZone, formatTimestamp, parseTimestamp, shiftTimestamp,
  timestampDifference, timestampUnits, timeZoneOffsetLabel, timeZones,
} from '../src/timestamp-model.ts';

const SECOND = 1_000_000_000n;
const MAX = 8_640_000_000_000_000_000_000n;

test('Shanghai and UTC interpret local dates separately, while explicit offsets identify an instant', () => {
  const instant = 1_704_067_200n * SECOND;
  assert.equal(parseTimestamp('2024-01-01 08:00', 'Asia/Shanghai'), instant);
  assert.equal(parseTimestamp('2024-01-01 00:00:00', 'UTC'), instant);
  assert.equal(parseTimestamp('2024-01-01T08:00:00+08:00', 'America/New_York'), instant);
  assert.equal(parseTimestamp('2024-01-01T08:00:00+0800', 'UTC'), instant);
  assert.equal(parseTimestamp('2024-01-01T00:00:00Z', 'Asia/Shanghai'), instant);
  assert.equal(formatTimestamp(instant, 'Asia/Shanghai').standard, '2024-01-01 08:00:00');
  assert.equal(formatTimestamp(instant, 'UTC').standard, '2024-01-01 00:00:00');
  assert.equal(timeZoneOffsetLabel('Asia/Shanghai', instant), 'UTC+08:00');
  assert.equal(timeZoneOffsetLabel('UTC', instant), 'UTC+00:00');
  assert.equal(timeZoneOffsetLabel('Asia/Kolkata', instant), 'UTC+05:30');
});

test('19-digit nanoseconds survive every exact round trip without Number rounding', () => {
  const ns = 1_704_067_200_123_456_789n;
  assert.equal(parseTimestamp('1704067200123456789', 'Asia/Shanghai'), ns);
  assert.deepEqual(formatTimestamp(ns, 'Asia/Shanghai'), {
    seconds: '1704067200', milliseconds: '1704067200123', nanoseconds: '1704067200123456789',
    standard: '2024-01-01 08:00:00', standardMilliseconds: '2024-01-01 08:00:00.123',
    standardNanoseconds: '2024-01-01 08:00:00.123456789', iso: '2024-01-01T00:00:00.123456789Z',
  });
  for (const zone of ['UTC', 'Asia/Shanghai', 'America/New_York', 'Pacific/Auckland']) {
    const result = formatTimestamp(ns, zone);
    assert.equal(parseTimestamp(result.nanoseconds, zone, 'nanoseconds'), ns);
    assert.equal(parseTimestamp(result.standardNanoseconds, zone), ns);
    assert.equal(parseTimestamp(result.iso, zone), ns);
  }
});

test('automatic unit boundaries and explicit units disambiguate old and short timestamps', () => {
  for (const [input, expected] of [
    ['0', 0n], ['+1704067200', 1_704_067_200n * SECOND],
    ['9999999999', 9_999_999_999n * SECOND],
    ['10000000000', 10_000_000_000n * 1_000_000n],
    ['9999999999999', 9_999_999_999_999n * 1_000_000n],
    ['10000000000000', 10_000_000_000_000n],
    ['-1704067200123', -1_704_067_200_123n * 1_000_000n],
    ['00000000000000000001', SECOND],
  ]) assert.equal(parseTimestamp(input, 'UTC'), expected, input);
  assert.equal(parseTimestamp('1', 'UTC', 'seconds'), SECOND);
  assert.equal(parseTimestamp('1', 'UTC', 'milliseconds'), 1_000_000n);
  assert.equal(parseTimestamp('1', 'UTC', 'nanoseconds'), 1n);
  assert.equal(parseTimestamp('1704067200123', 'UTC', 'seconds'), 1_704_067_200_123n * SECOND);
  assert.equal(parseTimestamp('1704067200.123456789', 'UTC'), 1_704_067_200_123_456_789n);
  assert.equal(parseTimestamp('1.000001', 'UTC', 'milliseconds'), 1_000_001n);
  assert.equal(parseTimestamp('1.000', 'UTC', 'nanoseconds'), 1n);
  assert.equal(parseTimestamp('  \n ', 'UTC'), null);
});

test('negative timestamps floor converted units and retain positive calendar fractions', () => {
  assert.deepEqual(formatTimestamp(-1n, 'UTC'), {
    seconds: '-1', milliseconds: '-1', nanoseconds: '-1', standard: '1969-12-31 23:59:59',
    standardMilliseconds: '1969-12-31 23:59:59.999',
    standardNanoseconds: '1969-12-31 23:59:59.999999999', iso: '1969-12-31T23:59:59.999999999Z',
  });
  for (const ns of [-1n, -1_000_001n, -SECOND, -SECOND - 1n, -123_456_789n]) {
    const result = formatTimestamp(ns, 'Asia/Shanghai');
    assert.equal(parseTimestamp(result.iso, 'UTC'), ns);
    assert.equal(parseTimestamp(result.standardNanoseconds, 'Asia/Shanghai'), ns);
  }
  assert.equal(parseTimestamp('-0.000000001', 'UTC', 'seconds'), -1n);
  assert.equal(parseTimestamp('-0.000001', 'UTC', 'milliseconds'), -1n);
  assert.equal(parseTimestamp('1969-12-31T23:59:59.876543211Z', 'UTC'), -123_456_789n);
});

test('strict Gregorian dates reject rollovers, invalid times and malformed offsets', () => {
  assert.equal(parseTimestamp('2024-02-29T00:00:00Z', 'UTC'), 1_709_164_800n * SECOND);
  assert.equal(formatTimestamp(parseTimestamp('2000-02-29 00:00', 'UTC'), 'UTC').standard, '2000-02-29 00:00:00');
  for (const input of [
    '2023-02-29 12:00', '1900-02-29 12:00', '2024-04-31T12:00:00Z',
    '2024-00-01 00:00', '2024-13-01 00:00', '2024-01-00 00:00',
    '2024-01-32 00:00', '2024-01-01 24:00', '2024-01-01 23:60',
    '2024-01-01 23:59:60', '2024-01-01T00:00:00+24:00', '2024-01-01T00:00:00+08:60',
    '2024-01-01', '2024/01/01 00:00', '2024-1-1 00:00',
    '2024-01-01T00:00:00.1234567890Z', '2024-01-01 00:00.1',
    '1e9', 'NaN', 'Infinity', '1,000', 'not a date', '-000000-01-01T00:00:00Z',
  ]) assert.throws(() => parseTimestamp(input, 'UTC'), RangeError, input);
  assert.throws(() => parseTimestamp('0.0000000001', 'UTC', 'seconds'), /纳秒/);
  assert.throws(() => parseTimestamp('0.1', 'UTC', 'nanoseconds'), /纳秒/);
});

test('New York normal dates and instant-specific offsets respect winter and summer DST', () => {
  for (const [local, utc, offset] of [
    ['2024-01-15 12:34:56.123456789', '2024-01-15T17:34:56.123456789Z', 'UTC-05:00'],
    ['2024-07-15 12:34:56.123456789', '2024-07-15T16:34:56.123456789Z', 'UTC-04:00'],
    ['2024-03-10 01:59:59.999999999', '2024-03-10T06:59:59.999999999Z', 'UTC-05:00'],
    ['2024-03-10 03:00:00', '2024-03-10T07:00:00Z', 'UTC-04:00'],
  ]) {
    const ns = parseTimestamp(utc, 'UTC');
    assert.equal(parseTimestamp(local, 'America/New_York'), ns);
    assert.equal(formatTimestamp(ns, 'America/New_York').iso, utc.replace(/00Z$/, '00.000000000Z'));
    assert.equal(timeZoneOffsetLabel('America/New_York', ns), offset);
  }
});

test('DST gaps fail, folds require an explicit offset, and offsets resolve both occurrences', () => {
  assert.throws(() => parseTimestamp('2024-03-10 02:30:00', 'America/New_York'), /不存在/);
  assert.throws(() => parseTimestamp('2024-11-03 01:30:00.123456789', 'America/New_York'), /歧义.*请指定.*偏移/);
  const first = parseTimestamp('2024-11-03T01:30:00.123456789-04:00', 'America/New_York');
  const second = parseTimestamp('2024-11-03T01:30:00.123456789-05:00', 'America/New_York');
  assert.equal(second - first, 3600n * SECOND);
  assert.equal(formatTimestamp(first, 'America/New_York').standardNanoseconds, '2024-11-03 01:30:00.123456789');
  assert.equal(formatTimestamp(second, 'America/New_York').standardNanoseconds, '2024-11-03 01:30:00.123456789');
  assert.equal(timeZoneOffsetLabel('America/New_York', first), 'UTC-04:00');
  assert.equal(timeZoneOffsetLabel('America/New_York', second), 'UTC-05:00');
  assert.equal(parseTimestamp('2024-03-10T02:30:00-05:00', 'America/New_York'),
    parseTimestamp('2024-03-10T07:30:00Z', 'UTC'));
});

test('timezone inversion handles half-hour DST, quarter-hour offsets and skipped calendar days', () => {
  assert.throws(() => parseTimestamp('2024-10-06 02:15:00', 'Australia/Lord_Howe'), /不存在/);
  assert.throws(() => parseTimestamp('2024-04-07 01:45:00', 'Australia/Lord_Howe'), /歧义/);
  assert.equal(parseTimestamp('2024-04-07T01:45:00+10:30', 'Australia/Lord_Howe'),
    parseTimestamp('2024-04-06T15:15:00Z', 'UTC'));
  assert.throws(() => parseTimestamp('2011-12-30 12:00:00', 'Pacific/Apia'), /不存在/);
  const kathmandu = parseTimestamp('2024-01-01 00:00:00', 'Asia/Kathmandu');
  assert.equal(kathmandu, parseTimestamp('2023-12-31T18:15:00Z', 'UTC'));
  assert.equal(timeZoneOffsetLabel('Asia/Kathmandu', kathmandu), 'UTC+05:45');
});

test('Date limits, expanded ISO years and years 0–99 format or throw deterministically', () => {
  for (const ns of [-MAX, -MAX + 1n, MAX - 1n, MAX]) {
    const result = formatTimestamp(ns, 'UTC');
    assert.equal(parseTimestamp(result.iso, 'UTC'), ns);
    assert.equal(parseTimestamp(result.standardNanoseconds, 'UTC'), ns);
    assert.equal(timeZoneOffsetLabel('UTC', ns), 'UTC+00:00');
  }
  assert.equal(formatTimestamp(MAX, 'Asia/Shanghai').standard, '+275760-09-13 08:00:00');
  assert.equal(parseTimestamp('+275760-09-13 08:00:00', 'Asia/Shanghai'), MAX);
  for (const ns of [-MAX, -MAX + 1n, MAX - 1n, MAX]) {
    for (const zone of ['Asia/Shanghai', 'America/New_York', 'Pacific/Auckland']) {
      const result = formatTimestamp(ns, zone);
      assert.equal(parseTimestamp(result.iso, 'UTC'), ns);
      assert.equal(parseTimestamp(result.standardNanoseconds, zone), ns);
      assert.match(timeZoneOffsetLabel(zone, ns), /^UTC[+-]\d{2}:\d{2}(?::\d{2})?$/);
    }
  }
  for (const date of ['0000-02-29', '0001-01-01', '0099-12-31', '-000001-01-01']) {
    const ns = parseTimestamp(`${date}T00:00:00Z`, 'UTC');
    assert.equal(formatTimestamp(ns, 'UTC').standard, `${date} 00:00:00`);
    assert.equal(parseTimestamp(formatTimestamp(ns, 'UTC').iso, 'UTC'), ns);
  }
  for (const ns of [MAX + 1n, -MAX - 1n, 10n ** 100n]) {
    assert.throws(() => formatTimestamp(ns, 'UTC'), /范围/);
    assert.throws(() => timeZoneOffsetLabel('UTC', ns), /范围/);
    assert.throws(() => parseTimestamp(String(ns), 'UTC', 'nanoseconds'), /范围/);
  }
  assert.throws(() => parseTimestamp('+275760-09-13T00:00:00.000000001Z', 'UTC'), /范围/);
  assert.throws(() => parseTimestamp('+999999-01-01T00:00:00Z', 'UTC'), /范围/);
});

test('calculator shifts use decimal BigInt arithmetic for every unit and direction', () => {
  const initial = 1_704_067_200_123_456_789n;
  for (const [unit, amount, delta] of [
    ['seconds', '0.000000001', 1n], ['seconds', '1.123456789', 1_123_456_789n],
    ['minutes', '0.00000000005', 3n], ['minutes', '.5', 30n * SECOND],
    ['hours', '1.25', 4500n * SECOND], ['days', '1.5', 129600n * SECOND],
    ['seconds', '-0.000000001', -1n], ['seconds', '+1.000000000000', SECOND],
  ]) {
    assert.equal(shiftTimestamp(initial, amount, unit, 1), initial + delta);
    assert.equal(shiftTimestamp(initial, amount, unit, -1), initial - delta);
  }
  assert.equal(shiftTimestamp(-1n, '0.000000001', 'seconds', 1), 0n);
  const beforeDST = parseTimestamp('2024-03-09 12:00:00', 'America/New_York');
  assert.equal(formatTimestamp(shiftTimestamp(beforeDST, '1', 'days', 1), 'America/New_York').standard,
    '2024-03-10 13:00:00');
  for (const amount of ['', '1e3', 'NaN', 'Infinity', '1,000', '0.0000000001']) {
    assert.throws(() => shiftTimestamp(initial, amount, 'seconds', 1), RangeError, amount);
  }
  assert.throws(() => shiftTimestamp(MAX, '0.000000001', 'seconds', 1), /范围/);
  assert.throws(() => shiftTimestamp(-MAX, '0.000000001', 'seconds', -1), /范围/);
  assert.throws(() => shiftTimestamp(initial, '1', 'months', 1), /单位/);
  assert.throws(() => shiftTimestamp(initial, '1', 'seconds', 0), /方向/);
});

test('differences report exact signed decimal units and readable duration components', () => {
  const start = 1_704_067_200_123_456_789n;
  const delta = 90_061_123_456_789n;
  assert.deepEqual(timestampDifference(start, start + delta), {
    description: '1 天 1 小时 1 分钟 1 秒 123 毫秒 456 微秒 789 纳秒',
    seconds: '90061.123456789', milliseconds: '90061123.456789', nanoseconds: String(delta),
  });
  assert.deepEqual(timestampDifference(0n, -1n), {
    description: '-1 纳秒', seconds: '-0.000000001', milliseconds: '-0.000001', nanoseconds: '-1',
  });
  assert.deepEqual(timestampDifference(start, start), {
    description: '0 秒', seconds: '0', milliseconds: '0', nanoseconds: '0',
  });
  assert.equal(timestampDifference(start + delta, start).seconds, '-90061.123456789');
  assert.equal(timestampDifference(-1n, 1n).nanoseconds, '2');
  assert.equal(timestampDifference(0n, 1_500_000_000n).seconds, '1.5');
  assert.equal(timestampDifference(0n, 1_000_000n).milliseconds, '1');
  assert.equal(timestampDifference(-MAX, MAX).nanoseconds, String(2n * MAX));
  assert.throws(() => timestampDifference(0n, MAX + 1n), /范围/);
});

test('oversized integers and fractions fail before BigInt parsing or exponentiation', () => {
  const values = [
    '9'.repeat(100_000), `0.${'0'.repeat(100_000)}1`,
    `1.${'0'.repeat(100_000)}`, `${'0'.repeat(100_000)}1`,
  ];
  for (const value of values) {
    for (const unit of ['auto', 'seconds', 'milliseconds', 'nanoseconds']) {
      assert.throws(() => parseTimestamp(value, 'UTC', unit), /输入过长.*128/);
    }
    for (const unit of ['seconds', 'minutes', 'hours', 'days']) {
      assert.throws(() => shiftTimestamp(0n, value, unit, 1), /输入过长.*128/);
    }
  }
  assert.equal(parseTimestamp(`1.${'0'.repeat(126)}`, 'UTC', 'seconds'), SECOND);
  assert.equal(shiftTimestamp(0n, `1.${'0'.repeat(126)}`, 'seconds', 1), SECOND);
  assert.throws(() => parseTimestamp(`1.${'0'.repeat(127)}`, 'UTC'), /输入过长/);
  assert.throws(() => shiftTimestamp(0n, `1.${'0'.repeat(127)}`, 'seconds', 1), /输入过长/);
  assert.throws(() => parseTimestamp(`0.${'0'.repeat(125)}1`, 'UTC', 'seconds'), /纳秒/);
});

test('common timezone choices and default zone are valid, while invalid zones fail clearly', () => {
  const ids = timeZones.map(zone => zone.id);
  assert.equal(new Set(ids).size, ids.length);
  for (const id of ['Asia/Shanghai', 'UTC', 'Asia/Tokyo', 'America/New_York', 'Europe/London']) {
    assert.ok(ids.includes(id), id);
  }
  for (const zone of timeZones) {
    assert.ok(zone.name);
    assert.match(timeZoneOffsetLabel(zone.id, 0n), /^UTC[+-]\d{2}:\d{2}(?::\d{2})?$/);
  }
  assert.doesNotThrow(() => new Intl.DateTimeFormat('en', { timeZone: defaultTimeZone() }));
  assert.deepEqual(timestampUnits.map(unit => unit.id), ['auto', 'seconds', 'milliseconds', 'nanoseconds']);
  assert.throws(() => parseTimestamp('0', 'Not/A_Zone'), /时区/);
  assert.throws(() => formatTimestamp(0n, 'Not/A_Zone'), /时区/);
  assert.throws(() => timeZoneOffsetLabel('Not/A_Zone', 0n), /时区/);
  assert.throws(() => parseTimestamp('0', 'UTC', 'minutes'), /单位/);
});
