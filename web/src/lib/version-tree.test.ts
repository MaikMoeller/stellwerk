import { describe, expect, it } from "vitest";
import type { FileVersions } from "../api/types";
import { filesIn } from "./path-tree";
import { filterVersions, newest, oldestVersion, versionTree } from "./version-tree";

const file = (path: string, times: string[] = ["2026-12-01T10:00:00Z"], deleted = false) => ({
  path,
  deleted,
  versions: times.map((versionTime) => ({ versionTime, modTime: versionTime, size: 1 })),
});

const FILES: FileVersions[] = [
  file("haul/src/config.ts"),
  file("haul/src/routes/upload.ts", undefined, true),
  file("haul/docs/notes.md"),
  file("README.md"),
  file("design/logo.svg"),
];

describe("versionTree", () => {
  it("puts directories before files, both by name", () => {
    const tree = versionTree(FILES);
    expect(tree.dirs.map((d) => d.name)).toEqual(["design", "haul"]);
    expect(tree.files.map((f) => f.path)).toEqual(["README.md"]);
    const haul = tree.dirs[1];
    expect(haul?.dirs.map((d) => [d.name, d.path])).toEqual([
      ["docs", "haul/docs"],
      ["src", "haul/src"],
    ]);
  });

  it("merges a chain of directories without files into one row", () => {
    const tree = versionTree([file("a/b/c/deep.txt"), file("a/b/c/d/deeper.txt")]);
    expect(tree.dirs.map((d) => [d.name, d.path])).toEqual([["a/b/c", "a/b/c"]]);
    expect(tree.dirs[0]?.dirs.map((d) => d.name)).toEqual(["d"]);
  });

  it("finds every file below a directory", () => {
    const haul = versionTree(FILES).dirs[1];
    expect(haul && filesIn(haul).map((f) => f.path)).toEqual([
      "haul/docs/notes.md",
      "haul/src/config.ts",
      "haul/src/routes/upload.ts",
    ]);
  });
});

describe("filterVersions", () => {
  it("searches paths without case and can keep only deleted files", () => {
    expect(filterVersions(FILES, " HAUL/src ", false).map((f) => f.path)).toEqual([
      "haul/src/config.ts",
      "haul/src/routes/upload.ts",
    ]);
    expect(filterVersions(FILES, "", true).map((f) => f.path)).toEqual([
      "haul/src/routes/upload.ts",
    ]);
  });
});

describe("oldestVersion and newest", () => {
  it("compare times, not strings in different zones", () => {
    const files = [
      file("a", ["2026-12-01T10:00:00+01:00"]),
      file("b", ["2026-12-01T09:30:00Z", "2026-11-01T09:30:00Z"]),
    ];
    expect(oldestVersion(files)).toBe("2026-11-01T09:30:00Z");
    expect(oldestVersion([])).toBeNull();
  });

  it("restore a file to its newest version", () => {
    const changed = file("b", ["2026-12-02T09:30:00Z", "2026-11-01T09:30:00Z"]);
    expect(newest(changed)).toEqual({ path: "b", versionTime: "2026-12-02T09:30:00Z" });
    expect(newest(file("c", []))).toBeNull();
  });
});
