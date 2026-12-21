import type { Mode, Why, WhyItem } from "../api/types";

// Which files a demo device lacks and why: the PAW Patrol save the Steamdeck keeps as its own, newer
// than the server's (the case from the issue), next to a game update of 2 000 files on its way
// and a conflict copy; two files the laptop cannot write in Documents; for every other cell a few
// files on their way, as many as the demo's hub counts.

const DAY = 24 * 60 * 60;

const SAVE = "prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/GameProgression.sav";

const deck = { kind: "device" as const, id: "steamdeck" };
const workbench = { kind: "device" as const, id: "workbench" };

/** The Steamdeck's own save, a file still on its way, and a file only the deck has. */
function pawPatrol(now: number): WhyItem[] {
  return [
    {
      path: SAVE,
      reason: "keptLocal",
      category: "stuck",
      device: { size: 145_092, modified: now - 8 * DAY, deleted: false, changedBy: deck },
      server: { size: 145_101, modified: now - 18 * DAY, deleted: false, changedBy: workbench },
      newer: "device",
    },
    {
      path: "prefix/user.reg",
      reason: "localOnly",
      category: "info",
      device: { size: 312_480, modified: now - DAY, deleted: false, changedBy: deck },
      server: null,
      newer: null,
    },
    ...gameUpdate(now),
  ];
}

/** Directories of the game update and how many files each brings. */
const UPDATE: [string, number][] = [
  ["prefix/drive_c/windows/system32", 577],
  ["prefix/drive_c/windows/syswow64", 423],
  ["prefix/drive_c/Program Files (x86)/Steam", 900],
  ["game/Binaries/Win64", 88],
  ["game/Content/Paks", 12],
];

/** The update on its way: 2 000 files, the first three being transferred right now. */
export const UPDATE_FILES = UPDATE.reduce((sum, [, count]) => sum + count, 0);
export const UPDATE_BYTES = UPDATE_FILES * 1_150_000;

function gameUpdate(now: number): WhyItem[] {
  return UPDATE.flatMap(([dir, count]) =>
    Array.from({ length: count }, (_, index) => `${dir}/file${String(index).padStart(4, "0")}.dll`),
  ).map((path, index) => ({
    path,
    reason: index < 3 ? "transferring" : "waiting",
    category: "normal",
    device: null,
    server: { size: 1_150_000, modified: now - 2 * DAY, deleted: false, changedBy: workbench },
    newer: null,
  }));
}

/** A conflict copy the deck made of an older save. */
const deckConflict = (now: number) => ({
  path: "prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/Settings.sync-conflict-20261201-201500-WORKBEN.sav",
  original: "prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/Settings.sav",
  size: 2_048,
  modified: now - 20 * DAY,
  changedBy: workbench,
});

/** Two files the laptop tried and failed to write, the errors it reports in Documents. */
export const LAPTOP_FAILED = 2;

function documents(now: number): WhyItem[] {
  const server = (size: number) => ({
    size,
    modified: now - 3 * DAY,
    deleted: false,
    changedBy: workbench,
  });
  const failed = { reason: "failed", category: "problem", device: null, newer: null } as const;
  return [
    {
      ...failed,
      path: "Scans/2026/tax-return.pdf",
      server: server(4_100_000),
      failure: "noPermission",
      // i18n-ignore: the engine's own words
      message: "open: permission denied",
    },
    {
      ...failed,
      path: "Reports/budget.xlsx",
      server: server(88_000),
      failure: "other",
      // i18n-ignore: the engine's own words
      message: "file is being used by another process",
    },
  ];
}

const SAMPLES = ["IMG_4410.HEIC", "IMG_4411.HEIC", "notes.md", "report.pdf", "song.flac"];

/** `count` files on their way, at most five of them listed. */
function onTheirWay(count: number, online: boolean, now: number): WhyItem[] {
  return SAMPLES.slice(0, Math.min(count, SAMPLES.length)).map((name, index) => ({
    path: name,
    reason: online && index === 0 ? "transferring" : "waiting",
    category: "normal",
    device: null,
    server: { size: 2_400_000, modified: now - index * 3600, deleted: false, changedBy: workbench },
    newer: null,
  }));
}

/** The deck's own files, which a revert takes back. */
const kept = (item: WhyItem) => item.reason === "keptLocal" || item.reason === "localOnly";

/** What the demo answers for one folder on one device. */
export function demoWhy(input: {
  folderId: string;
  deviceId: string;
  mode: Mode;
  online: boolean;
  missing: number;
  reverted: boolean;
  now: number;
  limit: number;
}): Why {
  const canRevert = input.online && input.mode === "receiveOnly";
  const base = { mode: input.mode, conflicts: [], truncated: false, canRevert };
  if (input.folderId === "paw" && input.deviceId === "steamdeck") {
    const items = pawPatrol(input.now).filter(
      (item) => input.mode === "receiveOnly" && !(input.reverted && kept(item)),
    );
    return {
      ...base,
      source: "device",
      items: items.slice(0, input.limit),
      truncated: items.length > input.limit,
      conflicts: input.mode === "receiveOnly" ? [deckConflict(input.now)] : [],
    };
  }
  if (input.folderId === "documents" && input.deviceId === "laptop") {
    return { ...base, source: "device", items: documents(input.now) };
  }
  return {
    ...base,
    source: input.online ? "device" : "server",
    items: onTheirWay(input.missing, input.online, input.now),
    truncated: input.missing > SAMPLES.length,
  };
}
