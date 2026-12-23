import { describe, expect, it } from "vitest";
import { GAME_PATTERNS, missingPatterns, prefixesToIgnore, withPatterns } from "./proton";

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

  it("counts a prefix the general template ignores by its name", () => {
    const found = ["Hades/prefix", "compatdata/1/pfx", "Hades/wine"];
    expect(prefixesToIgnore([...GAME_PATTERNS], found)).toEqual(["Hades/wine"]);
  });
});

describe("withPatterns", () => {
  it("puts the template before the patterns already there", () => {
    expect(withPatterns(["*.log"], ["/prefix"])).toEqual(["/prefix", "*.log"]);
  });

  it("moves a line of the template that is already there instead of repeating it", () => {
    const lines = ["/prefix", "*.log"];
    const result = withPatterns(lines, ["/prefix"]);
    expect(result.filter((line) => line === "/prefix")).toHaveLength(1);
    expect(result.indexOf("/prefix")).toBeLessThan(result.indexOf("*.log"));
  });
});

describe("missingPatterns", () => {
  it("ignores each prefix the hub found as a whole, save games included", () => {
    expect(missingPatterns(["*.log"], ["Hades/prefix"])).toEqual(["/Hades/prefix"]);
  });

  it("falls back to the usual names while the hub has no prefix", () => {
    expect(missingPatterns(["*.log"], [])).toEqual(["prefix", "pfx"]);
  });

  it("has nothing to add once a prefix is ignored, also when the hub no longer has it", () => {
    expect(missingPatterns(["/prefix"], ["prefix"])).toEqual([]);
    expect(missingPatterns(["/prefix"], [])).toEqual([]);
    expect(missingPatterns(["/compatdata/1/pfx"], [])).toEqual([]);
    expect(missingPatterns([...GAME_PATTERNS], [])).toEqual([]);
  });

  it("does not take a similar name or an exception for the template", () => {
    expect(missingPatterns(["myprefix", "!/prefix"], [])).toEqual(["prefix", "pfx"]);
  });
});
