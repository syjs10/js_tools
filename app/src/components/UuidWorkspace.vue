<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { createUuidGenerator, formatUuid, isValidUuid, UUID_MAX_BATCH, type UuidVersion } from "../generator-model";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
defineEmits<{ 'update:modelValue': [value: string] }>();
const version = ref<UuidVersion>(initial.version === 7 ? 7 : 4);
const count = ref<number | string>(typeof initial.count === "string" || (typeof initial.count === "number" && Number.isFinite(initial.count)) ? initial.count : 1);
const uppercase = ref(typeof initial.uppercase === "boolean" ? initial.uppercase : false);
const hyphens = ref(typeof initial.hyphens === "boolean" ? initial.hyphens : true);
const initialValues: unknown[] | null = Array.isArray(initial.values) && initial.values.length <= UUID_MAX_BATCH ? Array.from(initial.values) : null;
const restoredValues = initialValues && initialValues.every((value): value is string => typeof value === "string" && isValidUuid(value)) ? [...initialValues] : null;
const values = ref<string[]>(restoredValues ?? []);
const generatedVersion = ref<UuidVersion>(initial.generatedVersion === 4 || initial.generatedVersion === 7 ? initial.generatedVersion : version.value);
const error = ref(typeof initial.error === "string" ? initial.error : "");
const status = ref(typeof initial.status === "string" ? initial.status : "");
const countRef = ref<HTMLInputElement | null>(null);
const outputRef = ref<HTMLTextAreaElement | null>(null);
const generate = createUuidGenerator();
const output = computed(() => values.value.map(value => formatUuid(value, { uppercase: uppercase.value, hyphens: hyphens.value })).join("\n"));
let disposed = false;
let copyVersion = 0;

function focus() { countRef.value?.focus(); }
function run() {
  if (disposed) return;
  copyVersion++;
  status.value = "";
  error.value = "";
  try {
    const next = generate({ version: version.value, count: Number(count.value) });
    values.value = next;
    generatedVersion.value = version.value;
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : String(cause);
  }
}
async function copyAll() {
  if (!output.value || disposed) return;
  const request = ++copyVersion;
  status.value = "";
  try {
    await navigator.clipboard.writeText(output.value);
    if (!disposed && request === copyVersion) status.value = "已复制全部 UUID";
  } catch {
    if (!disposed && request === copyVersion) {
      outputRef.value?.focus();
      outputRef.value?.select();
      status.value = "已选中 UUID，请按 Ctrl / ⌘ + C 复制";
    }
  }
}
watch([uppercase, hyphens, version, count], () => { copyVersion++; status.value = ""; error.value = ""; }, { flush: "sync" });
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
    event.preventDefault(); event.stopPropagation();
    if (!event.repeat) run();
  }
}
onMounted(() => { if (restoredValues === null) run(); focus(); });
onUnmounted(() => { disposed = true; copyVersion++; });
function getState(): Record<string, unknown> {
  return { version: version.value, count: count.value, uppercase: uppercase.value, hyphens: hyphens.value, values: [...values.value], generatedVersion: generatedVersion.value, error: error.value, status: status.value };
}
defineExpose({ focus, run, getState });
</script>

<template>
  <section class="uuid-workspace" aria-label="UUID 生成工作区" @keydown="onKeydown">
    <div class="uuid-layout">
      <aside class="options-card" aria-label="UUID 生成选项">
        <h2>生成 UUID</h2>
        <p class="description">选择版本与数量，批量生成唯一标识。</p>
        <label class="field"><span>UUID 版本</span><select v-model="version" aria-label="UUID 版本"><option :value="4">v4 · 随机 UUID</option><option :value="7">v7 · 按时间排序</option></select></label>
        <label class="field"><span>生成数量</span><input ref="countRef" v-model.number="count" type="number" min="1" :max="UUID_MAX_BATCH" step="1" :aria-invalid="Boolean(error)" :aria-describedby="error ? 'uuid-error' : undefined" /></label>
        <div class="format-options"><label><input v-model="uppercase" type="checkbox" />大写字母</label><label><input v-model="hyphens" type="checkbox" />保留连字符</label></div>
        <button class="primary" type="button" @click="run">重新生成 <kbd>⌘ ↵</kbd></button>
        <p class="note">每批 1–1000 个。v4 使用安全随机数；v7 保留毫秒时间并按生成顺序递增。</p>
        <p v-if="error" id="uuid-error" class="error" role="alert">{{ error }}</p>
      </aside>
      <div class="output-card">
        <div class="card-heading"><strong>UUID v{{ generatedVersion }}</strong><span>{{ values.length }} 个</span><button type="button" :disabled="!values.length" @click="copyAll">复制全部</button></div>
        <textarea ref="outputRef" class="uuid-output" :value="output" readonly aria-label="UUID 生成结果，每行一个" spellcheck="false" wrap="off" />
        <div class="card-bottom">{{ hyphens ? '8–4–4–4–12 格式' : '32 位紧凑格式' }} · {{ uppercase ? '大写' : '小写' }}</div>
      </div>
    </div>
    <footer><span role="status">{{ status || '本地生成 · RFC 9562' }}</span><span>{{ detached ? 'Esc 关闭窗口' : 'Esc 返回工具列表' }}</span></footer>
  </section>
</template>

<style scoped>
.uuid-workspace { display: flex; flex: 1; flex-direction: column; min-height: 0; border-top: 1px solid var(--line); background: var(--surface); }
.uuid-layout { display: grid; grid-template-columns: 220px minmax(0, 1fr); gap: 14px; flex: 1; min-height: 0; padding: 16px; }
.options-card, .output-card { border: 1px solid var(--line); border-radius: 10px; background: var(--field); min-width: 0; }
.options-card { padding: 16px; overflow-y: auto; } h2 { margin: 0; font-size: 14px; font-weight: 600; }
.description, .note { color: var(--muted); font-size: 11px; line-height: 1.7; margin: 9px 0 18px; }.note { margin: 14px 0 0; font-size: 10px; }
.field { display: flex; flex-direction: column; gap: 7px; margin-bottom: 16px; font-size: 11px; }.field > span { color: var(--muted); }.field input { width: 100%; min-width: 0; box-sizing: border-box; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); color: inherit; padding: 9px 12px; font: inherit; font-size: 12px; }.field input:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
.format-options { display: flex; flex-direction: column; gap: 12px; margin: 18px 0; font-size: 11px; }.format-options label { display: flex; align-items: center; gap: 7px; }.format-options input { accent-color: var(--accent); }
button { padding: 7px 10px; border: 1px solid var(--line); border-radius: 7px; color: inherit; background: var(--field); font-size: 11px; }button:hover:not(:disabled) { border-color: var(--accent); }button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }button:disabled { opacity: .4; cursor: default; }.primary { width: 100%; border-color: var(--accent); color: var(--accent); background: var(--surface); font-weight: 600; }.primary kbd { margin-left: 8px; font: inherit; opacity: .65; }
.output-card { display: flex; flex-direction: column; min-height: 150px; overflow: hidden; }.card-heading { display: flex; align-items: center; gap: 12px; border-bottom: 1px solid var(--line); padding: 10px 12px; font-size: 12px; }.card-heading strong { font-weight: 600; }.card-heading span { margin-left: auto; color: var(--muted); font-size: 10px; }.card-heading button { color: var(--accent); }
.uuid-output { display: block; flex: 1; width: 100%; min-height: 0; box-sizing: border-box; padding: 14px; border: 0; outline: 0; resize: none; background: transparent; color: inherit; font: 12px/2 ui-monospace, 'SFMono-Regular', Menlo, monospace; user-select: text; }.output-card:focus-within { border-color: var(--accent); }.card-bottom { padding: 9px 12px; color: var(--muted); border-top: 1px solid var(--line); font-size: 10px; }.error { color: #c44653; font-size: 11px; line-height: 1.7; user-select: text; }
footer { display: flex; flex: none; justify-content: space-between; gap: 10px; border-top: 1px solid var(--line); padding: 10px 16px; color: var(--muted); font-size: 10px; }
@media (max-width: 620px) { .uuid-layout { grid-template-columns: 1fr; overflow-y: auto; padding: 10px; gap: 10px; }.options-card { overflow: visible; }.output-card { min-height: 240px; }.format-options { flex-direction: row; flex-wrap: wrap; }.uuid-output { min-height: 160px; }.description { margin-bottom: 12px; } }
</style>
