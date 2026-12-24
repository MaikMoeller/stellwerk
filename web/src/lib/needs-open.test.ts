import { describe, expect, it } from "vitest";
import { loadNeedsOpen, saveNeedsOpen } from "./needs-open";

const memory = (): Storage => {
  const items = new Map<string, string>();
  return {
    getItem: (k) => items.get(k) ?? null,
    setItem: (k, v) => void items.set(k, v),
  } as Storage;
};

const broken = {
  getItem: () => {
    throw new Error("blocked");
  },
  setItem: () => {
    throw new Error("blocked");
  },
} as unknown as Storage;

describe("needs open", () => {
  it("has no choice at first and remembers one", () => {
    const storage = memory();
    expect(loadNeedsOpen(storage)).toBeUndefined();
    saveNeedsOpen(storage, true);
    expect(loadNeedsOpen(storage)).toBe(true);
    saveNeedsOpen(storage, false);
    expect(loadNeedsOpen(storage)).toBe(false);
  });

  it("has no choice when the browser blocks storage", () => {
    expect(() => saveNeedsOpen(broken, true)).not.toThrow();
    expect(loadNeedsOpen(broken)).toBeUndefined();
  });
});
