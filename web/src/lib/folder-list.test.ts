import { describe, expect, it } from "vitest";
import type { Folder } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { filterFolders, freeLabel, NO_FILTER, sameLabel, sortFolders } from "./folder-list";

const labels = (folders: readonly Folder[]) => folders.map((f) => f.label);
const named = (...names: string[]) => names.map((label) => ({ id: label, label }) as Folder);

const overview = () => ({
  ...demoState(1_000_000),
  version: "0.1.8",
  hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
});

describe("sortFolders", () => {
  it("counts like people and ignores case", () => {
    expect(labels(sortFolders(named("Baustelle 10", "baustelle 2", "Archiv")))).toEqual([
      "Archiv",
      "baustelle 2",
      "Baustelle 10",
    ]);
  });
});

describe("filterFolders", () => {
  it("shows everything without a filter", () => {
    expect(filterFolders(overview(), demoLive(1_000_000), NO_FILTER)).toHaveLength(5);
  });

  it("finds a part of the name in any case", () => {
    const found = filterFolders(overview(), undefined, { search: " pHoT ", unsettled: false });
    expect(labels(found)).toEqual(["Photos"]);
  });

  it("leaves out what is in sync", () => {
    const found = filterFolders(overview(), demoLive(1_000_000), { search: "", unsettled: true });
    expect(labels(found)).not.toContain("Music");
    expect(labels(found)).toContain("Photos");
  });
});

it("takes names for the same without case and spaces around", () => {
  expect(sameLabel(" übungen", "Übungen")).toBe(true);
  expect(sameLabel("Musik", "Music")).toBe(false);
});

it("numbers a name that is taken", () => {
  expect(freeLabel(named("Musik"), "Kamera Pixel")).toBe("Kamera Pixel");
  expect(freeLabel(named("kamera pixel", "Kamera Pixel 2"), "Kamera Pixel")).toBe("Kamera Pixel 3");
  expect(freeLabel(named("a".repeat(100)), "a".repeat(120))).toBe(`${"a".repeat(98)} 2`);
});
