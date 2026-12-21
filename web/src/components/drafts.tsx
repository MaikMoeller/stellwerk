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

type Drafts = {
  matrix: { cells: Draft; paths: DraftPaths };
  /** By folder ID, then by device ID. */
  folders: Readonly<Record<string, Readonly<Record<string, RowEdit>>>>;
};

export const EMPTY_MATRIX: Drafts["matrix"] = { cells: new Map(), paths: {} };

const DraftsContext = createContext<[Drafts, Dispatch<SetStateAction<Drafts>>] | undefined>(
  undefined,
);

/** Keeps unsaved changes while moving between pages, until they are saved, discarded or the page reloads. */
export function DraftsProvider({ children }: { children: ReactNode }) {
  const drafts = useState<Drafts>({ matrix: EMPTY_MATRIX, folders: {} });
  return <DraftsContext value={drafts}>{children}</DraftsContext>;
}

export function useDrafts() {
  const drafts = use(DraftsContext);
  if (!drafts) throw new Error("useDrafts outside DraftsProvider");
  return drafts;
}
