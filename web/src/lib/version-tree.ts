import type { FileVersions, VersionRef } from "../api/types";
import { type PathDir, pathTree } from "./path-tree";

/** Ein Verzeichnis im Baum der Versionen. */
export type VersionDir = PathDir<FileVersions>;

/** Die Dateien mit Versionen als Baum. */
export const versionTree = (files: readonly FileVersions[]): VersionDir => pathTree(files);

/** Die Dateien, deren Pfad `search` enthält; mit `onlyDeleted` nur gelöschte. */
export function filterVersions(
  files: readonly FileVersions[],
  search: string,
  onlyDeleted: boolean,
): FileVersions[] {
  const needle = search.trim().toLowerCase();
  return files.filter((f) => (!onlyDeleted || f.deleted) && f.path.toLowerCase().includes(needle));
}

/** Die älteste Version im Ordner, als ISO-Zeit; `null` ohne Versionen. */
export function oldestVersion(files: readonly FileVersions[]): string | null {
  const times = files.flatMap((f) => f.versions.map((v) => v.versionTime));
  return times.reduce<string | null>(
    (oldest, time) => (oldest === null || Date.parse(time) < Date.parse(oldest) ? time : oldest),
    null,
  );
}

/** Die neueste Version einer Datei: bei einer gelöschten ihr letzter Stand. */
export function newest(file: FileVersions): VersionRef | null {
  const [first] = file.versions;
  return first ? { path: file.path, versionTime: first.versionTime } : null;
}
