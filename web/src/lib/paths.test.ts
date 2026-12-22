import { describe, expect, it } from "vitest";
import { baseName, defaultPath } from "./paths";

describe("baseName", () => {
  it("takes the last part with either separator", () => {
    expect(baseName("/home/demo/Pictures")).toBe("Pictures");
    expect(baseName("C:\\Users\\demo\\Holidays 2026")).toBe("Holidays 2026");
    expect(baseName("~/Fotos/")).toBe("Fotos");
    expect(baseName("/")).toBe("");
  });
});

// Dieselben Fälle prüft crates/zentrale/src/store/folders_tests.rs.
it.each([
  [" Fotos ", "Fotos"],
  ["a/b:c", "a-b-c"],
  ['Was? "Alles" <neu> | *', "Was- -Alles- -neu- - -"],
  ["Tab\there", "Tab-here"],
  ["Usw...", "Usw"],
  ["v1. ", "v1"],
  [".config", ".config"],
  ["CON", "_CON"],
  ["aux.txt", "_aux.txt"],
  ["lpt1", "_lpt1"],
  ["com¹", "_com¹"],
  ["con .txt", "_con .txt"],
  ["Console", "Console"],
  ["\u{feff}Fotos", "\u{feff}Fotos"],
  ["\u{85}Fotos", "Fotos"],
  ["..", "folder"],
  [" . ", "folder"],
])("shows the default path of %j as the server builds it", (label, name) => {
  expect(defaultPath(label)).toBe(`~/Stellwerk/${name}`);
});
