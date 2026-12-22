import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { ConflictList } from "./conflict-list";

const api = vi.hoisted(() => ({
  conflictContent: vi.fn(async () => ({ original: null, copy: null })),
}));
vi.mock("../backend", () => ({ api }));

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
      <ConflictList folderId="p" conflicts={conflicts} devices={[]} />
    </QueryClientProvider>,
  );
  await vi.waitFor(() => expect(api.conflictContent).toHaveBeenCalledTimes(10));
  await userEvent.click(screen.getByRole("button", { name: "Weitere 2 anzeigen" }));
  await vi.waitFor(() => expect(api.conflictContent).toHaveBeenCalledTimes(12));
  expect(screen.getAllByLabelText(/^Konflikt in/)).toHaveLength(12);
});
