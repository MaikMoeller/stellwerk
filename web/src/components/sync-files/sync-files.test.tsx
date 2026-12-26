import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { expect, it, vi } from "vitest";
import type { Why, WhyItem } from "../../api/types";
import { whyQuery } from "../../backend/queries";
import { demoApi } from "../../demo/api";
import { SyncFiles } from "./sync-files";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock("../../backend", () => ({ api: holder.api }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <span>{children}</span>,
}));

const version = { size: 10, modified: 1_800_000_000, deleted: false, changedBy: null };
const own = (path: string, modified = version.modified): WhyItem => ({
  path,
  reason: "keptLocal",
  category: "stuck",
  device: { ...version, modified },
  server: version,
  newer: "device",
});

const denied: WhyItem = {
  ...own("b.txt"),
  reason: "failed",
  category: "problem",
  device: null,
  newer: null,
  failure: "noPermission",
};

it("offers the actions again for a change that comes after one was settled", async () => {
  const demo = demoApi();
  const overview = await demo.overview();
  const folder = overview.folders.find((f) => f.id === "paw");
  const device = overview.devices.find((d) => d.id === "steamdeck");
  if (!folder || !device) throw new Error("the demo has no Steam Deck");
  const why = (items: WhyItem[]): Why => ({
    source: "device",
    mode: "receiveOnly",
    items,
    conflicts: [],
    truncated: false,
    canRevert: true,
  });
  const answer = { current: why([own("a.sav"), denied]) };
  Object.assign(holder.api, demo, { why: async () => answer.current, revert: async () => [] });
  const client = new QueryClient();
  render(
    <QueryClientProvider client={client}>
      <SyncFiles folder={folder} device={device} devices={overview.devices} live={undefined} />
    </QueryClientProvider>,
  );
  const next = (items: WhyItem[]) => {
    answer.current = why(items);
    return act(() => client.invalidateQueries({ queryKey: whyQuery("paw", "steamdeck").queryKey }));
  };
  const actions = () => screen.queryAllByRole("button", { name: /^Stand/ }).length;

  await userEvent.click(await screen.findByRole("button", { name: /a\.sav/ }));
  await userEvent.click(screen.getByRole("button", { name: /b\.txt/ }));
  const offered = actions();
  expect(offered).toBeGreaterThan(0);
  await userEvent.click(screen.getByRole("button", { name: "Stand vom Server holen" }));
  await userEvent.click(screen.getByRole("button", { name: "Ja, vom Server holen" }));
  await screen.findByRole("status");
  // The device has not caught up yet.
  expect(actions()).toBe(0);
  // What was decided does not repair another file.
  expect(screen.getByText(/dem Benutzer, unter dem der Agent läuft, Schreibrechte/)).toBeTruthy();
  // The same file, changed again.
  await next([own("a.sav", version.modified + 60)]);
  await vi.waitFor(() => expect(actions()).toBe(offered));
});
