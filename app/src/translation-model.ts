export const translationLanguages = [
  { code: "zh-CN", name: "简体中文" }, { code: "zh-TW", name: "繁体中文" },
  { code: "en", name: "英语" }, { code: "ja", name: "日语" }, { code: "ko", name: "韩语" },
  { code: "fr", name: "法语" }, { code: "de", name: "德语" }, { code: "es", name: "西班牙语" },
  { code: "ru", name: "俄语" }, { code: "pt", name: "葡萄牙语" }, { code: "it", name: "意大利语" },
] as const;
export interface TranslationResult { text: string; detectedLanguage: string | null; targetLanguage: string }
export function smartTranslationTarget(text: string): string {
  const han = text.match(/[\p{Script=Han}]/gu)?.length ?? 0;
  const latin = text.match(/[A-Za-z]/g)?.length ?? 0;
  return han > 0 && han * 2 >= latin ? "en" : "zh-CN";
}
export function languageName(code: string | null): string {
  if (!code) return "自动检测";
  return translationLanguages.find(language => language.code === code || language.code === (code === "zh" ? "zh-CN" : code))?.name ?? code;
}
export function validateTranslation(text: string, source: string, target: string): string | null {
  if (!text.trim()) return "请先输入要翻译的内容。";
  if (Array.from(text).length > 5000) return "每次最多翻译 5000 个字符，请缩短内容。";
  const known = (code: string) => translationLanguages.some(language => language.code === code);
  if ((source !== "auto" && !known(source)) || (target !== "smart" && !known(target))) return "翻译语言选项无效。";
  return null;
}
export function parseTranslationResponse(value: unknown, targetLanguage: string): TranslationResult {
  if (Array.isArray(value) && Array.isArray(value[0]) && typeof value[0][0] === "string") {
    const text = value.map(row => Array.isArray(row) && typeof row[0] === "string" ? row[0] : "").join("\n");
    if (!text.trim()) throw new Error("翻译服务没有返回译文，请重试。");
    return { text, detectedLanguage: typeof value[0][1] === "string" ? value[0][1] : null, targetLanguage };
  }
  if (Array.isArray(value) && typeof value[0] === "string") {
    const text = value.filter(row => typeof row === "string").join("\n");
    if (!text.trim()) throw new Error("翻译服务没有返回译文，请重试。");
    return { text, detectedLanguage: null, targetLanguage };
  }
  if (!Array.isArray(value) || !Array.isArray(value[0])) throw new Error("翻译服务返回了无法识别的结果，请重试。");
  const text = value[0].map(segment => Array.isArray(segment) && typeof segment[0] === "string" ? segment[0] : "").join("");
  if (!text.trim()) throw new Error("翻译服务没有返回译文，请重试。");
  return { text, detectedLanguage: typeof value[2] === "string" ? value[2] : null, targetLanguage };
}
export function parseGooglePageResponse(body: string, targetLanguage: string): TranslationResult {
  for (const line of body.split("\n")) {
    let rows: unknown;
    try { rows = JSON.parse(line); } catch { continue; }
    if (!Array.isArray(rows)) continue;
    for (const row of rows) {
      if (!Array.isArray(row) || row[1] !== "MkEWBc" || typeof row[2] !== "string") continue;
      const value = JSON.parse(row[2]);
      const segments = value?.[1]?.[0]?.[0]?.[5];
      if (!Array.isArray(segments)) throw new Error("翻译服务没有返回译文，请重试。");
      const text = segments.map(segment => Array.isArray(segment) && typeof segment[0] === "string" ? segment[0] : "").join("");
      if (!text.trim()) throw new Error("翻译服务没有返回译文，请重试。");
      return { text, detectedLanguage: typeof value[2] === "string" ? value[2] : null, targetLanguage };
    }
  }
  throw new Error("翻译服务返回了无法识别的结果，请重试。");
}
