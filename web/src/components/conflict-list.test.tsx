import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import type { Folder } from "../api/types";
import { ConflictList } from "./conflict-list";

const api = vi.hoisted(() => ({
  conflictContent: vi.fn(async () => ({ original: null, copy: null })),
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
