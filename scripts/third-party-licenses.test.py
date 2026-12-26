#!/usr/bin/env python3
"""Tests of third-party-licenses.py: python3 scripts/third-party-licenses.test.py (needs cargo).

The lists are the real ones, for every program and system we ship: a new crate without a license
text shows up in its pull request, not in the release.
"""

import subprocess
import sys
import tempfile
import unittest
from importlib.util import module_from_spec, spec_from_file_location
from pathlib import Path

HERE = Path(__file__).resolve().parent
SCRIPT = HERE / "third-party-licenses.py"
sys.dont_write_bytecode = True
spec = spec_from_file_location("licenses", SCRIPT)
licenses = module_from_spec(spec)
spec.loader.exec_module(licenses)

# As in .github/workflows/agents.yml and docker/Dockerfile
SHIPPED = [
    ("stellwerk-agent", "x86_64-unknown-linux-musl"),
    ("stellwerk-agent", "aarch64-unknown-linux-musl"),
    ("stellwerk-agent", "x86_64-pc-windows-msvc"),
    ("stellwerk-agent", "aarch64-apple-darwin"),
    ("stellwerk-agent", "x86_64-apple-darwin"),
    ("stellwerk-zentrale", "x86_64-unknown-linux-gnu"),
    ("stellwerk-zentrale", "aarch64-unknown-linux-gnu"),
]


def listed(package: str, target: str, *options: str) -> str:
    command = [sys.executable, str(SCRIPT), package, target, *options]
    return subprocess.run(command, check=True, cwd=HERE.parent, stdout=subprocess.PIPE).stdout.decode()


class RealLists(unittest.TestCase):
    def test_every_crate_is_named_and_has_a_text(self):
        for package, target in SHIPPED:
            with self.subTest(package=package, target=target):
                text = listed(package, target)
                index, texts = text.split(licenses.LINE, 1)
                foreign = {c for c in licenses.compiled_in(package, target)
                           if not c[0].startswith("stellwerk-")}
                self.assertGreater(len(foreign), 100)
                for name, version in foreign:
                    self.assertIn(f"\n{name} {version} | ", index)
                    self.assertIn(f"\n{name} {version}\n", texts)
                self.assertIn("\nRust standard library ", texts)

    def test_the_mpl_library_names_its_source(self):
        text = listed("stellwerk-agent", "x86_64-unknown-linux-musl")
        self.assertRegex(text, r"\noption-ext (\S+) \| MPL-2\.0 \| https://crates\.io/crates/option-ext/\1\n")
        self.assertIn("Mozilla Public License Version 2.0", text)

    def test_tools_for_building_are_not_listed(self):
        text = listed("stellwerk-agent", "x86_64-unknown-linux-musl")
        self.assertNotRegex(text, r"\n(syn|cc|serde_derive|stellwerk-\w+) \d")

    def test_a_linked_library_and_the_ui_are_added(self):
        with tempfile.TemporaryDirectory() as folder:
            Path(folder, "c").write_text("text of the C library", encoding="utf-8")
            Path(folder, "ui").write_text("list of the UI: Geist ©", encoding="utf-8")
            text = listed("stellwerk-agent", "x86_64-unknown-linux-musl",
                          "--text", f"musl | MIT | https://musl.libc.org={folder}/c",
                          "--append", f"{folder}/ui")
        self.assertIn("\nmusl | MIT | https://musl.libc.org\n", text)
        self.assertIn(f"\nmusl\n{licenses.LINE}\n\ntext of the C library\n", text)
        self.assertTrue(text.endswith("list of the UI: Geist ©\n"))


class Texts(unittest.TestCase):
    def test_texts_of_carried_code_count_and_code_does_not(self):
        with tempfile.TemporaryDirectory() as folder:
            for name in ("LICENSE-MIT", "carried/LICENSE", "LICENSES/ISC.txt", "NOTICE", "THIRD_PARTY",
                         "license.rs"):
                file = Path(folder, name)
                file.parent.mkdir(exist_ok=True)
                file.write_text(name, encoding="utf-8")
            self.assertEqual(licenses.license_texts(Path(folder)),
                             ["LICENSE-MIT", "NOTICE", "THIRD_PARTY", "LICENSES/ISC.txt", "carried/LICENSE"])

    def test_the_same_text_is_printed_once(self):
        text = licenses.render("t", [("a 1 | MIT | x", ["same  text", "own"]), ("b 1 | MIT | y", ["same\ntext"])])
        self.assertEqual(text.count("same"), 1)
        self.assertIn(f"\na 1\nb 1\n{licenses.LINE}\n\nsame  text\n", text)


if __name__ == "__main__":
    unittest.main()
