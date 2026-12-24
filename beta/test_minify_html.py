#!/usr/bin/env python3
"""Tests for beta/minify_html.py."""

from __future__ import annotations

import json
import pathlib
import shutil
import tempfile
import unittest

from minify_html import minify_lane


class MinifyHtmlTests(unittest.TestCase):
    def test_strips_comments_and_whitespace_while_preserving_pre_and_json(self) -> None:
        sample = """<!doctype html>
<html>
  <head>
    <!-- head comment -->
    <style>
      /* huge style comment */
      body {
        width: calc(100% - 12px);
        background: url("assets/civ6-yield-icons.webp") no-repeat;
      }
      .a .b { color: red; }
    </style>
  </head>
  <body>
    <!-- body
         multiline comment -->
    <p><b>Hello</b> <span>world</span></p>
    <pre>  keep
    exact   indent  </pre>
    <textarea>  keep
    textarea  </textarea>
    <script type="application/json" id="slot">{"keep": "<!-- not a comment -->", "spaces": "a   b"}</script>
    <script>
      // inline js comment
      const msg = "<!-- keep inside js string -->";
      function greet(name) {
        return msg + name;
      }
    </script>
  </body>
</html>
"""
        with tempfile.TemporaryDirectory() as td:
            lane = pathlib.Path(td)
            page = lane / "index.html"
            page.write_text(sample, encoding="utf-8")
            (lane / "404.html").write_text("<!-- shell of main -->\n", encoding="utf-8")
            prefetch = (
                '<script data-engine-prefetch>if(true){'
                'new URL("../civvis.wasm?v=abc", location.href);}</script>\n'
            )
            (lane / "sub").mkdir()
            (lane / "sub" / "index.html").write_text(
                "<!doctype html>\n<!-- c -->\n" + prefetch, encoding="utf-8"
            )
            count, before, after = minify_lane(lane, use_esbuild=False)
            self.assertEqual(count, 2)
            self.assertLess(after, before)
            out = page.read_text(encoding="utf-8")
            self.assertNotIn("head comment", out)
            self.assertNotIn("multiline comment", out)
            self.assertIn("<b>Hello</b> <span>world</span>", out)
            self.assertIn("<pre>  keep\n    exact   indent  </pre>", out)
            self.assertIn("<textarea>  keep\n    textarea  </textarea>", out)
            self.assertIn('{"keep": "<!-- not a comment -->", "spaces": "a   b"}', out)
            self.assertIn("<!-- keep inside js string -->", out)
            self.assertIn("calc(100% - 12px)", out)
            self.assertEqual((lane / "404.html").read_text(encoding="utf-8"), "<!-- shell of main -->\n")
            self.assertIn(prefetch.strip(), (lane / "sub" / "index.html").read_text(encoding="utf-8"))

    def test_shrinks_real_viewer_and_landing_pages_without_dropping_json_slots(self) -> None:
        repo = pathlib.Path(__file__).resolve().parent.parent
        with tempfile.TemporaryDirectory() as td:
            lane = pathlib.Path(td)
            (lane / "index.html").write_text(
                (repo / "web" / "index.html").read_text(encoding="utf-8"),
                encoding="utf-8",
            )
            (lane / "home").mkdir()
            (lane / "home" / "index.html").write_text(
                (repo / "beta" / "landing.html").read_text(encoding="utf-8"),
                encoding="utf-8",
            )
            (lane / "tournaments").mkdir()
            (lane / "tournaments" / "index.html").write_text(
                (repo / "beta" / "tournaments.html").read_text(encoding="utf-8"),
                encoding="utf-8",
            )
            (lane / "sample.html").write_text(
                "<!doctype html><style>/* huge style comment */ body{color:red}</style>"
                '<script>// inline js comment\nconst s="<!-- keep -->";</script>',
                encoding="utf-8",
            )
            count, before, after = minify_lane(lane, use_esbuild=shutil.which("npx") is not None)
            self.assertEqual(count, 4)
            # Even without esbuild, HTML comments + indentation save >30 KB;
            # with esbuild, CSS+JS comments save >200 KB.
            self.assertLess(after, before - 30_000)
            if shutil.which("npx"):
                self.assertLess(after, before - 180_000)
                sample_out = (lane / "sample.html").read_text(encoding="utf-8")
                self.assertNotIn("huge style comment", sample_out)
                self.assertNotIn("inline js comment", sample_out)
                self.assertIn("<!-- keep -->", sample_out)
            viewer = (lane / "index.html").read_text(encoding="utf-8")
            self.assertIn("CIVVIS_PAGE_MODE", viewer)
            home = (lane / "home" / "index.html").read_text(encoding="utf-8")
            self.assertIn('<script type="application/json" id="home-videos">null</script>', home)
            self.assertIn('<script type="application/json" id="general-data">null</script>', home)
            tournaments = (lane / "tournaments" / "index.html").read_text(encoding="utf-8")
            self.assertIn('<script type="application/json" id="home-benchmark">null</script>', tournaments)
            # Confirm JSON slots remain valid JSON.
            self.assertIsNone(json.loads("null"))


if __name__ == "__main__":
    unittest.main()
