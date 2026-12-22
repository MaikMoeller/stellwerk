import type { Conflict, Why, WhyItem } from "../api/types";
import { filesIn, type PathDir } from "./path-tree";

// Die Dateien, die in einem Ordner auf einem Gerät nicht synchron sind, mit einem Zeichen je Seite
// (Server, Gerät), und ihre Zähler. Reine Funktionen über die Antwort von
// `GET /api/folders/{id}/devices/{device}/why`.

/** Was an einer Datei nicht stimmt; das Schlimmste zuerst. */
export const SIGNS = ["failed", "gone", "different", "conflict", "coming"] as const;
export type Sign = (typeof SIGNS)[number];
export type Side = "server" | "device";

export type ConflictCopy = Why["conflicts"][number];

/** Eine Datei im Baum; ohne Zeichen ist auf der Seite nichts zu melden. */
export type SyncFile = { path: string; size: number; server?: Sign; device?: Sign } & (
  | { item: WhyItem; copy?: undefined }
  | { copy: ConflictCopy; item?: undefined }
);

/** Die Seite und das Zeichen zu einem Grund. */
function signsOf(item: WhyItem): { server?: Sign; device?: Sign } {
  switch (item.reason) {
    case "failed":
      return { device: "failed" };
    case "keptLocal":
      return { device: "different" };
    case "localDeleted":
    case "ignored":
      return { device: "gone" };
    case "localOnly":
      return { server: "gone" };
    case "transferring":
    case "waiting":
    case "deletePending":
    case "updating":
      return { device: "coming" };
  }
}

/**
 * Jede betroffene Datei einmal. Eine Konfliktkopie auf einem Gerät, das nur empfängt, nennt die
 * Antwort auch als Datei, die es nur dort gibt; sie zählt als Konfliktkopie. Auf dem Server liegt
 * sie, wenn er sie selbst als Konflikt führt.
 */
export function syncFiles(why: Why, onServer: readonly Conflict[]): SyncFile[] {
  const copies = new Set(why.conflicts.map((c) => c.path));
  const shared = new Set(onServer.map((c) => c.path));
  return [
    ...why.conflicts.map((copy) => ({
      path: copy.path,
      size: copy.size,
      device: "conflict" as const,
      ...(shared.has(copy.path) ? { server: "conflict" as const } : {}),
      copy,
    })),
    ...why.items
      .filter((item) => !copies.has(item.path))
      .map((item) => ({ path: item.path, size: sizeOf(item), ...signsOf(item), item })),
  ];
}

/** Die Größe der Datei, die es gibt; eine Löschung hat keine. */
function sizeOf(item: WhyItem): number {
  const there = [item.server, item.device].find((v) => v !== null && !v.deleted);
  return there?.size ?? 0;
}

/** Das schlimmere der beiden Zeichen einer Datei. */
const signOf = (file: SyncFile) => SIGNS.find((s) => file.device === s || file.server === s);

/** Ob jemand hinsehen muss; was nur noch kommt, erledigt sich von selbst. */
export const pressing = (file: SyncFile) => signOf(file) !== "coming";

/** Die Reihenfolge in der Zusammenfassung: Was nur noch kommt, steht am Ende. */
const SUMMARY: Sign[] = ["different", "gone", "failed", "conflict", "coming"];

export type SignCount = { sign: Sign; count: number };

/**
 * Wie viele Dateien je Zeichen, nur die vorkommenden. Ist die Liste abgeschnitten, nennt sie nur
 * einen Teil von dem, was noch kommt; der Server zählt alles, samt den Dateien, die das Gerät
 * anders hat, gelöscht hat oder nicht holen kann.
 */
export function signCounts(
  files: readonly SyncFile[],
  why: Pick<Why, "truncated">,
  missing: number,
): SignCount[] {
  const count = (sign: Sign) => files.filter((f) => signOf(f) === sign).length;
  const others = files.filter((f) => f.item && pressing(f) && f.device !== undefined).length;
  const coming = why.truncated ? Math.max(count("coming"), missing - others) : count("coming");
  return SUMMARY.map((sign) => ({ sign, count: sign === "coming" ? coming : count(sign) })).filter(
    (c) => c.count > 0,
  );
}

/** Die Zelle eines Verzeichnisses: das schlimmste Zeichen darin und wie viele Dateien es haben. */
export function dirSign(files: readonly SyncFile[], side: Side): SignCount | undefined {
  const sign = SIGNS.find((s) => files.some((f) => f[side] === s));
  return sign && { sign, count: files.filter((f) => f[side] === sign).length };
}

/** Ob ein Verzeichnis anfangs offen ist: Darin steckt mehr als das, was nur noch kommt. */
export const startsOpen = (dir: PathDir<SyncFile>) => filesIn(dir).some(pressing);

/** Der Inhalt eines Verzeichnisses; was ein Hinsehen braucht, vor dem, was nur noch kommt. */
export function pressingFirst({ dirs, files }: Pick<PathDir<SyncFile>, "dirs" | "files">) {
  const [open, calm] = [dirs.filter(startsOpen), dirs.filter((dir) => !startsOpen(dir))];
  return {
    dirs: [...open, ...calm],
    files: [...files.filter(pressing), ...files.filter((f) => !pressing(f))],
  };
}

/** Bis zu so vielen Dateien klappen Verzeichnisse von selbst auf; mehr liest niemand am Stück. */
const OPEN_UP_TO = 200;

/** Welche Verzeichnisse von `tree` anfangs offen sind: in einer Suche alle, sonst [`startsOpen`]. */
export function openAtFirst(tree: PathDir<SyncFile>, search: string) {
  const files = filesIn(tree);
  const shown = search === "" ? files.filter(pressing) : files;
  if (shown.length > OPEN_UP_TO) return () => false;
  return search === "" ? startsOpen : () => true;
}

/** Die Dateien, deren Pfad jedes Wort der Suche enthält. */
export function searchFiles(files: readonly SyncFile[], search: string): SyncFile[] {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  return files.filter((f) => words.every((word) => f.path.toLowerCase().includes(word)));
}
