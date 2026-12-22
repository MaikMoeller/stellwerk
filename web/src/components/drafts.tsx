import {
  createContext,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
  use,
  useState,
} from "react";
import type { CellMode, Draft, DraftPaths } from "../lib/matrix";

/** What was changed for a device on the folder page; the rest follows the stored state. */
export type RowEdit = { mode?: CellMode; path?: string };

export type MatrixDraft = { cells: Draft; paths: DraftPaths };
/** By device ID. */
export type FolderEdits = Readonly<Record<string, RowEdit>>;

type Drafts = {
  matrix: MatrixDraft;
  /** By folder ID. */
  folders: Readonly<Record<string, FolderEdits>>;
  /** What is under way to the server, until its answer is shown. */
  sending: { matrix?: MatrixDraft | undefined; folders: Readonly<Record<string, FolderEdits>> };
};

export const EMPTY_MATRIX: MatrixDraft = { cells: new Map(), paths: {} };

const DraftsContext = createContext<[Drafts, Dispatch<SetStateAction<Drafts>>] | undefined>(
  undefined,
);

/** Keeps unsaved changes while moving between pages, until they are saved, discarded or the page reloads. */
export function DraftsProvider({ children }: { children: ReactNode }) {
  const drafts = useState<Drafts>({
    matrix: EMPTY_MATRIX,
    folders: {},
    sending: { folders: {} },
  });
  return <DraftsContext value={drafts}>{children}</DraftsContext>;
}

export function useDrafts() {
  const drafts = use(DraftsContext);
  if (!drafts) throw new Error("useDrafts outside DraftsProvider");
  return drafts;
}
