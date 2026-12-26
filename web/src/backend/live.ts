import { type QueryClient, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { type Overview, type UiMessage, uiMessageSchema } from "../api/types";
import { merge } from "./patch";
import { eventsQuery, leftoversQuery, overviewQuery, statusQuery } from "./queries";

const MIN_RETRY_MS = 1_000;
const MAX_RETRY_MS = 30_000;
/** The Zentrale says something at least every 20 s (`api/live.rs`); after this the link is dead. */
const SILENCE_MS = 50_000;
/** Quiet for this long, a message is overdue: enough to doubt the link when the browser wakes up. */
const QUIET_MS = 25_000;
/** The activity is a request of its own, so a running sync does not repeat it with every update. */
const EVENTS_EVERY_MS = 5_000;

const onlineKey = (ids: readonly string[]) => [...ids].sort().join(",");

/**
 * Whether the live link to the Zentrale is up; the demo has no server and is always "open".
 * `outdated`: it is, but this page cannot read the updates, as the server is a newer version.
 */
export type LinkState = "connecting" | "open" | "closed" | "outdated";

type Message = { type?: unknown; status?: unknown };

const isMessage = (message: unknown): message is Message =>
  typeof message === "object" && message !== null;

/**
 * Reads the messages of one connection: after the first `update` the Zentrale sends only what
 * changed in the live state. `undefined` for anything else, such as "alive".
 */
function createReader() {
  const last = new Map<"status", unknown>();
  return (text: string) => {
    const message: unknown = JSON.parse(text);
    if (!isMessage(message) || (message.type !== "update" && message.type !== "patch")) return;
    const patched = message.type === "patch";
    const status = patched ? merge(last.get("status"), message.status) : message.status;
    last.set("status", status);
    return uiMessageSchema.safeParse({ ...message, status });
  };
}

/** Whether the overview does not show the revision or who is online as the update says. */
function outdated(overview: Overview | undefined, update: UiMessage): boolean {
  const online = overview?.devices.filter((d) => d.online).map((d) => d.id) ?? [];
  return overview?.revision !== update.revision || onlineKey(online) !== onlineKey(update.online);
}

/**
 * Loads the overview for an update. A request already under way is waited for, not restarted:
 * with updates coming faster than it answers it would never finish. Its answer may be older than
 * the update, then it is asked once more.
 */
async function loadOverview(queryClient: QueryClient, update: UiMessage): Promise<void> {
  const load = () => queryClient.fetchQuery({ ...overviewQuery, staleTime: 0 });
  if (outdated(await load(), update)) await load();
  await queryClient.invalidateQueries({ queryKey: leftoversQuery.queryKey });
}

/** Named timers; setting one again replaces it. */
function createTimers<Name extends string>() {
  const running = new Map<Name, { timer: ReturnType<typeof setTimeout>; due: number }>();
  const clear = (name: Name) => {
    clearTimeout(running.get(name)?.timer);
    running.delete(name);
  };
  return {
    clear,
    has: (name: Name) => running.has(name),
    /** Until it runs, by the clock: also after standby, which timers may sleep through. */
    left: (name: Name) => Math.max(0, (running.get(name)?.due ?? 0) - Date.now()),
    set: (name: Name, run: () => void, ms: number) => {
      clear(name);
      const timer = setTimeout(() => {
        running.delete(name);
        run();
      }, ms);
      running.set(name, { timer, due: Date.now() + ms });
    },
    clearAll: () => {
      for (const name of [...running.keys()]) clear(name);
    },
  };
}

/**
 * Keeps `/api/ws` connected and the query cache up to date with it, until the returned function
 * is called. Reconnects with a growing pause, at once when the browser is online or shown again.
 */
function connectLive(queryClient: QueryClient, onLink: (link: LinkState) => void): () => void {
  const timers = createTimers<"retry" | "silence" | "events" | "eventsPause">();
  let socket: WebSocket | undefined;
  let delay = MIN_RETRY_MS;

  /** Forgets a connection; a dead one would report its end only much later. */
  const drop = () => {
    timers.clear("silence");
    if (!socket) return;
    socket.onopen = null;
    socket.onmessage = null;
    socket.onclose = null;
    socket.close();
    socket = undefined;
  };
  const lose = () => {
    drop();
    onLink("closed");
    timers.set("retry", connect, delay);
    delay = Math.min(delay * 2, MAX_RETRY_MS);
  };
  const heard = () => timers.set("silence", lose, SILENCE_MS);

  /** Counts from the last start: a slow answer is neither restarted nor asked for more often. */
  const loadEvents = () => {
    if (timers.has("events")) return;
    const load = () => {
      if (queryClient.isFetching({ queryKey: eventsQuery.queryKey }) > 0) {
        timers.set("events", load, EVENTS_EVERY_MS);
        return;
      }
      timers.set("eventsPause", () => undefined, EVENTS_EVERY_MS);
      void queryClient.invalidateQueries({ queryKey: eventsQuery.queryKey });
    };
    timers.set("events", load, timers.left("eventsPause"));
  };
  const receive = (parsed: ReturnType<ReturnType<typeof createReader>>) => {
    // Anything else, such as "alive", only shows that the connection works.
    if (!parsed) return;
    onLink(parsed.success ? "open" : "outdated");
    if (!parsed.success) return;
    const update = parsed.data;
    // A poll still in flight would overwrite this newer state with its older answer: cancel
    // it, and set the state once the cancelled fetch has settled (it reverts on cancel).
    void queryClient
      .cancelQueries({ queryKey: statusQuery.queryKey })
      .then(() => queryClient.setQueryData(statusQuery.queryKey, update.status));
    if (outdated(queryClient.getQueryData(overviewQuery.queryKey), update)) {
      // A failure shows where the overview is used; the next update tries again.
      loadOverview(queryClient, update).catch(() => undefined);
    }
    loadEvents();
  };

  function connect() {
    const scheme = window.location.protocol === "https:" ? "wss" : "ws";
    socket = new WebSocket(`${scheme}://${window.location.host}/api/ws?patch=1`);
    const read = createReader();
    heard();
    socket.onopen = () => {
      delay = MIN_RETRY_MS;
      heard();
      onLink("open");
    };
    socket.onmessage = (event) => {
      heard();
      receive(read(String(event.data)));
    };
    socket.onclose = lose;
  }

  const wake = () => {
    // Without a connection there is no such timer, and nothing is left of it.
    const recent = timers.left("silence") > SILENCE_MS - QUIET_MS;
    if (document.visibilityState === "hidden" || recent) return;
    // After standby the old connection may be dead without having been closed.
    drop();
    onLink("closed");
    timers.clear("retry");
    delay = MIN_RETRY_MS;
    connect();
  };
  window.addEventListener("online", wake);
  document.addEventListener("visibilitychange", wake);
  connect();
  return () => {
    window.removeEventListener("online", wake);
    document.removeEventListener("visibilitychange", wake);
    timers.clearAll();
    drop();
  };
}

/** [`connectLive`] while the page is shown. Not in demo mode, which has no server. */
export function useLiveUpdates(): LinkState {
  const queryClient = useQueryClient();
  const [link, setLink] = useState<LinkState>(import.meta.env.VITE_DEMO ? "open" : "connecting");
  useEffect(
    () => (import.meta.env.VITE_DEMO ? undefined : connectLive(queryClient, setLink)),
    [queryClient],
  );
  return link;
}
