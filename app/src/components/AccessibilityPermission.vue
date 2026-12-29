<script setup lang="ts">
import { onMounted, onUnmounted, ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";

interface PermissionStatus { supported: boolean; granted: boolean; accessibilityGranted: boolean; eventPostingGranted: boolean; appPath: string; appName: string }
const permission = ref<PermissionStatus | null>(null);
const busy = ref(false);
const error = ref("");
const notice = ref("");
const windows = /Win/.test(navigator.platform);
let disposed = false;
async function check() {
  if (!isTauri()) return;
  try { const value = await invoke<PermissionStatus>("get_accessibility_status"); if (!disposed) { permission.value = value; error.value = ""; } }
  catch (cause) { if (!disposed) error.value = String(cause); }
}
async function run(command: "open_accessibility_settings" | "reveal_accessibility_app") {
  if (busy.value) return;
  busy.value = true; error.value = ""; notice.value = "";
  try {
    await invoke(command);
    notice.value = command === "open_accessibility_settings" ? "开启权限后退出并重新启动 JSTools；回到目标输入框后，用剪贴板快捷键唤起再粘贴。" : "在辅助功能页面点击“＋”，添加 Finder 中选中的应用。";
    await check();
  } catch (cause) { error.value = String(cause); }
  finally { busy.value = false; }
}
function onFocus() { void check(); }
defineExpose({ check });
onMounted(() => { void check(); window.addEventListener("focus", onFocus); });
onUnmounted(() => { disposed = true; window.removeEventListener("focus", onFocus); });
</script>

<template>
  <section v-if="permission?.supported" class="permission-card" aria-label="辅助功能授权" @keydown.stop>
    <div class="permission-heading"><strong>直接粘贴权限</strong><span :class="{ granted: permission.granted }">{{ windows ? 'Windows 系统输入' : permission.granted ? '已授权' : '需要辅助功能授权' }}</span></div>
    <p v-if="windows">请先在目标输入框中用剪贴板快捷键唤起。目标应用以管理员身份运行时，JSTools 也需相同权限等级；Windows 不能向更高权限的应用发送粘贴按键。</p>
    <template v-else-if="!permission.granted">
      <p>在系统的辅助功能列表中开启 {{ permission.appName }}。没有该项时，点击左下角“＋”添加当前应用。</p>
      <p v-if="permission.accessibilityGranted && !permission.eventPostingGranted">辅助功能已开启，但 macOS 仍未允许当前进程发送粘贴按键。</p>
      <p>更新版本后，系统里原有的开关可能对应旧版。仍不能粘贴时，移除旧项并重新添加当前应用，随后退出并重新启动 JSTools。</p>
      <p v-if="!permission.appPath.endsWith('.app')" class="development-note">当前是开发版本，可能显示为“{{ permission.appName }}”，请添加当前运行文件。</p>
      <div class="permission-actions"><button type="button" :disabled="busy" @click="run('open_accessibility_settings')">打开辅助功能设置 ↗</button><button type="button" :disabled="busy" @click="run('reveal_accessibility_app')">在 Finder 中显示应用</button></div>
      <details><summary>当前应用位置</summary><code>{{ permission.appPath }}</code><p>添加窗口中可按 ⌘ + Shift + G，粘贴上面的路径。</p></details>
    </template>
    <p v-else>辅助功能及按键发送权限均已通过。请先在目标输入框中，用剪贴板快捷键唤起，再选择内容粘贴。</p>
    <p v-if="error || notice" class="permission-message" :class="{ error }" role="status">{{ error || notice }}</p>
  </section>
</template>

<style scoped>
.permission-card { margin: 8px 16px; padding: 12px 14px; border: 1px solid var(--line); border-radius: 9px; background: var(--field); font-size: 11px; flex: none; }
.permission-heading { display: flex; align-items: center; justify-content: space-between; gap: 10px; }.permission-heading strong { font-size: 12px; }.permission-heading span { color: var(--muted); }.permission-heading .granted { color: #348a69; }
p { color: var(--muted); line-height: 1.65; margin: 7px 0; }.permission-actions { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
button { border: 1px solid var(--line); border-radius: 7px; padding: 7px 10px; color: inherit; background: var(--surface); font: inherit; cursor: pointer; }button:first-child { background: var(--accent); border-color: var(--accent); color: white; }button:disabled { opacity: .5; cursor: default; }button:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
details { margin-top: 9px; color: var(--muted); }summary { cursor: pointer; }code { display: block; overflow-wrap: anywhere; user-select: text; margin-top: 8px; }.error { color: #c44653; }
</style>
