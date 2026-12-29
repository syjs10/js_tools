import { invoke, isTauri } from "@tauri-apps/api/core";
import { parseTranslationResponse, smartTranslationTarget, validateTranslation, type TranslationResult } from "./translation-model";

export async function translateText(text: string, source: string, target: string, signal?: AbortSignal): Promise<TranslationResult> {
  const error = validateTranslation(text, source, target); if (error) throw new Error(error);
  const actualTarget = target === "smart" ? smartTranslationTarget(text) : target;
  if (isTauri()) return invoke("translate_text", { text, source, target: actualTarget });
  const controller = new AbortController();
  const abort = () => controller.abort();
  signal?.addEventListener("abort", abort, { once: true });
  const timer = window.setTimeout(abort, 20000);
  try {
    if (signal?.aborted) throw new DOMException("Aborted", "AbortError");
    const params = new URLSearchParams({ client: "gtx", sl: source, tl: actualTarget, dt: "t", q: text });
    const response = await fetch("https://translate.googleapis.com/translate_a/single?" + params, { signal: controller.signal, referrerPolicy: "no-referrer", credentials: "omit" });
    if (!response.ok) throw new Error("翻译服务暂不可用，请稍后重试。");
    return parseTranslationResponse(await response.json(), actualTarget);
  } catch (cause) {
    if (signal?.aborted) throw cause;
    if (cause instanceof Error && cause.name !== "TypeError" && cause.name !== "AbortError") throw cause;
    throw new Error("无法连接翻译服务，请检查网络或代理后重试。");
  } finally { window.clearTimeout(timer); signal?.removeEventListener("abort", abort); }
}
