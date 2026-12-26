import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Device, Folder, Why, WhyItem } from "../../api/types";
import type { SyncFile } from "../../lib/sync-files";
import type { TreeContext } from "./context";
import { FileDetails } from "./file-details";

vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <a href="/conflicts">{children}</a>,
}));

const device = { id: "deck", name: "steamdeck", online: true, managed: true } as Device;
const context: TreeContext = {
  why: { source: "device", mode: "receiveOnly", canRevert: true } as Why,
  folder: { id: "paw", label: "PAW Patrol World" } as Folder,
  device,
  devices: [device],
  ownChanges: 1,
  stopped: false,
  settled: () => false,
  onDone: () => {},
};
const version = { size: 145_092, modified: 1_800_000_000, deleted: false, changedBy: null };

const show = (file: SyncFile, patch: Partial<TreeContext> = {}) =>
  render(
    <QueryClientProvider client={new QueryClient()}>
      <FileDetails file={file} context={{ ...context, ...patch }} />
    </QueryClientProvider>,
  );

describe("the details of a file", () => {
  it("show a conflict copy on the server only when it is there too", () => {
    const copy = {
      path: "notes.sync-conflict.md",
      original: "notes.md",
      size: 7_000,
      modified: 1_800_000_000,
      changedBy: null,
    };
    const file: SyncFile = { path: copy.path, size: copy.size, device: "conflict", copy };
    const { unmount } = show(file);
    expect(screen.getAllByText(/7 KB/)).toHaveLength(1);
    expect(screen.getByText("nicht vorhanden")).toBeTruthy();
    expect(screen.queryByRole("link")).toBeNull();
    unmount();
    show({ ...file, server: "conflict" });
    expect(screen.getAllByText(/7 KB/)).toHaveLength(2);
    expect(screen.queryByText("nicht vorhanden")).toBeNull();
    // Only there does the page of the conflicts show both.
    expect(screen.getByRole("link", { name: "Konflikte ansehen" })).toBeTruthy();
  });

  it("offer no second action while the device catches up with the first", () => {
    const item: WhyItem = {
      path: "GameProgression.sav",
      reason: "keptLocal",
      category: "stuck",
      device: version,
      server: { ...version, size: 145_101 },
      newer: "device",
    };
    const file: SyncFile = { path: item.path, size: item.server?.size ?? 0, item };
    const { unmount } = show(file);
    expect(screen.getAllByRole("button")).toHaveLength(2);
    unmount();
    show(file, { settled: () => true });
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.getByText("Entschieden: steamdeck kommt gerade nach.")).toBeTruthy();
  });
});
