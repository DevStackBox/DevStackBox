import { act } from "react";
import { createRoot } from "react-dom/client";
import { expect, it, vi } from "vitest";
import { McpPage } from "./mcp";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@/lib/tauri", () => ({safeInvoke: invoke, isTauri: () => true}));
vi.mock("@tauri-apps/api/event", () => ({listen: async () => () => {}}));
vi.mock("react-i18next", () => {
  const t = (key: string) => key;
  return {useTranslation: () => ({t})};
});

it("shares only explicitly selected projects and never auto-approves", async () => {
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  invoke.mockImplementation(async (command: string) => command === "mcp_state" ? {
    projects:[{id:"one",domain:"shop.test"},{id:"two",domain:"private.test"}],
    sessions:[{id:"connection", pid:321,approved:false}],
  } : null);
  try {
    await act(async () => root.render(<McpPage/>));
    expect(invoke.mock.calls.map(args => args[0])).toEqual(["mcp_state"]);
    expect(host.querySelectorAll(":checked")).toHaveLength(0);
    await act(async () => {
      host.querySelector<HTMLInputElement>('input[value="one"]')!.click();
      host.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    });
    expect(invoke).toHaveBeenCalledWith("mcp_review",{id:"connection",stack:false,runtimes:false,actions:false,selected:{one:"shop.test"}});
  } finally {
    await act(async () => root.unmount());
    host.remove();
  }
});

it("binds approval to the visible request and connection", async () => {
  invoke.mockClear();
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  invoke.mockImplementation(async (command: string) => command === "mcp_state" ? {
    projects:[], sessions:[{id:"local",pid:123,approved:true,actions:true,
      pending:{action:"create_database",target:"shop",token:"unique"}}],
  } : null);
  try {
    await act(async () => root.render(<McpPage/>));
    expect(host.textContent).toContain("create_database · shop");
    expect(invoke).toHaveBeenCalledTimes(1);
    await act(async () => { Array.from(host.querySelectorAll("button")).find(b=>b.textContent==="localMcp.once")!.click(); });
    expect(invoke).toHaveBeenCalledWith("mcp_decide",{id:"local",token:"unique",approve:true});
  } finally {await act(async () => root.unmount()); host.remove();}
});
