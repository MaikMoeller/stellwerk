#!/usr/bin/env python3
"""The third-party libraries in a Rust program, with their license texts, for what we ship.

Usage: scripts/third-party-licenses.py <package> <target> [--text NAME=FILE]... [--append FILE]
Prints the list: every crate compiled into <package> for <target>, the Rust standard library, and
what --text names (a C library linked in). --append adds a finished list, the web UI's
(web/licenses.mjs). Nothing is maintained by hand: the crates come from Cargo.lock, the texts from
the crates themselves; a crate without one ends the run with an error.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from html.parser import HTMLParser
from pathlib import Path

LICENSE_FILE = re.compile(r"((un)?licen[sc]e|copying|copyright|notice|third[-_]party)([.-].*)?", re.IGNORECASE)
CODE = {".rs", ".py", ".go", ".h", ".c", ".sh", ".toml", ".json", ".yml", ".yaml"}
LINE = "=" * 80


def output(*command: str) -> str:
    # bytes, decoded here: Python on Windows would read UTF-8 as its own code page
    return subprocess.run(command, check=True, stdout=subprocess.PIPE).stdout.decode("utf-8")


def compiled_in(package: str, target: str) -> set[tuple[str, str]]:
    """Name and version of every crate in the program; no build scripts, macros or test tools."""
    tree = output("cargo", "tree", "--locked", "--package", package, "--target", target,
                  "--edges", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
    return {(name, version) for name, version in re.findall(r"^(\S+) v(\S+)", tree, re.MULTILINE)}


def license_texts(folder: Path) -> list[str]:
    """Every license and notice in a crate, also those of code it carries (aws-lc in aws-lc-sys)."""
    files = [
        Path(parent) / name
        for parent, _, names in os.walk(folder)
        for name in names
        if (LICENSE_FILE.fullmatch(name) or Path(parent).name == "LICENSES")
        and Path(name).suffix not in CODE
    ]
    files.sort(key=lambda file: (len(file.parts), str(file)))
    return [read(file) for file in files]


def read(file: Path) -> str:
    return file.read_text(encoding="utf-8", errors="replace").strip()


class Text(HTMLParser):
    """The text of the page Rust ships about its standard library."""

    def __init__(self) -> None:
        super().__init__()
        self.parts: list[str] = []

    def handle_data(self, data: str) -> None:
        self.parts.append(data)


def standard_library() -> str:
    page = Path(output("rustc", "--print", "sysroot").strip(), "share/doc/rust/COPYRIGHT-library.html")
    parser = Text()
    parser.feed(page.read_text(encoding="utf-8"))
    lines = "\n".join(line.rstrip() for line in "".join(parser.parts).splitlines())
    return re.sub(r"\n{3,}", "\n\n", lines).strip()


def crates(package: str, target: str) -> list[tuple[str, list[str]]]:
    """The line about each foreign crate, and its texts."""
    metadata = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1",
                                 "--filter-platform", target))
    wanted = compiled_in(package, target)
    found = []
    for crate in metadata["packages"]:
        key = (crate["name"], crate["version"])
        if key not in wanted or crate["source"] is None:
            continue
        folder = Path(crate["manifest_path"]).parent
        texts = license_texts(folder)
        if crate["license_file"] and not texts:
            texts = [read(folder / crate["license_file"])]
        if not texts:
            sys.exit(f"{key[0]} {key[1]} ({crate['license']}) ships no license text")
        source = f"https://crates.io/crates/{key[0]}/{key[1]}"
        found.append((f"{key[0]} {key[1]} | {crate['license']} | {source}", texts))
    return sorted(found)


def render(title: str, libraries: list[tuple[str, list[str]]]) -> str:
    """One line per library, then every text once with the libraries it belongs to."""
    texts: dict[str, str] = {}
    users: dict[str, list[str]] = {}
    for line, its_texts in libraries:
        # The same text wrapped or indented differently counts once
        for words, text in {" ".join(text.split()): text for text in its_texts}.items():
            texts.setdefault(words, text)
            users.setdefault(words, []).append(line.split(" | ")[0])
    parts = [title, "", "The source code of each library is available at the address behind it.", ""]
    parts += [line for line, _ in libraries]
    for words, names in users.items():
        parts += ["", LINE, *names, LINE, "", texts[words]]
    return "\n".join(parts) + "\n"


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("package")
    parser.add_argument("target")
    parser.add_argument("--text", action="append", default=[], metavar="NAME=FILE")
    parser.add_argument("--append", type=Path)
    args = parser.parse_args()

    version = output("rustc", "--version").split()[1]
    libraries = crates(args.package, args.target)
    libraries.append((f"Rust standard library {version} | MIT OR Apache-2.0 | "
                      "https://github.com/rust-lang/rust", [standard_library()]))
    for extra in args.text:
        name, file = extra.rsplit("=", 1)
        libraries.append((name, [read(Path(file))]))
    text = render(f"Third-party libraries in {args.package}", libraries)
    if args.append:
        text += f"\n{LINE}\n\n{read(args.append)}\n"
    sys.stdout.buffer.write(text.encode("utf-8"))


if __name__ == "__main__":
    main()
