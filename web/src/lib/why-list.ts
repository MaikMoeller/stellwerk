import type { Why, WhyItem } from "../api/types";
import { dirName } from "./why";

// The files behind "why not 100 %?" when there are many: totals by reason for the top (the rare
// and important ones first, the mass of transfers last), a filter, and groups by directory.
// Pure functions.

/** A reason as the overview counts it: transfers running and waiting are one. */
export type Kind =
  | "failed"
  | "ignored"
  | "keptLocal"
  | "localDeleted"
  | "conflicts"
  | "moving"
  | "deletePending"
  | "updating"
  | "localOnly";

/** The order of the totals: what needs a look first, what runs by itself after. */
const ORDER: Kind[] = [
  "failed",
  "keptLocal",
  "localDeleted",
  "conflicts",
  "ignored",
  "moving",
  "deletePending",
  "updating",
  "localOnly",
];

export const kindOf = (item: WhyItem): Kind =>
  item.reason === "transferring" || item.reason === "waiting" ? "moving" : item.reason;

/** The bytes a file stands for: what is coming, or what the device holds. */
const bytesOf = (item: WhyItem) =>
  kindOf(item) === "moving" || item.reason === "deletePending"
    ? (item.server?.size ?? 0)
    : (item.device?.size ?? item.server?.size ?? 0);

export type Total = { kind: Kind; count: number; bytes: number };

/** What the server counts as missing on the device, for a list that was cut. */
export type Missing = { items: number; bytes: number };

/**
 * Files and bytes per reason. A cut list names only some of the transfers; the server's count
 * has them all, minus the device's own changes it counts as missing too.
 */
export function totals(why: Why, missing: Missing): Total[] {
  const listed = (kind: Kind) => why.items.filter((i) => kindOf(i) === kind);
  const sum = (items: WhyItem[]) => items.reduce((total, i) => total + bytesOf(i), 0);
  const counted = [...listed("keptLocal"), ...listed("localDeleted")];
  const moving = listed("moving");
  const cut = why.truncated
    ? {
        count: Math.max(moving.length, missing.items - counted.length),
        bytes: Math.max(
          sum(moving),
          missing.bytes - counted.reduce((t, i) => t + (i.server?.size ?? 0), 0),
        ),
      }
    : { count: moving.length, bytes: sum(moving) };
  return ORDER.map((kind) => {
    if (kind === "moving") return { kind, ...cut };
    if (kind === "conflicts") {
      const bytes = why.conflicts.reduce((t, c) => t + c.size, 0);
      return { kind, count: why.conflicts.length, bytes };
    }
    const items = listed(kind);
    return { kind, count: items.length, bytes: sum(items) };
  }).filter((total) => total.count > 0);
}

/** The files that match the chosen reason and the search, in any part of their path. */
export function filterItems(items: readonly WhyItem[], kind: Kind | undefined, search: string) {
  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  return items.filter(
    (item) =>
      (kind === undefined || kindOf(item) === kind) &&
      words.every((word) => item.path.toLowerCase().includes(word)),
  );
}

export type Group = {
  /** The directory with a trailing `/`, empty at the top of the folder. */
  dir: string;
  items: WhyItem[];
  /** Whether it holds something that needs a look; such groups start open. */
  pressing: boolean;
};

const CATEGORY_RANK = { problem: 0, stuck: 1, normal: 2, info: 3 } as const;
const rank = (items: WhyItem[]) =>
  items.reduce((best, i) => Math.min(best, CATEGORY_RANK[i.category]), 3);

/** Files by directory: the groups with something pressing first, then the larger ones. */
export function groupByDir(items: readonly WhyItem[]): Group[] {
  const byDir = new Map<string, WhyItem[]>();
  for (const item of items) {
    const dir = dirName(item.path);
    const group = byDir.get(dir);
    if (group) group.push(item);
    else byDir.set(dir, [item]);
  }
  return [...byDir.entries()]
    .map(([dir, grouped]) => ({ dir, items: grouped, pressing: rank(grouped) <= 1 }))
    .sort(
      (a, b) =>
        rank(a.items) - rank(b.items) ||
        b.items.length - a.items.length ||
        a.dir.localeCompare(b.dir),
    );
}
