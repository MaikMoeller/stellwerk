import type {
  ActivityEvent,
  ApiToken,
  Conflict,
  ConflictContent,
  Device,
  FileVersions,
  Folder,
  FolderView,
  Leftover,
  Live,
  PendingPhone,
  Share,
  WaitingDevice,
} from "../api/types";
import { demoPending, demoPhone } from "./phone-fixtures";
import { UPDATE_BYTES, UPDATE_FILES } from "./why";

// Demo data for `vite --mode demo`, the E2E tests and the screenshots. Times are relative to
// `now`, so "offline for 3 days" stays true.

const DAY = 24 * 60 * 60;

export type DemoState = {
  revision: number;
  devices: Device[];
  folders: Folder[];
  shares: Share[];
  events: ActivityEvent[];
  /** By folder ID. */
  conflicts: Record<string, Conflict[]>;
  /** By folder ID. */
  versions: Record<string, FileVersions[]>;
  /** Agents in the LAN waiting for approval. */
  waiting: WaitingDevice[];
  /** Phones that knocked at the hub with its device ID. */
  pending: PendingPhone[];
  tokens: ApiToken[];
  /** Directories on the hub that no folder uses any more; {@link demoLeftovers} if not given. */
  leftovers?: Leftover[];
};

export const DEMO_CONFLICT_PATH = "haul/src/config.sync-conflict-20261012-103112-WORKBEN.ts";

/** Both sides of the demo conflict, as in the mockup. */
export const demoConflictContent = (now: number): ConflictContent => ({
  original: {
    size: 4_100,
    modified: now - 11 * 60,
    text: "export const config = {\n  retries: 5,\n  hoster: 'ddownload',\n  proxy: true,\n};\n",
  },
  copy: {
    size: 4_000,
    modified: now - 13 * 60,
    text: "export const config = {\n  retries: 3,\n  timeoutMs: 30_000,\n  parallel: 4,\n  hoster: 'ddownload',\n};\n",
  },
});

const iso = (seconds: number) => new Date(seconds * 1000).toISOString();

const device = (now: number, d: Partial<Device> & Pick<Device, "id" | "name">): Device => ({
  kind: "desktop",
  os: "linux",
  syncthingId: `${d.id.toUpperCase()}-SYNCTHING-ID`,
  agentVersion: "0.1.0",
  syncthingVersion: "v2.2.0",
  approved: true,
  createdAt: now - 30 * DAY,
  lastSeen: now,
  appliedRev: 12,
  online: true,
  onlineSince: now - 2 * 60 * 60,
  fingerprint: "7F3A-91C2-4E08-B6D1",
  managed: true,
  ...d,
});

const folder = (
  now: number,
  id: string,
  label: string,
  syncthingFolderId: string,
  ignorePatterns: string[] = [],
): Folder => ({
  id,
  label,
  syncthingFolderId,
  versioning: { type: "staggered", max_age_days: 365 },
  ignorePatterns,
  createdAt: now - 20 * DAY,
});

/** An old folder, removed without its copy on the hub: the leftovers until a state names its own. */
export const demoLeftovers: Leftover[] = [{ name: "games-7k2m9", bytes: 3_400_000_000 }];

/** A handheld that only receives the game and saved it itself: it keeps its own, newer save. */
const steamdeck = (now: number) =>
  device(now, {
    id: "steamdeck",
    name: "steamdeck",
    kind: "laptop",
    os: "linux",
    agentVersion: "0.1.18",
    fingerprint: "5D0E-C4A1-77B2-9E36",
  });

const pawPatrolShares: Share[] = [
  { folderId: "paw", deviceId: "workbench", mode: "sendOnly", path: "~/Games/PAW Patrol World" },
  { folderId: "paw", deviceId: "steamdeck", mode: "receiveOnly", path: "~/Games/PAW Patrol World" },
];

const demoWaiting = (now: number): WaitingDevice[] => [
  {
    fingerprint: "9C41-07AB-E2D5-3F18",
    name: "living-room-pc",
    os: "windows",
    syncthingId: "LIVINGR-SYNCTHING-ID",
    since: now - 40,
  },
];

const demoTokens = (now: number): ApiToken[] => [
  {
    id: "token-claude",
    name: "Claude Code",
    scope: "manage",
    createdAt: now - 9 * DAY,
    lastUsedAt: now - 2 * 3600,
  },
];

/** The conflict in Projects, as in the mockup. */
const demoConflicts = (now: number): Record<string, Conflict[]> => ({
  projects: [
    {
      path: DEMO_CONFLICT_PATH,
      original: "haul/src/config.ts",
      at: now - 11 * 60,
      deviceId: "workbench",
      size: 4_000,
      modified: now - 13 * 60,
      originalSize: 4_100,
      originalModified: now - 11 * 60,
    },
  ],
});

/** Versions the hub keeps of a few files. */
function demoVersions(now: number): Record<string, FileVersions[]> {
  const version = (ago: number, size: number) => ({
    versionTime: iso(now - ago),
    modTime: iso(now - ago - 300),
    size,
  });
  return {
    projects: [
      {
        path: "haul/src/config.ts",
        versions: [version(2 * 3600, 4_050), version(DAY, 3_900), version(9 * DAY, 3_700)],
      },
      { path: "README.md", versions: [version(3 * DAY, 12_400)] },
    ],
    documents: [{ path: "Taxes/2025/Receipts.pdf", versions: [version(5 * DAY, 2_400_000)] }],
  };
}

export function demoState(now: number): DemoState {
  const devices = [
    device(now, {
      id: "workbench",
      name: "workbench",
      os: "linux",
      fingerprint: "7F3A-91C2-4E08-B6D1",
    }),
    device(now, {
      id: "laptop",
      name: "laptop",
      kind: "laptop",
      os: "windows",
      fingerprint: "A04B-17EE-93C5-0F72",
    }),
    device(now, {
      id: "office",
      name: "office-pc",
      os: "windows",
      online: false,
      onlineSince: null,
      lastSeen: now - 3 * DAY,
      appliedRev: 11,
      fingerprint: "C3D9-5520-1AB4-E86F",
    }),
    device(now, {
      id: "macbook",
      name: "macbook",
      kind: "laptop",
      os: "macos",
      fingerprint: "11F0-8B3A-D27C-5409",
    }),
    steamdeck(now),
    demoPhone(now),
  ];
  const folders = [
    folder(now, "projects", "Projects", "k3j9x-2mwqa", [
      "node_modules/",
      "dist/",
      "target/",
      "*.log",
      ".DS_Store",
    ]),
    folder(now, "documents", "Documents", "p8rte-4nq2c"),
    folder(now, "photos", "Photos", "b7wz4-hh3ke"),
    folder(now, "music", "Music", "m2xc9-q7tpa"),
    folder(now, "paw", "PAW Patrol World", "g4m3s-paw01"),
  ];
  const shares: Share[] = [
    { folderId: "projects", deviceId: "workbench", mode: "sendReceive", path: "~/dev" },
    {
      folderId: "projects",
      deviceId: "laptop",
      mode: "sendReceive",
      path: "C:\\Users\\tristan\\dev",
    },
    { folderId: "projects", deviceId: "office", mode: "sendReceive", path: "D:\\Projects" },
    { folderId: "documents", deviceId: "workbench", mode: "sendReceive", path: "~/Documents" },
    {
      folderId: "documents",
      deviceId: "laptop",
      mode: "sendReceive",
      path: "C:\\Users\\tristan\\Documents",
    },
    { folderId: "documents", deviceId: "office", mode: "receiveOnly", path: "D:\\Documents" },
    { folderId: "documents", deviceId: "macbook", mode: "receiveOnly", path: "~/Documents" },
    { folderId: "photos", deviceId: "workbench", mode: "receiveOnly", path: "~/Pictures" },
    { folderId: "photos", deviceId: "macbook", mode: "sendOnly", path: "~/Pictures" },
    { folderId: "music", deviceId: "workbench", mode: "sendReceive", path: "~/Music" },
    {
      folderId: "music",
      deviceId: "laptop",
      mode: "receiveOnly",
      path: "C:\\Users\\tristan\\Music",
    },
    ...pawPatrolShares,
    { folderId: "photos", deviceId: "pixel", mode: "sendOnly", path: "" },
    { folderId: "documents", deviceId: "pixel", mode: "receiveOnly", path: "" },
  ];
  const events: ActivityEvent[] = [
    {
      id: 6,
      at: now - 2 * 60,
      deviceId: "workbench",
      folderId: "projects",
      kind: "changes",
      text: "18",
    },
    {
      id: 5,
      at: now - 9 * 60,
      deviceId: "macbook",
      folderId: "photos",
      kind: "changes",
      text: "46",
    },
    { id: 4, at: now - 18 * 60, deviceId: "macbook", folderId: null, kind: "online", text: "" },
    {
      id: 3,
      at: now - 2 * 60 * 60,
      deviceId: "laptop",
      folderId: null,
      kind: "error",
      text: "Folder b7wz4-hh3ke: path is not writable",
    },
    { id: 2, at: now - 9 * DAY, deviceId: "macbook", folderId: null, kind: "paired", text: "" },
    { id: 1, at: now - 30 * DAY, deviceId: "workbench", folderId: null, kind: "paired", text: "" },
  ];
  const [waiting, pending, tokens] = [demoWaiting(now), demoPending(now), demoTokens(now)];
  return {
    revision: 12,
    devices,
    folders,
    shares,
    events,
    conflicts: demoConflicts(now),
    versions: demoVersions(now),
    waiting,
    pending,
    tokens,
  };
}

const folderView = (globalFiles: number, globalBytes: number, extra: Partial<FolderView> = {}) =>
  ({
    state: "idle",
    globalFiles,
    globalBytes,
    needFiles: 0,
    needBytes: 0,
    errors: 0,
    ...extra,
  }) satisfies FolderView;

/** Live state to go with [`demoState`]: Photos is arriving on workbench, office-pc is behind. */
export function demoLive(now: number): Live {
  const done = { percent: 100, needBytes: 0, needItems: 0 };
  return {
    devices: {
      workbench: {
        at: now,
        folders: {
          projects: folderView(48_210, 18_400_000_000),
          documents: folderView(3_912, 2_100_000_000),
          photos: folderView(61_004, 412_000_000_000, {
            state: "syncing",
            needFiles: 18,
            needBytes: 115_000_000_000,
          }),
          music: folderView(9_880, 96_000_000_000),
          paw: folderView(3_204, 8_700_000_000),
        },
      },
      steamdeck: {
        at: now,
        canExplain: true,
        folders: {
          paw: folderView(3_204, 8_700_000_000, {
            state: "syncing",
            needFiles: UPDATE_FILES,
            needBytes: UPDATE_BYTES,
            needItems: UPDATE_FILES,
            localChanges: 2,
            localChangesOnHub: 1,
          }),
        },
      },
      laptop: {
        at: now,
        folders: {
          projects: folderView(48_210, 18_400_000_000),
          documents: folderView(3_912, 2_100_000_000, { errors: 2 }),
          music: folderView(9_880, 96_000_000_000),
        },
      },
      macbook: {
        at: now,
        folders: {
          documents: folderView(3_912, 2_100_000_000),
          photos: folderView(61_004, 412_000_000_000),
        },
      },
    },
    hub: {
      folders: {
        projects: folderView(48_210, 18_400_000_000),
        documents: folderView(3_912, 2_100_000_000),
        photos: folderView(61_004, 412_000_000_000),
        music: folderView(9_880, 96_000_000_000),
        paw: folderView(3_204, 8_700_000_000),
      },
      completion: {
        projects: {
          workbench: done,
          laptop: done,
          office: { percent: 96.2, needBytes: 690_000_000, needItems: 202 },
        },
        documents: {
          workbench: done,
          laptop: done,
          office: { percent: 99.1, needBytes: 18_000_000, needItems: 12 },
          macbook: done,
          pixel: { percent: 0, needBytes: 2_100_000_000, needItems: 3_912, share: "offered" },
        },
        photos: {
          workbench: { percent: 72.4, needBytes: 115_000_000_000, needItems: 18 },
          macbook: done,
          pixel: { ...done, share: "accepted" },
        },
        music: { workbench: done, laptop: done },
        // The hub counts the Steamdeck's own save as missing, besides the update on its way.
        paw: {
          workbench: done,
          steamdeck: {
            percent: 73.4,
            needBytes: UPDATE_BYTES + 145_101,
            needItems: UPDATE_FILES + 1,
          },
        },
      },
    },
    conflicts: {},
    waiting: [],
    pending: [],
  };
}
