#!/usr/bin/env python3
"""Every published page shares one visual foundation, with no external fetches.

The eleven headed pages (`publish.sh`) wear one obsidian-slate palette,
atmospheric celestial-and-gold header lighting, Palatino/Iowan display lockup
(`--display`), elevated card tokens (`--shadow-card`, `--radius-md`), and
reduced-motion rules. `download.html` and `404.html` keep their deep-emerald
and antique-gold look with accessible focus rings and reduced-motion rules.
Every static page paints from inline CSS alone — no external stylesheets,
scripts, or expensive GPU filters (`backdrop-filter`, `mix-blend-mode`).

    python3 beta/site_theme_test.py
"""

from __future__ import annotations

import pathlib
import re
import unittest

BETA = pathlib.Path(__file__).resolve().parent
PUBLISH = (BETA / "publish.sh").read_text(encoding="utf-8")

#: Standalone deep-emerald pages outside the site-header shell.
STANDALONE_SOURCES = ("download.html", "404.html")

#: Every headed page `publish.sh` publishes from this tree.
HEADED_SOURCES = sorted(
    source
    for source in set(re.findall(r'_page="\$source_tree/beta/([a-z_]+\.html)"', PUBLISH))
    if source not in STANDALONE_SOURCES and (BETA / source).is_file()
)

ROOT_TOKENS = (
    "--bg: #10161f;",
    "--panel: #18202c;",
    "--panel-raised: #202b3b;",
    "--border: #283548;",
    "--border-strong: #3d5068;",
    "--text: #e6edf5;",
    "--muted: #9aaabf;",
    "--faint: #788ba2;",
    "--shadow-card:",
    "--shadow-raise:",
    "--radius-sm: 6px;",
    "--radius-md: 10px;",
    "--display:",
)


def read_style(name: str) -> tuple[str, str]:
    html = (BETA / name).read_text(encoding="utf-8")
    m = re.search(r"<style>(.*?)</style>", html, re.S)
    assert m is not None, f"{name} has no <style> block"
    return html, m.group(1)


class EveryPublishedPageSharesOneVisualFoundation(unittest.TestCase):
    def test_headed_pages_discovered_from_publish_script(self):
        self.assertGreaterEqual(len(HEADED_SOURCES), 11)
        self.assertIn("landing.html", HEADED_SOURCES)
        self.assertIn("tournaments.html", HEADED_SOURCES)
        self.assertIn("battle.html", HEADED_SOURCES)

    def test_every_headed_page_carries_the_unified_palette_and_header(self):
        for name in HEADED_SOURCES:
            html, style = read_style(name)
            self.assertIn('<meta name="theme-color" content="#10161f">', html, name)
            root = style[style.index(":root {"):style.index("}", style.index(":root {"))]
            for token in ROOT_TOKENS:
                self.assertIn(token, root, f"{name} missing :root token {token}")
            self.assertRegex(style, r"body::before\s*\{[^}]*radial-gradient\(", f"{name} missing the light at its top")
            self.assertRegex(style, r"body\s*\{[^}]*min-width:\s*0;", f"{name} missing body min-width: 0")
            self.assertIn(".site-header::after", style, name)
            self.assertRegex(style, r"\.site-title\s*\{[^}]*var\(--display\);", name)
            self.assertIn("@media (prefers-reduced-motion: reduce)", style, name)

    def test_the_light_at_the_top_is_painted_no_further_than_it_shows(self):
        # On `body` its three gradients covered the whole page, up to 8,000 px,
        # and were painted over it again at every change of its height: 1,560 ms
        # of a 4 GB laptop's work to open Charts, and 165 without.
        lights = set()
        for name in HEADED_SOURCES:
            _, style = read_style(name)
            rule = re.search(r"^  body::before \{\n(.*?)^  \}", style, re.S | re.M)[1]
            lights.add(rule)
            self.assertIn("position: absolute; z-index: -1; inset: 0 0 auto; height: 340px; pointer-events: none;", rule, name)
            # It has faded into the page's own colour where the box ends.
            self.assertIn("linear-gradient(180deg, #131c28 0%, var(--bg) 340px)", rule, name)
            for whole in re.findall(r"^  (?:html|body) \{.*?\}", style, re.S | re.M):
                self.assertNotIn("gradient(", whole, name)
                self.assertNotIn("url(", whole, name)
        self.assertEqual(len(lights), 1)

    def test_standalone_pages_keep_emerald_theme_with_focus_and_reduced_motion(self):
        for name in STANDALONE_SOURCES:
            html, style = read_style(name)
            self.assertIn('<meta name="theme-color" content="#07110f">', html, name)
            self.assertIn(":focus-visible", style, name)
            self.assertIn("@media (prefers-reduced-motion: reduce)", style, name)
        not_found = (BETA / "404.html").read_text(encoding="utf-8")
        for href in ('/battle-civvis-ai-in-civ-6/', '/home/', '/', '/debugger', '/charts/elo-rankings/', '/charts/general/', '/download/'):
            self.assertIn(f'href="{href}"', not_found)
        self.assertIn('<b>Downloads</b>', not_found)
        self.assertIn('Standalone offline simulator binaries', not_found)
        self.assertIn('document.querySelectorAll("nav a")', not_found)

    def test_static_pages_stay_self_contained_and_lightweight(self):
        for name in [*HEADED_SOURCES, *STANDALONE_SOURCES]:
            html, style = read_style(name)
            self.assertNotRegex(html, r'<link[^>]+rel=["\']stylesheet["\']', name)
            self.assertNotRegex(html, r'<script[^>]+src=["\']https?:', name)
            self.assertNotIn("backdrop-filter:", style, name)
            self.assertNotIn("mix-blend-mode:", style, name)


if __name__ == "__main__":
    unittest.main()
