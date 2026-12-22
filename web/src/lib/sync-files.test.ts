import { describe, expect, it } from "vitest";
import type { Conflict, Reason, Why, WhyItem } from "../api/types";
import { demoWhy } from "../demo/why";
import { filesIn, pathTree } from "./path-tree";
import {
  dirSign,
  openAtFirst,
  pressingFirst,
  type SyncFile,
  searchFiles,
  signCounts,
  startsOpen,
  syncFiles,
} from "./sync-files";

const now = 1_800_000_000;
const version = { size: 10, modified: now, deleted: false, changedBy: null };

const item = (path: string, reason: Reason, patch: Partial<WhyItem> = {}): WhyItem => ({
  path,
  reason,
  category: "normal",
  device: null,
  server: version,
  newer: null,
  ...patch,
});
const copy = (path: string) => ({
  path,
  original: "notes.md",
  size: 7,
  modified: now,
  changedBy: null,
});
const answer = (patch: Partial<Why>): Why => ({
  source: "device",
  mode: "receiveOnly",
  items: [],
  conflicts: [],
  truncated: false,
  canRevert: true,
  ...patch,
});
const signs = (files: SyncFile[]) => files.map((f) => [f.path, f.server, f.device]);

/** The demo's large case: 2 000 files of an update, the deck's own save, a copy, a file only there. */
const paw = (limit: number) =>
  demoWhy({
    folderId: "paw",
    deviceId: "steamdeck",
    mode: "receiveOnly",
    online: true,
    missing: 2_001,
    reverted: false,
    now,
    limit,
  });

describe("syncFiles", () => {
  it("gives every reason its sign on the side it belongs to", () => {
    const reasons: Reason[] = [
      "transferring",
      "waiting",
      "deletePending",
      "updating",
      "keptLocal",
      "localDeleted",
      "localOnly",
      "ignored",
      "failed",
    ];
    const files = syncFiles(answer({ items: reasons.map((r) => item(r, r)) }), []);
    expect(signs(files)).toEqual([
      ["transferring", undefined, "coming"],
      ["waiting", undefined, "coming"],
      ["deletePending", undefined, "coming"],
      ["updating", undefined, "coming"],
      ["keptLocal", undefined, "different"],
      ["localDeleted", undefined, "gone"],
      ["localOnly", "gone", undefined],
      ["ignored", undefined, "gone"],
      ["failed", undefined, "failed"],
    ]);
  });

  it("lists a conflict copy once, on the server only when it is there too", () => {
    const why = answer({
      items: [item("a.sync-conflict.md", "localOnly")],
      conflicts: [copy("a.sync-conflict.md"), copy("b.sync-conflict.md")],
    });
    const onServer = [{ path: "b.sync-conflict.md" } as Conflict];
    expect(signs(syncFiles(why, onServer))).toEqual([
      ["a.sync-conflict.md", undefined, "conflict"],
      ["b.sync-conflict.md", "conflict", "conflict"],
    ]);
  });

  it("takes the size of the version that exists", () => {
    const gone = { ...version, size: 0, deleted: true };
    const files = syncFiles(
      answer({
        items: [
          item("a", "localDeleted", { device: gone }),
          item("b", "deletePending", { server: gone, device: { ...version, size: 5 } }),
          item("c", "localOnly", { server: null, device: { ...version, size: 6 } }),
        ],
      }),
      [],
    );
    expect(files.map((f) => f.size)).toEqual([10, 5, 6]);
  });
});

describe("signCounts", () => {
  it("counts only what occurs, what is still to come last", () => {
    const why = paw(5_000);
    expect(signCounts(syncFiles(why, []), why, 2_001)).toEqual([
      { sign: "different", count: 1 },
      { sign: "gone", count: 1 },
      { sign: "conflict", count: 1 },
      { sign: "coming", count: 2_000 },
    ]);
  });

  it("takes the server's count for what is still to come when the list was cut", () => {
    const why = paw(100);
    expect(why.truncated).toBe(true);
    const counts = signCounts(syncFiles(why, []), why, 2_001);
    // 2 001 missing by the server's count, one of them the deck's own save.
    expect(counts.at(-1)).toEqual({ sign: "coming", count: 2_000 });
  });

  it("does not count failed and excluded files as still to come", () => {
    const why = answer({
      items: [item("a", "failed"), item("b", "ignored"), item("c", "waiting")],
      truncated: true,
    });
    expect(signCounts(syncFiles(why, []), why, 50).at(-1)).toEqual({ sign: "coming", count: 48 });
  });
});

describe("the tree", () => {
  const files = syncFiles(paw(5_000), []);
  const tree = pathTree(files);
  const dir = (name: string) => {
    const find = (dirs: typeof tree.dirs): typeof tree | undefined =>
      dirs.find((d) => d.name === name) ??
      dirs.map((d) => find(d.dirs)).find((d) => d !== undefined);
    const found = find(tree.dirs);
    if (!found) throw new Error(name);
    return found;
  };

  it("sums a directory up as its worst sign and how many files have it", () => {
    const prefix = filesIn(dir("prefix"));
    expect(prefix).toHaveLength(1_903);
    expect(dirSign(prefix, "device")).toEqual({ sign: "different", count: 1 });
    expect(dirSign(prefix, "server")).toEqual({ sign: "gone", count: 1 });
    expect(dirSign(filesIn(dir("system32")), "device")).toEqual({ sign: "coming", count: 577 });
    expect(dirSign(filesIn(dir("system32")), "server")).toBeUndefined();
  });

  it("starts open where someone has to look, and folded where files only come", () => {
    expect(startsOpen(dir("prefix"))).toBe(true);
    expect(startsOpen(dir("users/steamuser/AppData/Local/PPA/Saved/SaveGames"))).toBe(true);
    expect(startsOpen(dir("windows"))).toBe(false);
    expect(startsOpen(dir("game"))).toBe(false);
  });

  it("puts files to look at before the mass that only comes", () => {
    const mixed = syncFiles(
      answer({ items: [item("a", "waiting"), item("b", "waiting"), item("z", "failed")] }),
      [],
    );
    expect(pressingFirst({ dirs: [], files: mixed }).files.map((f) => f.path)).toEqual([
      "z",
      "a",
      "b",
    ]);
  });

  it("is searched by every word in the path, without case", () => {
    expect(searchFiles(files, " SYSWOW64 file0001 ").map((f) => f.path)).toEqual([
      "prefix/drive_c/windows/syswow64/file0001.dll",
    ]);
    expect(searchFiles(files, "nothing here")).toEqual([]);
    expect(searchFiles(files, "")).toHaveLength(files.length);
  });
});

describe("openAtFirst", () => {
  const many = (count: number, reason: Reason) =>
    pathTree(
      syncFiles(
        answer({ items: Array.from({ length: count }, (_, i) => item(`a/f${i}.txt`, reason)) }),
        [],
      ),
    );
  const isOpen = (tree: ReturnType<typeof many>, search: string) =>
    tree.dirs.map(openAtFirst(tree, search));

  it("opens what needs a look, unless that is very much", () => {
    expect(isOpen(many(200, "localOnly"), "")).toEqual([true]);
    expect(isOpen(many(201, "localOnly"), "")).toEqual([false]);
    expect(isOpen(many(1, "waiting"), "")).toEqual([false]);
  });

  it("opens every hit of a search, unless they are very many", () => {
    expect(isOpen(many(200, "waiting"), "txt")).toEqual([true]);
    expect(isOpen(many(201, "waiting"), "txt")).toEqual([false]);
  });
});
