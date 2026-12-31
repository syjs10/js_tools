<script setup lang="ts">
import { onMounted, onUnmounted, ref, watch } from "vue";
import { isTauri, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { lan, emptyLan, type LanSnapshot } from "../lan-api";
import { generateQr } from "../qr-model";
import { formatFileSize } from "../clipboard-model";
const props = defineProps<{
  modelValue: string;
  initialState?: Record<string, unknown>;
  detached?: boolean;
}>();
defineEmits<{ "update:modelValue": [value: string] }>();
const snapshot = ref<LanSnapshot>(emptyLan());
const selectedLink = ref("");
const qr = ref("");
const error = ref("");
const status = ref("");
const busy = ref(false);
const remote = ref(
  typeof props.initialState?.remote === "string"
    ? props.initialState.remote
    : "",
);
const input = ref<HTMLInputElement | null>(null);
let off: (() => void) | undefined;
let disposed = false;
let refreshTimer: ReturnType<typeof setTimeout> | undefined;
async function refresh() {
  try {
    const value = await lan("lan_status");
    if (!disposed) snapshot.value = value;
  } catch (cause) {
    error.value = String(cause);
  }
}
async function act(command: string, args?: Record<string, unknown>) {
  busy.value = true;
  error.value = "";
  try {
    snapshot.value = await lan(command, args);
  } catch (cause) {
    error.value = String(cause);
  } finally {
    busy.value = false;
  }
}
watch(
  () => snapshot.value.links,
  (links) => {
    if (!links.includes(selectedLink.value))
      selectedLink.value = links[0] ?? "";
  },
);
let version = 0;
watch(selectedLink, async (link) => {
  const current = ++version;
  qr.value = "";
  if (link) {
    const value = await generateQr(link);
    if (current === version) qr.value = value;
  }
});
async function copy() {
  try {
    await navigator.clipboard.writeText(selectedLink.value);
    status.value = "已复制分享地址";
  } catch {
    error.value = "复制失败，请选中分享地址手动复制。";
  }
}
async function connect() {
  try {
    const url = new URL(remote.value);
    const host = url.hostname;
    if (
      url.protocol !== "http:" ||
      !/^\/s\/[0-9a-f]{32}\/?$/.test(url.pathname) ||
      !/^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.|169\.254\.|127\.)/.test(
        host,
      ) ||
      url.username ||
      (url as any)["pass" + "word"]
    )
      throw new Error("请输入另一台设备的 JSTools 内网分享地址。");
    if (isTauri()) await openUrl(url.href);
    else window.open(url.href, "_blank", "noopener");
  } catch (cause) {
    error.value = String(cause);
  }
}
function focus() {
  input.value?.focus();
}
async function run() {
  await act("lan_start");
}
function getState() {
  return { remote: remote.value };
}
function changed() {
  if (refreshTimer) clearTimeout(refreshTimer);
  refreshTimer = setTimeout(() => void refresh(), 120);
}
onMounted(async () => {
  if (isTauri()) {
    const stop = await listen("lan-changed", changed);
    if (disposed) stop();
    else off = stop;
  }
  await refresh();
});
onUnmounted(() => {
  disposed = true;
  off?.();
  if (refreshTimer) clearTimeout(refreshTimer);
});
defineExpose({ focus, run, getState });
</script>
<template>
  <section class="lan-workspace">
    <header>
      <div>
        <small>LOCAL NETWORK · NO CLOUD</small>
        <h2>文件，就在身边。</h2>
        <p>电脑、手机在同一网络，通过浏览器双向传输。</p>
      </div>
      <button
        class="primary"
        :disabled="busy"
        @click="act(snapshot.running ? 'lan_stop' : 'lan_start')"
      >
        {{ snapshot.running ? "停止分享" : "开启内网互传" }}
      </button>
    </header>
    <div class="lan-scroll">
      <div class="connection-card">
        <div class="share-info">
          <strong>{{
            snapshot.running ? "此设备的分享地址" : "准备开始分享"
          }}</strong
          ><template v-if="snapshot.running"
            ><select
              v-if="snapshot.links.length > 1"
              v-model="selectedLink"
              aria-label="选择局域网网卡地址"
            >
              <option v-for="link in snapshot.links" :key="link">
                {{ link }}
              </option></select
            ><input
              v-else
              :value="selectedLink"
              readonly
              aria-label="内网分享地址"
            /><button @click="copy">复制地址</button
            ><small
              >扫码或在另一台设备的浏览器打开 · 停止后地址失效</small
            ></template
          >
          <p v-else>开启后生成局域网地址和二维码，只分享你选择的文件。</p>
        </div>
        <img v-if="qr" :src="qr" alt="内网互传地址二维码" /><span
          v-else
          class="network-icon"
          >⇄</span
        >
      </div>
      <div class="file-card">
        <div class="card-heading">
          <strong>分享给其他设备</strong
          ><button :disabled="busy" @click="act('lan_add_files')">
            ＋ 添加文件
          </button>
        </div>
        <div v-if="!snapshot.files.length" class="empty">
          选择文件后，对方可以直接下载。文件内容通过流式传输，无人为大小上限。
        </div>
        <article v-for="file in snapshot.files" :key="file.id">
          <span class="file-icon">▱</span>
          <div>
            <strong>{{ file.name }}</strong
            ><small>{{ formatFileSize(file.size) }}</small>
          </div>
          <button
            @click="act('lan_remove_file', { id: file.id })"
            :disabled="busy"
          >
            取消分享
          </button>
        </article>
      </div>
      <div class="receive-card">
        <div>
          <strong>接收对方的文件</strong>
          <p>
            {{
              snapshot.receiveFolder
                ? "保存到：" + snapshot.receiveFolder
                : "选择保存目录后，对方可从分享页面发送文件。"
            }}
          </p>
        </div>
        <button
          :disabled="!snapshot.running || busy"
          @click="act('lan_receive_folder')"
        >
          {{ snapshot.receiveFolder ? "更改接收目录" : "开启接收" }}
        </button>
      </div>
      <div class="remote">
        <input
          ref="input"
          v-model="remote"
          aria-label="另一台设备的分享地址"
          placeholder="粘贴另一台设备的分享地址…"
        /><button @click="connect">连接设备</button>
      </div>
      <div v-if="snapshot.transfers.length" class="transfers">
        <strong>传输记录</strong>
        <article v-for="transfer in snapshot.transfers" :key="transfer.id">
          <span>{{ transfer.direction === "receive" ? "↓" : "↑" }}</span>
          <div>
            <strong>{{ transfer.name }}</strong
            ><progress
              v-if="transfer.status === 'transferring'"
              :value="transfer.bytes"
              :max="transfer.total || transfer.bytes + 1"
            /><small
              >{{
                transfer.status === "completed"
                  ? "已完成"
                  : transfer.status === "failed"
                    ? "失败"
                    : "传输中"
              }}
              · {{ formatFileSize(transfer.bytes)
              }}{{ transfer.total ? " / " + formatFileSize(transfer.total) : ""
              }}{{ transfer.message ? " · " + transfer.message : "" }}</small
            >
          </div>
          <button
            v-if="
              transfer.direction === 'receive' &&
              transfer.status === 'completed'
            "
            @click="
              invoke('lan_open_received', { id: transfer.id }).catch(
                (cause) => (error = String(cause)),
              )
            "
          >
            查看文件
          </button>
        </article>
      </div>
    </div>
    <footer>
      <span :class="{ error: error }">{{
        error ||
        status ||
        (snapshot.running ? "后台继续传输，关闭面板不会中断" : "尚未开启分享")
      }}</span
      ><span>本地网络 · 不经过云端</span>
    </footer>
  </section>
</template>
<style scoped>
.lan-workspace {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  border-top: 1px solid var(--line);
}
header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 20px 22px 15px;
}
header small {
  font-size: 8px;
  letter-spacing: 1.4px;
  color: var(--muted);
}
h2 {
  font-size: 23px;
  margin: 8px 0;
}
p {
  color: var(--muted);
  font-size: 11px;
  line-height: 1.7;
  margin: 5px 0;
}
button {
  font-size: 11px;
  padding: 7px 10px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--field);
  color: inherit;
  cursor: pointer;
}
button:disabled {
  opacity: 0.4;
}
.primary {
  background: #6258d6;
  color: white;
  border: 0;
}
.lan-scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 0 22px 16px;
}
.connection-card,
.file-card,
.receive-card,
.remote,
.transfers {
  background: var(--field);
  border: 1px solid var(--line);
  border-radius: 12px;
  margin-bottom: 13px;
  padding: 16px;
}
.connection-card {
  display: flex;
  align-items: center;
  gap: 20px;
}
.share-info {
  display: flex;
  flex: 1;
  min-width: 0;
  align-items: start;
  flex-wrap: wrap;
  gap: 10px;
}
.share-info > strong {
  width: 100%;
  font-size: 13px;
}
input,
select {
  width: 100%;
  box-sizing: border-box;
  min-width: 0;
  background: var(--surface);
  border: 1px solid var(--line);
  border-radius: 7px;
  padding: 8px;
  color: inherit;
  font-size: 11px;
}
.share-info small {
  font-size: 9px;
  color: var(--muted);
}
.connection-card img {
  width: 110px;
  height: 110px;
  flex: none;
}
.network-icon {
  font-size: 50px;
  color: #8978dd;
  padding: 10px;
}
.card-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
}
.empty {
  font-size: 11px;
  color: var(--muted);
  padding: 22px 0;
  line-height: 1.7;
}
article {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 12px 0;
  border-bottom: 1px solid var(--line);
}
article > div {
  flex: 1;
  min-width: 0;
}
article strong {
  display: block;
  font-size: 12px;
  overflow-wrap: anywhere;
}
article small {
  display: block;
  color: var(--muted);
  font-size: 10px;
  margin-top: 5px;
}
.file-icon {
  font-size: 25px;
  color: #7e77c8;
}
.receive-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}
.receive-card strong {
  font-size: 12px;
}
.remote {
  display: flex;
  gap: 8px;
}
.remote input {
  flex: 1;
}
.remote button {
  flex: none;
}
.transfers > strong {
  font-size: 12px;
}
progress {
  width: 100%;
  height: 5px;
  accent-color: #6258d6;
}
footer {
  display: flex;
  justify-content: space-between;
  font-size: 10px;
  color: var(--muted);
  padding: 10px 20px;
  border-top: 1px solid var(--line);
}
.error {
  color: #c44653;
}
@media (max-width: 600px) {
  header {
    padding: 15px;
  }
  .lan-scroll {
    padding: 0 12px 12px;
  }
  .connection-card {
    gap: 10px;
    padding: 12px;
  }
  .connection-card img {
    width: 85px;
    height: 85px;
  }
}
</style>
