import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { beforeEach, expect, it, vi } from "vitest";
import type { Live, Overview } from "../api/types";
import { overviewQuery, statusQuery } from "../backend/queries";
import { demoLive, demoState } from "../demo/fixtures";
import * as cells from "../lib/matrix";
import { DraftsProvider } from "./drafts";
import { Matrix } from "./matrix";

// A live update or a picked mode draws only the cells that changed. With 200 folders on 50 devices,
// drawing all of them took seconds; that the cells ask for their name when drawn is what counts here.

vi.mock("../backend", () => ({ api: {} }));
vi.mock("@tanstack/react-router", async (load) => ({
  ...(await load<typeof import("@tanstack/react-router")>()),
  Link: ({ children }: { children: ReactNode }) => <span>{children}</span>,
}));
vi.mock("../lib/matrix", async (load) => {
  const real = await load<typeof cells>();
  return { ...real, cellName: vi.fn(real.cellName) };
});

const NOW = 1_800_000_000;
const drawn = () =>
  vi.mocked(cells.cellName).mock.calls.map(([folder, device]) => `${folder}/${device}`);

/** The demo with 10 more folders like Music on every device, which all have everything. */
function large() {
  const state = demoState(NOW);
  const live = demoLive(NOW);
  const music = state.folders.find((f) => f.id === "music");
  const view = live.hub.folders.music;
  if (!music || !view) throw new Error("demo without music");
  const folders = Array.from({ length: 10 }, (_, i) => ({ ...music, id: `m${i}`, label: `M${i}` }));
  const ids = state.devices.filter((d) => d.approved).map((d) => d.id);
  const done = { percent: 100, needBytes: 0, needItems: 0, share: "accepted" as const };
  const overview: Overview = {
    version: "0.1.0",
    revision: 12,
    hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
    devices: state.devices,
    folders,
    shares: folders.flatMap((f) =>
      ids.map((deviceId) => ({
        folderId: f.id,
        deviceId,
        mode: "sendReceive" as const,
        path: `~/${f.id}`,
      })),
    ),
  };
  const status: Live = {
    ...live,
    devices: {},
    conflicts: {},
    hub: {
      folders: Object.fromEntries(folders.map((f) => [f.id, view])),
      completion: Object.fromEntries(
        folders.map((f) => [f.id, Object.fromEntries(ids.map((id) => [id, { ...done }]))]),
      ),
    },
  };
  return { overview, status };
}

beforeEach(() => {
  vi.spyOn(window, "matchMedia").mockReturnValue(
    Object.assign(new EventTarget(), { matches: true }) as unknown as MediaQueryList,
  );
});

function show() {
  const { overview, status } = large();
  const client = new QueryClient({ defaultOptions: { queries: { staleTime: Infinity } } });
  client.setQueryData(overviewQuery.queryKey, overview);
  client.setQueryData(statusQuery.queryKey, status);
  render(
    <QueryClientProvider client={client}>
      <DraftsProvider>
        <Matrix overview={overview} />
      </DraftsProvider>
    </QueryClientProvider>,
  );
  expect(new Set(drawn()).size).toBeGreaterThanOrEqual(40);
  vi.mocked(cells.cellName).mockClear();
  return { client, status };
}

it("draws only the cell a live update changed", async () => {
  const { client, status } = show();
  const next = structuredClone(status);
  Object.assign(next.hub.completion.m3?.laptop ?? {}, { percent: 40, needItems: 7 });
  await act(async () => client.setQueryData(statusQuery.queryKey, next));
  expect(await screen.findByRole("button", { name: /^M3 auf laptop: .*40/ })).toBeTruthy();
  expect(new Set(drawn())).toEqual(new Set(["M3/laptop"]));
});

it("draws only the cell whose mode was picked", async () => {
  show();
  await userEvent.click(screen.getByRole("button", { name: /^M3 auf laptop/ }));
  await userEvent.click(await screen.findByRole("menuitemradio", { name: "Senden" }));
  expect(screen.getByRole("button", { name: /^M3 auf laptop: Senden/ })).toBeTruthy();
  expect(new Set(drawn())).toEqual(new Set(["M3/laptop"]));
});
