import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { Folder } from "../api/types";
import { ConflictList } from "./conflict-list";

const api = vi.hoisted(() => ({
  conflictContent: vi.fn(async () => ({ original: null, copy: null })),
  resolveConflict: vi.fn(async () => undefined),
}));
vi.mock("../backend", () => ({ api }));

const folder: Folder = {
  id: "p",
  label: "P",
  syncthingFolderId: "st-p",
  versioning: { type: "none" },
  ignorePatterns: [],
  createdAt: 0,
};

it("loads the contents of ten conflicts at a time", async () => {
  const conflicts = Array.from({ length: 12 }, (_, i) => ({
    path: `f${i}.sync-conflict-20261221-103000-ABCDEFG.txt`,
    original: `f${i}.txt`,
    at: 0,
    deviceId: null,
    modified: 0,
    size: 1,
    originalSize: null,
    originalModified: null,
  }));
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ConflictList folder={folder} conflicts={conflicts} devices={[]} />
    </QueryClientProvider>,
  );
  await vi.waitFor(() => expect(api.conflictContent).toHaveBeenCalledTimes(10));
  await userEvent.click(screen.getByRole("button", { name: "Weitere 2 anzeigen" }));
  await vi.waitFor(() => expect(api.conflictContent).toHaveBeenCalledTimes(12));
  expect(screen.getAllByLabelText(/^Konflikt in/)).toHaveLength(12);
});

it("says where the discarded version stays when the folder keeps no versions", async () => {
  const conflict = {
    path: "f.sync-conflict-20261221-103000-ABCDEFG.txt",
    original: "f.txt",
    at: 0,
    deviceId: null,
    size: 1,
    modified: 0,
    originalSize: null,
    originalModified: null,
  };
  const show = (versioning: Folder["versioning"]) =>
    render(
      <QueryClientProvider client={new QueryClient()}>
        <ConflictList folder={{ ...folder, versioning }} conflicts={[conflict]} devices={[]} />
      </QueryClientProvider>,
    );
  const { unmount } = show({ type: "none" });
  await screen.findByText(/\.stversions/);
  unmount();
  show({ type: "staggered", max_age_days: 365 });
  await screen.findByText(/bleibt in den Versionen/);
});

it("resolves all conflicts of a folder with one decision, after asking", async () => {
  const conflict = (name: string, modified: number) => ({
    path: `${name}.sync-conflict-20261221-103000-ABCDEFG.txt`,
    original: `${name}.txt`,
    at: 0,
    deviceId: null,
    size: 1,
    modified,
    originalSize: 1,
    originalModified: 10,
  });
  const confirm = vi.spyOn(window, "confirm").mockReturnValueOnce(false).mockReturnValueOnce(true);
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ConflictList
        folder={folder}
        conflicts={[conflict("a", 20), conflict("b", 5)]}
        devices={[]}
      />
    </QueryClientProvider>,
  );
  await userEvent.click(screen.getByRole("button", { name: "Alle lösen" }));
  expect(api.resolveConflict).not.toHaveBeenCalled();
  await userEvent.click(screen.getByRole("button", { name: "Alle lösen" }));
  await vi.waitFor(() => expect(api.resolveConflict).toHaveBeenCalledTimes(2));
  expect(api.resolveConflict.mock.calls).toEqual([
    ["p", conflict("a", 0).path, "newer"],
    ["p", conflict("b", 0).path, "newer"],
  ]);
  confirm.mockRestore();
});

const both = ["a", "b"].map((name) => ({
  path: `${name}.sync-conflict-20261221-103000-ABCDEFG.txt`,
  original: `${name}.txt`,
  at: 0,
  deviceId: null,
  size: 1,
  modified: 20,
  originalSize: 1,
  originalModified: 10,
}));

it("still says what went wrong when one conflict is left", async () => {
  const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
  api.resolveConflict.mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error("gone"));
  const client = new QueryClient();
  const list = (conflicts: typeof both) => (
    <QueryClientProvider client={client}>
      <ConflictList folder={folder} conflicts={conflicts} devices={[]} />
    </QueryClientProvider>
  );
  const { rerender } = render(list(both));
  await userEvent.click(screen.getByRole("button", { name: "Alle lösen" }));
  await screen.findByText("gone");
  rerender(list(both.slice(1)));
  expect(screen.queryByText("gone")).not.toBeNull();
  confirm.mockRestore();
});

it("does not give up the copy of a file that was deleted since the search", async () => {
  const confirm = vi.spyOn(window, "confirm").mockReturnValue(true);
  api.resolveConflict.mockClear();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ConflictList folder={folder} conflicts={both} devices={[]} />
    </QueryClientProvider>,
  );
  await userEvent.click(screen.getByRole("combobox"));
  await userEvent.click(screen.getByRole("option", { name: /aktuelle/i }));
  await userEvent.click(screen.getByRole("button", { name: "Alle lösen" }));
  await screen.findByText(/2 von 2|Alle lösen/);
  expect(api.resolveConflict).not.toHaveBeenCalled();
  confirm.mockRestore();
});
