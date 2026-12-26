import type { Folder, Live, Overview } from "../api/types";
import { folderBadge } from "./live";
import { sharesOfFolder } from "./share-index";

// Which folders a long list shows, and in which order. Pure functions.

/** From this many folders on, a list can be searched; below, the search would only be in the way. */
export const SEARCH_FROM = 8;

export type FolderFilter = {
  search: string;
  /** Only folders not known to be in sync; those on the server alone have nothing to sync. */
  unsettled: boolean;
};

export const NO_FILTER: FolderFilter = { search: "", unsettled: false };

const byLabel = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

/** By name as people count: „Baustelle 2“ before „Baustelle 10“. */
export const sortFolders = (folders: readonly Folder[]): Folder[] =>
  [...folders].sort((a, b) => byLabel.compare(a.label, b.label));

export function filterFolders(
  overview: Overview,
  live: Live | undefined,
  { search, unsettled }: FolderFilter,
): Folder[] {
  const open = (folder: Folder) => {
    const { tone } = folderBadge(overview, live, folder.id);
    return tone === "neutral" ? sharesOfFolder(overview, folder.id).length > 0 : tone !== "ok";
  };
  const needle = search.trim().toLowerCase();
  return overview.folders.filter(
    (folder) => folder.label.toLowerCase().includes(needle) && (!unsettled || open(folder)),
  );
}

/** As long as the server lets a folder's name be (`MAX_LABEL_CHARS` in store/folders.rs). */
export const MAX_LABEL = 100;

/** Whether two names are the same to the server, which lets no two folders share one. */
export const sameLabel = (a: string, b: string): boolean =>
  a.trim().toLowerCase() === b.trim().toLowerCase();

/** The name, or if a folder has it, the name with the first free number behind it. */
export function freeLabel(folders: readonly Folder[], wanted: string): string {
  const label = wanted.trim();
  const taken = (name: string) => folders.some((f) => sameLabel(f.label, name));
  // One more than there are folders, so one is free.
  return (
    [...folders, undefined]
      .map((_, i) => (i === 0 ? "" : ` ${i + 1}`))
      .map((number) => label.slice(0, MAX_LABEL - number.length) + number)
      .find((name) => !taken(name)) ?? label
  );
}
