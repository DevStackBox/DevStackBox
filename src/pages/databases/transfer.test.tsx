import { act } from "react";
import { createRoot } from "react-dom/client";
import { MemoryRouter } from "react-router-dom";
import { afterEach, describe, expect, it, vi } from "vitest";
import en from "../../../locales/en.json";
import { DatabaseTransferPage } from "./transfer";
const mock = vi.hoisted(() => ({
  jobs: [] as any[],
  cancel: vi.fn(),
  invoke: vi.fn(),
  start: vi.fn(),
  refresh: vi.fn(),
  state: "running",
}));
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string) =>
      key.split(".").reduce((value: any, part) => value?.[part], en) ?? key,
  }),
}));
vi.mock("@/context/database-cache-context", () => ({
  useDatabaseCache: () => ({
    databases: [{ name: "example", tableCount: 1, sizeBytes: 1024 }],
    refresh: mock.refresh,
  }),
}));
vi.mock("@/context/service-status-context", () => ({
  useServiceStatus: () => ({ services: { mysql: { state: mock.state } } }),
}));
vi.mock("@/context/database-operations-context", () => ({
  databaseInvoke: mock.invoke,
  useDatabaseOperations: () => ({
    operations: mock.jobs,
    active: mock.jobs.some(job => ["queued", "running"].includes(job.status)),
    error: null,
    start: mock.start,
    cancel: mock.cancel,
  }),
}));
afterEach(() => {
  mock.jobs = [];
  vi.clearAllMocks();
  mock.state = "running";
});
async function render(database?: string) {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  await act(async () =>
    root.render(
      <MemoryRouter initialEntries={database ? [{ pathname: "/", state: { tab: "import", database } }] : undefined}>
        <DatabaseTransferPage />
      </MemoryRouter>,
    ),
  );
  return {
    host,
    button: (label: string) =>
      [...host.querySelectorAll("button")].find(
        (button) => button.textContent === label,
      )!,
    dispose: async () => {
      await act(async () => root.unmount());
      host.remove();
      vi.unstubAllGlobals();
    },
  };
}
describe("database import risk review", () => {
  it.each(["sql-zip", "package"])("uses detected %s kind for target selection", async (kind) => {
    mock.invoke.mockImplementation(async (command: string) => command === "pick_database_files"
      ? ["C:/backup.zip"]
      : [{ file: "C:/backup.zip", kind, size: 32, databases: kind === "package" ? ["original"] : [], engine: [], warning: "Review SQL" }]);
    const view = await render("example");
    await act(async () => view.button("Choose files").click());
    const target = view.host.querySelector('input:not([type="checkbox"])') as HTMLInputElement;
    expect(target.disabled).toBe(kind === "package");
    expect(target.value).toBe(kind === "package" ? "" : "example");
    if (kind === "sql-zip") {
      expect(view.host.textContent).toContain("a full dump may fail if tables already exist");
      expect(view.host.textContent).toContain("Use a new, empty database");
    }
    await view.dispose();
  });
  it("clears a failed review on retry and restores controls", async () => {
    let fail = true;
    mock.invoke.mockImplementation(async (command: string) => {
      if (command === "pick_database_files") return ["C:/backup.zip"];
      if (fail) throw new Error("Invalid archive");
      return [{ file: "C:/backup.zip", kind: "sql-zip", size: 32, databases: [], engine: [], warning: "Review SQL" }];
    });
    const view = await render();
    await act(async () => view.button("Import").click());
    await act(async () => view.button("Choose files").click());
    expect(view.host.textContent).toContain("Invalid archive");
    expect(view.button("Review files").disabled).toBe(false);
    fail = false;
    await act(async () => view.button("Review files").click());
    expect(view.host.textContent).not.toContain("Invalid archive");
    expect(view.host.textContent).not.toContain("Checking files");
    expect(view.button("Choose files").disabled).toBe(false);
    await view.dispose();
  });
  it("requires a successful file review and explicit acknowledgement before native import", async () => {
    mock.invoke.mockImplementation(async (command: string) =>
      command === "pick_database_files"
        ? ["C:/example.sql"]
        : [
            {
              file: "C:/example.sql",
              size: 32,
              databases: [],
              engine: [],
              warning: "SQL scope is not confined",
            },
          ],
    );
    mock.start.mockResolvedValue("job-1");
    const view = await render();
    await act(async () => view.button("Import").click());
    expect(view.button("Start reviewed import").disabled).toBe(true);
    await act(async () => view.button("Choose files").click());
    expect(view.button("Start reviewed import").disabled).toBe(true);
    await act(async () =>
      (
        view.host.querySelector('input[type="checkbox"]') as HTMLInputElement
      ).click(),
    );
    expect(view.button("Start reviewed import").disabled).toBe(false);
    await act(async () => view.button("Start reviewed import").click());
    expect(mock.start).toHaveBeenCalledWith(
      expect.objectContaining({
        kind: "import",
        sources: ["C:/example.sql"],
        targets: [null],
        reviewed: true,
      }),
    );
    await view.dispose();
  });
  it("does not enable import when validation fails", async () => {
    mock.invoke.mockImplementation(async (command: string) => {
      if (command === "pick_database_files") return ["C:/broken.zip"];
      throw new Error("Package checksum mismatch");
    });
    const view = await render();
    await act(async () => view.button("Import").click());
    await act(async () => view.button("Choose files").click());
    expect(view.host.textContent).toContain("Package checksum mismatch");
    expect(view.button("Start reviewed import").disabled).toBe(true);
    expect(mock.start).not.toHaveBeenCalled();
    await view.dispose();
  });
  it("keeps import unavailable while MySQL is stopped even after review", async () => {
    mock.state = "stopped";
    const view = await render();
    await act(async () => view.button("Import").click());
    expect(view.button("Start reviewed import").disabled).toBe(true);
    expect(view.host.textContent).toContain("MySQL is not running");
    await view.dispose();
  });
});
describe("transfer feedback", () => {
  it.each([
    ["import", null, "Importing SQL"],
    ["import", "unpacking", "Extracting SQL"],
    ["export", null, "Exporting SQL"],
    ["export", "compressing", "Compressing SQL"],
    ["backup", null, "Creating backup"],
  ])("shows live %s progress for %s", async (kind, phase, label) => {
    mock.jobs = [{ id: "one", kind, phase, status: "running", items: [
      { status: "completed" },
      { status: "running", source: "D:\\files\\site.sql", target: "my_site", bytes: 1024 },
    ] }];
    const view = await render();
    const status = view.host.querySelector('[role="status"]')!;
    expect(status.textContent).toContain(label);
    expect(status.textContent).toContain("1 / 2");
    expect(status.textContent).toContain("site.sql → my_site");
    expect(status.textContent).not.toContain("%");
    await act(async () => view.button("Cancel operation").click());
    expect(mock.cancel).toHaveBeenCalledWith("one");
    expect(status.textContent).toContain("Cancelling");
    expect(view.button("Cancel operation").disabled).toBe(true);
    await view.dispose();
  });
  it("offers the result when the job finishes on another transfer tab", async () => {
    mock.jobs = [{ id: "one", kind: "export", status: "running", started: 123, items: [] }];
    const view = await render();
    mock.jobs = [{ ...mock.jobs[0], status: "completed" }];
    await act(async () => view.button("Import").click());
    expect(view.host.querySelector('[role="status"]')?.textContent).toContain("Completed");
    await act(async () => view.button("View result").click());
    expect(view.button("Activity").getAttribute("aria-pressed")).toBe("true");
    await view.dispose();
  });
  it("keeps packaging visible until publication", async () => {
    mock.jobs = [{ id: "one", kind: "export", phase: "packaging", status: "running", items: [{ status: "completed" }] }];
    const view = await render();
    expect(view.host.textContent).toContain("Creating ZIP archive");
    await view.dispose();
  });
  it("reports a failed import once and warns about partial results", async () => {
    mock.jobs = [{ id: "one", kind: "import", status: "failed", error: "Table exists", items: [{ status: "failed", error: "Table exists" }] }];
    const view = await render();
    await act(async () => view.button("Activity").click());
    expect(view.host.textContent?.match(/Table exists/g)).toHaveLength(1);
    expect(view.host.textContent).toContain("Check the database before retrying");
    expect(view.button("Cancel operation")).toBeUndefined();
    await view.dispose();
  });
});
