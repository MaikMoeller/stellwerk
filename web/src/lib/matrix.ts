import type { Device, Mode, Overview, ShareChange } from "../api/types";
import { m } from "../paraglide/messages.js";
import { onlyEdits } from "./drafts";
import { cellKey, deviceById, folderById, shareOf } from "./share-index";

export { cellKey } from "./share-index";

// The folder × device matrix as data: what is stored, what the draft changes, what "Apply"
// sends. Pure functions, tested without React.

export type CellMode = Mode | "off";

/** The modes in the order a menu lists them. */
export const MODES: readonly CellMode[] = ["sendReceive", "sendOnly", "receiveOnly", "off"];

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

/** The folder and device of a [`cellKey`]. */
function cellIds(key: string): [folderId: string, deviceId: string] {
  const [folderId = "", deviceId = ""] = key.split("\u0000");
  return [folderId, deviceId];
}

export function storedMode(overview: Overview, folderId: string, deviceId: string): CellMode {
  return shareOf(overview, folderId, deviceId)?.mode ?? "off";
}

export function cellMode(
  overview: Overview,
  draft: Draft,
  folderId: string,
  deviceId: string,
): CellMode {
  return draft.get(cellKey(folderId, deviceId)) ?? storedMode(overview, folderId, deviceId);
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
    const known = folderById(overview, folderId) && deviceById(overview.devices, deviceId);
    if (!known || mode === storedMode(overview, folderId, deviceId)) return [];
    if (mode === "off") return [{ folderId, deviceId, mode: null }];
    const path = storedMode(overview, folderId, deviceId) === "off" ? paths[key]?.trim() : "";
    return [path ? { folderId, deviceId, mode, path } : { folderId, deviceId, mode }];
  });
}

/** Whether the agent runs on the device; a phone without it takes folders in its app. */
const hasAgent = (overview: Overview, deviceId: string) =>
  deviceById(overview.devices, deviceId)?.managed ?? true;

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

/** [`waitingFor`] with a draft. */
export const offlineChanges = (overview: Overview, draft: Draft): number =>
  waitingFor(overview, draftChanges(overview, draft));

/**
 * How many changes touch devices that are offline now. A phone without an agent waits for
 * nothing: the hub takes the change at once and offers it when the phone comes.
 */
export function waitingFor(overview: Overview, changes: readonly ShareChange[]): number {
  return changes.filter((change) => {
    const device = deviceById(overview.devices, change.deviceId);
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

const UNTOUCHED: Draft = new Map();

/** The draft of one folder; always the same empty one if it has none, so its row stays as it is. */
export function draftOf(draft: Draft, folderId: string): Draft {
  const own = [...draft].filter(([key]) => key.startsWith(cellKey(folderId, "")));
  return own.length > 0 ? new Map(own) : UNTOUCHED;
}
