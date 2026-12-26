/**
 * Sync UI settings (localStorage) to the Rust app-settings.json file so
 * the backend can honor minimize-to-tray on window close.
 */

import { safeInvoke, isTauri } from "@/lib/tauri";
import { TAURI_COMMANDS } from "@/lib/commands";

export const AUTOSTART_APACHE_KEY = "devstackbox.settings.autoStartApache";
export const AUTOSTART_MYSQL_KEY = "devstackbox.settings.autoStartMysql";
export const MINIMIZE_TO_TRAY_KEY = "devstackbox.settings.minimizeToTray";

export interface AppSettingsPayload {
  minimizeToTray: boolean;
  autoStartApache: boolean;
  autoStartMysql: boolean;
  language: string;
  updateChannel: string;
}

export function readAppSettingsFromStorage(): AppSettingsPayload {
  return {
    language: localStorage.getItem("devstackbox-language") ?? "en",
    minimizeToTray: localStorage.getItem(MINIMIZE_TO_TRAY_KEY) !== "false",
    autoStartApache: localStorage.getItem(AUTOSTART_APACHE_KEY) === "true",
    autoStartMysql: localStorage.getItem(AUTOSTART_MYSQL_KEY) === "true",
    updateChannel: "stable",
  };
}

export async function syncAppSettingsToBackend(): Promise<void> {
  if (!isTauri()) return;
  await safeInvoke(TAURI_COMMANDS.system.setAppSettings, {
    settings: readAppSettingsFromStorage(),
  });
}
