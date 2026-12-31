import { ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { defaultSettings, migrateDefaultShortcuts, validateSettings, type AppSettings } from "./settings-model";

export const appSettings = ref<AppSettings>(defaultSettings());
export const shortcutError = ref<string | null>(null);
const storageKey = "jstools:settings";
export async function loadSettings(): Promise<void> {
  if (isTauri()) {
    const snapshot = await invoke<{settings: AppSettings; shortcutError: string | null}>("get_settings");
    appSettings.value = { ...defaultSettings(), ...snapshot.settings }; shortcutError.value = snapshot.shortcutError;
  } else {
    const stored = localStorage.getItem(storageKey);
    const defaults = defaultSettings();
    const saved = stored ? JSON.parse(stored) : {};
    appSettings.value = { ...defaults, ...saved, clipboard: { ...defaults.clipboard, ...saved.clipboard } };
    if (migrateDefaultShortcuts(appSettings.value)) localStorage.setItem(storageKey, JSON.stringify(appSettings.value));
  }
}
export async function saveSettings(settings: AppSettings): Promise<void> {
  const error = validateSettings(settings); if (error) throw new Error(error);
  if (isTauri()) await invoke("save_settings", { settings });
  else { localStorage.setItem(storageKey, JSON.stringify(settings)); window.dispatchEvent(new CustomEvent("jstools-settings-changed")); }
  appSettings.value = structuredClone(settings); shortcutError.value = null;
}
export async function openSettings(): Promise<void> {
  if (isTauri()) { await invoke("open_settings"); return; }
  const url = new URL(window.location.href); url.search = "settings=1";
  if (!window.open(url.href, "_blank", "popup,width=840,height=680")) throw new Error("请允许本站打开设置窗口。");
}
