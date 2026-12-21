import { describe, expect, it } from "vitest";
import { loadDeviceView, saveDeviceView } from "./device-view";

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

describe("device view", () => {
  it("starts with cards and remembers the list", () => {
    const storage = memory();
    expect(loadDeviceView(storage)).toBe("cards");
    saveDeviceView(storage, "list");
    expect(loadDeviceView(storage)).toBe("list");
  });

  it("falls back to cards when the browser blocks storage", () => {
    expect(() => saveDeviceView(broken, "list")).not.toThrow();
    expect(loadDeviceView(broken)).toBe("cards");
  });
});
