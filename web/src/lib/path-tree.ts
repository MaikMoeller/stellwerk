/** Ein Verzeichnis im Baum aus Pfaden; `path` ohne `/` am Ende, die Wurzel ist "". */
export type PathDir<T> = {
  name: string;
  path: string;
  dirs: PathDir<T>[];
  files: T[];
};

type HasPath = { path: string };
type Entry<T> = { rest: string[]; file: T };

const join = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);
const byName = (a: string, b: string) => a.localeCompare(b);

/** Ein Verzeichnis ohne eigene Dateien mit genau einem Unterverzeichnis wird eine Zeile: `haul/src`. */
function merged<T>(dir: PathDir<T>): PathDir<T> {
  const [only] = dir.dirs;
  if (dir.path === "" || dir.files.length > 0 || dir.dirs.length !== 1 || !only) return dir;
  return merged({ ...only, name: `${dir.name}/${only.name}` });
}

function grouped<T>(entries: Entry<T>[]): Map<string, Entry<T>[]> {
  const groups = new Map<string, Entry<T>[]>();
  for (const { rest, file } of entries) {
    const [head = "", ...tail] = rest;
    const group = groups.get(head);
    if (group) group.push({ rest: tail, file });
    else groups.set(head, [{ rest: tail, file }]);
  }
  return groups;
}

function build<T extends HasPath>(name: string, path: string, entries: Entry<T>[]): PathDir<T> {
  const files = entries
    .filter((e) => e.rest.length === 1)
    .map((e) => e.file)
    .sort((a, b) => byName(a.path, b.path));
  const dirs = [...grouped(entries.filter((e) => e.rest.length > 1))]
    .sort(([a], [b]) => byName(a, b))
    .map(([dirName, inside]) => merged(build(dirName, join(path, dirName), inside)));
  return { name, path, dirs, files };
}

/** Dateien als Baum, Verzeichnisse vor Dateien, beide nach Namen. */
export function pathTree<T extends HasPath>(files: readonly T[]): PathDir<T> {
  return build(
    "",
    "",
    files.map((file) => ({ rest: file.path.split("/"), file })),
  );
}

/** Jede Datei im Verzeichnis und darunter. */
export function filesIn<T>(dir: PathDir<T>): T[] {
  return [...dir.files, ...dir.dirs.flatMap(filesIn)];
}
