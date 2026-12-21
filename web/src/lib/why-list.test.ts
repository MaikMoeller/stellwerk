import { describe, expect, it } from "vitest";
import type { Why, WhyItem } from "../api/types";
import { demoWhy, UPDATE_BYTES, UPDATE_FILES } from "../demo/why";
import { filterItems, groupByDir, totals } from "./why-list";

const now = 1_800_000_000;

/** The demo's large case: 2 000 files of a game update, the deck's own save, a conflict copy. */
const paw = (limit: number): Why =>
  demoWhy({
    folderId: "paw",
    deviceId: "steamdeck",
    mode: "receiveOnly",
    online: true,
    missing: UPDATE_FILES + 1,
    reverted: false,
    now,
    limit,
  });

const missing = { items: UPDATE_FILES + 1, bytes: UPDATE_BYTES + 145_101 };

describe("many files behind the answer", () => {
  it("counts by reason, the rare and pressing ones before the mass", () => {
    expect(totals(paw(5_000), missing)).toEqual([
      { kind: "keptLocal", count: 1, bytes: 145_092 },
      { kind: "conflicts", count: 1, bytes: 2_048 },
      { kind: "moving", count: 2_000, bytes: 2_300_000_000 },
      { kind: "localOnly", count: 1, bytes: 312_480 },
    ]);
  });

  it("takes the server's count for transfers when the list was cut", () => {
    const cut = paw(100);
    expect(cut.truncated).toBe(true);
    expect(cut.items).toHaveLength(100);
    const moving = totals(cut, missing).find((t) => t.kind === "moving");
    // 2 001 counted by the server, one of them the deck's own save.
    expect(moving).toEqual({ kind: "moving", count: 2_000, bytes: 2_300_000_000 });
  });

  it("groups by directory, the one with the save first and open", () => {
    const groups = groupByDir(paw(5_000).items);
    expect(groups.map((g) => [g.dir, g.items.length, g.pressing]).slice(0, 4)).toEqual([
      ["prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/", 1, true],
      ["prefix/drive_c/Program Files (x86)/Steam/", 900, false],
      ["prefix/drive_c/windows/system32/", 577, false],
      ["prefix/drive_c/windows/syswow64/", 423, false],
    ]);
    expect(groups.at(-1)?.dir).toBe("prefix/");
  });

  it("filters by reason and by words in the path", () => {
    const items = paw(5_000).items;
    expect(filterItems(items, "keptLocal", "").map((i) => i.path)).toEqual([
      "prefix/drive_c/users/steamuser/AppData/Local/PPA/Saved/SaveGames/GameProgression.sav",
    ]);
    expect(filterItems(items, undefined, "SYSWOW64 file0001")).toHaveLength(1);
    expect(filterItems(items, "moving", "savegames")).toEqual([]);
  });

  it("puts a group with a failure before a larger one", () => {
    const item = (path: string, category: WhyItem["category"]): WhyItem => ({
      path,
      reason: category === "problem" ? "failed" : "waiting",
      category,
      device: null,
      server: null,
      newer: null,
    });
    const groups = groupByDir([
      item("a/1", "normal"),
      item("a/2", "normal"),
      item("b/1", "problem"),
    ]);
    expect(groups.map((g) => g.dir)).toEqual(["b/", "a/"]);
  });
});
