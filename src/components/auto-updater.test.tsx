import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { UpdaterProvider } from "@/context/updater-context";
import { TAURI_COMMANDS } from "@/lib/commands";
import { AutoUpdater } from "./auto-updater";

const invoke = vi.hoisted(() => vi.fn());
const install = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: install }));
vi.mock("@/lib/tauri", () => ({ safeInvoke: invoke, isTauri: () => true }));
vi.mock("@/lib/app-settings", () => ({ syncAppSettingsToBackend: vi.fn() }));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string, fallback?: string) => fallback ?? key }),
}));

let root: Root;
let host: HTMLDivElement;
beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  localStorage.setItem("devstackbox.settings.autoCheckUpdates", "false");
  invoke.mockReset();
  install.mockReset();
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
  await act(async () => root.render(
    <UpdaterProvider>
      <AutoUpdater mode="indicator" />
      <AutoUpdater />
    </UpdaterProvider>,
  ));
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  localStorage.clear();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

async function click(label: string) {
  const scope = document.querySelector('[role="dialog"]') ?? host;
  const button = Array.from(scope.querySelectorAll("button"))
    .find((item) => item.textContent === label);
  expect(button, label).toBeDefined();
  await act(async () => {
    button!.click();
    await vi.dynamicImportSettled();
  });
}

it("checks again after network loss and shows just one confirmed update", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  invoke.mockRejectedValueOnce(new Error("offline"))
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ version: "9.0.0", rid: 42 });
  await click("Check Updates");
  await click("Retry check");
  expect(document.querySelector('[role="dialog"]')).toBeNull();
  await click("Retry check");
  expect(invoke.mock.calls).toEqual(Array(3).fill([TAURI_COMMANDS.system.checkAppUpdate]));
  const dialogs = document.querySelectorAll('[role="dialog"]');
  expect(dialogs).toHaveLength(1);
  expect(dialogs[0].textContent).toContain("New: v9.0.0");
  expect(install).not.toHaveBeenCalled();
});

it("retries the known download after an installer failure without rechecking", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  invoke.mockResolvedValueOnce({ version: "9.0.0", rid: 42 });
  install.mockRejectedValueOnce(new Error("installation cancelled")).mockResolvedValueOnce(null);
  await click("Check Updates");
  await click("Download & Install");
  await click("Retry update");
  expect(install).toHaveBeenCalledTimes(2);
  expect(install.mock.calls[1][1].rid).toBe(42);
  expect(invoke.mock.calls.map(([command]) => command)).toEqual([
    TAURI_COMMANDS.system.checkAppUpdate,
    TAURI_COMMANDS.backup.createFull,
    TAURI_COMMANDS.backup.createFull,
  ]);
});

it("returns to Check Updates if the retry finds no release", async () => {
  vi.spyOn(console, "error").mockImplementation(() => {});
  invoke.mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(null);
  await click("Check Updates");
  await click("Retry check");
  expect(host.textContent).toContain("Check Updates");
  expect(document.querySelector('[role="dialog"]')).toBeNull();
});
