export type TimestampUnit = "auto" | "seconds" | "milliseconds" | "nanoseconds";

export const timestampUnits = [
  { id: "auto", name: "自动识别" },
  { id: "seconds", name: "秒" },
  { id: "milliseconds", name: "毫秒" },
  { id: "nanoseconds", name: "纳秒" },
] as const;

export const timeZones = [
  { id: "Asia/Shanghai", name: "中国 · 上海" },
  { id: "UTC", name: "协调世界时 · UTC" },
  { id: "Asia/Tokyo", name: "日本 · 东京" },
  { id: "Asia/Seoul", name: "韩国 · 首尔" },
  { id: "Asia/Hong_Kong", name: "中国 · 香港" },
  { id: "Asia/Singapore", name: "新加坡" },
  { id: "Asia/Kolkata", name: "印度 · 加尔各答" },
  { id: "Asia/Dubai", name: "阿联酋 · 迪拜" },
  { id: "Europe/London", name: "英国 · 伦敦" },
  { id: "Europe/Paris", name: "法国 · 巴黎" },
  { id: "Europe/Berlin", name: "德国 · 柏林" },
  { id: "America/New_York", name: "美国 · 纽约" },
  { id: "America/Chicago", name: "美国 · 芝加哥" },
  { id: "America/Denver", name: "美国 · 丹佛" },
  { id: "America/Los_Angeles", name: "美国 · 洛杉矶" },
  { id: "America/Sao_Paulo", name: "巴西 · 圣保罗" },
  { id: "Australia/Sydney", name: "澳大利亚 · 悉尼" },
  { id: "Pacific/Auckland", name: "新西兰 · 奥克兰" },
] as const;

const SECOND = 1_000_000_000n;
const MILLISECOND = 1_000_000n;
const MINUTE = 60n * SECOND;
const HOUR = 60n * MINUTE;
const DAY = 24n * HOUR;
const MAX_MILLISECONDS = 8_640_000_000_000_000;
const MAX_NANOSECONDS = BigInt(MAX_MILLISECONDS) * MILLISECOND;
const MAX_INPUT_LENGTH = 128;
const timestampScales = { seconds: SECOND, milliseconds: MILLISECOND, nanoseconds: 1n };
const shiftScales = { seconds: SECOND, minutes: MINUTE, hours: HOUR, days: DAY };
const formatters = new Map<string, Intl.DateTimeFormat>();

interface DateFields {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
  second: number;
}

function formatterFor(timeZone: string): Intl.DateTimeFormat {
  const cached = formatters.get(timeZone);
  if (cached) return cached;
  try {
    const formatter = new Intl.DateTimeFormat("en-US-u-ca-iso8601-nu-latn", {
      timeZone, year: "numeric", month: "2-digit", day: "2-digit",
      hour: "2-digit", minute: "2-digit", second: "2-digit",
      hourCycle: "h23", era: "short",
    });
    formatters.set(timeZone, formatter);
    return formatter;
  } catch {
    throw new RangeError(`无效的时区：${timeZone}。`);
  }
}

export function defaultTimeZone(): string {
  try {
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    if (zone) {
      formatterFor(zone);
      return zone;
    }
  } catch { /* Some environments cannot report a local IANA zone. */ }
  return "Asia/Shanghai";
}

function floorDivide(value: bigint, divisor: bigint): bigint {
  const quotient = value / divisor;
  return value % divisor < 0n ? quotient - 1n : quotient;
}

function checkRange(ns: bigint): bigint {
  if (ns < -MAX_NANOSECONDS || ns > MAX_NANOSECONDS) {
    throw new RangeError("时间戳超出支持的日期范围。");
  }
  return ns;
}

function zonedFields(milliseconds: number, formatter: Intl.DateTimeFormat): DateFields {
  const date = new Date(milliseconds);
  if (formatter.resolvedOptions().timeZone === "UTC") return {
    year: date.getUTCFullYear(), month: date.getUTCMonth() + 1, day: date.getUTCDate(),
    hour: date.getUTCHours(), minute: date.getUTCMinutes(), second: date.getUTCSeconds(),
  };
  const parts = formatter.formatToParts(date);
  const number = (type: Intl.DateTimeFormatPartTypes): number =>
    Number(parts.find(part => part.type === type)?.value);
  const year = number("year");
  return {
    // CLDR data may use BC or BCE depending on the platform/ICU version.
    year: /^B/i.test(parts.find(part => part.type === "era")?.value ?? "") || date.getUTCFullYear() < 0 && year > 0 ? 1 - year : year,
    month: number("month"), day: number("day"), hour: number("hour"),
    minute: number("minute"), second: number("second"),
  };
}

function wallMilliseconds(fields: DateFields): number {
  // Gregorian calendars repeat every 400 years. Keeping Date.UTC in 2000–2399
  // avoids its special handling of years 0–99 and supports boundary wall dates.
  const cycles = Math.floor((fields.year - 2000) / 400);
  return Date.UTC(fields.year - cycles * 400, fields.month - 1, fields.day,
    fields.hour, fields.minute, fields.second) + cycles * 146_097 * 86_400_000;
}

function offsetAt(milliseconds: number, formatter: Intl.DateTimeFormat): number {
  return wallMilliseconds(zonedFields(milliseconds, formatter))
    - Math.floor(milliseconds / 1000) * 1000;
}

function validateFields(fields: DateFields): void {
  const leap = fields.year % 4 === 0 && (fields.year % 100 !== 0 || fields.year % 400 === 0);
  const monthDays = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  if (fields.month < 1 || fields.month > 12 || fields.day < 1
      || fields.day > monthDays[fields.month - 1]! || fields.hour > 23
      || fields.minute > 59 || fields.second > 59) {
    throw new RangeError("无效的日期或时间，请检查年月日、小时、分钟和秒。");
  }
}

function localMilliseconds(fields: DateFields, timeZone: string, formatter: Intl.DateTimeFormat): number {
  const wall = wallMilliseconds(fields);
  const offsets = new Set<number>();
  // Probe both sides of nearby transitions, including half-hour DST changes
  // and date-line jumps. Only exact round trips are accepted as candidates.
  for (let hours = -48; hours <= 48; hours += 6) {
    const sample = wall + hours * 3_600_000;
    if (Math.abs(sample) <= MAX_MILLISECONDS) offsets.add(offsetAt(sample, formatter));
  }
  const candidates = [...offsets].map(offset => wall - offset).filter(candidate => {
    if (Math.abs(candidate) > MAX_MILLISECONDS) return false;
    const actual = zonedFields(candidate, formatter);
    return actual.year === fields.year && actual.month === fields.month && actual.day === fields.day
      && actual.hour === fields.hour && actual.minute === fields.minute && actual.second === fields.second;
  });
  if (candidates.length > 1) {
    throw new RangeError(`该时间在时区 ${timeZone} 中有歧义（夏令时回拨），请指定明确的 UTC 偏移，例如 -04:00 或 -05:00。`);
  }
  if (candidates.length === 0) {
    if (Math.abs(wall) > MAX_MILLISECONDS + 86_400_000) {
      throw new RangeError("时间戳超出支持的日期范围。");
    }
    throw new RangeError(`该时间在时区 ${timeZone} 中不存在（夏令时跳时），请指定有效的本地时间或明确的 UTC 偏移。`);
  }
  return candidates[0]!;
}

const decimalPattern = /^([+-]?)(?:(\d+)(?:\.(\d*))?|\.(\d+))$/;

function checkInputLength(value: string): void {
  if (value.length > MAX_INPUT_LENGTH) {
    throw new RangeError(`输入过长（最多 ${MAX_INPUT_LENGTH} 个字符），请缩短时间戳或数值。`);
  }
}

function decimalNanoseconds(value: string, scale: bigint): bigint {
  // Bound parsing and exponentiation before allocating any BigInts.
  checkInputLength(value);
  const match = decimalPattern.exec(value);
  if (!match) throw new RangeError("请输入有效的十进制数值。");
  const fraction = (match[3] ?? match[4] ?? "").replace(/0+$/, "");
  const denominator = 10n ** BigInt(fraction.length);
  const magnitude = BigInt((match[2] ?? "0") + fraction) * scale;
  if (magnitude % denominator !== 0n) throw new RangeError("数值精度超出纳秒，无法精确表示。");
  return (match[1] === "-" ? -1n : 1n) * (magnitude / denominator);
}

/** Empty input returns null; invalid dates, zones and precision throw RangeError. */
export function parseTimestamp(input: string, timeZone: string, unit: TimestampUnit = "auto"): bigint | null {
  const value = input.trim();
  if (!value) return null;
  checkInputLength(value);
  const formatter = formatterFor(timeZone);
  if (!timestampUnits.some(option => option.id === unit)) throw new RangeError("无效的时间戳单位。");
  const numeric = decimalPattern.exec(value);
  if (numeric) {
    const digits = (numeric[2] ?? "0").replace(/^0+/, "").length || 1;
    const detected = digits <= 10 ? "seconds" : digits <= 13 ? "milliseconds" : "nanoseconds";
    return checkRange(decimalNanoseconds(value, timestampScales[unit === "auto" ? detected : unit]));
  }
  const match = /^(\d{4}|[+-]\d{6})-(\d{2})-(\d{2})[ T](\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,9}))?)?(Z|[+-]\d{2}:?\d{2})?$/i.exec(value);
  if (!match || match[1] === "-000000") {
    throw new RangeError("请输入秒、毫秒、纳秒时间戳或 YYYY-MM-DD HH:mm[:ss[.纳秒]] 日期，可附加 Z 或 +08:00 等 UTC 偏移。");
  }
  const fields: DateFields = {
    year: Number(match[1]), month: Number(match[2]), day: Number(match[3]),
    hour: Number(match[4]), minute: Number(match[5]), second: Number(match[6] ?? 0),
  };
  validateFields(fields);
  const fraction = BigInt((match[7] ?? "").padEnd(9, "0"));
  const offset = match[8];
  let milliseconds: number;
  if (offset) {
    let offsetMilliseconds = 0;
    if (offset.toUpperCase() !== "Z") {
      const digits = offset.slice(1).replace(":", "");
      const hours = Number(digits.slice(0, 2));
      const minutes = Number(digits.slice(2));
      if (hours > 23 || minutes > 59) throw new RangeError("无效的 UTC 偏移。");
      offsetMilliseconds = (offset[0] === "-" ? -1 : 1) * (hours * 60 + minutes) * 60_000;
    }
    milliseconds = wallMilliseconds(fields) - offsetMilliseconds;
  } else {
    milliseconds = localMilliseconds(fields, timeZone, formatter);
  }
  if (!Number.isSafeInteger(milliseconds)) throw new RangeError("时间戳超出支持的日期范围。");
  return checkRange(BigInt(milliseconds) * MILLISECOND + fraction);
}

function yearLabel(year: number): string {
  return year >= 0 && year <= 9999 ? String(year).padStart(4, "0")
    : `${year < 0 ? "-" : "+"}${String(Math.abs(year)).padStart(6, "0")}`;
}

/** Seconds/milliseconds are floored integers; ISO is UTC with nine fractional digits. */
export function formatTimestamp(ns: bigint, timeZone: string): {
  seconds: string; milliseconds: string; nanoseconds: string; standard: string;
  standardMilliseconds: string; standardNanoseconds: string; iso: string;
} {
  checkRange(ns);
  const seconds = floorDivide(ns, SECOND);
  const milliseconds = floorDivide(ns, MILLISECOND);
  const fraction = String(ns - seconds * SECOND).padStart(9, "0");
  const fields = zonedFields(Number(milliseconds), formatterFor(timeZone));
  const pad = (value: number) => String(value).padStart(2, "0");
  const standard = `${yearLabel(fields.year)}-${pad(fields.month)}-${pad(fields.day)} ${pad(fields.hour)}:${pad(fields.minute)}:${pad(fields.second)}`;
  return {
    seconds: String(seconds), milliseconds: String(milliseconds), nanoseconds: String(ns), standard,
    standardMilliseconds: `${standard}.${fraction.slice(0, 3)}`,
    standardNanoseconds: `${standard}.${fraction}`,
    iso: new Date(Number(seconds * 1000n)).toISOString().replace(/\.000Z$/, `.${fraction}Z`),
  };
}

export function timeZoneOffsetLabel(zone: string, ns: bigint): string {
  checkRange(ns);
  const seconds = offsetAt(Number(floorDivide(ns, MILLISECOND)), formatterFor(zone)) / 1000;
  const absolute = Math.abs(seconds);
  const pad = (value: number) => String(value).padStart(2, "0");
  const label = `UTC${seconds < 0 ? "-" : "+"}${pad(Math.floor(absolute / 3600))}:${pad(Math.floor(absolute / 60) % 60)}`;
  // Historical IANA offsets can include seconds. Preserve them when present.
  return absolute % 60 === 0 ? label : `${label}:${pad(absolute % 60)}`;
}

/** Days mean 24 elapsed hours; decimal amounts must resolve to whole nanoseconds. */
export function shiftTimestamp(ns: bigint, amount: string, unit: "seconds" | "minutes" | "hours" | "days", direction: 1 | -1): bigint {
  checkRange(ns);
  if (!Object.prototype.hasOwnProperty.call(shiftScales, unit)) throw new RangeError("无效的时间计算单位。");
  if (direction !== 1 && direction !== -1) throw new RangeError("无效的时间计算方向。");
  return checkRange(ns + decimalNanoseconds(amount.trim(), shiftScales[unit]) * BigInt(direction));
}

function exactDecimal(value: bigint, scale: bigint): string {
  const magnitude = value < 0n ? -value : value;
  const fraction = String(magnitude % scale).padStart(String(scale).length - 1, "0").replace(/0+$/, "");
  return `${value < 0n ? "-" : ""}${magnitude / scale}${fraction ? `.${fraction}` : ""}`;
}

/** Signed difference is end minus start, with exact decimal unit values. */
export function timestampDifference(start: bigint, end: bigint): {
  description: string; seconds: string; milliseconds: string; nanoseconds: string;
} {
  const difference = checkRange(end) - checkRange(start);
  let remaining = difference < 0n ? -difference : difference;
  const parts: string[] = [];
  const units: readonly (readonly [bigint, string])[] = [
    [DAY, "天"], [HOUR, "小时"], [MINUTE, "分钟"], [SECOND, "秒"],
    [MILLISECOND, "毫秒"], [1000n, "微秒"], [1n, "纳秒"],
  ];
  for (const [scale, label] of units) {
    const count = remaining / scale;
    if (count) parts.push(`${count} ${label}`);
    remaining %= scale;
  }
  return {
    description: parts.length ? `${difference < 0n ? "-" : ""}${parts.join(" ")}` : "0 秒",
    seconds: exactDecimal(difference, SECOND),
    milliseconds: exactDecimal(difference, MILLISECOND), nanoseconds: String(difference),
  };
}
