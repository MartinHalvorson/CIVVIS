#!/usr/bin/env python3
"""Every page says what it is before it is opened.

A search engine, and the site a link is pasted into, read a page's title and
description and run none of its scripts. Until 2026-12-23 civvis.ai itself,
the simulator, had no description, no page had a picture to show, and the AI
Debugger and the thought exercises all named their tabs "CIVVIS · Civ VI
Simulator".

    python3 beta/page_names_test.py
"""

from __future__ import annotations

import html
import json
import pathlib
import re
import unittest

from addresses_test import SIMULATOR

BETA = pathlib.Path(__file__).resolve().parent
VIEWER = (BETA.parent / "web" / "index.html").read_text(encoding="utf-8")
PAGES = {path.name: path.read_text(encoding="utf-8") for path in sorted(BETA.glob("*.html"))
         if "http-equiv=\"refresh\"" not in path.read_text(encoding="utf-8")}


def meta(page: str, name: str) -> str | None:
    found = re.search(r'<meta (?:name|property)="%s" content="([^"]*)">' % re.escape(name), page)
    return html.unescape(found.group(1)) if found else None


class Named(unittest.TestCase):
    def test_every_page_a_visitor_can_open_has_a_title_and_a_description(self):
        for name, page in {**PAGES, "index.html": VIEWER}.items():
            if name in ("404.html", "chess.html"):
                continue
            with self.subTest(page=name):
                self.assertRegex(page, r"<title>[^<]{5,}</title>")
                self.assertGreater(len(meta(page, "description") or ""), 60)

    def test_a_shared_link_shows_the_page_s_own_words_and_a_picture(self):
        for name, page in (
            ("index.html", VIEWER),
            ("landing.html", PAGES["landing.html"]),
            ("battle.html", PAGES["battle.html"]),
        ):
            with self.subTest(page=name):
                self.assertEqual(meta(page, "og:title"), html.unescape(re.search(r"<title>(.*?)</title>", page).group(1)))
                self.assertEqual(meta(page, "og:description"), meta(page, "description"))
                art = meta(page, "og:image")
                self.assertTrue(art.startswith("https://civvis.ai/home/assets/"), art)
                self.assertTrue((BETA / "assets" / art.rsplit("/", 1)[1]).is_file(), art)

    def test_each_simulator_page_s_tab_has_the_name_the_site_gives_it(self):
        def table(name: str) -> dict:
            text = re.search(r"const %s = (\{.*?\});" % name, VIEWER).group(1)
            return json.loads(re.sub(r"([{ ])(\w+):(?= \")", r'\1"\2":', text))
        titles, pages = table("PAGE_TITLES"), table("SIMULATOR_PAGES")
        self.assertEqual(sorted(titles), sorted(pages))
        self.assertEqual(len(set(titles.values())), len(titles))
        names = {address: name for name, address in SIMULATOR.items()}
        for address, title in titles.items():
            self.assertEqual(title.replace(" · CIVVIS.ai", ""), names[address])
        # Set before the page is drawn, in the head's first script after the
        # one that hears of a lost script (beta/lost_script_test.py).
        first = VIEWER.index("<script>")
        self.assertIn("document.title = PAGE_TITLES[page]", VIEWER[first:VIEWER.index("</script>", first)])
        self.assertLess(first, VIEWER.index("</head>"))

    def test_every_page_names_its_language(self):
        # A screen reader picks its voice by it. The viewer had none until 2026-12-24.
        for name, page in {"web/index.html": VIEWER, **PAGES}.items():
            with self.subTest(page=name):
                self.assertIn('<html lang="en">', page[:200])

    def test_every_canonical_beta_page_exposes_valid_json_ld(self):
        checked = 0
        for name, page in PAGES.items():
            if name in ("404.html", "chess.html"):
                continue
            canonical = re.search(r'<link rel="canonical" href="(https://civvis\.ai/[^"]*)">', page)
            if not canonical:
                continue
            checked += 1
            with self.subTest(page=name):
                block = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', page, re.S)
                self.assertIsNotNone(block, f"{name} is missing Schema.org JSON-LD metadata")
                doc = json.loads(block.group(1))
                self.assertEqual(doc.get("@context"), "https://schema.org")
                nodes = doc.get("@graph", [doc])
                self.assertTrue(any(node.get("url") == canonical.group(1) for node in nodes),
                                f"{name} JSON-LD should reference canonical URL {canonical.group(1)}")
        self.assertGreaterEqual(checked, 11)
        # The root simulator page (`web/index.html`) also exposes WebApplication JSON-LD.
        sim_ld = re.search(r'<script type="application/ld\+json">\s*(\{.*?\})\s*</script>', VIEWER, re.S)
        self.assertIsNotNone(sim_ld, "web/index.html is missing Schema.org JSON-LD metadata")
        sim_doc = json.loads(sim_ld.group(1))
        self.assertEqual(sim_doc.get("@context"), "https://schema.org")
        self.assertEqual(sim_doc.get("@type"), "WebApplication")
        self.assertEqual(sim_doc.get("url"), "https://civvis.ai/")
        self.assertTrue(sim_doc.get("isAccessibleForFree"))


if __name__ == "__main__":
    unittest.main()
