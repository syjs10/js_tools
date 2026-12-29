import { invoke, isTauri } from "@tauri-apps/api/core";
import { parseGooglePageResponse, parseTranslationResponse, smartTranslationTarget, validateTranslation, type TranslationResult } from "./translation-model";

const cache = new Map<string, { value: TranslationResult; expires: number }>();
const pending = new Map<string, Promise<TranslationResult>>();
let cooldownUntil = 0;
let lastRequest = 0;

async function requestBrowser(text: string, source: string, target: string): Promise<TranslationResult> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 20000);
  try {
    let failure: unknown;
    for (const page of [true, false]) {
      try {
        const url = page ? "https://translate.google.com/_/TranslateWebserverUi/data/batchexecute" : "https://translate.googleapis.com/translate_a/t?" + new URLSearchParams({ client: "dict-chrome-ex", sl: source, tl: target, dt: "t", q: text });
        const body = new URLSearchParams({ "f.req": JSON.stringify([[["MkEWBc", JSON.stringify([[text, source, target, true], [null]]), null, "generic"]]]) });
        const response = await fetch(url, { method: page ? "POST" : "GET", body: page ? body : undefined, signal: controller.signal, referrerPolicy: "no-referrer", credentials: "omit" });
        if (response.status === 429) {
          cooldownUntil = Date.now() + 60000;
          throw new Error("翻译服务请求过于频繁（HTTP 429），已暂停自动请求，请一分钟后重试。");
        }
        if (!response.ok) throw new Error("翻译服务暂不可用（HTTP " + response.status + "），请稍后重试。");
        return page ? parseGooglePageResponse(await response.text(), target) : parseTranslationResponse(await response.json(), target);
      } catch (cause) {
        if (controller.signal.aborted || Date.now() < cooldownUntil) throw cause;
        failure = cause;
      }
    }
    throw failure;
  } catch (cause) {
    if (controller.signal.aborted) throw new Error("翻译请求超时，请稍后重试。");
    if (cause instanceof Error && cause.name !== "TypeError") throw cause;
    throw new Error("无法连接翻译服务，请检查网络或代理后重试。");
  } finally { clearTimeout(timer); lastRequest = Date.now(); }
}
export async function translateText(text: string, source: string, target: string, signal?: AbortSignal): Promise<TranslationResult> {
  const error = validateTranslation(text, source, target); if (error) throw new Error(error);
  if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
  const actualTarget = target === "smart" ? smartTranslationTarget(text) : target;
  const key = JSON.stringify([text, source, actualTarget]);
  const saved = cache.get(key);
  if (saved && saved.expires > Date.now()) return saved.value;
  let promise = pending.get(key);
  if (!promise) {
    const native = isTauri();
    if (!native && Date.now() < cooldownUntil) throw new Error("翻译服务请求过于频繁（HTTP 429），请一分钟后重试。");
    if (!native && (pending.size > 0 || Date.now() - lastRequest < 700)) throw new Error("翻译请求间隔太短，请稍后重试。");
    promise = (native ? invoke<TranslationResult>("translate_text", { text, source, target: actualTarget }) : requestBrowser(text, source, actualTarget)).then(value => {
      if (cache.size >= 40) cache.delete(cache.keys().next().value!);
      cache.set(key, { value, expires: Date.now() + 300000 });
      return value;
    }).finally(() => pending.delete(key));
    pending.set(key, promise);
  }
  // Leaving a tool must not cancel another caller of the same native request.
  const value = await promise;
  if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
  return value;
}
