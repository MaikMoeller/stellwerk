import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { expect, it, vi } from "vitest";
import type { Api, Overview } from "../api/types";
import { ApiError } from "../api/types";
import { demoState } from "../demo/fixtures";
import { ActivityCard } from "./activity-card";

const api = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
vi.mock("../backend", () => ({ api: api as unknown as Api }));
vi.mock("@tanstack/react-router", async (original) => ({
  ...(await original<object>()),
  Link: ({ children }: { children: ReactNode }) => <a href="/x">{children}</a>,
}));

const empty: Overview = {
  version: "0.1.0",
  revision: 1,
  hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
  devices: [],
  folders: [],
  shares: [],
};
const events = (count: number) =>
  Array.from({ length: count }, (_, i) => ({
    id: count - i,
    at: 1000 - i,
    deviceId: null,
    folderId: null,
    kind: "x",
    text: `e${i}`,
  }));
const show = (overview = empty) =>
  render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <ActivityCard overview={overview} />
    </QueryClientProvider>,
  );
const more = () => screen.findByRole("button", { name: "Älteres anzeigen" });

it("keeps the keyboard focus on the button while more loads", async () => {
  const gate = { open: () => {} };
  const opened = new Promise<void>((resolve) => {
    gate.open = resolve;
  });
  api.events = vi.fn(async (limit: number) => {
    if (limit > 8) await opened;
    return events(limit);
  });
  show();
  await userEvent.click(await more());
  expect(document.activeElement).toBe(await more());
  gate.open();
  await screen.findByText("e49");
  expect(document.activeElement).toBe(await more());
});

it("says when more could not be loaded, and tries again", async () => {
  const refuse = { now: true };
  api.events = vi.fn(async (limit: number) => {
    if (limit > 8 && refuse.now) throw new ApiError(500, "boom");
    return events(limit);
  });
  show();
  await userEvent.click(await more());
  await screen.findByRole("alert");
  refuse.now = false;
  await userEvent.click(await more());
  await screen.findByText("e49");
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
});

it("keeps what is shown when the next step cannot be loaded", async () => {
  api.events = vi.fn(async (limit: number) => {
    if (limit > 50) throw new ApiError(500, "boom");
    return events(limit);
  });
  show();
  await userEvent.click(await more());
  await screen.findByText("e49");
  await userEvent.click(await more());
  await screen.findByRole("alert");
  expect(screen.queryByText("e49")).not.toBeNull();
});

it("offers deleted files back only where the folder keeps versions", async () => {
  const { devices, folders } = demoState(1_000_000);
  const two = folders.slice(0, 2).map((folder, i) => ({
    ...folder,
    versioning: i === 0 ? folder.versioning : { type: "none" as const },
  }));
  api.events = vi.fn(async () =>
    two.map((folder, id) => ({
      id,
      at: 1000,
      deviceId: devices[0]?.id ?? null,
      folderId: folder.id,
      kind: "deletions",
      text: "40",
    })),
  );
  show({ ...empty, devices, folders: two });
  await screen.findAllByText(/40/);
  expect(screen.getAllByRole("link", { name: "Wiederherstellen" })).toHaveLength(1);
});
