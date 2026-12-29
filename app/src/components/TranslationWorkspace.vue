<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { appSettings } from "../settings-api";
import { translateText } from "../translation-api";
import { languageName, smartTranslationTarget, translationLanguages, validateTranslation, type TranslationResult } from "../translation-model";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const input = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const source = ref(initial.source === "auto" || translationLanguages.some(language => language.code === initial.source) ? initial.source as string : String(appSettings.value.plugins.translate?.source ?? "auto"));
const target = ref(initial.target === "smart" || translationLanguages.some(language => language.code === initial.target) ? initial.target as string : String(appSettings.value.plugins.translate?.target ?? "smart"));
const automatic = ref(typeof initial.automatic === "boolean" ? initial.automatic : Boolean(appSettings.value.plugins.translate?.autoTranslate ?? false));
function initialResult(): TranslationResult | null {
  const value = initial.result;
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const row = value as Record<string, unknown>;
  if (typeof row.text !== "string" || (row.detectedLanguage !== null && typeof row.detectedLanguage !== "string") || typeof row.targetLanguage !== "string" || !translationLanguages.some(language => language.code === row.targetLanguage)) return null;
  return { text: row.text, detectedLanguage: row.detectedLanguage, targetLanguage: row.targetLanguage };
}
const result = ref<TranslationResult | null>(initialResult());
const busy = ref(false);
const error = ref("");
const status = ref("");
const inputRef = ref<HTMLTextAreaElement | null>(null);
const outputRef = ref<HTMLTextAreaElement | null>(null);
const count = computed(() => Array.from(input.value).length);
const targetName = computed(() => languageName(target.value === "smart" ? smartTranslationTarget(input.value) : target.value));
let version = 0;
let timer: ReturnType<typeof setTimeout> | undefined;
let controller: AbortController | undefined;
let disposed = false;

function invalidate() { version++; controller?.abort(); controller = undefined; if (timer) clearTimeout(timer); busy.value = false; result.value = null; error.value = ""; status.value = ""; }
watch([input, source, target], () => { invalidate(); schedule(); }, { flush: "sync" });
watch(automatic, () => { if (timer) clearTimeout(timer); if (automatic.value) schedule(); });
watch(() => appSettings.value.plugins.translate, value => { source.value = String(value?.source ?? "auto"); target.value = String(value?.target ?? "smart"); automatic.value = Boolean(value?.autoTranslate ?? false); });
function schedule() { if (automatic.value && input.value.trim() && count.value <= 5000) timer = setTimeout(() => { void translate(); }, 700); }
async function translate() {
  if (timer) clearTimeout(timer);
  controller?.abort();
  const request = ++version;
  busy.value = false;
  const text = input.value;
  const invalid = validateTranslation(text, source.value, target.value);
  if (invalid) { error.value = invalid; return; }
  const abort = new AbortController(); controller = abort;
  busy.value = true; error.value = ""; status.value = "";
  try { const value = await translateText(text, source.value, target.value, abort.signal); if (!disposed && request === version) result.value = value; }
  catch (cause) { if (!disposed && request === version && !abort.signal.aborted) error.value = cause instanceof Error ? cause.message : String(cause); }
  finally { if (!disposed && request === version) busy.value = false; }
}
function focus() { inputRef.value?.focus(); }
function swap() {
  const detected = source.value === "auto" ? result.value?.detectedLanguage ?? (smartTranslationTarget(input.value) === "en" ? "zh-CN" : "en") : source.value;
  const nextSource = target.value === "smart" ? smartTranslationTarget(input.value) : target.value;
  const text = result.value?.text;
  source.value = nextSource;
  target.value = detected === "zh" ? "zh-CN" : translationLanguages.some(language => language.code === detected) ? detected : "smart";
  if (text) input.value = text;
  focus();
}
async function copy() {
  const text = result.value?.text; if (!text) return;
  const request = version;
  try { await navigator.clipboard.writeText(text); if (request === version) status.value = "已复制译文"; }
  catch { outputRef.value?.focus(); outputRef.value?.select(); status.value = "已选中译文，请按 Ctrl/⌘ + C 复制"; }
}
function onKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.defaultPrevented) return;
  if ((event.metaKey || event.ctrlKey) && event.key === "Enter") { event.preventDefault(); event.stopPropagation(); if (!event.repeat) void translate(); }
}
onMounted(() => { focus(); if (!result.value) schedule(); });
onUnmounted(() => { disposed = true; invalidate(); });
function getState(): Record<string, unknown> {
  return { source: source.value, target: target.value, automatic: automatic.value, result: result.value ? { ...result.value } : null };
}
defineExpose({ focus, run: translate, getState });
</script>

<template>
  <section class="translation-workspace" aria-label="文本翻译工作区" @keydown="onKeydown">
    <div class="translation-toolbar">
      <div class="language-pair"><label><span>原文语言</span><select v-model="source" aria-label="原文语言"><option value="auto">自动检测</option><option v-for="language in translationLanguages" :key="language.code" :value="language.code">{{ language.name }}</option></select></label><button class="swap" type="button" aria-label="交换翻译语言" title="交换语言，使用译文作为新原文" @click="swap">⇄</button><label><span>译文语言</span><select v-model="target" aria-label="译文语言"><option value="smart">中英互译</option><option v-for="language in translationLanguages" :key="language.code" :value="language.code">{{ language.name }}</option></select></label></div>
      <label class="auto-translate"><input v-model="automatic" type="checkbox" />自动翻译</label>
      <button class="translate-button" type="button" :disabled="busy || !input.trim() || count > 5000" @click="translate">{{ busy ? '正在翻译…' : '翻译' }} <kbd>⌘ ↵</kbd></button>
    </div>
    <div class="translation-editors"><div class="translation-pane"><div class="pane-heading"><strong>原文</strong><span>{{ count }} / 5000</span><button type="button" :disabled="!input" @click="input = ''; focus()">清空</button></div><textarea ref="inputRef" v-model="input" class="translation-text" aria-label="翻译原文" placeholder="输入或粘贴文字，Ctrl/⌘ + Enter 翻译…" spellcheck="false" /><div class="pane-bottom"><span>{{ source === 'auto' && result?.detectedLanguage ? '检测为 ' + languageName(result.detectedLanguage) : '保留段落与换行' }}</span></div></div><div class="translation-pane result-pane"><div class="pane-heading"><strong>译文</strong><span>{{ result ? languageName(result.targetLanguage) : targetName }}</span><button type="button" :disabled="!result" @click="copy">复制</button></div><textarea v-if="result" ref="outputRef" class="translation-text" :value="result.text" readonly aria-label="翻译结果" spellcheck="false" /><div v-else class="translation-empty" aria-live="polite"><span class="empty-symbol">文 ⇄ A</span><strong>{{ busy ? '正在翻译' : '译文显示在这里' }}</strong><span>{{ busy ? '请稍候…' : '选择语言，点击翻译' }}</span></div><div class="pane-bottom"><span>{{ result ? Array.from(result.text).length + ' 字符' : '自动识别 · 多语言' }}</span></div></div></div>
    <div class="translation-message" aria-live="polite"><span v-if="error" class="error" role="alert">{{ error }}</span><span v-else>{{ status || 'Google 翻译 · 点击翻译时发送原文；开启自动翻译后随输入发送' }}</span><button v-if="error" type="button" :disabled="busy" @click="translate">重试</button></div>
    <footer><span>Ctrl / ⌘ + Enter 翻译</span><span>{{ detached ? 'Esc 关闭窗口' : 'Esc 返回工具列表' }}</span></footer>
  </section>
</template>

<style scoped>
.translation-workspace{display:flex;flex:1;flex-direction:column;min-height:0;border-top:1px solid var(--line)}.translation-toolbar{display:flex;flex-wrap:wrap;align-items:center;gap:12px;padding:14px 16px}.language-pair{display:flex;align-items:center;gap:8px;flex:1}.language-pair label{display:flex;flex-direction:column;gap:5px}.language-pair label>span{font-size:10px;color:var(--muted)}.language-pair select{min-width:120px}button{border:1px solid var(--line);border-radius:7px;background:var(--field);color:inherit;padding:7px 10px;font-size:11px}.swap{border:0;background:transparent;color:var(--muted);font-size:22px;margin-top:14px}.auto-translate{display:flex;gap:5px;align-items:center;font-size:11px;color:var(--muted);white-space:nowrap}.auto-translate input{accent-color:var(--accent)}.translate-button{background:#6258d6;border-color:#6258d6;color:white;font-size:12px;white-space:nowrap}.translate-button kbd{margin-left:6px;opacity:.75;font:inherit;font-size:10px}button:disabled{opacity:.4;cursor:default}.translation-editors{display:grid;grid-template-columns:1fr 1fr;flex:1;min-height:100px;margin:0 16px;border:1px solid var(--line);border-radius:10px;overflow:hidden;background:var(--field)}.translation-pane{display:flex;flex-direction:column;min-height:0;min-width:0}.result-pane{border-left:1px solid var(--line)}.pane-heading{display:flex;align-items:center;gap:10px;padding:10px 12px;border-bottom:1px solid var(--line);font-size:11px;flex:none}.pane-heading strong{font-weight:600}.pane-heading>span{margin-left:auto;color:var(--muted);font-size:10px}.pane-heading button{padding:3px 7px;border:0;color:var(--accent);background:transparent}.translation-text{flex:1;min-height:0;width:100%;resize:none;border:0;outline:0;background:transparent;color:inherit;padding:14px;font:13px/1.85 -apple-system,BlinkMacSystemFont,"Segoe UI",sans-serif;overflow-wrap:anywhere;user-select:text}.translation-text::placeholder{color:var(--muted)}.translation-pane:focus-within{box-shadow:inset 0 0 0 1px var(--accent)}.pane-bottom{display:flex;align-items:center;padding:8px 12px;color:var(--muted);font-size:10px;flex:none}.translation-empty{display:flex;flex:1;min-height:0;align-items:center;justify-content:center;flex-direction:column;gap:9px;color:var(--muted);padding:20px;font-size:11px}.empty-symbol{font-size:28px;color:var(--accent);opacity:.45}.translation-empty strong{font-weight:500}.translation-message{display:flex;align-items:center;gap:10px;padding:10px 18px;font-size:10px;color:var(--muted);line-height:1.5;min-height:36px;flex:none}.error{color:#c44653}footer{display:flex;justify-content:space-between;gap:10px;padding:10px 18px;border-top:1px solid var(--line);font-size:10px;color:var(--muted);flex:none}@media(max-width:620px){.translation-toolbar{gap:8px;padding:10px}.language-pair select{min-width:105px}.translation-editors{margin:0 10px;grid-template-columns:1fr;overflow:auto}.translation-pane{min-height:160px}.result-pane{border-left:0;border-top:1px solid var(--line)}.translation-message{padding:8px 12px}}
</style>
