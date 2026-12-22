import type { Device, Mode, Overview, ShareChange } from "../api/types";
import { m } from "../paraglide/messages.js";
import { onlyEdits } from "./drafts";

// The folder × device matrix as data: what is stored, what the draft changes, what "Apply"
// sends. Pure functions, tested without React.

export type CellMode = Mode | "off";

/** A click moves a cell one step on. */
export const CYCLE: readonly CellMode[] = ["off", "sendReceive", "sendOnly", "receiveOnly"];

export const modeLabel = (mode: CellMode): string =>
  ({
    off: m.mode_off,
    sendReceive: m.mode_both,
    sendOnly: m.mode_send,
    receiveOnly: m.mode_receive,
  })[mode]();

export const modeLong = (mode: CellMode): string =>
  ({
    off: m.mode_long_off,
    sendReceive: m.mode_long_both,
    sendOnly: m.mode_long_send,
    receiveOnly: m.mode_long_receive,
  })[mode]();

/**
 * A cell's accessible name. It starts with what the cell shows, its badge included (WCAG 2.5.3,
 * label in name), then the long form where that says more.
 */
export function cellName(folder: string, device: string, mode: CellMode, badge?: string): string {
  const shown = [modeLabel(mode), badge].filter(Boolean).join(" ");
  const long = modeLong(mode);
  const said = long.toLowerCase() === modeLabel(mode).toLowerCase() ? shown : `${shown}, ${long}`;
  return m.matrix_cell_label({ folder, device, mode: said });
}

/** Changed cells only, by [`cellKey`]. */
export type Draft = ReadonlyMap<string, CellMode>;

export const cellKey = (folderId: string, deviceId: string) => `${folderId}\u0000${deviceId}`;

/** The folder and device of a [`cellKey`]. */
function cellIds(key: string): [folderId: string, deviceId: string] {
  const [folderId = "", deviceId = ""] = key.split("\u0000");
  return [folderId, deviceId];
}

export function storedMode(overview: Overview, folderId: string, deviceId: string): CellMode {
  const share = overview.shares.find((s) => s.folderId === folderId && s.deviceId === deviceId);
  return share?.mode ?? "off";
}

export function cellMode(
  overview: Overview,
  draft: Draft,
  folderId: string,
  deviceId: string,
): CellMode {
  return draft.get(cellKey(folderId, deviceId)) ?? storedMode(overview, folderId, deviceId);
}

export function nextMode(mode: CellMode): CellMode {
  const index = CYCLE.indexOf(mode);
  return CYCLE[(index + 1) % CYCLE.length] ?? "off";
}

/** The cells that still change something: not those back at their stored mode ([`onlyEdits`]). */
export function editedCells(overview: Overview, draft: Draft, sending: Draft = new Map()): Draft {
  const stored = (key: string) => storedMode(overview, ...cellIds(key));
  return new Map(
    Object.entries(onlyEdits(Object.fromEntries(draft), stored, Object.fromEntries(sending))),
  );
}

/** Sets a cell in the draft, while `sending` may be on its way to the server. */
export function setCell(
  overview: Overview,
  draft: Draft,
  folderId: string,
  deviceId: string,
  mode: CellMode,
  sending?: Draft,
): Draft {
  return editedCells(overview, new Map(draft).set(cellKey(folderId, deviceId), mode), sending);
}

export function cycleCell(
  overview: Overview,
  draft: Draft,
  folderId: string,
  deviceId: string,
  sending?: Draft,
): Draft {
  const mode = nextMode(cellMode(overview, draft, folderId, deviceId));
  return setCell(overview, draft, folderId, deviceId, mode, sending);
}

/** Paths typed or picked for new shares, by [`cellKey`]. */
export type DraftPaths = Readonly<Record<string, string>>;

/** What "Apply" sends. Cells of folders or devices that are gone or already stored that way are
 * dropped; a new share takes its path from `paths` when one is given there, else the Zentrale's default. */
export function draftChanges(
  overview: Overview,
  draft: Draft,
  paths: DraftPaths = {},
): ShareChange[] {
  return [...draft].flatMap(([key, mode]): ShareChange[] => {
    const [folderId, deviceId] = cellIds(key);
    const known =
      overview.folders.some((f) => f.id === folderId) &&
      overview.devices.some((d) => d.id === deviceId);
    if (!known || mode === storedMode(overview, folderId, deviceId)) return [];
    if (mode === "off") return [{ folderId, deviceId, mode: null }];
    const path = storedMode(overview, folderId, deviceId) === "off" ? paths[key]?.trim() : "";
    return [path ? { folderId, deviceId, mode, path } : { folderId, deviceId, mode }];
  });
}

/** Whether the agent runs on the device; a phone without it takes folders in its app. */
const hasAgent = (overview: Overview, deviceId: string) =>
  overview.devices.find((d) => d.id === deviceId)?.managed ?? true;

/**
 * Draft cells that put a folder on a device that does not hold it yet: they need a path. Not
 * on a phone without an agent, which picks the path when it accepts the invitation.
 */
export function newShares(
  overview: Overview,
  draft: Draft,
): { folderId: string; deviceId: string }[] {
  return draftChanges(overview, draft)
    .filter((c) => c.mode && storedMode(overview, c.folderId, c.deviceId) === "off")
    .filter((c) => hasAgent(overview, c.deviceId))
    .map(({ folderId, deviceId }) => ({ folderId, deviceId }));
}

/**
 * How many draft changes touch devices that are offline now. A phone without an agent waits
 * for nothing: the hub takes the change at once and offers it when the phone comes.
 */
export function offlineChanges(overview: Overview, draft: Draft): number {
  return draftChanges(overview, draft).filter((change) => {
    const device = overview.devices.find((d) => d.id === change.deviceId);
    return device?.managed !== false && !device?.online;
  }).length;
}

/** An offline device that has not yet applied the current revision. */
export function isWaiting(device: Device, revision: number): boolean {
  // A phone without an agent applies nothing; the hub takes its revisions for it.
  return device.managed && !device.online && (device.appliedRev ?? -1) < revision;
}

/** Devices shown as columns: approved ones, in the order the Zentrale lists them. */
export function matrixDevices(overview: Overview): Device[] {
  return overview.devices.filter((d) => d.approved);
}
