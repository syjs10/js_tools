<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from "vue";
import { previewClipboardFile } from "../clipboard-api";
import { clipboardFileNames, formatFileSize, type ClipboardEntry, type FilePreview } from "../clipboard-model";

const props = defineProps<{ entry: ClipboardEntry }>();
const names = computed(() => clipboardFileNames(props.entry));
const index = ref(0);
const preview = ref<FilePreview | null>(null);
const loading = ref(false);
const error = ref("");
let version = 0;
let disposed = false;

watch(() => props.entry.id, () => { index.value = 0; }, { flush: "sync" });
watch([() => props.entry.id, index], async () => {
  const current = ++version;
  loading.value = true; error.value = ""; preview.value = null;
  try {
    const value = await previewClipboardFile(props.entry, index.value);
    if (!disposed && current === version) preview.value = value;
  } catch (cause) {
    if (!disposed && current === version) error.value = cause instanceof Error ? cause.message : String(cause);
  } finally { if (!disposed && current === version) loading.value = false; }
}, { immediate: true });
onUnmounted(() => { disposed = true; version += 1; });
</script>

<template>
  <div class="file-preview">
    <div v-if="names.length > 1" class="file-selector"><label for="preview-file">文件</label><select id="preview-file" v-model.number="index" aria-label="选择要预览的文件"><option v-for="(name, position) in names" :key="position" :value="position">{{ name }}</option></select></div>
    <div class="file-heading"><span class="file-symbol" aria-hidden="true">{{ preview?.kind === 'image' ? '▧' : preview?.kind === 'text' ? '≡' : '▱' }}</span><div><strong>{{ names[index] || '文件' }}</strong><span v-if="preview">{{ preview.fileType }} · {{ formatFileSize(preview.size) }}</span></div></div>
    <div v-if="loading" class="preview-message" role="status">正在生成预览…</div>
    <div v-else-if="error" class="preview-message error" role="status">{{ error }}</div>
    <template v-else-if="preview">
      <textarea v-if="preview.kind === 'text'" class="file-text" :value="preview.text ?? ''" readonly aria-label="文件内容预览" spellcheck="false" />
      <div v-else-if="preview.kind === 'image' && preview.image" class="file-image"><img :src="preview.image" :alt="names[index] + ' 预览'" @error="error = '无法显示此文件的预览。'" /></div>
      <div v-else class="preview-message"><span class="unsupported-icon" aria-hidden="true">▱</span><span>{{ preview.message || '此文件暂无可用预览。' }}</span></div>
      <p v-if="preview.truncated" class="preview-note">内容较长，当前显示部分预览。</p>
      <p v-else-if="preview.message && preview.kind !== 'unsupported'" class="preview-note">{{ preview.message }}</p>
    </template>
  </div>
</template>

<style scoped>
.file-preview { flex: 1; min-height: 0; min-width: 0; display: flex; flex-direction: column; }
.file-selector { display: flex; align-items: center; gap: 8px; padding: 10px 12px 0; color: var(--muted); font-size: 11px; }
select { flex: 1; min-width: 0; border: 1px solid var(--line); border-radius: 5px; padding: 5px 7px; background: var(--field); color: inherit; font-size: 11px; }
.file-heading { flex: none; display: flex; align-items: center; gap: 10px; margin: 12px; padding: 10px; border: 1px solid var(--line); border-radius: 7px; background: var(--surface); }
.file-symbol { flex: none; display: grid; place-items: center; width: 32px; height: 36px; border-radius: 5px; color: var(--accent); background: var(--selected); font-size: 23px; }
.file-heading > div { min-width: 0; display: flex; flex-direction: column; gap: 5px; }
.file-heading strong { font-size: 12px; font-weight: 550; overflow-wrap: anywhere; }
.file-heading div > span { color: var(--muted); font-size: 10px; }
.file-text { flex: 1; min-height: 0; width: 100%; padding: 0 14px 12px; border: 0; outline: 0; background: transparent; color: inherit; resize: none; user-select: text; font: 12px/1.8 ui-monospace, 'SFMono-Regular', Menlo, Consolas, monospace; }
.file-image { flex: 1; min-height: 0; display: flex; align-items: center; justify-content: center; padding: 0 12px 10px; overflow: auto; }
.file-image img { max-width: 100%; max-height: 100%; object-fit: contain; border-radius: 4px; }
.preview-message { flex: 1; display: flex; flex-direction: column; justify-content: center; align-items: center; gap: 12px; padding: 15px; color: var(--muted); font-size: 11px; text-align: center; }
.unsupported-icon { font-size: 42px; opacity: 0.35; }
.error { color: #c44653; }
.preview-note { flex: none; margin: 0; padding: 5px 12px 10px; color: var(--muted); font-size: 10px; }
</style>
