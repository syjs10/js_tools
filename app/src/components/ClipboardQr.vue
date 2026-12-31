<script setup lang="ts">
import { ref, watch, onUnmounted } from "vue";
import { decodeQrImage } from "../qr-model";
const props = defineProps<{ source: string | null }>();
const decoded = ref("");
const scanning = ref(false);
const status = ref("");
let version = 0;
watch(
  () => props.source,
  async (source) => {
    const current = ++version;
    decoded.value = "";
    status.value = "";
    scanning.value = Boolean(source);
    if (!source) return;
    try {
      const result = await decodeQrImage(source);
      if (current === version) decoded.value = result ?? "";
    } catch {
      if (current === version) status.value = "二维码识别失败，可重新识别。";
    } finally {
      if (current === version) scanning.value = false;
    }
  },
  { immediate: true },
);
async function copy() {
  try {
    await navigator.clipboard.writeText(decoded.value);
    status.value = "已复制二维码内容";
  } catch {
    status.value = "复制失败，请手动复制内容。";
  }
}
onUnmounted(() => version++);
</script>
<template>
  <div v-if="decoded || scanning || status" class="clipboard-qr">
    <div>
      <strong>{{
        decoded ? "识别到二维码" : scanning ? "正在识别二维码…" : status
      }}</strong
      ><button v-if="decoded" @click="copy">复制内容 / 链接</button>
    </div>
    <textarea
      v-if="decoded"
      :value="decoded"
      readonly
      aria-label="剪贴板二维码内容"
    /><small v-if="decoded && status">{{ status }}</small>
  </div>
</template>
<style scoped>
.clipboard-qr {
  flex: none;
  margin: 0 12px;
  padding: 10px;
  border: 1px solid #9a91d84d;
  background: #8e7bd80c;
  border-radius: 8px;
}
.clipboard-qr > div {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.clipboard-qr strong {
  font-size: 11px;
  color: var(--accent);
}
button {
  font-size: 10px;
  border: 1px solid var(--line);
  background: var(--field);
  color: var(--accent);
  border-radius: 6px;
  padding: 5px 7px;
  cursor: pointer;
}
textarea {
  display: block;
  width: 100%;
  box-sizing: border-box;
  resize: vertical;
  height: 48px;
  min-height: 32px;
  border: 0;
  background: transparent;
  color: inherit;
  font-size: 11px;
  line-height: 1.5;
  margin-top: 6px;
  user-select: text;
  outline: none;
}
small {
  color: var(--muted);
  font-size: 9px;
}
</style>
