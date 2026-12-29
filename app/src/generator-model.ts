export type UuidVersion = 4 | 7;
export interface UuidOptions { version?: UuidVersion; count?: number; uppercase?: boolean; hyphens?: boolean }
export const UUID_MAX_BATCH = 1000;
const UUID_MAX_TIME = 0xffffffffffff;
const UUID_RANDOM_MASK = (1n << 74n) - 1n;
const UUID_LOW_MASK = (1n << 62n) - 1n;
const uuidPattern = /^(?:[0-9a-f]{8}-[0-9a-f]{4}-[47][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}|[0-9a-f]{12}[47][0-9a-f]{3}[89ab][0-9a-f]{15})$/i;

/** Accepts canonical or compact UUID v4/v7 with the RFC variant bits. */
export function isValidUuid(value: string, version?: UuidVersion): boolean {
  return uuidPattern.test(value) && (version === undefined || value.replace(/-/g, "")[12] === String(version));
}

export function formatUuid(value: string, options: Pick<UuidOptions, "uppercase" | "hyphens"> = {}): string {
  if (!isValidUuid(value)) throw new RangeError("请输入符合 RFC 格式的 UUID v4 或 v7。");
  const hex = value.replace(/-/g, "").toLowerCase();
  const result = options.hyphens === false ? hex
    : [hex.slice(0, 8), hex.slice(8, 12), hex.slice(12, 16), hex.slice(16, 20), hex.slice(20)].join("-");
  return options.uppercase ? result.toUpperCase() : result;
}

export function uuidV7Timestamp(value: string): number {
  if (!isValidUuid(value, 7)) throw new RangeError("请输入有效的 UUID v7。");
  return Number(BigInt("0x" + value.replace(/-/g, "").slice(0, 12)));
}

function randomBytes(): Uint8Array {
  if (!globalThis.crypto?.getRandomValues) throw new Error("当前环境不支持安全随机数生成。");
  return globalThis.crypto.getRandomValues(new Uint8Array(16));
}

/** Each generator keeps v7 monotonic across equal milliseconds and clock rollback. */
export function createUuidGenerator(now: () => number = () => Date.now()): (options?: UuidOptions) => string[] {
  let lastTime = -1;
  let lastRandom = 0n;
  return (options = {}) => {
    const { version = 4, count = 1 } = options;
    if (version !== 4 && version !== 7) throw new RangeError("UUID 版本必须为 v4 或 v7。");
    if (!Number.isInteger(count) || count < 1 || count > UUID_MAX_BATCH) {
      throw new RangeError("生成数量必须是 1–" + UUID_MAX_BATCH + " 的整数。");
    }
    const results: string[] = [];
    for (let index = 0; index < count; index++) {
      let hex: string;
      if (version === 4) {
        const bytes = randomBytes();
        bytes[6] = (bytes[6]! & 0x0f) | 0x40;
        bytes[8] = (bytes[8]! & 0x3f) | 0x80;
        hex = Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
      } else {
        const time = now();
        if (!Number.isSafeInteger(time) || time < 0 || time > UUID_MAX_TIME) {
          throw new RangeError("UUID v7 时间必须是有效的 48 位 Unix 毫秒时间戳。");
        }
        if (time > lastTime || lastRandom === UUID_RANDOM_MASK) {
          const nextTime = Math.max(time, lastTime + 1);
          if (nextTime > UUID_MAX_TIME) throw new RangeError("UUID v7 时间超出 48 位范围。");
          const bytes = randomBytes();
          let random = 0n;
          for (const byte of bytes) random = (random << 8n) | BigInt(byte);
          lastTime = nextTime;
          lastRandom = random & UUID_RANDOM_MASK;
        } else {
          lastRandom++;
        }
        const bits = (BigInt(lastTime) << 80n) | (7n << 76n)
          | ((lastRandom >> 62n) << 64n) | (2n << 62n) | (lastRandom & UUID_LOW_MASK);
        hex = bits.toString(16).padStart(32, "0");
      }
      results.push(formatUuid(hex, options));
    }
    return results;
  };
}

export const generateUuids = createUuidGenerator();

export const hashAlgorithms = [
  { id: "md5", name: "MD5", bits: 128 },
  { id: "sha1", name: "SHA-1", bits: 160 },
  { id: "sha256", name: "SHA-256", bits: 256 },
  { id: "sha512", name: "SHA-512", bits: 512 },
] as const;
export type HashAlgorithm = typeof hashAlgorithms[number]["id"];
export interface HashResult { algorithm: HashAlgorithm; value: string }
export interface HashOptions { uppercase?: boolean; signal?: AbortSignal }
export const HASH_MAX_INPUT_BYTES = 16 * 1024 * 1024;
const HASH_CHUNK_BYTES = 256 * 1024;
const encoder = new TextEncoder();
let hashModule: Promise<typeof import("hash-wasm")> | undefined;

export function utf8ByteLength(text: string): number { return encoder.encode(text).byteLength; }

function checkAbort(signal?: AbortSignal): void {
  if (signal?.aborted) throw new DOMException("摘要计算已取消。", "AbortError");
}

/** Lazy, local WASM hashing with isolated instances and cooperative cancellation. */
export async function computeHashes(
  text: string,
  algorithms: readonly HashAlgorithm[] = hashAlgorithms.map(item => item.id),
  options: HashOptions = {},
): Promise<HashResult[]> {
  checkAbort(options.signal);
  if (!algorithms.length || algorithms.some(id => !hashAlgorithms.some(item => item.id === id))) {
    throw new RangeError("请选择 MD5、SHA-1、SHA-256 或 SHA-512 摘要算法。");
  }
  if (text.length > HASH_MAX_INPUT_BYTES) throw new RangeError("摘要输入最多支持 16 MiB UTF-8 文本。");
  const bytes = encoder.encode(text);
  if (bytes.byteLength > HASH_MAX_INPUT_BYTES) throw new RangeError("摘要输入最多支持 16 MiB UTF-8 文本。");
  hashModule ??= import("hash-wasm").catch(cause => { hashModule = undefined; throw cause; });
  const wasm = await hashModule;
  checkAbort(options.signal);
  const factories = { md5: wasm.createMD5, sha1: wasm.createSHA1, sha256: wasm.createSHA256, sha512: wasm.createSHA512 };
  return Promise.all(algorithms.map(async algorithm => {
    const hasher = await factories[algorithm]();
    checkAbort(options.signal);
    hasher.init();
    for (let offset = 0; offset < bytes.byteLength; offset += HASH_CHUNK_BYTES) {
      checkAbort(options.signal);
      hasher.update(bytes.subarray(offset, offset + HASH_CHUNK_BYTES));
      if (offset + HASH_CHUNK_BYTES < bytes.byteLength) await new Promise<void>(resolve => setTimeout(resolve, 0));
    }
    checkAbort(options.signal);
    const value = hasher.digest("hex");
    return { algorithm, value: options.uppercase ? value.toUpperCase() : value };
  }));
}

export async function computeHash(text: string, algorithm: HashAlgorithm = "sha256", options: HashOptions = {}): Promise<string> {
  return (await computeHashes(text, [algorithm], options))[0]!.value;
}

export const BASE_MAX_INPUT_LENGTH = 4096;
export const commonBases = [
  { base: 2, name: "二进制", short: "BIN" },
  { base: 8, name: "八进制", short: "OCT" },
  { base: 10, name: "十进制", short: "DEC" },
  { base: 16, name: "十六进制", short: "HEX" },
] as const;

function validateBase(base: number): void {
  if (!Number.isInteger(base) || base < 2 || base > 36) throw new RangeError("进制必须是 2–36 的整数。");
}

/** Prefixes are optional, but never override the explicitly selected base. */
export function parseBaseInteger(input: string, base = 10): bigint | null {
  validateBase(base);
  if (input.length > BASE_MAX_INPUT_LENGTH) throw new RangeError("输入过长，最多支持 " + BASE_MAX_INPUT_LENGTH + " 个字符。");
  let digits = input.trim();
  if (!digits) return null;
  const negative = digits[0] === "-";
  if (negative || digits[0] === "+") digits = digits.slice(1);
  const prefix = /^0([xbo])/i.exec(digits);
  if (prefix) {
    const prefixBase = { x: 16, b: 2, o: 8 }[prefix[1]!.toLowerCase() as "x" | "b" | "o"];
    if (prefixBase !== base) throw new RangeError("前缀 " + prefix[0] + " 表示 " + prefixBase + " 进制，请明确选择 " + prefixBase + " 进制；当前为 " + base + " 进制。");
    digits = digits.slice(2);
  }
  if (!digits) throw new RangeError("请输入整数，符号或进制前缀后必须包含数字。");
  const radix = BigInt(base);
  let result = 0n;
  for (let index = 0; index < digits.length; index++) {
    const character = digits[index]!;
    const code = character.charCodeAt(0);
    const digit = code >= 48 && code <= 57 ? code - 48
      : code >= 65 && code <= 90 ? code - 55 : code >= 97 && code <= 122 ? code - 87 : -1;
    if (digit < 0 || digit >= base) throw new RangeError("第 " + (index + 1) + " 位字符「" + character + "」不是有效的 " + base + " 进制数字；仅支持整数。");
    result = result * radix + BigInt(digit);
  }
  return negative ? -result : result;
}

export function formatBaseInteger(value: bigint, base: number, uppercase = false): string {
  validateBase(base);
  const result = value.toString(base);
  return uppercase ? result.toUpperCase() : result;
}

export function convertBaseInteger(input: string, inputBase = 10, uppercase = false) {
  const value = parseBaseInteger(input, inputBase);
  return value === null ? null : { value, rows: commonBases.map(item => ({ ...item, value: formatBaseInteger(value, item.base, uppercase) })) };
}
