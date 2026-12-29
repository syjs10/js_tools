import { isCollection, isPair, isScalar, parseDocument, stringify, type Document } from "yaml";
import { XMLBuilder, XMLParser, XMLValidator } from "fast-xml-parser";
import type { Diagnostic, LintSource } from "@codemirror/lint";
import { parseDataLiteral } from "./data-literal.ts";

export const MAX_INPUT_LENGTH = 1_000_000;
export const MAX_OUTPUT_LENGTH = 2_000_000;
export const MAX_DATA_DEPTH = 80;
export const MAX_DATA_NODES = 100_000;
export const MAX_ALIAS_COUNT = 50;
export type DataValue = null | boolean | number | string | DataValue[] | { [key: string]: DataValue };
export interface ConversionOptions { rootGo?: string; indent?: 2 | 4; xmlRoot?: string }
export interface ConversionOperation {
  id: string;
  label: string;
  input: "json" | "yaml" | "xml" | "python" | "go";
  output: "json" | "yaml" | "go" | "xml" | "python";
  example: string;
  description: string;
  convert: (input: string, options: ConversionOptions) => string;
}

function checkInput(input: string) {
  if (input.length > MAX_INPUT_LENGTH) throw new Error("输入过长，最多 " + MAX_INPUT_LENGTH.toLocaleString("en-US") + " 字符。");
  if (!input.trim()) throw new Error("请先输入要处理的内容。");
}
function checkOutput(output: string): string {
  if (output.length > MAX_OUTPUT_LENGTH) throw new Error("结果过长，最多 " + MAX_OUTPUT_LENGTH.toLocaleString("en-US") + " 字符。");
  return output;
}
function indentation(options: ConversionOptions): 2 | 4 { return options.indent === 4 ? 4 : 2; }
function validUnicode(value: string) {
  for (let i = 0; i < value.length; i++) {
    const code = value.charCodeAt(i);
    if (code >= 0xd800 && code <= 0xdbff) {
      const next = value.charCodeAt(++i);
      if (!(next >= 0xdc00 && next <= 0xdfff)) throw new Error("字符串包含无效的 Unicode 代理字符。");
    } else if (code >= 0xdc00 && code <= 0xdfff) throw new Error("字符串包含无效的 Unicode 代理字符。");
  }
}

// Count expanded occurrences, not just unique objects, so aliases cannot bypass the budget.
function checkTree(value: unknown) {
  let count = 0;
  const ancestors = new Set<object>();
  const stack: { value: unknown; depth: number; exit?: boolean }[] = [{ value, depth: 0 }];
  while (stack.length) {
    const item = stack.pop()!;
    if (item.exit) { ancestors.delete(item.value as object); continue; }
    if (++count > MAX_DATA_NODES) throw new Error("数据节点过多，最多 " + MAX_DATA_NODES + " 个。");
    if (item.depth > MAX_DATA_DEPTH) throw new Error("数据嵌套过深，最多 " + MAX_DATA_DEPTH + " 层。");
    if (typeof item.value !== "object" || item.value === null) continue;
    if (ancestors.has(item.value)) throw new Error("不支持循环引用的 YAML 别名。");
    ancestors.add(item.value);
    stack.push({ ...item, exit: true });
    const children = item.value instanceof Map ? [...item.value.entries()].flat() : Object.values(item.value);
    for (const child of children) stack.push({ value: child, depth: item.depth + 1 });
  }
}
function normalizeValue(value: unknown): DataValue {
  if (value === null || typeof value === "boolean") return value;
  if (typeof value === "string") { validUnicode(value); return value; }
  if (typeof value === "bigint") {
    const number = Number(value);
    if (!Number.isSafeInteger(number)) throw new Error("整数超出安全精度范围，请将大整数写成带引号的字符串。");
    return number;
  }
  if (typeof value === "number") {
    if (!Number.isFinite(value) || (Number.isInteger(value) && !Number.isSafeInteger(value))) throw new Error("数字超出安全精度范围，或不是有限数字；请改为带引号的字符串。");
    return value;
  }
  if (Array.isArray(value)) return value.map(normalizeValue);
  if (typeof value === "object" && value !== null) {
    if (!(value instanceof Map) && Object.getPrototypeOf(value) !== Object.prototype && Object.getPrototypeOf(value) !== null) throw new Error("数据包含 JSON 无法表示的特殊 YAML 类型。");
    const result: Record<string, DataValue> = Object.create(null);
    for (const [key, child] of value instanceof Map ? value : Object.entries(value)) {
      if (typeof key !== "string") throw new Error("转换只支持字符串映射键；请给 YAML 键加上引号。");
      validUnicode(key);
      result[key] = normalizeValue(child);
    }
    return result;
  }
  throw new Error("数据包含 JSON 无法表示的值。");
}

// Compare decimal representations before Number silently rounds the input.
function decimalParts(token: string): string {
  const [mantissa, exponent = "0"] = token.toLowerCase().split("e");
  const negative = mantissa!.startsWith("-");
  const unsigned = negative ? mantissa!.slice(1) : mantissa!;
  const [integer = "", fraction = ""] = unsigned.split(".");
  let digits = (integer + fraction).replace(/^0+/, "");
  if (!digits) return "0";
  const trailing = /0*$/.exec(digits)![0].length;
  digits = digits.slice(0, digits.length - trailing);
  return (negative ? "-" : "") + digits + "e" + (Number(exponent) - fraction.length + trailing);
}
function checkNumberToken(token: string) {
  if (token.length > 128) throw new Error("数字过长，最多 128 字符；请改为字符串。");
  const number = Number(token);
  if (!Number.isFinite(number) || (Number.isInteger(number) && !Number.isSafeInteger(number)) || decimalParts(token) !== decimalParts(String(number))) {
    throw new Error("数字 " + token + " 会丢失精度或超出安全范围；请将其写成带引号的字符串。");
  }
}
export function parseJson(input: string): DataValue {
  checkInput(input);
  const value: unknown = JSON.parse(input);
  const tokens = /"(?:\\[\s\S]|[^"\\])*"|(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)/g;
  for (const match of input.matchAll(tokens)) if (match[1]) checkNumberToken(match[1]);
  checkTree(value);
  return normalizeValue(value);
}

export function parseYamlDocument(input: string): Document.Parsed {
  checkInput(input);
  const doc = parseDocument(input, { uniqueKeys: true, strict: true, intAsBigInt: true, keepSourceTokens: true });
  if (doc.errors.length) throw doc.errors[0];
  if (doc.warnings.length) throw doc.warnings[0];
  let count = 0;
  const stack: { node: unknown; depth: number }[] = [{ node: doc.contents, depth: 0 }];
  while (stack.length) {
    const { node, depth } = stack.pop()!;
    if (++count > MAX_DATA_NODES) throw new Error("数据节点过多，最多 " + MAX_DATA_NODES + " 个。");
    if (depth > MAX_DATA_DEPTH) throw new Error("数据嵌套过深，最多 " + MAX_DATA_DEPTH + " 层。");
    if (isCollection(node)) for (const child of node.items) stack.push({ node: child, depth: depth + 1 });
    else if (isPair(node)) { stack.push({ node: node.key, depth }, { node: node.value, depth }); }
    else if (isScalar(node) && typeof node.value === "number" && node.source && !/^[+-]?\.(?:inf|nan)$/i.test(node.source)) {
      const token = node.source.replace(/_/g, "");
      if (!/^[+-]?\d+(?::\d+)+(?:\.\d*)?$/.test(token)) checkNumberToken(token);
    }
  }
  checkTree(doc.toJS({ mapAsMap: true, maxAliasCount: MAX_ALIAS_COUNT }));
  return doc;
}
export function parseYaml(input: string): DataValue {
  const doc = parseYamlDocument(input);
  return normalizeValue(doc.toJS({ mapAsMap: true, maxAliasCount: MAX_ALIAS_COUNT }));
}
export function formatYaml(input: string, options: ConversionOptions = {}): string {
  // Stringify the document itself to retain comments, anchors and scalar styles.
  return checkOutput(parseYamlDocument(input).toString({ indent: indentation(options), lineWidth: 0 }));
}
export function yamlDiagnostics(input: string): Diagnostic[] {
  if (!input.trim()) return [];
  try { parseYamlDocument(input); return []; }
  catch (cause) {
    const error = cause as { message?: string; pos?: [number, number] };
    const from = Math.max(0, Math.min(input.length, error.pos?.[0] ?? 0));
    return [{ from, to: Math.max(from, Math.min(input.length, error.pos?.[1] ?? from + 1)), severity: "error", message: error.message ?? "YAML 解析失败。" }];
  }
}
export const yamlEditorLinter: LintSource = view => yamlDiagnostics(view.state.doc.toString());

const initialisms = new Set(["ID", "URL", "URI", "HTTP", "HTTPS", "API", "JSON", "XML", "YAML", "IP", "UUID", "SQL", "TCP", "UDP", "CPU"]);
export function goExportedName(value: string, fallback = "Field"): string {
  const words = value.slice(0, 128).match(/[\p{L}\p{Nd}]+/gu) ?? [];
  let name = words.map(word => initialisms.has(word.toUpperCase()) ? word.toUpperCase() : Array.from(word)[0]!.toUpperCase() + word.slice(Array.from(word)[0]!.length)).join("").replace(/[^\p{L}\p{Nd}]/gu, "");
  if (!name) return fallback;
  if (!/^\p{Lu}/u.test(name)) name = fallback + name;
  return name;
}
function uniqueName(base: string, used: Set<string>): string {
  let name = base;
  for (let suffix = 2; used.has(name); suffix++) name = base + suffix;
  used.add(name);
  return name;
}
function quotedString(value: string): string {
  // JSON escapes work in both Python and Go; escape source separators and Go's reserved BOM.
  return JSON.stringify(value).replace(/[\u2028\u2029\ufeff]/g, character => "\\u" + character.charCodeAt(0).toString(16).padStart(4, "0"));
}
function goTag(key: string, optional: boolean): string {
  const value = key + (optional ? ",omitempty" : "");
  const tag = "json:" + quotedString(value) + " yaml:" + quotedString(value);
  const backtick = String.fromCharCode(96);
  return tag.includes(backtick) || /[\r\n]/.test(tag) ? quotedString(tag) : backtick + tag + backtick;
}
function valueKind(value: DataValue): string { return Array.isArray(value) ? "array" : typeof value; }
export function generateGoStruct(value: DataValue, rootGo = "Root"): string {
  checkTree(value);
  value = normalizeValue(value);
  const root = goExportedName(rootGo, "Root");
  const names = new Set([root]);
  const declarations: string[] = [];
  function infer(samples: DataValue[], suggested: string, reserved?: string): string {
    const nonNull = samples.filter(value => value !== null);
    if (!nonNull.length) return "interface{}";
    const kinds = new Set(nonNull.map(valueKind));
    if (kinds.size > 1) return "interface{}";
    let type: string;
    const first = nonNull[0]!;
    if (Array.isArray(first)) {
      const elements = (nonNull as DataValue[][]).flat();
      type = "[]" + infer(elements, suggested + "Item");
    } else if (typeof first === "object") {
      const name = reserved ?? uniqueName(goExportedName(suggested, "Object"), names);
      const objects = nonNull as Record<string, DataValue>[];
      const samplesByKey = new Map<string, DataValue[]>();
      for (const object of objects) for (const [key, child] of Object.entries(object)) {
        const values = samplesByKey.get(key);
        if (values) values.push(child);
        else samplesByKey.set(key, [child]);
      }
      const fields = new Set<string>();
      const lines = [...samplesByKey].map(([key, values]) => {
        const missing = values.length < objects.length;
        const field = uniqueName(goExportedName(key), fields);
        let child = infer(values, name + field);
        if (missing && !child.startsWith("*") && child !== "interface{}" && !child.startsWith("[]")) child = "*" + child;
        return "\t" + field + " " + child + " " + goTag(key, missing);
      });
      declarations.push("type " + name + " struct {" + (lines.length ? "\n" + lines.join("\n") + "\n" : "") + "}");
      type = name;
    } else if (typeof first === "number") type = nonNull.every(value => Number.isInteger(value)) ? "int64" : "float64";
    else type = typeof first === "boolean" ? "bool" : "string";
    if (nonNull.length < samples.length && type !== "interface{}" && !type.startsWith("[]")) type = "*" + type;
    return type;
  }
  const rootType = infer([value], root, typeof value === "object" && value !== null && !Array.isArray(value) ? root : undefined);
  if (rootType !== root) declarations.push("type " + root + " " + rootType);
  const index = declarations.findIndex(item => item.startsWith("type " + root + " "));
  if (index > 0) declarations.unshift(declarations.splice(index, 1)[0]!);
  return checkOutput(declarations.join("\n\n") + "\n");
}

function generateContainerValue(value: DataValue, language: "python" | "go", options: ConversionOptions): string {
  checkTree(value);
  value = normalizeValue(value);
  if (value === null || typeof value !== "object") throw new Error("JSON 根节点必须是对象或数组，才能转换为 " + (language === "python" ? "Python dict / list" : "Go map / slice") + "。");
  const python = language === "python";
  const indent = " ".repeat(indentation(options));
  function render(value: DataValue, depth: number): string {
    if (value === null) return python ? "None" : "nil";
    if (typeof value === "boolean") return python ? (value ? "True" : "False") : String(value);
    if (typeof value === "string") return quotedString(value);
    if (typeof value === "number") return String(value);
    const array = Array.isArray(value);
    const open = python ? (array ? "[" : "{") : (array ? "[]interface{}{" : "map[string]interface{}{");
    const close = python && array ? "]" : "}";
    const children = array
      ? value.map(child => render(child, depth + 1))
      : Object.entries(value).map(([key, child]) => quotedString(key) + ": " + render(child, depth + 1));
    if (!children.length) return open + close;
    return open + "\n" + children.map(child => indent.repeat(depth + 1) + child + ",").join("\n") + "\n" + indent.repeat(depth) + close;
  }
  return checkOutput(render(value, 0) + "\n");
}
export function generatePythonValue(value: DataValue, options: ConversionOptions = {}): string {
  return generateContainerValue(value, "python", options);
}
export function generateGoValue(value: DataValue, options: ConversionOptions = {}): string {
  return generateContainerValue(value, "go", options);
}
export function parsePythonValue(input: string): DataValue {
  return parseContainerInput(input, "python");
}
export function parseGoValue(input: string): DataValue {
  return parseContainerInput(input, "go");
}
function parseContainerInput(input: string, language: "python" | "go"): DataValue {
  checkInput(input);
  validUnicode(input);
  const value = parseDataLiteral(input, language, checkNumberToken, MAX_DATA_DEPTH, MAX_DATA_NODES);
  checkTree(value);
  return normalizeValue(value);
}

function xmlName(name: string) {
  if (!/^[\p{L}_][\p{L}\p{N}_.-]*$/u.test(name) || /^xml/i.test(name)) throw new Error("XML 名称 " + JSON.stringify(name) + " 无效；请使用字母或下划线开头的普通元素名。");
}
function isXmlCharacter(code: number): boolean {
  return code === 9 || code === 10 || code === 13 || (code >= 32 && code <= 0xd7ff) || (code >= 0xe000 && code <= 0xfffd) || (code >= 0x10000 && code <= 0x10ffff);
}
function xmlCharacters(value: string) {
  for (const character of value) {
    const code = character.codePointAt(0)!;
    if (!isXmlCharacter(code)) throw new Error("内容包含 XML 1.0 不允许的字符。");
  }
}
function escapeXml(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&apos;").replace(/\r/g, "&#13;").replace(/\n/g, "&#10;").replace(/\t/g, "&#9;");
}
function checkXmlEntities(input: string) {
  // Comments, CDATA and processing instructions do not expand entity references.
  const tokens = /<!\[CDATA\[[\s\S]*?\]\]>|<!--[\s\S]*?-->|<\?[\s\S]*?\?>|(&[^;\s<&]*;?)/g;
  for (const match of input.matchAll(tokens)) {
    if (!match[1]) continue;
    const entity = match[1];
    if (/^&(?:amp|lt|gt|quot|apos);$/.test(entity)) continue;
    const number = /^&#(x[0-9a-fA-F]+|[0-9]+);$/.exec(entity)?.[1];
    if (!number || !isXmlCharacter(number.startsWith("x") ? parseInt(number.slice(1), 16) : Number(number))) throw new Error("XML 包含无效或未定义的实体：" + entity);
  }
}
export function jsonToXml(input: string, options: ConversionOptions = {}): string {
  const value = parseJson(input);
  const root = options.xmlRoot ?? "root";
  xmlName(root);
  let mixedContent = false;
  function prepare(value: DataValue): unknown {
    if (Array.isArray(value)) return value.map(child => Array.isArray(child) ? { item: prepare(child) } : prepare(child));
    if (value !== null && typeof value === "object") {
      if (Object.prototype.hasOwnProperty.call(value, "#text") && Object.keys(value).some(key => key !== "#text" && !key.startsWith("@_"))) mixedContent = true;
      const result: Record<string, unknown> = Object.create(null);
      for (const [key, child] of Object.entries(value)) {
        if (key === "#text" || key.startsWith("@_")) {
          if (key !== "#text") xmlName(key.slice(2));
          if (typeof child === "object" && child !== null) throw new Error("XML 属性和 #text 必须是标量值。");
        } else xmlName(key);
        result[key] = prepare(child);
      }
      return result;
    }
    if (typeof value === "string") { xmlCharacters(value); return escapeXml(value); }
    return value === null ? "" : value;
  }
  const payload = Array.isArray(value) ? { item: prepare(value) } : prepare(value);
  const builder = new XMLBuilder({ ignoreAttributes: false, format: !mixedContent, indentBy: " ".repeat(indentation(options)), suppressEmptyNode: false, processEntities: false, maxNestedTags: MAX_DATA_DEPTH * 2 + 1 });
  const output = checkOutput(builder.build({ [root]: payload }));
  const validation = XMLValidator.validate(output);
  if (validation !== true) throw new Error("XML 生成失败：" + validation.err.msg);
  return output;
}
export function xmlToJson(input: string, options: ConversionOptions = {}): string {
  checkInput(input);
  if (/<!\s*(?:DOCTYPE|ENTITY)\b/i.test(input)) throw new Error("不支持 XML DTD 或自定义实体。");
  validUnicode(input);
  xmlCharacters(input);
  checkXmlEntities(input);
  const validation = XMLValidator.validate(input);
  if (validation !== true) throw new Error("XML 第 " + validation.err.line + " 行：" + validation.err.msg);
  // FXP 5 enables numeric references through htmlEntities; checkXmlEntities above still permits only XML entities.
  const parserOptions = { ignoreAttributes: false, parseTagValue: false, parseAttributeValue: false, trimValues: false, htmlEntities: true, ignoreDeclaration: true, ignorePiTags: true, maxNestedTags: MAX_DATA_DEPTH, onDangerousProperty: (name: string) => { throw new Error("不支持 XML 保留属性名 " + name + "。"); } };
  const ordered: Record<string, unknown>[] = new XMLParser({ ...parserOptions, preserveOrder: true }).parse(input);
  const roots = ordered.filter(node => Object.keys(node).some(key => key !== ":@" && key !== "#text" && !key.startsWith("?")));
  if (roots.length !== 1) throw new Error("XML 必须有且只有一个根元素。");
  const value: unknown = new XMLParser(parserOptions).parse(input);
  checkTree(value);
  return checkOutput(JSON.stringify(normalizeValue(value), null, indentation(options)));
}

const jsonExample = '{\n  "name": "JSTools",\n  "enabled": true,\n  "users": [{ "id": 1, "email": "hello@example.com" }, { "id": 2, "email": null }]\n}';
const yamlExample = 'name: JSTools\nenabled: true\nusers:\n  - id: 1\n    email: hello@example.com\n  - id: 2\n    email: null\n';
export const conversionOperations: ConversionOperation[] = [
  { id: "json-to-yaml", label: "JSON → YAML", input: "json", output: "yaml", example: jsonExample, description: "将 JSON 数据转换为 YAML。", convert: (input, options) => stringify(parseJson(input), { indent: indentation(options), lineWidth: 0 }) },
  { id: "yaml-to-json", label: "YAML → JSON", input: "yaml", output: "json", example: yamlExample, description: "转换数据，展开别名；JSON 不包含 YAML 注释。", convert: (input, options) => JSON.stringify(parseYaml(input), null, indentation(options)) },
  { id: "json-to-go", label: "JSON → Go struct", input: "json", output: "go", example: jsonExample, description: "合并数组对象字段；可空标量使用指针，混合类型使用 interface{}。输出为类型声明，可放入已有 Go 包。", convert: (input, options) => generateGoStruct(parseJson(input), options.rootGo) },
  { id: "yaml-to-go", label: "YAML → Go struct", input: "yaml", output: "go", example: yamlExample, description: "推断嵌套结构、数组与可选字段，生成 JSON / YAML 标签。输出为类型声明。", convert: (input, options) => generateGoStruct(parseYaml(input), options.rootGo) },
  { id: "json-to-xml", label: "JSON → XML", input: "json", output: "xml", example: jsonExample, description: "使用 root 根节点；数组生成重复元素，顶层和嵌套数组使用 item。@_ 前缀表示属性，#text 表示文本；空数组省略，null 生成空元素。", convert: jsonToXml },
  { id: "xml-to-json", label: "XML → JSON", input: "xml", output: "json", example: '<root><name>JSTools</name><users id="1">Alice</users><users id="2">Bob</users></root>', description: "保留根节点；属性使用 @_ 前缀，文本使用 #text，重复元素变为数组。标量保留为字符串；混合文本合并，注释省略，无法还原 JSON 的数字、null 和空数组类型。", convert: xmlToJson },
  { id: "json-to-python", label: "JSON → Python dict / list", input: "json", output: "python", example: jsonExample, description: "根节点须为对象或数组，递归生成 Python dict / list；null、布尔值转换为 None、True / False。输出为可赋给变量的值表达式。", convert: (input, options) => generatePythonValue(parseJson(input), options) },
  { id: "json-to-go-value", label: "JSON → Go map / slice", input: "json", output: "go", example: '[{"name":"JSTools","enabled":true,"meta":{"tags":["Go",null]}},[]]', description: "根节点须为对象或数组，递归生成 map[string]interface{} / []interface{}，null 转换为 nil。输出为可赋给变量的值表达式，无需根类型名。", convert: (input, options) => generateGoValue(parseJson(input), options) },
  { id: "python-to-json", label: "Python dict / list → JSON", input: "python", output: "json", example: '{"name": "JSTools", "enabled": True, "users": [{"id": 1, "email": None}]}', description: "解析 dict / list 数据字面量，支持嵌套、注释、字符串转义和尾逗号；True / False / None 转为 JSON 值。不执行代码，不支持函数、赋值、推导式或特殊对象。", convert: (input, options) => JSON.stringify(parsePythonValue(input), null, indentation(options)) },
  { id: "go-value-to-json", label: "Go map / slice → JSON", input: "go", output: "json", example: 'map[string]interface{}{\n  "name": "JSTools",\n  "enabled": true,\n  "users": []interface{}{map[string]interface{}{"id": 1, "email": nil}},\n}', description: "解析 map[string]T / []T 数据字面量，支持 interface{}、any、常见标量类型、嵌套容器、注释和原始字符串；nil 转为 null。不执行 Go 代码。", convert: (input, options) => JSON.stringify(parseGoValue(input), null, indentation(options)) },
];
export function registerConversion(operation: ConversionOperation): void {
  if (!operation.id || conversionOperations.some(item => item.id === operation.id)) throw new Error("转换操作 " + operation.id + " 已存在或无效。");
  conversionOperations.push(operation);
}
export function convertData(operationId: string, input: string, options: ConversionOptions = {}): string {
  checkInput(input);
  const operation = conversionOperations.find(item => item.id === operationId);
  if (!operation) throw new Error("未知转换操作：" + operationId);
  return checkOutput(operation.convert(input, options));
}
