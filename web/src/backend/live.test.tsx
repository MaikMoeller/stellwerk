import { QueryClient, QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { Live, Overview } from "../api/types";
import { demoApi } from "../demo/api";
import { useLiveUpdates } from "./live";
import { eventsQuery, overviewQuery, statusQuery } from "./queries";

const holder = vi.hoisted(() => ({ api: {} as Record<string, unknown> }));
vi.mock(".", () => ({ api: holder.api }));

const sockets: FakeSocket[] = [];

class FakeSocket {
  onopen: (() => void) | null = null;
  onclose: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  close = vi.fn();
  constructor(readonly url: string) {
    sockets.push(this);
  }
  say(message: unknown) {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
}

const after = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));

type Setup = { overview: Overview; status: Live; events: ReturnType<typeof vi.fn> };

async function setup(
  answer: (overview: Overview) => Promise<Overview>,
  loadEvents?: ReturnType<typeof demoApi>["events"],
) {
  const demo = demoApi();
  const [overview, status] = [await demo.overview(), await demo.status()];
  const events = vi.fn(loadEvents ?? demo.events);
  Object.assign(holder.api, demo, { overview: vi.fn(() => answer(overview)), events });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  const { result, unmount } = renderHook(
    () => ({
      link: useLiveUpdates(),
      overview: useQuery(overviewQuery).data,
      status: useQuery(statusQuery).data,
      events: useQuery(eventsQuery),
    }),
    { wrapper },
  );
  const online = overview.devices.filter((d) => d.online).map((d) => d.id);
  const update = (revision: number) => ({ type: "update", revision, online, status });
  await after(0);
  return { ...({ overview, status, events } satisfies Setup), result, unmount, update };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  sockets.length = 0;
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const latest = () => {
  const socket = sockets.at(-1);
  if (!socket) throw new Error("no socket");
  return socket;
};

it("shows a new revision although updates come faster than the overview loads", async () => {
  const { result, overview, update } = await setup(async (now) => {
    const revision = holder.api.revision as number | undefined;
    await new Promise((done) => setTimeout(done, 600));
    return { ...now, revision: revision ?? now.revision };
  });
  await after(700);
  act(() => latest().onopen?.());
  const next = overview.revision + 1;
  holder.api.revision = next;
  for (const _ of Array(6)) {
    act(() => latest().say(update(next)));
    await after(350);
  }
  expect(result.current.overview?.revision).toBe(next);
});

it("loads again when the answer under way is older than the update", async () => {
  const { result, overview, update } = await setup(async (now) => {
    const revision = (holder.api.revision as number | undefined) ?? now.revision;
    await new Promise((done) => setTimeout(done, 600));
    return { ...now, revision };
  });
  await after(700);
  const next = overview.revision + 1;
  holder.api.revision = next;
  act(() => latest().say(update(next)));
  await after(100);
  holder.api.revision = next + 1;
  act(() => latest().say(update(next + 1)));
  await after(1_300);
  expect(result.current.overview?.revision).toBe(next + 1);
});

it("says that the page is too old for updates it cannot read, until it can again", async () => {
  const { result, update, overview } = await setup(async (now) => now);
  act(() => latest().onopen?.());
  act(() => latest().say({ type: "alive" }));
  expect(result.current.link).toBe("open");
  act(() => latest().say({ ...update(overview.revision), online: "all" }));
  expect(result.current.link).toBe("outdated");
  act(() => latest().say({ type: "alive" }));
  expect(result.current.link).toBe("outdated");
  act(() => latest().say(update(overview.revision)));
  expect(result.current.link).toBe("open");
});

it("notices a silent connection, reports it and connects again", async () => {
  const { result } = await setup(async (now) => now);
  act(() => latest().onopen?.());
  await after(30_000);
  act(() => latest().say({ type: "alive" }));
  await after(30_000);
  expect(result.current.link).toBe("open");

  await after(30_000);
  expect(result.current.link).not.toBe("open");
  await after(1_000);
  expect(sockets).toHaveLength(2);
  expect(sockets[0]?.close).toHaveBeenCalled();
  act(() => latest().onopen?.());
  expect(result.current.link).toBe("open");
});

it("connects at once when the browser is online again", async () => {
  const { result } = await setup(async (now) => now);
  for (const _ of Array(6)) {
    act(() => latest().onclose?.());
    await after(30_000);
  }
  act(() => latest().onclose?.());
  const before = sockets.length;
  act(() => window.dispatchEvent(new Event("online")));
  expect(sockets).toHaveLength(before + 1);
  act(() => latest().onopen?.());
  expect(result.current.link).toBe("open");
});

it("asks for the activity at most every five seconds", async () => {
  const { overview, events, update } = await setup(async (now) => now);
  events.mockClear();
  for (const _ of Array(20)) {
    act(() => latest().say(update(overview.revision)));
    await after(500);
  }
  expect(events.mock.calls.length).toBeGreaterThanOrEqual(1);
  expect(events.mock.calls.length).toBeLessThanOrEqual(3);
});

it("stops everything when the page is left", async () => {
  const { unmount } = await setup(async (now) => now);
  unmount();
  await after(120_000);
  expect(sockets).toHaveLength(1);
  expect(latest().close).toHaveBeenCalled();
});

it.each([
  ["slow", async () => new Promise((done) => setTimeout(() => done([]), 600))],
  ["failing", async () => Promise.reject(new Error("boom"))],
])("does not ask for the activity more often when it is %s", async (name, load) => {
  const { result, overview, events, update } = await setup(async (now) => now, load as never);
  await after(6_000);
  events.mockClear();
  const before = result.current.events.dataUpdatedAt;
  for (const _ of Array(28)) {
    act(() => latest().say(update(overview.revision)));
    await after(350);
  }
  expect(events.mock.calls.length).toBeLessThanOrEqual(3);
  if (name === "slow") expect(result.current.events.dataUpdatedAt).toBeGreaterThan(before);
});

it.each(["online", "visibilitychange"])("replaces a quiet connection on %s", async (name) => {
  await setup(async (now) => now);
  act(() => latest().onopen?.());
  const wake = () =>
    act(() => void (name === "online" ? window : document).dispatchEvent(new Event(name)));
  await after(15_000);
  wake();
  expect(sockets).toHaveLength(1);
  await after(15_000);
  wake();
  expect(sockets).toHaveLength(2);
  expect(sockets[0]?.close).toHaveBeenCalled();
});

it("shows an activity that takes longer to load than the pause between two requests", async () => {
  const load = async () => new Promise((done) => setTimeout(() => done([]), 7_000));
  const { result, overview, events, update } = await setup(async (now) => now, load as never);
  await after(12_000);
  events.mockClear();
  const before = result.current.events.dataUpdatedAt;
  for (const _ of Array(40)) {
    act(() => latest().say(update(overview.revision)));
    await after(350);
  }
  expect(events.mock.calls.length).toBeLessThanOrEqual(3);
  expect(result.current.events.dataUpdatedAt).toBeGreaterThan(before);
});

it("puts an update together from what changed since the last one", async () => {
  const { result, overview, status, update } = await setup(async (now) => now);
  const shown = () => result.current.status;
  expect(latest().url).toContain("/api/ws?patch=1");
  await act(async () => latest().say(update(overview.revision)));
  const { online } = update(overview.revision);
  const patch = (changed: unknown) => ({
    type: "patch",
    revision: overview.revision,
    online,
    status: changed,
  });
  await act(async () => latest().say(patch({ devices: { macbook: { at: 7 } } })));
  await act(async () => latest().say(patch({ devices: { laptop: null } })));
  await after(0);
  expect(result.current.link).toBe("open");
  const { laptop: _, ...devices } = status.devices;
  expect(shown()).toEqual({
    ...status,
    devices: { ...devices, macbook: { ...devices.macbook, at: 7 } },
  });
});
