import type { FileVersions, VersionRef } from "../api/types";

/** Ein Verzeichnis im Baum der Versionen; `path` ohne `/` am Ende, die Wurzel ist "". */
export type VersionDir = {
  name: string;
  path: string;
  dirs: VersionDir[];
  files: FileVersions[];
};

type Entry = { rest: string[]; file: FileVersions };

const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
const byName = (a: string, b: string) => a.localeCompare(b);

/** Ein Verzeichnis ohne eigene Dateien mit genau einem Unterverzeichnis wird eine Zeile: `haul/src`. */
function merged(dir: VersionDir): VersionDir {
  const [only] = dir.dirs;
  if (dir.path === "" || dir.files.length > 0 || dir.dirs.length !== 1 || !only) return dir;
  return merged({ ...only, name: `${dir.name}/${only.name}` });
}

function grouped(entries: Entry[]): Map<string, Entry[]> {
  return entries.reduce((groups, { rest, file }) => {
    const [head = "", ...tail] = rest;
    groups.set(head, [...(groups.get(head) ?? []), { rest: tail, file }]);
    return groups;
  }, new Map<string, Entry[]>());
}

function build(name: string, path: string, entries: Entry[]): VersionDir {
  const files = entries
    .filter((e) => e.rest.length === 1)
    .map((e) => e.file)
    .sort((a, b) => byName(a.path, b.path));
  const dirs = [...grouped(entries.filter((e) => e.rest.length > 1))]
    .sort(([a], [b]) => byName(a, b))
    .map(([dirName, inside]) => merged(build(dirName, join(path, dirName), inside)));
  return { name, path, dirs, files };
}

/** Die Dateien mit Versionen als Baum, Verzeichnisse vor Dateien, beide nach Namen. */
export function versionTree(files: readonly FileVersions[]): VersionDir {
  return build(
    "",
    "",
    files.map((file) => ({ rest: file.path.split("/"), file })),
  );
}

/** Jede Datei im Verzeichnis und darunter. */
export function filesIn(dir: VersionDir): FileVersions[] {
  return [...dir.files, ...dir.dirs.flatMap(filesIn)];
}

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
