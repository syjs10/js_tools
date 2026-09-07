<script setup lang="ts">
import { ref, onMounted } from "vue";

const keyword = ref("");
const inputRef = ref<HTMLInputElement | null>(null);

onMounted(() => {
  inputRef.value?.focus();
});
</script>

<template>
  <!-- data-tauri-drag-region：按住这块区域可以拖动整个窗口 -->
  <div class="launcher" data-tauri-drag-region>
    <div class="logo" data-tauri-drag-region>JS</div>

    <input
      ref="inputRef"
      v-model="keyword"
      class="search"
      type="text"
      placeholder="搜索工具、插件，或直接输入内容…"
      spellcheck="false"
    />

    <div v-if="keyword" class="badge">{{ keyword.length }}</div>
  </div>
</template>

<style>
/* 全局：让窗口真正透明，圆角由 .launcher 画 */
html,
body,
#app {
  margin: 0;
  padding: 0;
  height: 100%;
  background: transparent;
  overflow: hidden;
  /* 启动器不是网页，整体禁止选中文本，输入框单独放开 */
  user-select: none;
}
</style>

<style scoped>
.launcher {
  height: 100vh;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 16px;

  border-radius: 12px;
  /* 极淡的一层底色：毛玻璃生效时几乎不可见，
     万一某平台毛玻璃不支持，也不至于整个窗口透明到看不见 */
  background: rgba(255, 255, 255, 0.35);
  border: 1px solid rgba(255, 255, 255, 0.18);

  font-family: -apple-system, "SF Pro SC", "PingFang SC", "Microsoft YaHei",
    system-ui, sans-serif;
}

.logo {
  flex: none;
  width: 30px;
  height: 30px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  font-size: 13px;
  font-weight: 700;
  letter-spacing: -0.5px;
  color: #fff;
  background: linear-gradient(135deg, #6366f1, #8b5cf6);
}

.search {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  font-size: 18px;
  font-family: inherit;
  color: #1a1a1a;
  caret-color: #6366f1;
  user-select: text;
}

.search::placeholder {
  color: rgba(0, 0, 0, 0.35);
}

.badge {
  flex: none;
  padding: 3px 9px;
  border-radius: 6px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  color: rgba(0, 0, 0, 0.5);
  background: rgba(0, 0, 0, 0.06);
}

@media (prefers-color-scheme: dark) {
  .launcher {
    background: rgba(30, 30, 32, 0.35);
    border-color: rgba(255, 255, 255, 0.08);
  }
  .search {
    color: #f0f0f0;
  }
  .search::placeholder {
    color: rgba(255, 255, 255, 0.35);
  }
  .badge {
    color: rgba(255, 255, 255, 0.5);
    background: rgba(255, 255, 255, 0.08);
  }
}
</style>
