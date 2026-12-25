import { z } from "zod";
import { modeSchema, type Overview } from "../api/types";
import { onlyEdits } from "./drafts";
import { type CellMode, type Draft, type DraftPaths, editedCells, storedMode } from "./matrix";
import { shareOf } from "./share-index";

// The unsaved changes of the matrix and the folder pages: what they hold, what is left of them
// once the server has a new state, and how they get through a reload or a new login. The tab
// keeps them (sessionStorage), so another tab or the next day starts without them.

/** What was changed for a device on the folder page; the rest follows the stored state. */
export type RowEdit = { mode?: CellMode | undefined; path?: string | undefined };
/** By device ID. */
export type FolderEdits = Readonly<Record<string, RowEdit>>;
export type MatrixDraft = { cells: Draft; paths: DraftPaths };

export type Drafts = {
  matrix: MatrixDraft;
  /** By folder ID. */
  folders: Readonly<Record<string, FolderEdits>>;
  /** What is under way to the server, until its answer is shown. */
  sending: { matrix?: MatrixDraft | undefined; folders: Readonly<Record<string, FolderEdits>> };
};

export const EMPTY_MATRIX: MatrixDraft = { cells: new Map(), paths: {} };
export const NO_DRAFTS: Drafts = { matrix: EMPTY_MATRIX, folders: {}, sending: { folders: {} } };

/** A device's row on the folder page. */
export type Row = { mode: CellMode; path: string };

export const storedRow = (overview: Overview, folderId: string, deviceId: string): Row => ({
  mode: storedMode(overview, folderId, deviceId),
  path: shareOf(overview, folderId, deviceId)?.path ?? "",
});

/** Every device's edit after `change`; devices without one left are dropped. */
export const mapEdits = (
  edits: FolderEdits,
  change: (edit: RowEdit, deviceId: string) => RowEdit,
): FolderEdits =>
  Object.fromEntries(
    Object.entries(edits)
      .map(([deviceId, edit]) => [deviceId, change(edit, deviceId)] as const)
      .filter(([, edit]) => Object.keys(edit).length > 0),
  );

/** The fields of a row that change something ([`onlyEdits`]). */
export const editedFields = (edit: RowEdit, stored: Row, sending?: RowEdit): RowEdit =>
  onlyEdits<string | undefined>(edit, (field) => stored[field as keyof Row], sending);

const fieldCount = (folders: Drafts["folders"]) =>
  Object.values(folders)
    .flatMap((edits) => Object.values(edits))
    .reduce((sum, edit) => sum + Object.keys(edit).length, 0);

/**
 * Forgets what the server has by now, as when someone else made the same change: kept, it would
 * come back unasked once they take it back. The same object if nothing is to be forgotten.
 */
export function settled(overview: Overview, drafts: Drafts): Drafts {
  const cells = editedCells(overview, drafts.matrix.cells, drafts.sending.matrix?.cells);
  const folders = Object.fromEntries(
    Object.entries(drafts.folders).map(([folderId, edits]) => [
      folderId,
      mapEdits(edits, (edit, deviceId) =>
        editedFields(
          edit,
          storedRow(overview, folderId, deviceId),
          drafts.sending.folders[folderId]?.[deviceId],
        ),
      ),
    ]),
  );
  const same =
    cells.size === drafts.matrix.cells.size && fieldCount(folders) === fieldCount(drafts.folders);
  return same ? drafts : { ...drafts, matrix: { ...drafts.matrix, cells }, folders };
}

const KEY = "stellwerk-drafts";
const cellModeSchema = z.union([modeSchema, z.literal("off")]);
const storedSchema = z.object({
  cells: z.array(z.tuple([z.string(), cellModeSchema])),
  paths: z.record(z.string(), z.string()),
  folders: z.record(
    z.string(),
    z.record(
      z.string(),
      z.object({ mode: cellModeSchema.optional(), path: z.string().optional() }),
    ),
  ),
});

/** The drafts this tab kept; none if there are none, or an older version wrote them differently. */
export function loadDrafts(storage: Storage): Drafts {
  try {
    const { cells, paths, folders } = storedSchema.parse(JSON.parse(storage.getItem(KEY) ?? ""));
    return { ...NO_DRAFTS, matrix: { cells: new Map(cells), paths }, folders };
  } catch {
    return NO_DRAFTS;
  }
}

export function saveDrafts(storage: Storage, { matrix, folders }: Drafts): void {
  const text = JSON.stringify({ cells: [...matrix.cells], paths: matrix.paths, folders });
  try {
    storage.setItem(KEY, text);
  } catch {}
}

/** On logging out: the next person at this tab starts without them. */
export function forgetDrafts(storage: Storage): void {
  try {
    storage.removeItem(KEY);
  } catch {}
}
