#!/usr/bin/env python3
"""The Download page against what a visitor meets when they follow it.

Until 2026-12-23 it listed commands no download answers to as typed (the
file is `civvis-macos-aarch64`, not `civvis`), left out the Windows on ARM
build every release since v0.7.1 has held, showed a phone the commands
without what they do, and had people `git clone` every version of the
evidence archives, many gigabytes, to build an 80 MB source tree.

    python3 beta/download_page_test.py
"""

from __future__ import annotations

import html
import json
import pathlib
import re
import unittest

from pages_draw_test import browser, opened

ROOT = pathlib.Path(__file__).resolve().parent.parent
PATH = ROOT / "beta" / "download.html"
PAGE = PATH.read_text(encoding="utf-8")


class Page(unittest.TestCase):
    def test_it_links_every_build_a_release_holds_and_no_other(self):
        built = re.findall(r"^\s+asset: (\S+)$", (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8"), re.M)
        self.assertGreaterEqual(len(built), 5)
        linked = re.findall(r'<a class="get" href="https://civvis\.ai/github/releases/latest/download/([^"]+)"', PAGE)
        self.assertEqual(sorted(linked), sorted(built))

    def test_single_player_goes_to_the_same_workshop_item_before_the_simulator_builds(self):
        guide = (ROOT / "beta/battle.html").read_text(encoding="utf-8")
        card = guide.split('id="steam-workshop"', 1)[1].split("</section>", 1)[0]
        item, = re.findall(r'href="(https://steamcommunity\.com/sharedfiles/filedetails/\?id=\d+)"', card)
        intro = PAGE.split("<main>", 1)[1].split('class="downloads"', 1)[0]
        self.assertIn("Single Player", intro)
        self.assertIn(f'href="{item}"', intro)
        self.assertIn("CIVVIS AI fix", intro)
        self.assertIn("normal Civ VI rules (no modded units or balance changes)", intro)
        self.assertIn("not an LLM", intro)
        self.assertIn("proven beating Lv 8 Deity with zero AI bonuses", intro)
        self.assertIn('href="../battle-civvis-ai-in-civ-6/"', intro)
        self.assertIn('href="../battle-civvis-ai-in-civ-6/#strategies"', intro)
        self.assertIn('href="../battle-civvis-ai-in-civ-6/#bonus-levels"', intro)
        self.assertIn('href="../charts/elo-rankings/"', intro)
        self.assertIn("Hot Seat", intro)
        self.assertIn("does not connect to Civilization VI", intro)
        self.assertIn('href="../debugger"', intro)
        self.assertIn("<h2>Simulator downloads</h2>", intro)

    def test_every_command_is_one_the_program_answers_to_as_typed(self):
        commands = [html.unescape(one) for one in re.findall(r"<dt>(.*?)</dt>", PAGE)]
        self.assertGreaterEqual(len(commands), 5)
        source = (ROOT / "src/main.rs").read_text(encoding="utf-8")
        known = re.search(r"usage: civvis <([a-z|-]+)>", source).group(1).split("|")
        for command in commands:
            with self.subTest(command=command):
                program, name, *flags = command.split()
                self.assertEqual(program, "./civvis")
                self.assertIn(name, known)
                for flag in flags:
                    if flag.startswith("--"):
                        self.assertIn(f'"{flag}"', source)

    def test_the_program_s_own_help_gives_the_same_commands(self):
        source = (ROOT / "src/main.rs").read_text(encoding="utf-8")
        shown = source.split("fn print_help()", 1)[1].split("Every command and flag:", 1)[0]
        for command in re.findall(r"<dt>\./(.*?)</dt>", PAGE):
            with self.subTest(command=command):
                self.assertRegex(shown, rf"(?m)^  {re.escape(html.unescape(command))}  ")

    def test_a_release_is_built_with_its_own_number(self):
        release = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        name, = set(re.findall(r'option_env!\("(CIVVIS_RELEASE)"\)', (ROOT / "src/main.rs").read_text(encoding="utf-8")))
        self.assertIn(f"{name}: ${{{{ inputs.tag || ", release)
        self.assertIn(f'--version | tr -d \'\\r\')" = "civvis ${name}"', release)

    def test_the_build_leaves_out_only_folders_the_program_does_not_read(self):
        steps = html.unescape(re.search(r"<pre>(git clone.*?)</pre>", PAGE, re.S).group(1))
        self.assertIn("--depth 1 --filter=blob:none --no-checkout", steps)
        left_out = re.findall(r"'!/([^']+)/'", steps)
        self.assertEqual(left_out, ["docs/eval", "docs/gene_screens"])
        read = [found for path in [ROOT / "build.rs", *(ROOT / "src").rglob("*.rs")] if path.exists()
                for found in re.findall(r'include_(?:str|bytes)!\(\s*"([^"]+)"', path.read_text(encoding="utf-8"))]
        self.assertGreater(len(read), 50)
        self.assertEqual([one for one in read if any(folder + "/" in one for folder in left_out)], [])

    def test_no_page_sends_a_reader_to_clone_all_of_it(self):
        # The Battle page's `--depth 1` was 687 MB in and a third done after
        # 100 seconds: it points at the steps here.
        self.assertIn('<h2 id="build">', PAGE)
        self.assertIn('<a href="../download/#build">get the code</a>', (ROOT / "beta/battle.html").read_text(encoding="utf-8"))
        for path in sorted((ROOT / "beta").glob("*.html")):
            for clone in re.findall(r"git clone[^\n<]*", path.read_text(encoding="utf-8")):
                self.assertTrue("--filter=blob:none" in clone or clone.startswith("git clone`"), f"{path.name}: {clone}")
        host = (ROOT / "docs/VERIFICATION_HOST.md").read_text(encoding="utf-8")
        self.assertRegex(host, r"git clone --filter=blob:none https://civvis\.ai/github")

    def test_a_phone_shows_each_command_with_what_it_does(self):
        dev = browser(self)
        for width in (320, 390, 1280):
            opened(dev, PATH.as_uri(), width)
            drawn = dev.evaluate("""(() => {
                const edge = document.documentElement.clientWidth, box = (one) => one.getBoundingClientRect();
                return {
                    past: [...document.querySelectorAll("main *")].filter((one) => !one.closest("pre") && box(one).right > edge + 1).map((one) => one.textContent.trim().slice(0, 40)),
                    said: [...document.querySelectorAll(".runs dd")].filter((one) => one.offsetHeight && one.textContent.trim()).length,
                    commands: document.querySelectorAll(".runs dt").length,
                    lines: [...document.querySelectorAll("a.get")].map((one) => Math.round(box(one).height)),
                    copy: Boolean(document.getElementById("build-copy")?.offsetHeight),
                    backRows: new Set([...document.querySelectorAll("nav.back a")].map((one) => Math.round(box(one).top))).size,
                    backTips: [...document.querySelectorAll("nav.back a")].every((one) => one.title.trim().length > 0),
                    downloadTips: [...document.querySelectorAll(".downloads a.get")].every((one) => one.title.includes("Standalone offline CIVVIS simulator binary")),
                };
            })()""")
            with self.subTest(width=width):
                self.assertEqual(drawn["past"], [])
                self.assertEqual(drawn["said"], drawn["commands"])
                self.assertTrue(drawn["backTips"])
                # Each download is one line, its arrow at the end of it.
                self.assertLess(max(drawn["lines"]), 65, drawn["lines"])
                self.assertTrue(drawn["copy"])
                self.assertTrue(drawn["downloadTips"])
                if width >= 1280:
                    self.assertEqual(drawn["backRows"], 1)
        self.assertEqual(dev.console, [])

    def test_structured_search_metadata_is_valid_json_ld(self):
        block = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', PAGE, re.S)
        self.assertIsNotNone(block, "Download page should expose Schema.org JSON-LD metadata")
        data = json.loads(block.group(1))
        self.assertEqual(data.get("@context"), "https://schema.org")
        self.assertEqual(data.get("@type"), "SoftwareApplication")
        self.assertEqual(data.get("url"), "https://civvis.ai/download/")
        self.assertEqual(data.get("offers", {}).get("price"), "0")
        self.assertIn("MIT", data.get("license", ""))


if __name__ == "__main__":
    unittest.main()
