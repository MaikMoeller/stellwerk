import { describe, expect, it } from "vitest";
import { prefixesToIgnore, protonPatterns, withProtonTemplate } from "./proton";

describe("protonPatterns", () => {
  it("ignores the whole prefix, save games included: Spielstand transfers those", () => {
    expect(protonPatterns("prefix")).toEqual(["/prefix"]);
  });
});

describe("prefixesToIgnore", () => {
  it("names only the prefixes that are not ignored yet", () => {
    const lines = ["*.log", "/compatdata/1/pfx"];
    expect(prefixesToIgnore(lines, ["compatdata/1/pfx", "compatdata/2/pfx"])).toEqual([
      "compatdata/2/pfx",
    ]);
  });

  it("does not count a pattern that only resembles the prefix", () => {
    expect(prefixesToIgnore(["prefix/"], ["prefix"])).toEqual(["prefix"]);
  });
});

describe("withProtonTemplate", () => {
  it("puts the template before the patterns already there", () => {
    expect(withProtonTemplate(["*.log"], ["prefix"])).toEqual(["/prefix", "*.log"]);
  });

  it("moves a line of the template that is already there instead of repeating it", () => {
    const lines = ["/prefix", "*.log"];
    const result = withProtonTemplate(lines, ["prefix"]);
    expect(result.filter((line) => line === "/prefix")).toHaveLength(1);
    expect(result.indexOf("/prefix")).toBeLessThan(result.indexOf("*.log"));
  });
});
