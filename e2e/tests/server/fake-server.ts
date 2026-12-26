import type { Page, WebSocketRoute } from "@playwright/test";

const laptop = {
  id: "laptop",
  name: "laptop",
  kind: "laptop",
  os: "linux",
  syncthingId: "AAAAAAA-BBBBBBB",
  agentVersion: "1.0.0",
  syncthingVersion: "v2.2.0",
  approved: true,
  createdAt: 1,
  lastSeen: 1,
  appliedRev: 1,
  online: true,
  onlineSince: 1,
  fingerprint: "AAAA",
  managed: true,
};

const folder = (label: string) => ({
  id: "photos",
  label,
  syncthingFolderId: "abcde-fghij",
  versioning: { type: "staggered", max_age_days: 365 },
  ignorePatterns: [],
  createdAt: 1,
});

/** What the server's Syncthing reports about the folder. */
const view = {
  state: "idle",
  globalFiles: 1,
  globalBytes: 1,
  needFiles: 0,
  needBytes: 0,
  errors: 0,
};

/**
 * Answers the UI in place of the server. `fail` lets requests to a path fail with a status until
 * `recover`; `drop` ends the live connection and refuses new ones until `recover`.
 * `watchError`: why the server's Syncthing cannot watch the folder.
 */
export async function fakeServer(page: Page, watchError?: string) {
  const status = {
    devices: {},
    hub: { folders: { photos: { ...view, watchError } }, completion: {} },
    conflicts: {},
    waiting: [],
    pending: [],
  };
  const failing = new Map<string, number>();
  const sockets = new Set<WebSocketRoute>();
  const state = { label: "Photos", revision: 1, down: false };
  const answers: Record<string, () => unknown> = {
    "/api/session": () => ({ loggedIn: true, passwordSet: true, csrfToken: "x" }),
    "/api/overview": () => ({
      version: "1.0.0",
      revision: state.revision,
      hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
      devices: [laptop],
      folders: [folder(state.label)],
      shares: [],
    }),
    "/api/status": () => status,
    "/api/events": () => [],
    "/api/leftovers": () => [],
  };
  await page.route("**/api/**", (route) => {
    const { pathname } = new URL(route.request().url());
    const code = failing.get(pathname);
    if (code) return route.fulfill({ status: code, json: { error: "boom" } });
    const answer = answers[pathname];
    return answer ? route.fulfill({ json: answer() }) : route.fulfill({ status: 404, json: {} });
  });
  const update = () =>
    JSON.stringify({ type: "update", revision: state.revision, online: ["laptop"], status });
  await page.routeWebSocket("**/api/ws*", (socket) => {
    if (state.down) return socket.close();
    sockets.add(socket);
    socket.onClose(() => sockets.delete(socket));
    socket.send(update());
  });
  return {
    fail: (path: string, code: number) => failing.set(path, code),
    drop: () => {
      state.down = true;
      for (const socket of sockets) socket.close();
      sockets.clear();
    },
    recover: () => {
      failing.clear();
      state.down = false;
    },
    /** Another browser renames the folder; this one hears of it if it is connected. */
    rename: (label: string) => {
      Object.assign(state, { label, revision: state.revision + 1 });
      for (const socket of sockets) socket.send(update());
    },
  };
}
