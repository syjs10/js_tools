import { invoke, isTauri } from "@tauri-apps/api/core";
export interface LanFile {
  id: string;
  name: string;
  size: number;
}
export interface LanTransfer {
  id: string;
  name: string;
  direction: "send" | "receive";
  bytes: number;
  total: number;
  status: string;
  message: string | null;
}
export interface LanSnapshot {
  running: boolean;
  links: string[];
  files: LanFile[];
  transfers: LanTransfer[];
  receiveFolder: string | null;
}
export const emptyLan = (): LanSnapshot => ({
  running: false,
  links: [],
  files: [],
  transfers: [],
  receiveFolder: null,
});
export async function lan(
  command: string,
  args?: Record<string, unknown>,
): Promise<LanSnapshot> {
  if (!isTauri()) {
    if (command === "lan_status") return emptyLan();
    throw new Error("内网互传需要在 JSTools 桌面应用中使用。");
  }
  return invoke(command, args);
}
