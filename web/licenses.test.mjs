import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { build } from "vite";
import { afterEach, expect, test } from "vitest";
import { library, licenses, packageOf, render, styledBy } from "./licenses.mjs";

const web = import.meta.dirname;
const folders = [];
afterEach(() => {
  for (const folder of folders.splice(0)) rmSync(folder, { recursive: true });
});

/** A package in a folder of its own, with these files next to its package.json. */
function pack(manifest, files = {}) {
  const dir = mkdtempSync(join(tmpdir(), "stellwerk-licenses-"));
  folders.push(dir);
  writeFileSync(join(dir, "package.json"), JSON.stringify(manifest));
  for (const [name, text] of Object.entries(files)) writeFileSync(join(dir, name), text);
  return dir;
}

test("the fonts and Tailwind come in through the style sheet", () => {
  const css = readFileSync(join(web, "src/styles.css"), "utf8");
  const names = styledBy(css, web).map((dir) => library(dir).id.split(" ")[0]);
  expect(names).toEqual(
    expect.arrayContaining([
      "tailwindcss",
      "@firsttris/design",
      "@fontsource-variable/geist",
      "@fontsource-variable/geist-mono",
    ]),
  );
});

test("the build lists what the code imports", async () => {
  const entry = join(pack({ name: "app" }, { "main.js": "" }), "main.js");
  writeFileSync(
    entry,
    `import { clsx } from ${JSON.stringify(join(web, "node_modules/clsx"))}; clsx();`,
  );
  const { output } = await build({
    root: web,
    configFile: false,
    logLevel: "silent",
    plugins: [licenses()],
    build: { write: false, rolldownOptions: { input: entry } },
  });
  const list = output.find((file) => file.fileName === "third-party-licenses.txt");
  expect(list.source).toMatch(/^clsx \S+ \| MIT \| https:/m);
});

test("a file belongs to the innermost package, our own to none", () => {
  expect(packageOf("/a/node_modules/.bun/x@1/node_modules/@s/x/dist/i.js?v=1")).toBe(
    "/a/node_modules/.bun/x@1/node_modules/@s/x",
  );
  expect(packageOf("C:/a/node_modules/x/i.js")).toBe("C:/a/node_modules/x");
  expect(packageOf("/a/src/main.tsx")).toBeUndefined();
  expect(packageOf("\0vite/preload-helper.js")).toBeUndefined();
});

test("license and notice of a package are both in the list", () => {
  const dir = pack(
    { name: "x", version: "1.0.0", license: "Apache-2.0", repository: "owner/x" },
    { "LICENSE-APACHE": "the license", NOTICE: "the notice", "licenses.js": "code" },
  );
  expect(library(dir)).toEqual({
    id: "x 1.0.0",
    license: "Apache-2.0",
    source: "https://www.npmjs.com/package/x/v/1.0.0",
    text: "the license\n\nthe notice",
  });
});

test("without a text only MIT gets the standard one, with the author", () => {
  const mit = library(pack({ name: "x", version: "1.0.0", license: "MIT", author: "Ada" }));
  expect(mit.text).toMatch(/^Copyright \(c\) Ada\n\nPermission is hereby granted/);
  const bsd = pack({ name: "y", version: "2.0.0", license: "BSD-3-Clause" });
  expect(() => library(bsd)).toThrow("y 2.0.0 (BSD-3-Clause) ships no license text");
});

test("a folder named like a license is not read as one", () => {
  const dir = pack({ name: "x", version: "1.0.0", license: "MIT" }, { LICENSE: "the text" });
  mkdirSync(join(dir, "third_party"));
  expect(library(dir).text).toBe("the text");
});

test("each library once, the same text once", () => {
  const one = { license: "MIT", source: "https://example.org", text: "same" };
  const list = render([
    { id: "b 1", ...one },
    { id: "a 1", ...one },
    { id: "a 1", ...one },
  ]);
  expect(list.match(/^a 1 \| MIT \| https:\/\/example\.org$/gm)).toHaveLength(1);
  expect(list.match(/^same$/gm)).toHaveLength(1);
  expect(list).toContain("\na 1\nb 1\n===");
});
