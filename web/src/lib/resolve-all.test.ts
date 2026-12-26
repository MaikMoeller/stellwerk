import { expect, it } from "vitest";
import type { Conflict } from "../api/types";
import { toResolve } from "./resolve-all";

const conflict = (path: string, at: number, originalSize: number | null = 1): Conflict => ({
  path,
  original: "a.txt",
  at,
  deviceId: null,
  size: 1,
  modified: 0,
  originalSize,
  originalModified: originalSize && 10,
});

it("resolves all, the oldest first", () => {
  expect(toResolve([conflict("b", 2), conflict("a", 1)], "copy")).toEqual(["a", "b"]);
});

it("leaves a conflict open whose current version is gone, if that one was to stay", () => {
  const list = [conflict("a", 1), conflict("gone", 2, null)];
  expect(toResolve(list, "original")).toEqual(["a"]);
  expect(toResolve(list, "newer")).toEqual(["a", "gone"]);
});
