import type { Device, Folder, Live, Overview } from "../api/types";
import { m } from "../paraglide/messages.js";
import { type Badge, folderBadge, folderSubline } from "./live";
import { type CellMode, cellMode, type Draft, isWaiting, storedMode } from "./matrix";
import { invitation } from "./phones";
import { keepsOwn, standing, syncProgress } from "./progress";
import { hasReason } from "./why";

// What one folder on one device shows, in the matrix on a wide screen and in its cards on a
// phone: the mode, whether the draft changed it, and the small label (progress, own version,
// waiting, invitation). Pure, tested without React.

export type CellState = {
  mode: CellMode;
  /** Changed in the draft, not applied yet. */
  changed: boolean;
  /** Offline and behind the current revision. */
  waiting: boolean;
  /** Below 100 % while online and settled: the floored percentage. */
  progress: number | undefined;
  /** Changes of its own the others lack: leads to the files like the progress. */
  own: boolean;
  /** The device keeps them (receive only): shown as a warning. */
  keeps: boolean;
  /** A phone has not accepted the folder in its app yet. */
  invited: boolean;
  /** The device is online and has not taken the folder yet. */
  setup: boolean;
  /** The label's text, if any. */
  badge: string | undefined;
};

export function cellState(
  overview: Overview,
  live: Live | undefined,
  draft: Draft,
  folder: Folder,
  device: Device,
): CellState {
  const mode = cellMode(overview, draft, folder.id, device.id);
  // The draft may hold what was saved elsewhere meanwhile: no change any more, as in `draftChanges`.
  const changed = mode !== storedMode(overview, folder.id, device.id);
  const waiting = !changed && mode !== "off" && isWaiting(device, overview.revision);
  const done = syncProgress(live, folder.id, device.id);
  const percent = done?.percent ?? 100;
  const settled = !changed && !waiting && mode !== "off" && device.online;
  const progress = settled && percent < 100 ? Math.floor(percent) : undefined;
  const keeps = keepsOwn(live, folder.id, device.id);
  // Changes of its own stay until someone decides, so they show while the device is offline
  // too, as it last reported them.
  const own =
    progress === undefined &&
    !changed &&
    !waiting &&
    mode !== "off" &&
    (keeps || (settled && hasReason(100, done?.localChanges ?? 0)));
  // Only a phone takes a folder as an invitation in its app; an agent takes it by itself.
  const invited =
    !device.managed &&
    !changed &&
    mode !== "off" &&
    invitation(live, folder.id, device.id) === "offered";
  const state = settled ? standing(live, folder.id, device, overview.revision) : "known";
  const setup = state === "setup" && !invited;
  // While the state is still loading the folder's own badge says so, once instead of in every cell.
  const unknown = state === "unknown" && live !== undefined;
  const badge = () => {
    if (progress !== undefined) return m.matrix_progress({ percent: progress });
    if (own) return m.matrix_local_changes();
    if (waiting) return m.matrix_waiting();
    if (invited) return m.matrix_invited();
    if (setup) return m.matrix_setup();
    return unknown ? m.matrix_unknown() : undefined;
  };
  return { mode, changed, waiting, progress, own, keeps, invited, setup, badge: badge() };
}

/** Whether the label leads to the files: progress below 100 % or changes of its own. */
export const explainable = (state: CellState) => state.progress !== undefined || state.own;

/** A cell with what it needs to know about its device. */
export type Cell = CellState & { deviceId: string; device: string; managed: boolean };

/** What one row of the matrix shows. */
export type MatrixRow = {
  id: string;
  label: string;
  badge: Badge;
  subline: string;
  cells: readonly Cell[];
};

export function matrixRow(
  overview: Overview,
  live: Live | undefined,
  draft: Draft,
  folder: Folder,
  devices: readonly Device[],
): MatrixRow {
  return {
    id: folder.id,
    label: folder.label,
    badge: folderBadge(overview, live, folder.id),
    subline: folderSubline(overview, live, folder.id),
    cells: devices.map((device) => ({
      ...cellState(overview, live, draft, folder, device),
      deviceId: device.id,
      device: device.name,
      managed: device.managed,
    })),
  };
}
