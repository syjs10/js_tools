<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from "vue";
import { appSettings } from "../settings-api";
import { defaultTimeZone, formatTimestamp, parseTimestamp, shiftTimestamp, timestampDifference, timeZoneOffsetLabel, timeZones, type TimestampUnit } from "../timestamp-model";

const props = defineProps<{ modelValue: string; initialState?: Record<string, unknown>; detached?: boolean }>();
const initial = props.initialState && typeof props.initialState === "object" && !Array.isArray(props.initialState) ? props.initialState : {};
const emit = defineEmits<{ 'update:modelValue': [value: string] }>();
const input = computed({ get: () => props.modelValue, set: value => emit('update:modelValue', value) });
const tab = ref<'timestamp' | 'zones' | 'calculator'>(initial.tab === 'zones' || initial.tab === 'calculator' ? initial.tab : 'timestamp');
const inputRef = ref<HTMLInputElement | null>(null);
const plugin = appSettings.value.plugins.timestamp;
function initialZone(): string {
  if (typeof initial.zone === 'string') {
    try { new Intl.DateTimeFormat('en', { timeZone: initial.zone }); return initial.zone; } catch { /* Use the configured zone for invalid snapshots. */ }
  }
  return String(plugin?.timeZone ?? 'system') === 'system' ? defaultTimeZone() : String(plugin?.timeZone);
}
const zone = ref(initialZone());
const inputUnit = ref<TimestampUnit>(initial.inputUnit === 'auto' || initial.inputUnit === 'seconds' || initial.inputUnit === 'milliseconds' || initial.inputUnit === 'nanoseconds'
  ? initial.inputUnit : (plugin?.unit as TimestampUnit | undefined) ?? 'auto');
const now = ref(BigInt(Date.now()) * 1000000n);
const copyStatus = ref('');
const zoneQuery = ref(typeof initial.zoneQuery === 'string' ? initial.zoneQuery : '');
const calculatorMode = ref<'shift' | 'difference'>(initial.calculatorMode === 'difference' ? 'difference' : 'shift');
const amount = ref(typeof initial.amount === 'string' ? initial.amount : '1');
const shiftUnit = ref<'seconds' | 'minutes' | 'hours' | 'days'>(initial.shiftUnit === 'seconds' || initial.shiftUnit === 'minutes' || initial.shiftUnit === 'hours' ? initial.shiftUnit : 'days');
const direction = ref<1 | -1>(initial.direction === -1 ? -1 : 1);
const end = ref(typeof initial.end === 'string' ? initial.end : '');
let clock: ReturnType<typeof setInterval> | undefined;
let disposed = false;
let copyVersion = 0;
const tabs = [{ id: 'timestamp', name: '时间戳' }, { id: 'zones', name: '时区' }, { id: 'calculator', name: '计算器' }] as const;
const outputUnits = [{ id: 'seconds', name: '秒' }, { id: 'milliseconds', name: '毫秒' }, { id: 'nanoseconds', name: '纳秒' }] as const;
const units = [{ id: 'auto', name: '自动识别' }, ...outputUnits] as const;
const zoneOptions = computed(() => timeZones.some(item => item.id === zone.value) ? timeZones : [{ id: zone.value, name: '本地时区' }, ...timeZones]);
const parsed = computed(() => {
  try { return { value: parseTimestamp(input.value, zone.value, inputUnit.value), error: '' }; }
  catch (cause) { return { value: null, error: cause instanceof Error ? cause.message : String(cause) }; }
});
const converted = computed(() => parsed.value.value === null ? null : formatTimestamp(parsed.value.value, zone.value));
const tableTime = computed(() => parsed.value.error ? null : parsed.value.value ?? now.value);
const formatted = computed(() => tableTime.value === null ? null : formatTimestamp(tableTime.value, zone.value));
const formats = computed(() => [
  { id: 'standard', name: '标准时间(秒)', value: formatted.value?.standard ?? '', unit: 'auto' as TimestampUnit },
  { id: 'seconds', name: 'Unix时间戳(秒)', value: formatted.value?.seconds ?? '', unit: 'seconds' as TimestampUnit },
  { id: 'standardMilliseconds', name: '标准时间(毫秒)', value: formatted.value?.standardMilliseconds ?? '', unit: 'auto' as TimestampUnit },
  { id: 'milliseconds', name: 'Unix时间戳(毫秒)', value: formatted.value?.milliseconds ?? '', unit: 'milliseconds' as TimestampUnit },
]);
const zones = computed(() => zoneOptions.value.filter(item => !zoneQuery.value.trim() || (item.id + ' ' + item.name).toLowerCase().includes(zoneQuery.value.trim().toLowerCase())).map(item => ({ ...item,
  offset: timeZoneOffsetLabel(item.id, tableTime.value ?? now.value),
  time: tableTime.value === null ? '' : formatTimestamp(tableTime.value, item.id).standardMilliseconds,
})));
const calculation = computed(() => {
  if (parsed.value.error) return { time: null, difference: null, error: parsed.value.error };
  const base = parsed.value.value ?? now.value;
  try {
    if (calculatorMode.value === 'shift') return { time: formatTimestamp(shiftTimestamp(base, amount.value, shiftUnit.value, direction.value), zone.value), difference: null, error: '' };
    const ending = parseTimestamp(end.value, zone.value, inputUnit.value);
    return { time: null, difference: ending === null ? null : timestampDifference(base, ending), error: '' };
  } catch (cause) { return { time: null, difference: null, error: cause instanceof Error ? cause.message : String(cause) }; }
});
function zoneLabel(id: string) { return timeZoneOffsetLabel(id, tableTime.value ?? now.value) + ' ' + id + ' - ' + (zoneOptions.value.find(item => item.id === id)?.name ?? '本地时区'); }
function focus() { inputRef.value?.focus(); }
function useTime(value: string, unit: TimestampUnit = 'auto') { inputUnit.value = unit; input.value = value; copyStatus.value = ''; focus(); }
function loadNow() { useTime(formatTimestamp(BigInt(Date.now()) * 1000000n, zone.value).standardMilliseconds); }
async function copy(value: string, name: string) {
  if (!value) return;
  const request = ++copyVersion; copyStatus.value = '';
  try { await navigator.clipboard.writeText(value); if (!disposed && request === copyVersion) copyStatus.value = '已复制' + name; }
  catch { if (!disposed && request === copyVersion) copyStatus.value = '复制失败，可选中结果按 Ctrl / ⌘ + C 复制'; }
}
function onKeydown(event: KeyboardEvent) {
  if (event.defaultPrevented || event.isComposing) return;
  if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) { event.preventDefault(); event.stopPropagation(); focus(); }
}
function onTabKeydown(event: KeyboardEvent, index: number) {
  if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
  event.preventDefault();
  const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
  tab.value = tabs[next]!.id; document.getElementById('timestamp-tab-' + tab.value)?.focus();
}
onMounted(() => { focus(); clock = setInterval(() => { now.value = BigInt(Date.now()) * 1000000n; }, 1000); });
onUnmounted(() => { disposed = true; copyVersion++; if (clock) clearInterval(clock); });
function getState(): Record<string, unknown> {
  return { zone: zone.value, inputUnit: inputUnit.value, tab: tab.value, zoneQuery: zoneQuery.value, calculatorMode: calculatorMode.value, amount: amount.value, shiftUnit: shiftUnit.value, direction: direction.value, end: end.value };
}
defineExpose({ focus, run: focus, getState });
</script>

<template>
  <section class="timestamp-workspace" aria-label="时间戳工作区" @keydown="onKeydown">
    <div class="timestamp-tabs" role="tablist" aria-label="时间工具">
      <button v-for="(item, index) in tabs" :id="'timestamp-tab-' + item.id" :key="item.id" type="button" role="tab" :aria-selected="tab === item.id" :aria-controls="'timestamp-panel-' + item.id" :tabindex="tab === item.id ? 0 : -1" :class="{ selected: tab === item.id }" @click="tab = item.id" @keydown="onTabKeydown($event, index)">{{ item.name }}</button>
    </div>
    <div :id="'timestamp-panel-' + tab" class="timestamp-panel" role="tabpanel" :aria-labelledby="'timestamp-tab-' + tab">
      <div class="field-row zone-field"><label for="timestamp-zone">时区</label><select id="timestamp-zone" v-model="zone" aria-label="时间戳时区"><option v-for="item in zoneOptions" :key="item.id" :value="item.id">{{ zoneLabel(item.id) }}</option></select></div>
      <div class="field-row input-field"><label for="timestamp-input">{{ tab === 'calculator' ? '起始' : '输入' }}</label><input id="timestamp-input" ref="inputRef" v-model="input" :aria-label="tab === 'calculator' ? '计算起始时间' : '时间戳或日期输入'" placeholder="支持 YYYY-MM-DD HH:mm:ss[.小数] 与时间戳(秒/毫秒/纳秒)输入" :aria-invalid="Boolean(parsed.error)" :aria-describedby="parsed.error ? 'timestamp-error' : undefined" autocomplete="off" spellcheck="false" /><select v-model="inputUnit" class="unit-select" aria-label="输入时间戳单位"><option v-for="item in units" :key="item.id" :value="item.id">{{ item.name }}</option></select><button v-if="input" type="button" class="clear-input" aria-label="清空时间输入" @click="input = ''; focus()">×</button></div>
      <p v-if="parsed.error" id="timestamp-error" class="timestamp-error" role="alert">{{ parsed.error }}</p>

      <template v-if="tab === 'timestamp'">
        <div class="field-row result-field"><label for="timestamp-seconds">秒</label><input id="timestamp-seconds" :value="converted?.seconds ?? ''" aria-label="秒时间戳" readonly /><button v-if="converted" type="button" class="copy-value" aria-label="复制秒时间戳" @click="copy(converted.seconds, '秒时间戳')">复制</button></div>
        <div class="precision-fields"><div class="field-row result-field"><label for="timestamp-milliseconds">毫秒</label><input id="timestamp-milliseconds" :value="converted?.milliseconds ?? ''" aria-label="毫秒时间戳" readonly /><button v-if="converted" type="button" class="copy-value" aria-label="复制毫秒时间戳" @click="copy(converted.milliseconds, '毫秒时间戳')">复制</button></div><div class="field-row result-field"><label for="timestamp-nanoseconds">纳秒</label><input id="timestamp-nanoseconds" :value="converted?.nanoseconds ?? ''" aria-label="纳秒时间戳" readonly /><button v-if="converted" type="button" class="copy-value" aria-label="复制纳秒时间戳" @click="copy(converted.nanoseconds, '纳秒时间戳')">复制</button></div></div>
        <table class="time-table" aria-label="时间格式转换"><thead><tr><th scope="col">格式</th><th scope="col">值 <small>{{ input.trim() ? '转换结果' : '当前时间' }}</small></th><th scope="col">操作</th></tr></thead><tbody><tr v-for="row in formats" :key="row.id"><th scope="row">{{ row.name }}</th><td><span class="time-value">{{ row.value }}</span></td><td><button type="button" :disabled="!row.value" :aria-label="'加载' + row.name" @click="useTime(row.value, row.unit)">加载</button></td></tr></tbody></table>
        <p class="timestamp-note">输入后自动换算。无时区的日期按上方时区解析；Z 或 ±HH:mm 指定时区偏移。短数字可手动选择单位。</p>
      </template>

      <template v-else-if="tab === 'zones'">
        <div class="zone-search"><input v-model="zoneQuery" aria-label="筛选时区" placeholder="搜索时区或城市，例如上海、Tokyo…" /></div>
        <table class="time-table zone-table" aria-label="世界时区"><thead><tr><th scope="col">时区 / 城市</th><th scope="col">当地时间</th><th scope="col">操作</th></tr></thead><tbody><tr v-for="item in zones" :key="item.id" :class="{ 'active-zone': zone === item.id }"><th scope="row"><span>{{ item.name }}</span><small>{{ item.id }} · {{ item.offset }}</small></th><td class="time-value">{{ item.time }}</td><td><button type="button" :aria-label="'使用' + item.name + '时区'" @click="zone = item.id">{{ zone === item.id ? '当前' : '使用' }}</button></td></tr><tr v-if="!zones.length"><td colspan="3" class="empty-zones">没有匹配的时区</td></tr></tbody></table>
        <p class="timestamp-note">同一时刻在不同时区的当地时间，UTC 偏移根据该时刻的夏令时计算。</p>
      </template>

      <template v-else>
        <div class="calculator-mode" role="group" aria-label="计算方式"><button type="button" :aria-pressed="calculatorMode === 'shift'" :class="{ selected: calculatorMode === 'shift' }" @click="calculatorMode = 'shift'">日期加减</button><button type="button" :aria-pressed="calculatorMode === 'difference'" :class="{ selected: calculatorMode === 'difference' }" @click="calculatorMode = 'difference'">时间间隔</button><span /><button type="button" @click="loadNow">使用当前时间</button></div>
        <div v-if="calculatorMode === 'shift'" class="field-row shift-field"><label for="timestamp-amount">加减</label><select v-model="direction" aria-label="时间加减方向"><option :value="1">加上</option><option :value="-1">减去</option></select><input id="timestamp-amount" v-model="amount" inputmode="decimal" aria-label="时间加减数值" placeholder="数量" autocomplete="off" /><select v-model="shiftUnit" aria-label="时间加减单位"><option value="days">天</option><option value="hours">小时</option><option value="minutes">分钟</option><option value="seconds">秒</option></select></div>
        <div v-else class="field-row input-field"><label for="timestamp-end">结束</label><input id="timestamp-end" v-model="end" aria-label="计算结束时间" placeholder="输入结束日期或时间戳…" autocomplete="off" spellcheck="false" /></div>
        <p v-if="calculation.error && !parsed.error" class="timestamp-error" role="alert">{{ calculation.error }}</p>
        <table class="time-table" aria-label="时间计算结果"><thead><tr><th scope="col">格式</th><th scope="col">值</th><th scope="col">操作</th></tr></thead><tbody v-if="calculation.time"><tr><th scope="row">标准时间</th><td class="time-value">{{ calculation.time.standardNanoseconds }}</td><td><button type="button" @click="useTime(calculation.time!.standardNanoseconds)">加载</button></td></tr><tr v-for="item in outputUnits" :key="item.id"><th scope="row">Unix时间戳({{ item.name }})</th><td class="time-value">{{ calculation.time[item.id] }}</td><td><button type="button" :aria-label="'复制计算结果' + item.name" @click="copy(calculation.time![item.id], item.name + '计算结果')">复制</button></td></tr></tbody><tbody v-else-if="calculation.difference"><tr><th scope="row">时间间隔</th><td class="time-value">{{ calculation.difference.description }}</td><td><button type="button" @click="copy(calculation.difference!.description, '时间间隔')">复制</button></td></tr><tr v-for="item in outputUnits" :key="item.id"><th scope="row">{{ item.name }}</th><td class="time-value">{{ calculation.difference[item.id] }}</td><td><button type="button" :aria-label="'复制时间间隔' + item.name" @click="copy(calculation.difference![item.id], item.name + '时间间隔')">复制</button></td></tr></tbody><tbody v-else><tr><td colspan="3" class="empty-zones">{{ calculation.error ? '请检查输入时间' : '输入起始和结束时间，计算间隔' }}</td></tr></tbody></table>
        <p class="timestamp-note">起始为空时使用当前时间。“天”按 24 小时计算，保留纳秒精度。</p>
      </template>
    </div>
    <footer><span role="status">{{ copyStatus || '自动换算 · 纳秒精度' }}</span><span>{{ detached ? 'Esc 关闭窗口' : 'Esc 返回工具列表' }}</span></footer>
  </section>
</template>

<style scoped>
.timestamp-workspace { display: flex; flex: 1; min-height: 0; flex-direction: column; border-top: 1px solid var(--line); --time-accent: #19b69b; --time-label: rgba(117, 125, 142, .055); }
.timestamp-tabs { display: flex; justify-content: center; flex: none; height: 42px; border-bottom: 1px solid var(--line); }.timestamp-tabs button { min-width: 86px; padding: 0 18px; border: 0; border-bottom: 2px solid transparent; background: transparent; color: var(--muted); font-size: 14px; }.timestamp-tabs button.selected { border-bottom-color: var(--time-accent); color: var(--time-accent); }
.timestamp-panel { flex: 1; min-height: 0; overflow-y: auto; padding: 10px; }.field-row { display: flex; align-items: stretch; min-height: 42px; margin-bottom: 8px; border: 1px solid var(--line); border-radius: 6px; overflow: hidden; background: var(--field); }.field-row:focus-within { border-color: var(--time-accent); }.field-row label { display: flex; align-items: center; justify-content: center; flex: none; min-width: 52px; padding: 0 10px; border-right: 1px solid var(--line); background: var(--time-label); color: var(--muted); font-size: 13px; }.field-row input { flex: 1; min-width: 0; width: 100%; padding: 10px 12px; border: 0; outline: 0; background: transparent; color: inherit; font-size: 13px; }.field-row input::placeholder { color: var(--muted); opacity: .75; }.field-row input[readonly] { font-family: ui-monospace, 'SFMono-Regular', Menlo, monospace; font-size: 12px; }.timestamp-workspace .field-row select { border: 0; border-radius: 0; height: auto; min-height: 40px; box-shadow: none; background-color: transparent; }.zone-field select { flex: 1; min-width: 0; width: 100%; font-size: 13px; }.timestamp-workspace .unit-select { flex: none; width: 96px; padding-left: 6px; font-size: 10px; }.clear-input { flex: none; border: 0; background: transparent; color: var(--muted); font-size: 18px; padding: 0 9px; }.precision-fields { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }.copy-value { flex: none; border: 0; background: transparent; color: var(--muted); padding: 0 8px; font-size: 10px; }.copy-value:hover { color: var(--time-accent); }
.time-table { border: 1px solid var(--line); border-collapse: separate; border-spacing: 0; width: 100%; background: var(--field); font-size: 12px; text-align: left; table-layout: fixed; }.time-table th, .time-table td { height: 40px; padding: 8px 12px; border-bottom: 1px solid var(--line); vertical-align: middle; font-weight: 400; overflow-wrap: anywhere; }.time-table thead th { height: 38px; background: var(--time-label); color: var(--muted); font-size: 13px; }.time-table thead th:first-child { width: 35%; }.time-table thead th:last-child { width: 72px; text-align: center; }.time-table tbody tr:last-child > * { border-bottom: 0; }.time-table tbody tr:nth-child(odd) { background: var(--time-label); }.time-table th small { margin-left: 6px; color: var(--muted); font-size: 9px; }.time-table td:last-child { text-align: center; }.time-table button { padding: 4px 9px; border: 1px solid var(--line); border-radius: 5px; background: var(--field); color: inherit; font-size: 11px; }.time-table button:hover:not(:disabled) { border-color: var(--time-accent); color: var(--time-accent); }.time-value { user-select: text; font-variant-numeric: tabular-nums; }.timestamp-note { margin: 9px 6px 3px; font-size: 10px; line-height: 1.7; color: var(--muted); }.timestamp-error { margin: 0 5px 8px; color: #c44653; font-size: 11px; line-height: 1.65; user-select: text; }.zone-search { margin-bottom: 8px; }.zone-search input { width: 100%; border: 1px solid var(--line); border-radius: 6px; padding: 10px 12px; background: var(--field); color: inherit; outline-color: var(--time-accent); font-size: 12px; }.zone-table th small { display: block; margin: 5px 0 0; font-size: 10px; }.zone-table .active-zone { color: var(--time-accent); }.empty-zones { text-align: center; color: var(--muted); font-size: 11px; }.calculator-mode { display: flex; align-items: center; gap: 6px; margin-bottom: 10px; }.calculator-mode > span { flex: 1; }.calculator-mode button { border: 1px solid var(--line); border-radius: 5px; padding: 6px 10px; background: var(--field); color: var(--muted); font-size: 11px; }.calculator-mode button.selected { border-color: var(--time-accent); color: var(--time-accent); }.shift-field select { width: 88px; flex: none; }.shift-field input { font-variant-numeric: tabular-nums; }footer { display: flex; justify-content: space-between; flex: none; gap: 8px; padding: 10px 16px; border-top: 1px solid var(--line); font-size: 10px; color: var(--muted); }
@media (max-width: 620px) { .precision-fields { grid-template-columns: 1fr; gap: 0; }.timestamp-panel { padding: 8px; }.input-field input { font-size: 11px; padding: 10px 8px; }.time-table th, .time-table td { padding: 8px; font-size: 11px; }.time-table thead th:first-child { width: 32%; }.time-table thead th:last-child { width: 62px; }.time-table button { padding: 4px 6px; } }
@media (prefers-color-scheme: dark) { .timestamp-workspace { --time-accent: #5cd4ba; } }
</style>
