import { existsSync, readdirSync, readFileSync, realpathSync } from "node:fs";
import { dirname, join } from "node:path";

/** Their code ends up in the build without a module of their own: helpers they generate. */
const GENERATORS = ["vite", "rolldown", "@inlang/paraglide-js"];

const LICENSE_FILE = /^((un)?licen[sc]e|copying|copyright|notice|third[-_]party)([.-].*)?$/i;

/** For packages that name MIT but ship no text, the only such case so far. */
const MIT = `Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;

/** @typedef {{ id: string, license: string, source: string, text: string }} Library */

/** @param {string} dir */
const manifest = (dir) => JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));

/**
 * The folder of the package a file belongs to, undefined for our own code and virtual modules.
 * @param {string} file
 */
export function packageOf(file) {
  return file.match(/^\/?.*[\\/]node_modules[\\/](?:@[^\\/]+[\\/])?[^\\/]+/)?.[0];
}

/**
 * An installed package as seen from `from`, the way Node looks for it.
 * @param {string} name
 * @param {string} from
 */
function installed(name, from) {
  for (let dir = from; ; dir = dirname(dir)) {
    const found = join(dir, "node_modules", name);
    if (existsSync(join(found, "package.json"))) return found;
    if (dir === dirname(dir)) throw new Error(`${name}, needed by ${from}, is not installed`);
  }
}

/**
 * The packages a style sheet imports, with what they depend on (the fonts of the design).
 * @param {string} css
 * @param {string} from
 * @returns {string[]}
 */
export function styledBy(css, from) {
  /** @type {string[]} */
  const found = [];
  /** @param {string} name @param {string} parent */
  const add = (name, parent) => {
    // Bun links packages: their neighbours are next to the real folder
    const dir = realpathSync(installed(name, parent));
    if (found.includes(dir)) return;
    found.push(dir);
    for (const dependency of Object.keys(manifest(dir).dependencies ?? {})) add(dependency, dir);
  };
  for (const [, name] of css.matchAll(/@import\s+["']((?:@[^/"']+\/)?[^./"'][^/"']*)/g))
    if (name) add(name, from);
  return found;
}

/**
 * What the list says about one package. One without a license text has to be MIT or under the
 * license of Stellwerk itself, whose text lies next to the list; otherwise the build fails.
 * @param {string} dir
 * @returns {Library}
 */
export function library(dir) {
  const { name, version, license = "unknown", author, repository } = manifest(dir);
  const texts = readdirSync(dir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && LICENSE_FILE.test(entry.name))
    .map((entry) => entry.name)
    .sort()
    .map((file) => readFileSync(join(dir, file), "utf8").trim());
  if (texts.length === 0) {
    const holder = typeof author === "string" ? author : author?.name;
    if (license === "MIT")
      texts.push(`Copyright (c) ${holder ?? `the authors of ${name}`}\n\n${MIT}`);
    else if (license === "AGPL-3.0-only")
      texts.push(
        "GNU Affero General Public License, version 3: the text is the LICENSE of Stellwerk.",
      );
    else throw new Error(`${name} ${version} (${license}) ships no license text`);
  }
  const url = typeof repository === "string" ? repository : repository?.url;
  // `owner/name` and git@ addresses are no links
  const source = /^(git\+)?https?:/.test(url ?? "")
    ? url.replace(/^git\+/, "")
    : `https://www.npmjs.com/package/${name}/v/${version}`;
  return { id: `${name} ${version}`, license, source, text: texts.join("\n\n") };
}

/**
 * One line per library, then every license text once with the libraries it belongs to.
 * @param {Library[]} libraries
 */
export function render(libraries) {
  const unique = [...new Map(libraries.map((l) => [l.id, l])).values()];
  const sorted = unique.sort((a, b) => a.id.localeCompare(b.id, "en"));
  /** @type {Map<string, Library[]>} */
  const texts = new Map();
  for (const l of sorted) texts.set(l.text, [...(texts.get(l.text) ?? []), l]);
  const line = "=".repeat(80);
  return [
    "Third-party libraries in the web UI of Stellwerk",
    "",
    ...sorted.map((l) => `${l.id} | ${l.license} | ${l.source}`),
    ...[...texts].map(
      ([text, users]) => `\n${line}\n${users.map((l) => l.id).join("\n")}\n${line}\n\n${text}`,
    ),
    "",
  ].join("\n");
}

/**
 * Writes `third-party-licenses.txt` into the build: every package whose code, styles or fonts are
 * in it. Vite's own `build.license` knows only the modules, not what comes in through CSS.
 * @returns {import("vite").Plugin}
 */
export function licenses() {
  let root = "";
  return {
    name: "stellwerk-licenses",
    apply: "build",
    configResolved: (config) => {
      root = config.root;
    },
    generateBundle(_options, bundle) {
      const dirs = new Set();
      for (const output of Object.values(bundle)) {
        const files = output.type === "chunk" ? Object.keys(output.modules) : [];
        for (const file of files) {
          const dir = packageOf(file);
          if (dir) dirs.add(dir);
        }
      }
      for (const id of this.getModuleIds())
        if (/\.css$/.test(id) && !packageOf(id))
          for (const dir of styledBy(readFileSync(id, "utf8"), root)) dirs.add(dir);
      const vite = realpathSync(installed("vite", root));
      for (const name of GENERATORS) dirs.add(installed(name, name === "rolldown" ? vite : root));
      this.emitFile({
        type: "asset",
        fileName: "third-party-licenses.txt",
        source: render([...dirs].map(library)),
      });
    },
  };
}
