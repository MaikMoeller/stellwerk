import {
  type Api,
  ApiError,
  type ApiToken,
  type Device,
  type Enrollment,
  type Folder,
  type Overview,
  type Share,
} from "../api/types";
import { sameLabel } from "../lib/folder-list";
import { nowSeconds } from "../lib/format";
import { defaultPath } from "../lib/paths";
import {
  DEMO_VERSION,
  type DemoState,
  demoConflictContent,
  demoLeftovers,
  demoLive,
  demoState,
} from "./fixtures";
import { demoDirectory } from "./folders";
import { demoPhoneApi } from "./phones";
import { collision } from "./share-paths";
import { demoStatus } from "./status";
import { demoVersionsApi } from "./versions";
import { demoWhy } from "./why";

/** How many status polls until the demo's "new device" shows up in the pairing dialog. */
const POLLS_UNTIL_PAIRED = 2;

/**
 * The API in memory: logged in, seeded from the fixtures. Online devices apply every new
 * revision at once, offline ones keep waiting, as with a real Zentrale.
 */
/**
 * Why a cell is not at 100 %, and the Steamdeck giving up its own save: afterwards the demo
 * answers without it, as a real device would once it has the server's version.
 */
const demoWhyApi = (current: () => DemoState): Pick<Api, "why" | "revert"> => {
  const reverted = new Set<string>();
  const share = (folderId: string, deviceId: string) => {
    const found = current().shares.find((s) => s.folderId === folderId && s.deviceId === deviceId);
    if (!found) throw new ApiError(404, "share not found");
    return found;
  };
  return {
    why: async (folderId, deviceId, limit) => {
      const { mode } = share(folderId, deviceId);
      const now = nowSeconds();
      return demoWhy({
        folderId,
        deviceId,
        mode,
        online: current().devices.some((d) => d.id === deviceId && d.online),
        missing: demoLive(now).hub.completion[folderId]?.[deviceId]?.needItems ?? 0,
        reverted: reverted.has(`${folderId}/${deviceId}`),
        now,
        limit,
      });
    },
    revert: async (folderId, deviceId) => {
      if (share(folderId, deviceId).mode !== "receiveOnly") {
        throw new ApiError(409, "only a device that only receives keeps changes of its own");
      }
      reverted.add(`${folderId}/${deviceId}`);
      return [".stversions/GameProgression~20261213-214000.sav"];
    },
  };
};

/** Versionen, Prefixe und Gründe der Ordner; `findFolder` wirft für einen unbekannten Ordner. */
const demoFolderFiles = (
  current: () => DemoState,
  findFolder: (id: string) => Folder,
): Pick<
  Api,
  | "versions"
  | "protonPrefixes"
  | "restoreVersions"
  | "versionContent"
  | "versionFileUrl"
  | "why"
  | "revert"
> => ({
  ...demoWhyApi(current),
  ...demoVersionsApi(() => current().versions, findFolder),
  // Die Demo hat keine Spiele-Ordner, also auch keine Proton-Prefixe.
  protonPrefixes: async (folderId) => {
    findFolder(folderId);
    return [];
  },
});

/** The demo's state while it runs: with leftovers, the fixtures' unless the seed names its own. */
type RunningState = DemoState & Required<Pick<DemoState, "leftovers">>;

const DEMO_HUB = {
  syncthingId: "7NWEN3C-CKTJNSA-XB6VQ3A-3NHVH3I-OLBNJRR-YQAJFEN-NEZGXUG-FGR3BAQ",
  address: "tcp://nas.local:22001",
  freeBytes: 1_240_000_000_000,
};

/**
 * Removing a folder and the leftovers on the hub: kept, the copy of a removed folder becomes a
 * leftover, as on a real Zentrale.
 */
const demoRemovals = (
  current: () => RunningState,
  set: (state: RunningState) => void,
  findFolder: (id: string) => Folder,
  bump: () => void,
): Pick<Api, "deleteFolder" | "leftovers" | "deleteLeftover"> => ({
  deleteFolder: async (id, deleteHubCopy) => {
    const kept = { name: findFolder(id).syncthingFolderId, bytes: 1_200_000_000 };
    const state = current();
    set({
      ...state,
      folders: state.folders.filter((f) => f.id !== id),
      shares: state.shares.filter((s) => s.folderId !== id),
      leftovers: deleteHubCopy ? state.leftovers : [...state.leftovers, kept],
    });
    bump();
    return { hubCopyDeleted: deleteHubCopy ?? false };
  },
  leftovers: async () => structuredClone(current().leftovers),
  deleteLeftover: async (name) => {
    const state = current();
    if (!state.leftovers.some((l) => l.name === name)) {
      throw new ApiError(404, "no such leftover");
    }
    set({ ...state, leftovers: state.leftovers.filter((l) => l.name !== name) });
  },
});

/** As the server: no two folders share a name; `own` is the folder being renamed. */
const ensureFree = (folders: readonly Folder[], label: string | undefined, own?: string) => {
  if (label && folders.some((f) => f.id !== own && sameLabel(f.label, label))) {
    throw new ApiError(400, "there is already a folder with this name");
  }
};

const newFolder = (label: string, number: number): Folder => ({
  id: `folder-${number}`,
  label: label.trim(),
  syncthingFolderId: `demo${number}-xxxxx`,
  versioning: { type: "staggered", max_age_days: 365 },
  ignorePatterns: [],
  createdAt: nowSeconds(),
});

/** A device whose agent just paired, online and on the next revision. */
const newAgentDevice = (
  state: DemoState,
  name = "workshop-pc",
  os = "linux",
  fingerprint = "5E21-D0A7-88C3-41F9",
): Device => ({
  id: `${name}-${state.devices.length}`,
  name,
  kind: "desktop",
  os,
  syncthingId: `${name.toUpperCase()}-SYNCTHING-ID`,
  agentVersion: DEMO_VERSION,
  syncthingVersion: "v2.2.0",
  approved: true,
  createdAt: nowSeconds(),
  lastSeen: nowSeconds(),
  appliedRev: state.revision + 1,
  online: true,
  onlineSince: nowSeconds(),
  fingerprint,
  managed: true,
});

export function demoApi(seed: DemoState = demoState(nowSeconds())): Api {
  let state: RunningState = { leftovers: demoLeftovers, ...structuredClone(seed) };
  const setState = (next: RunningState) => {
    state = next;
  };
  const enrollments = new Map<string, number>();
  // A counter, not the list's length: that repeats after a folder other than the last is removed.
  let folderCount = state.folders.length;
  let tokenCount = state.tokens.length;

  const bump = () => {
    const revision = state.revision + 1;
    state = {
      ...state,
      revision,
      devices: state.devices.map((d) => (d.online ? { ...d, appliedRev: revision } : d)),
    };
    return revision;
  };

  const findFolder = (id: string): Folder => {
    const folder = state.folders.find((f) => f.id === id);
    if (!folder) throw new ApiError(404, "folder not found");
    return folder;
  };

  const overview = (): Overview => ({
    version: DEMO_VERSION,
    revision: state.revision,
    hub: DEMO_HUB,
    devices: state.devices,
    folders: state.folders,
    shares: state.shares,
  });

  const newDevice = (name?: string, os?: string, fingerprint?: string) =>
    newAgentDevice(state, name, os, fingerprint);

  const takeWaiting = (fingerprint: string) => {
    const waiting = state.waiting.find((w) => w.fingerprint === fingerprint);
    if (!waiting) throw new ApiError(404, "this device is no longer waiting");
    state = { ...state, waiting: state.waiting.filter((w) => w !== waiting) };
    return waiting;
  };

  return {
    session: async () => ({ loggedIn: true, passwordSet: true, csrfToken: "demo" }),
    login: async () => ({ loggedIn: true, passwordSet: true, csrfToken: "demo" }),
    logout: async () => {},
    overview: async () => structuredClone(overview()),
    createFolder: async (label) => {
      if (!label.trim()) throw new ApiError(400, "a folder needs a name");
      ensureFree(state.folders, label);
      folderCount++;
      const folder = newFolder(label, folderCount);
      state = { ...state, folders: [...state.folders, folder] };
      bump();
      return folder;
    },
    updateFolder: async (id, patch) => {
      const folder = findFolder(id);
      ensureFree(state.folders, patch.label, id);
      const updated = {
        ...folder,
        label: patch.label?.trim() || folder.label,
        ignorePatterns:
          patch.ignorePatterns?.map((l) => l.trimEnd()).filter(Boolean) ?? folder.ignorePatterns,
        versioning: patch.versioning ?? folder.versioning,
      };
      state = { ...state, folders: state.folders.map((f) => (f.id === id ? updated : f)) };
      bump();
    },
    ...demoRemovals(() => state, setState, findFolder, bump),
    applyShares: async (changes) => {
      let shares: Share[] = state.shares;
      for (const change of changes) {
        const folder = findFolder(change.folderId);
        const current = shares.find(
          (s) => s.folderId === change.folderId && s.deviceId === change.deviceId,
        );
        shares = shares.filter((s) => s !== current);
        if (change.mode) {
          const path = change.path?.trim() || current?.path || defaultPath(folder.label);
          shares = [...shares, { ...change, mode: change.mode, path }];
        }
      }
      const refused = collision(state.devices, state.folders, state.shares, shares);
      if (refused) throw new ApiError(400, refused);
      state = { ...state, shares };
      return { revision: changes.length > 0 ? bump() : state.revision };
    },
    updateDevice: async (id, patch) => {
      const device = state.devices.find((d) => d.id === id);
      if (!device) throw new ApiError(404, "device not found");
      const updated = { ...device, ...patch };
      state = { ...state, devices: state.devices.map((d) => (d.id === id ? updated : d)) };
      if (patch.approved !== undefined) bump();
      return updated;
    },
    updateAgent: async (id) => {
      const device = state.devices.find((d) => d.id === id);
      if (!device) throw new ApiError(404, "device not found");
    },
    deleteDevice: async (id) => {
      state = {
        ...state,
        devices: state.devices.filter((d) => d.id !== id),
        shares: state.shares.filter((s) => s.deviceId !== id),
      };
      bump();
    },
    browse: async (deviceId, path) => {
      const device = state.devices.find((d) => d.id === deviceId);
      if (!device) throw new ApiError(404, "device not found");
      if (!device.online) throw new ApiError(409, "the device is offline");
      return demoDirectory(device.os, path);
    },
    createEnrollment: async (): Promise<Enrollment> => {
      const code = "K7Q2-MX9P-41TZ";
      enrollments.set(code, 0);
      return { code, expiresAt: nowSeconds() + 15 * 60, version: DEMO_VERSION, caSha256: null };
    },
    enrollmentStatus: async (code) => {
      const polls = (enrollments.get(code) ?? 0) + 1;
      enrollments.set(code, polls);
      if (polls < POLLS_UNTIL_PAIRED) return { device: null };
      const existing = state.devices.find((d) => d.name === "workshop-pc");
      if (existing) return { device: existing };
      const device = newDevice();
      state = { ...state, devices: [...state.devices, device] };
      bump();
      return { device };
    },
    approveWaiting: async (fingerprint) => {
      const waiting = takeWaiting(fingerprint);
      const device = newDevice(waiting.name, waiting.os, waiting.fingerprint);
      state = { ...state, devices: [...state.devices, device] };
      bump();
    },
    rejectWaiting: async (fingerprint) => {
      takeWaiting(fingerprint);
    },
    ...demoPhoneApi(
      () => state,
      (next) => setState({ ...state, ...next }),
      bump,
    ),
    events: async (limit = 20) => state.events.slice(0, limit),
    status: async () => demoStatus(state, nowSeconds()),
    conflictContent: async (folderId, path) => {
      if (!state.conflicts[folderId]?.some((c) => c.path === path)) {
        throw new ApiError(404, "conflict copy not found");
      }
      return demoConflictContent(nowSeconds());
    },
    resolveConflict: async (folderId, path) => {
      const remaining = (state.conflicts[folderId] ?? []).filter((c) => c.path !== path);
      state = { ...state, conflicts: { ...state.conflicts, [folderId]: remaining } };
    },
    ...demoFolderFiles(() => state, findFolder),
    tokens: async () => structuredClone(state.tokens),
    createToken: async (name, scope) => {
      if (!name.trim()) throw new ApiError(400, "a token needs a name");
      tokenCount++;
      const token: ApiToken = {
        id: `token-${tokenCount}`,
        name: name.trim(),
        scope,
        createdAt: nowSeconds(),
        lastUsedAt: null,
      };
      state = { ...state, tokens: [token, ...state.tokens] };
      return { ...token, secret: `stw_demo${tokenCount}xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx` };
    },
    deleteToken: async (id) => {
      if (!state.tokens.some((t) => t.id === id)) throw new ApiError(404, "token not found");
      state = { ...state, tokens: state.tokens.filter((t) => t.id !== id) };
    },
  };
}
