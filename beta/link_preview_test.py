#!/usr/bin/env python3
"""A link to any page of the site shows the page's name, its words and a picture.

    python3 beta/link_preview_test.py
"""

from __future__ import annotations

import contextlib
import io
import pathlib
import shutil
import tempfile
import unittest

import link_preview
from page_names_test import PAGES, meta

BETA = pathlib.Path(__file__).resolve().parent


class LinkPreview(unittest.TestCase):
    def setUp(self):
        self.lane = pathlib.Path(tempfile.mkdtemp(prefix="civvis-previews-"))
        self.addCleanup(shutil.rmtree, self.lane)
        for name, page in PAGES.items():
            (self.lane / name).write_text(page, encoding="utf-8")

    def give(self) -> dict[str, str]:
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(link_preview.main(self.lane), 0)
        return {path.name: path.read_text(encoding="utf-8") for path in self.lane.glob("*.html")}

    def test_every_page_with_an_address_gets_its_own_words_and_a_picture(self):
        given = self.give()
        addressed = [name for name, page in PAGES.items() if link_preview.ADDRESS.search(page)]
        self.assertGreater(len(addressed), 10)
        for name in addressed:
            with self.subTest(page=name):
                page = given[name]
                self.assertEqual(meta(page, "og:title"), meta(
                    '<meta name="t" content="%s">' % link_preview.TITLE.search(page)[1], "t"))
                self.assertEqual(meta(page, "og:description"), meta(page, "description"))
                self.assertEqual(meta(page, "twitter:card"), "summary_large_image")
                self.assertEqual(page.count("og:title"), 1)
                self.assertTrue((BETA / "assets" / meta(page, "og:image").rsplit("/", 1)[1]).is_file())
                self.assertLess(page.index("og:image"), page.index("</head>"))

    def test_a_page_s_own_tags_and_a_page_with_no_address_stay(self):
        given = self.give()
        self.assertEqual(given["landing.html"], PAGES["landing.html"])
        self.assertEqual(given["404.html"], PAGES["404.html"])

    def test_a_second_run_changes_nothing(self):
        self.assertEqual(self.give(), self.give())

    def test_a_lane_whose_pages_name_no_picture_is_published_as_it_is(self):
        # A pinned revision's pages can be older than the tags.
        (self.lane / "landing.html").unlink()
        self.assertEqual(self.give(), {name: page for name, page in PAGES.items() if name != "landing.html"})

    def test_the_publisher_runs_it_before_the_pages_are_made_small(self):
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        self.assertLess(publish.index("beta/link_preview.py"), publish.index("beta/cache_bust.py\""))


if __name__ == "__main__":
    unittest.main()
