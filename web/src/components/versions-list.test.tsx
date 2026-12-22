import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ApiError, type FileVersions, type Folder } from "../api/types";
import { VersionsList } from "./versions-list";

const api = vi.hoisted(() => ({
  versions: vi.fn(),
  restoreVersions: vi.fn(),
  versionContent: vi.fn(),
  versionFileUrl: vi.fn(() => "#"),
  events: vi.fn(async () => []),
}));
vi.mock("../backend", () => ({ api }));

const folder: Folder = {
  id: "p",
  label: "P",
  syncthingFolderId: "st-p",
  versioning: { type: "staggered", max_age_days: 365 },
  ignorePatterns: [],
  createdAt: 0,
};

const file = (path: string): FileVersions => ({
  path,
  deleted: false,
  versions: [{ versionTime: "2026-12-01T10:00:00Z", modTime: "2026-12-01T10:00:00Z", size: 1 }],
});

const show = () =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <VersionsList folder={folder} />
    </QueryClientProvider>,
  );

describe("VersionsList", () => {
  beforeEach(() => vi.clearAllMocks());

  it("shows a large directory in parts", async () => {
    const names = Array.from({ length: 250 }, (_, i) => `f${String(i).padStart(3, "0")}.txt`);
    api.versions.mockResolvedValue(names.map(file));
    show();
    await screen.findByText("f000.txt");
    expect(screen.getAllByText(/^f\d+\.txt$/)).toHaveLength(100);
    await userEvent.click(screen.getByRole("button", { name: "Weitere 100 anzeigen" }));
    await userEvent.click(screen.getByRole("button", { name: "Weitere 50 anzeigen" }));
    expect(screen.getAllByText(/^f\d+\.txt$/)).toHaveLength(250);
    expect(screen.queryByRole("button", { name: /^Weitere/ })).toBeNull();
  });

  it("keeps directories closed while a search finds very many files", async () => {
    const paths = Array.from({ length: 300 }, (_, i) => `d${i % 30}/f${i}.txt`);
    api.versions.mockResolvedValue([...paths, "d0/one.txt"].map(file));
    show();
    const search = await screen.findByRole("searchbox");
    await userEvent.type(search, "txt");
    expect(await screen.findAllByText(/^d\d+$/)).toHaveLength(30);
    expect(screen.queryByText("one.txt")).toBeNull();
    await userEvent.clear(search);
    await userEvent.type(search, "one");
    await screen.findByText("one.txt");
  });

  it("reloads the list after a restore that only partly worked", async () => {
    api.versions.mockResolvedValue([file("a.txt"), file("b.txt")]);
    api.restoreVersions.mockRejectedValue(
      new ApiError(400, "b.txt: staggered versioner: restore: version not found"),
    );
    show();
    await userEvent.click(await screen.findByRole("checkbox", { name: "a.txt auswählen" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "b.txt auswählen" }));
    await userEvent.click(
      screen.getByRole("button", { name: "Neueste Versionen wiederherstellen" }),
    );
    const dialog = screen.getByRole("dialog");
    await userEvent.click(
      Array.from(dialog.querySelectorAll("button")).find(
        (b) => b.textContent === "Neueste Versionen wiederherstellen",
      ) as HTMLElement,
    );
    await screen.findByText(/version not found/);
    // a.txt ist auf dem Server zurück und seine Version weg: die Liste muss neu geladen werden,
    // sonst schickt der nächste Klick dieselbe, nicht mehr vorhandene Version.
    await vi.waitFor(() => expect(api.versions).toHaveBeenCalledTimes(2), { timeout: 1000 });
  });

  it("keeps a file open that was opened by hand when the search narrows", async () => {
    api.versions.mockResolvedValue(
      ["x1.txt", "x2.txt", "x3.txt", "x4.txt", "x5.txt", "x6.txt"].map(file),
    );
    show();
    const search = await screen.findByPlaceholderText("Datei suchen");
    await userEvent.type(search, "x");
    const x1 = screen.getByRole("button", { name: "x1.txt" });
    expect(x1.getAttribute("aria-expanded")).toBe("false");
    await userEvent.click(x1);
    expect(screen.getByRole("button", { name: "x1.txt" }).getAttribute("aria-expanded")).toBe(
      "true",
    );
    await userEvent.type(search, "1");
    expect(screen.getByRole("button", { name: "x1.txt" }).getAttribute("aria-expanded")).toBe(
      "true",
    );
  });
});
