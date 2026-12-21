import { describe, expect, it } from "vitest";
import {
  applyTheme,
  chooseTheme,
  currentTheme,
  parseTheme,
  saveTheme,
  subscribeTheme,
} from "./theme";

describe("theme", () => {
  it("parses what is stored", () => {
    expect(parseTheme("light")).toBe("light");
    expect(parseTheme("dark")).toBe("dark");
    expect(parseTheme("auto")).toBe("auto");
    expect(parseTheme(null)).toBe("auto");
    expect(parseTheme("sepia")).toBe("auto");
  });

  it("reads the name from before the shared design as auto", () => {
    expect(parseTheme("system")).toBe("auto");
  });

  it("keeps the choice under the key public/theme-init.js reads", () => {
    saveTheme(localStorage, "dark");
    expect(localStorage.getItem("stellwerk-theme")).toBe("dark");
    localStorage.clear();
  });

  it("does not fail when storage is blocked", () => {
    const blocked = {
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("blocked");
      },
    } as unknown as Storage;
    expect(() => saveTheme(blocked, "dark")).not.toThrow();
  });

  it("sets data-theme on the root, also for auto", () => {
    const root = document.createElement("html");
    applyTheme(root, "dark");
    expect(root.dataset.theme).toBe("dark");
    applyTheme(root, "light");
    expect(root.dataset.theme).toBe("light");
    applyTheme(root, "auto");
    expect(root.dataset.theme).toBe("auto");
  });

  it("reads the current theme from the root", () => {
    const root = document.createElement("html");
    expect(currentTheme(root)).toBe("auto");
    root.dataset.theme = "light";
    expect(currentTheme(root)).toBe("light");
  });

  it("choosing saves, applies and tells every subscriber", () => {
    const root = document.createElement("html");
    const calls: string[] = [];
    const stopFirst = subscribeTheme(() => calls.push("first"));
    const stopSecond = subscribeTheme(() => calls.push("second"));
    chooseTheme("dark", localStorage, root);
    expect(root.dataset.theme).toBe("dark");
    expect(localStorage.getItem("stellwerk-theme")).toBe("dark");
    expect(calls).toEqual(["first", "second"]);
    stopFirst();
    stopSecond();
    chooseTheme("auto", localStorage, root);
    expect(calls).toHaveLength(2);
    localStorage.clear();
  });
});
