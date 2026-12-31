<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  generateQr,
  decodeQrImage,
  defaultQrOptions,
  type QrOptions,
} from "../qr-model";
import { exportToolFile } from "../project-api";
const props = defineProps<{
  modelValue: string;
  initialState?: Record<string, unknown>;
  detached?: boolean;
}>();
const emit = defineEmits<{ "update:modelValue": [value: string] }>();
const text = computed({
  get: () => props.modelValue,
  set: (value) => emit("update:modelValue", value),
});
const input = ref<HTMLTextAreaElement | null>(null);
const savedOptions = props.initialState?.options as
  Partial<QrOptions> | undefined;
const options = ref<QrOptions>({ ...defaultQrOptions, ...savedOptions });
const image = ref("");
const decoded = ref("");
const error = ref("");
const status = ref("");
let version = 0;
function focus() {
  input.value?.focus();
}
async function run() {
  const current = ++version;
  error.value = "";
  image.value = "";
  try {
    const result = await generateQr(text.value, options.value);
    if (current === version) image.value = result;
  } catch (cause) {
    if (current === version)
      error.value = String(cause instanceof Error ? cause.message : cause);
  }
}
watch(
  [text, options],
  () => {
    if (text.value) void run();
    else {
      version++;
      image.value = "";
      error.value = "";
    }
  },
  { deep: true, immediate: true },
);
async function save(format: "png" | "svg") {
  try {
    let blob: Blob;
    if (format === "svg") {
      const { default: QRCode } = await import("qrcode");
      blob = new Blob(
        [
          await QRCode.toString(text.value, {
            type: "svg",
            margin: 4,
            errorCorrectionLevel: options.value.errorCorrectionLevel,
            color: {
              dark: options.value.foreground,
              light: options.value.background,
            },
          }),
        ],
        { type: "image/svg+xml" },
      );
    } else blob = await (await fetch(image.value)).blob();
    if (await exportToolFile("二维码." + format, blob))
      status.value = "图片已保存";
  } catch (cause) {
    error.value = String(cause);
  }
}
async function recognize(file: File) {
  const url = URL.createObjectURL(file);
  try {
    decoded.value = (await decodeQrImage(url)) ?? "";
    status.value = decoded.value
      ? "已识别二维码"
      : "图片中未发现可识别的二维码";
  } catch (cause) {
    error.value = String(cause);
  } finally {
    URL.revokeObjectURL(url);
  }
}
async function copy() {
  try {
    await navigator.clipboard.writeText(decoded.value);
    status.value = "已复制二维码内容";
  } catch {
    error.value = "复制失败，请手动复制下方内容。";
  }
}
function getState() {
  return { options: { ...options.value } };
}
defineExpose({ focus, run, getState });
</script>
<template>
  <section class="qr-workspace">
    <div class="qr-header">
      <div>
        <small>LINKS, WORDS & MORE</small>
        <h2>让内容，一扫即达。</h2>
      </div>
      <button @click="text = 'https://github.com/syjs10/js_tools'">
        填入示例
      </button>
    </div>
    <div class="qr-body">
      <div class="qr-input">
        <label>二维码内容</label
        ><textarea
          ref="input"
          v-model="text"
          aria-label="二维码内容"
          placeholder="输入 URL、文字、Wi-Fi 配置或其他内容…"
        />
        <div class="qr-options">
          <label
            >尺寸<select v-model.number="options.width">
              <option :value="256">256 px</option>
              <option :value="512">512 px</option>
              <option :value="1024">1024 px</option>
              <option :value="2048">2048 px</option>
            </select></label
          ><label
            >纠错<select v-model="options.errorCorrectionLevel">
              <option value="L">L · 7%</option>
              <option value="M">M · 15%</option>
              <option value="Q">Q · 25%</option>
              <option value="H">H · 30%</option>
            </select></label
          ><label>前景<input v-model="options.foreground" type="color" /></label
          ><label
            >背景<input v-model="options.background" type="color"
          /></label>
        </div>
        <div class="recognize">
          <strong>识别图片中的二维码</strong
          ><label class="upload"
            >选择图片<input
              type="file"
              accept="image/*"
              @change="
                ($event.target as HTMLInputElement).files?.[0] &&
                recognize(($event.target as HTMLInputElement).files![0]!)
              " /></label
          ><textarea
            v-if="decoded"
            :value="decoded"
            readonly
            aria-label="二维码识别结果"
          /><button v-if="decoded" @click="copy">复制内容 / 链接</button>
        </div>
      </div>
      <div class="qr-preview">
        <img v-if="image" :src="image" alt="生成的二维码" />
        <div v-else class="empty">
          ▦
          <p>输入内容，生成二维码</p>
        </div>
        <div>
          <button :disabled="!image" @click="save('png')">保存 PNG</button
          ><button :disabled="!image" @click="save('svg')">保存 SVG</button>
        </div>
        <small>保留四格留白 · 本地生成与识别</small>
      </div>
    </div>
    <footer :class="{ error: error }">
      {{ error || status || "内容只在本机处理，扫描前请确认链接内容。" }}
    </footer>
  </section>
</template>
<style scoped>
.qr-workspace {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  border-top: 1px solid var(--line);
  overflow: auto;
}
.qr-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 20px 22px;
}
.qr-header small {
  font-size: 8px;
  color: var(--muted);
  letter-spacing: 1.5px;
}
h2 {
  font-size: 21px;
  margin: 7px 0;
}
.qr-body {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 20px;
  margin: 0 22px;
  flex: 1;
  min-height: 0;
}
.qr-input {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}
.qr-input > label {
  font-size: 12px;
}
textarea {
  min-height: 100px;
  resize: vertical;
  background: var(--field);
  border: 1px solid var(--line);
  border-radius: 9px;
  color: inherit;
  padding: 12px;
  font:
    12px/1.7 ui-monospace,
    monospace;
  box-sizing: border-box;
  width: 100%;
}
.qr-options {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  font-size: 10px;
}
.qr-options label {
  display: flex;
  align-items: center;
  gap: 5px;
}
select,
button {
  font-size: 11px;
  background: var(--field);
  color: inherit;
  border: 1px solid var(--line);
  border-radius: 7px;
  padding: 6px 9px;
}
button {
  cursor: pointer;
}
button:disabled {
  opacity: 0.4;
}
.qr-options input {
  width: 25px;
  height: 25px;
  border: 0;
  background: none;
}
.qr-preview {
  border: 1px solid var(--line);
  border-radius: 14px;
  display: flex;
  align-items: center;
  justify-content: center;
  flex-direction: column;
  gap: 15px;
  padding: 20px;
  background: var(--field);
}
.qr-preview img {
  width: min(100%, 250px);
  aspect-ratio: 1;
  image-rendering: pixelated;
  border-radius: 4px;
}
.qr-preview > div {
  display: flex;
  gap: 9px;
}
.qr-preview > small {
  color: var(--muted);
  font-size: 10px;
}
.qr-preview .empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  color: var(--muted);
  font-size: 60px;
}
.empty p {
  font-size: 12px;
}
.recognize {
  margin-top: 10px;
  display: flex;
  gap: 10px;
  align-items: start;
  flex-direction: column;
  border-top: 1px solid var(--line);
  padding-top: 15px;
}
.recognize strong {
  font-size: 11px;
}
.upload {
  font-size: 10px;
  border: 1px dashed var(--line);
  padding: 8px;
  border-radius: 6px;
  cursor: pointer;
}
.upload input {
  display: none;
}
footer {
  padding: 12px 22px;
  color: var(--muted);
  font-size: 10px;
}
.error {
  color: #c44653;
}
@media (max-width: 600px) {
  .qr-body {
    gap: 10px;
    margin: 0 12px;
  }
  .qr-preview {
    padding: 10px;
  }
  .qr-header {
    padding: 15px;
  }
}
</style>
