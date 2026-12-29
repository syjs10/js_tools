import type { DataValue } from "./data-conversion";

type GoType = { kind: "map" | "slice"; child: GoType } | { kind: "scalar"; name: string };
const scalarTypes = new Set(["any", "string", "bool", "int", "int8", "int16", "int32", "int64", "uint", "uint8", "uint16", "uint32", "uint64", "uintptr", "byte", "rune", "float32", "float64"]);

// A bounded literal parser: no eval, runtime, imports, calls or expressions.
export function parseDataLiteral(input: string, language: "python" | "go", validateNumber: (token: string) => void, maxDepth: number, maxNodes: number): DataValue {
  let position = 0;
  let nodes = 0;
  const python = language === "python";
  function fail(message: string): never {
    const prefix = input.slice(0, position);
    const line = prefix.split("\n").length;
    const column = position - prefix.lastIndexOf("\n");
    throw new Error((python ? "Python" : "Go") + " 第 " + line + " 行，第 " + column + " 列：" + message);
  }
  function skip() {
    while (position < input.length) {
      if (/\s/.test(input[position]!)) { position++; continue; }
      if ((python && input[position] === "#") || (!python && input.startsWith("//", position))) {
        const end = input.indexOf("\n", position);
        position = end < 0 ? input.length : end + 1;
        continue;
      }
      if (!python && input.startsWith("/*", position)) {
        const end = input.indexOf("*/", position + 2);
        if (end < 0) fail("注释未结束。");
        position = end + 2; continue;
      }
      break;
    }
  }
  function take(token: string): boolean { skip(); if (!input.startsWith(token, position)) return false; position += token.length; return true; }
  function expect(token: string) { if (!take(token)) fail("需要 " + token + "。"); }
  function word(token: string): boolean {
    skip();
    if (!input.startsWith(token, position) || /[\w$]/.test(input[position + token.length] ?? "")) return false;
    position += token.length; return true;
  }
  function stringValue(): string {
    skip();
    let raw = false;
    if (python && /^[rRuU]["']/.test(input.slice(position, position + 2))) { raw = /r/i.test(input[position]!); position++; }
    const quote = input[position];
    if (quote !== '"' && !(python && quote === "'") && !(!python && quote === "`")) fail("需要字符串；映射键必须是字符串。");
    if (!python && quote === "`") {
      const end = input.indexOf("`", ++position);
      if (end < 0) fail("原始字符串未结束。");
      const result = input.slice(position, end).replace(/\r/g, "");
      position = end + 1; return result;
    }
    const triple = python && input.startsWith(quote!.repeat(3), position);
    const delimiter = quote!.repeat(triple ? 3 : 1);
    position += delimiter.length;
    let result = "";
    while (position < input.length) {
      if (input.startsWith(delimiter, position)) { position += delimiter.length; return result; }
      const character = input[position++]!;
      if ((character === "\n" || character === "\r") && !triple) fail("字符串中不能直接换行。");
      if (character !== "\\") { result += character; continue; }
      if (position >= input.length) fail("字符串转义未结束。");
      const escaped = input[position++]!;
      if (raw) { result += "\\" + escaped; continue; }
      if (python && (escaped === "\n" || escaped === "\r")) { if (escaped === "\r" && input[position] === "\n") position++; continue; }
      const simple: Record<string, string> = { n: "\n", r: "\r", t: "\t", b: "\b", f: "\f", a: "\x07", v: "\v", "\\": "\\", '"': '"' };
      if (python) simple["'"] = "'";
      if (Object.prototype.hasOwnProperty.call(simple, escaped)) { result += simple[escaped]; continue; }
      const digits = escaped === "x" ? 2 : escaped === "u" ? 4 : escaped === "U" ? 8 : 0;
      if (digits) {
        const token = input.slice(position, position + digits);
        if (token.length !== digits || !/^[\da-f]+$/i.test(token)) fail("无效的十六进制字符串转义。");
        position += digits; const code = parseInt(token, 16);
        if (code > 0x10ffff || (!python && code >= 0xd800 && code <= 0xdfff)) fail("无效的 Unicode 转义。");
        // Go \xNN / octal escapes encode bytes; decode these after the complete string.
        result += !python && escaped === "x" ? String.fromCharCode(0xdc00 + code) : String.fromCodePoint(code); continue;
      }
      if (/[0-7]/.test(escaped)) {
        const tail = /^[0-7]{0,2}/.exec(input.slice(position))![0];
        if (!python && tail.length !== 2) fail("Go 八进制转义需要三位数字。");
        position += tail.length; const code = parseInt(escaped + tail, 8);
        if (!python && code > 255) fail("Go 字节转义超出范围。");
        result += python ? String.fromCodePoint(code) : String.fromCharCode(0xdc00 + code); continue;
      }
      if (python) result += "\\" + escaped; else fail("不支持的 Go 字符串转义。");
    }
    fail("字符串未结束。");
  }
  function decodedString(): string {
    const value = stringValue();
    if (python || !/[\udc00-\udcff]/.test(value)) return value;
    // Preserve Unicode text and combine adjacent escaped bytes before strict UTF-8 decoding.
    const bytes: number[] = [];
    for (const character of value) {
      const code = character.codePointAt(0)!;
      if (code >= 0xdc00 && code <= 0xdcff) bytes.push(code - 0xdc00);
      else bytes.push(...new TextEncoder().encode(character));
    }
    try { return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(new Uint8Array(bytes)); }
    catch { fail("字符串包含不能表示为 JSON 文本的非 UTF-8 字节。"); }
  }
  function numberValue(): number {
    skip();
    const match = /^[+-]?(?:0[xX][\da-fA-F](?:_?[\da-fA-F])*|0[bB][01](?:_?[01])*|0[oO][0-7](?:_?[0-7])*|(?:\d(?:_?\d)*(?:\.(?:\d(?:_?\d)*)?)?|\.\d(?:_?\d)*)(?:[eE][+-]?\d(?:_?\d)*)?)/.exec(input.slice(position));
    if (!match) fail("只支持字符串、数值、布尔值、空值及嵌套容器。");
    position += match[0].length;
    if (/[\w.]/.test(input[position] ?? "")) fail("无效的数字字面量。");
    const token = match[0].replace(/_/g, "");
    const unsigned = token.replace(/^[+-]/, "");
    const sign = token.startsWith("-") ? -1 : 1;
    if (/^0[xbo]/i.test(unsigned) || (!python && /^0[0-7]+$/.test(unsigned))) {
      const integer = BigInt(!python && /^0[0-7]+$/.test(unsigned) ? "0o" + unsigned.slice(1) : unsigned);
      if (integer > BigInt(Number.MAX_SAFE_INTEGER)) fail("整数超出安全精度范围，请改为字符串。");
      return sign * Number(integer);
    }
    if (/^0\d/.test(unsigned) && (python ? /[1-9]/.test(unsigned.split(/[.eE]/)[0]!) : !/[.eE]/.test(unsigned))) fail("无效的前导零或八进制数字。");
    const decimal = token.replace(/^\+/, "").replace(/^(-?)\./, "$10.").replace(/\.(?=[eE]|$)/, ".0");
    validateNumber(decimal); return Number(decimal);
  }
  function goType(depth = 0): GoType {
    if (depth > maxDepth) fail("类型嵌套过深。");
    if (word("map")) { expect("["); if (!word("string")) fail("只支持字符串映射键。"); expect("]"); return { kind: "map", child: goType(depth + 1) }; }
    if (take("[")) { expect("]"); return { kind: "slice", child: goType(depth + 1) }; }
    if (word("interface")) { expect("{"); expect("}"); return { kind: "scalar", name: "any" }; }
    skip(); const name = /^[A-Za-z][A-Za-z0-9]*/.exec(input.slice(position))?.[0];
    if (!name || !scalarTypes.has(name)) fail("支持 map[string]T、[]T、interface{}、any 和常见标量类型。");
    position += name.length; return { kind: "scalar", name };
  }
  function typed(value: DataValue, type?: GoType): DataValue {
    if (!type || type.kind === "scalar" && type.name === "any") return value;
    if (value === null && type.kind !== "scalar") return value;
    if (type.kind === "map" && value !== null && typeof value === "object" && !Array.isArray(value)) { for (const child of Object.values(value)) typed(child, type.child); return value; }
    if (type.kind === "slice" && Array.isArray(value)) { for (const child of value) typed(child, type.child); return value; }
    if (type.kind !== "scalar") fail("值与 Go 容器类型不匹配。");
    if (type.name === "string" && typeof value === "string" || type.name === "bool" && typeof value === "boolean") return value;
    if (type.name !== "string" && type.name !== "bool" && typeof value === "number") {
      if (!type.name.startsWith("float")) {
        if (!Number.isInteger(value)) fail("整数类型不能包含小数。");
        const unsigned = type.name.startsWith("uint") || type.name === "byte";
        const bits = type.name === "byte" ? 8 : type.name === "rune" ? 32 : Number(/\d+$/.exec(type.name)?.[0] ?? 64);
        if (unsigned && value < 0 || bits < 64 && (value < (unsigned ? 0 : -(2 ** (bits - 1))) || value >= 2 ** (bits - (unsigned ? 0 : 1)))) fail("整数超出 Go 类型范围。");
      }
      return value;
    }
    fail("值与 Go 标量类型不匹配。");
  }
  function container(depth: number, kind: "map" | "slice", childType?: GoType): DataValue {
    const close = python && kind === "slice" ? "]" : "}";
    const result: DataValue[] | Record<string, DataValue> = kind === "slice" ? [] : Object.create(null);
    if (take(close)) return result;
    while (true) {
      if (kind === "map") {
        if (++nodes > maxNodes) fail("数据节点过多，最多 " + maxNodes + " 个。");
        const key = decodedString(); expect(":");
        (result as Record<string, DataValue>)[key] = value(depth + 1, childType);
      } else (result as DataValue[]).push(value(depth + 1, childType));
      if (take(close)) return result;
      expect(","); if (take(close)) return result;
    }
  }
  function value(depth: number, expected?: GoType): DataValue {
    if (depth > maxDepth) fail("数据嵌套过深，最多 " + maxDepth + " 层。");
    if (++nodes > maxNodes) fail("数据节点过多，最多 " + maxNodes + " 个。");
    skip();
    let result: DataValue;
    if (python && take("{")) result = container(depth, "map");
    else if (python && take("[")) result = container(depth, "slice");
    else if (!python && (input.startsWith("map", position) || input[position] === "[")) {
      const type = goType(); if (type.kind === "scalar") fail("需要 map 或 slice。");
      expect("{"); result = container(depth, type.kind, type.child);
    } else if (!python && expected && expected.kind !== "scalar" && take("{")) result = container(depth, expected.kind, expected.child);
    else if (word(python ? "True" : "true")) result = true;
    else if (word(python ? "False" : "false")) result = false;
    else if (word(python ? "None" : "nil")) result = null;
    else if (/^["'`]/.test(input[position] ?? "") || python && /^[rRuU]["']/.test(input.slice(position, position + 2))) result = decodedString();
    else result = numberValue();
    return typed(result, expected);
  }
  const result = value(0); skip();
  if (position !== input.length) fail("只支持数据字面量，请移除赋值、函数调用或其他表达式。");
  if (result === null || typeof result !== "object") fail("根节点必须是 " + (python ? "dict 或 list。" : "map 或 slice。"));
  return result;
}
