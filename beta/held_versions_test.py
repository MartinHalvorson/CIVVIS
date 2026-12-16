#!/usr/bin/env python3
"""`beta/held_versions.py`: the list of what a lane holds, by version.

    python3 beta/held_versions_test.py

The list is what `beta/_worker.js` reads before it tells a browser to keep
a versioned file for a year, so these hold it to three things: it names
every file the Worker's rule can be asked of and no other, by the hash
`beta/cache_bust.py` gives the same bytes; `beta/publish.sh` writes it when
no such file changes again; and a lane whose pages ask for a version it
does not hold says so in the publish, and is published.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import cache_bust  # noqa: E402
import held_versions  # noqa: E402
from test_cache_bust import APP_JS, APP_JS_PAGE, SHIM  # noqa: E402


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


class Lane(unittest.TestCase):
    """A lane in a folder of its own, written file by file."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.lane = Path(folder.name) / "lane"
        self.lane.mkdir()

    def put(self, name: str, data: bytes = b"") -> Path:
        path = self.lane / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data or name.encode())
        return path

    def run_it(self, *args: str):
        said, failed = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(said), contextlib.redirect_stderr(failed):
            code = held_versions.main([*args] or [str(self.lane)])
        return code, said.getvalue(), failed.getvalue()


class WhatIsListedTests(Lane):
    def test_the_rule_is_the_workers(self):
        # Every address the Worker can tell a browser to keep, and no other.
        for name, listed in (
            ("civvis.wasm", True), ("shim.js", True), ("worker.js", True),
            ("assets/app.js", True), ("assets/feature-atlas.webp", True), ("assets/style.css", True),
            ("assets/openings/1704749316.json.gz", True), ("assets/engine-deltas/349e7f1641942979.bin.gz", True),
            ("home/assets/civvis-sim.webp", True), ("charts/general/assets/a.png", True),
            ("charts/general/page.js", True), ("assets/noextension", True),
            # The stored copies answer in a file's place and are no addresses.
            ("civvis.wasm.br", False), ("shim.js.br", False), ("assets/app.js.br", False),
            ("assets/openings/1704749316.json.br", False),
            # Nothing is kept of these, whatever they are asked with.
            ("civvis.wasm.gz", False), ("index.html", False), ("build.json", False), ("status.json", False),
            ("home/index.html", False), ("404.html", False), ("download/CIVVIS.zip", False),
            ("assets", False), ("xassets/a.png", False), ("home/assetsx/a.png", False), ("a.jsx", False),
            ("a.JS", False), ("civvis.wasm2", False),
            # The list itself, and the Worker, which is no file of the site.
            ("versions.json", False), ("_worker.js", False),
        ):
            with self.subTest(name=name):
                self.assertIs(held_versions.versioned(name), listed)

    def test_a_name_that_ends_in_js_without_its_dot_is_no_script(self):
        # The Worker's test is `.js`, dot and all.
        for name in ("bundlejs", "home/notjs", "civviswasm"):
            with self.subTest(name=name):
                self.assertIs(held_versions.versioned(name), False)

    def test_the_worker_still_has_the_rule_this_one_copies(self):
        # `versioned` is the Worker's three tests, of an address inside its
        # lane. A Worker that keeps another kind of file needs it listed.
        worker = (HERE / "_worker.js").read_text(encoding="utf-8")
        self.assertIn(
            '  const buildFile = path.endsWith(".js") || path.endsWith(".wasm") || path.includes("/assets/");\n'
            '  const versionedBuildFile = url.searchParams.has("v") && buildFile;\n', worker)
        self.assertIn("`${lane}/versions.json`", worker)
        self.assertEqual(held_versions.NAME, "versions.json")
        # And the fewest digits a version is asked by is the Worker's fewest.
        self.assertIn("const VERSION = /^[0-9a-f]{%d,64}$/;" % held_versions.LEAST_DIGITS, worker)

    def test_a_file_is_listed_by_the_hash_of_its_bytes(self):
        self.put("civvis.wasm", b"\0asm engine")
        self.put("assets/app.js", b"renderer")
        self.put("home/assets/art.webp", b"art")
        self.put("index.html", b"<!doctype html>")
        self.put("assets/app.js.br", b"copy")
        self.assertEqual(held_versions.held(self.lane), {
            "assets/app.js": sha(b"renderer"),
            "civvis.wasm": sha(b"\0asm engine"),
            "home/assets/art.webp": sha(b"art"),
        })

    def test_it_is_the_version_the_pages_ask_by(self):
        # cache_bust.py writes `?v=` from the same bytes: one hash, or the
        # Worker would keep nothing.
        path = self.put("assets/app.js", b"renderer of some length")
        self.assertEqual(held_versions.held(self.lane)["assets/app.js"], cache_bust.content_version(path))

    def test_a_folder_is_not_a_file_and_an_empty_lane_holds_nothing(self):
        (self.lane / "assets" / "openings.js").mkdir(parents=True)
        self.assertEqual(held_versions.held(self.lane), {})

    def test_an_empty_file_is_listed(self):
        path = self.lane / "assets" / "empty.css"
        path.parent.mkdir()
        path.write_bytes(b"")
        self.assertEqual(held_versions.held(self.lane), {"assets/empty.css": sha(b"")})

    def test_the_other_lane_is_not_this_lanes(self):
        # A lane is listed where publish.sh built it, alone. Were the head
        # lane inside it, as it is in the assembled site, its files would be
        # this lane's under `test/`, which no address of this lane is asked by:
        # the Worker reads an address under /test of the head lane's list.
        self.put("assets/app.js", b"stable")
        self.put("test/assets/app.js", b"head")
        listed = held_versions.held(self.lane)
        self.assertEqual(listed["assets/app.js"], sha(b"stable"))
        self.assertEqual(held_versions.held(self.lane / "test"), {"assets/app.js": sha(b"head")})


class TheFileTests(Lane):
    def test_it_writes_the_list_at_the_lanes_root(self):
        self.put("shim.js", b"shim")
        self.put("assets/b.js", b"b")
        self.put("assets/a.js", b"a")
        code, said, failed = self.run_it()
        self.assertEqual((code, failed), (0, ""))
        text = (self.lane / "versions.json").read_text(encoding="utf-8")
        # One line, no spaces, in the order of the names: the same lane is
        # the same file, byte for byte.
        self.assertEqual(text, '{"assets/a.js":"%s","assets/b.js":"%s","shim.js":"%s"}\n' % (sha(b"a"), sha(b"b"), sha(b"shim")))
        self.assertEqual(said, "  versions    3 files a versioned address can name, in versions.json\n")

    def test_a_second_run_writes_the_same_file(self):
        self.put("shim.js", b"shim")
        self.run_it()
        first = (self.lane / "versions.json").read_bytes()
        self.run_it()
        self.assertEqual((self.lane / "versions.json").read_bytes(), first)
        self.assertNotIn("versions.json", json.loads(first))

    def test_a_changed_file_changes_its_line_alone(self):
        self.put("shim.js", b"shim")
        self.put("worker.js", b"worker")
        self.run_it()
        before = json.loads((self.lane / "versions.json").read_text())
        self.put("shim.js", b"another shim")
        self.run_it()
        after = json.loads((self.lane / "versions.json").read_text())
        self.assertEqual(after["worker.js"], before["worker.js"])
        self.assertEqual(after["shim.js"], sha(b"another shim"))
        self.assertNotEqual(after["shim.js"], before["shim.js"])

    def test_a_lane_that_is_not_there_is_an_error(self):
        code, said, failed = self.run_it(str(self.lane / "nowhere"))
        self.assertEqual((code, said), (1, ""))
        self.assertIn("is not a folder", failed)
        self.assertFalse((self.lane / "nowhere").exists())

    def test_a_file_is_no_lane(self):
        path = self.put("shim.js", b"shim")
        code, _, failed = self.run_it(str(path))
        self.assertEqual(code, 1)
        self.assertIn("is not a folder", failed)

    def test_the_list_is_in_the_order_of_the_names(self):
        # As strings: `assets.js` before `assets/a.js` ("." before "/"),
        # where a walk of the folders would have the folder's files first.
        self.put("assets.js", b"one")
        self.put("assets/a.js", b"two")
        self.run_it()
        text = (self.lane / "versions.json").read_text(encoding="utf-8")
        self.assertLess(text.index('"assets.js"'), text.index('"assets/a.js"'))


class StrangersTests(Lane):
    """A `?v=` that is not the version of the file it names is kept by no
    browser: said in the publish, which goes on."""

    def lines(self):
        return held_versions.strangers(self.lane, held_versions.held(self.lane))

    def test_a_page_that_asks_by_the_versions_held_says_nothing(self):
        self.put("civvis.wasm", b"engine")
        self.put("assets/app.js", b"app")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script><link href="civvis.wasm?v=%s">'
                                % (sha(b"app"), sha(b"engine"))).encode())
        self.assertEqual(self.lines(), [])

    def test_a_version_that_is_not_the_files_is_said(self):
        self.put("assets/app.js", b"app")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script>' % sha(b"older app")).encode())
        self.assertEqual(self.lines(), [
            "index.html asks for assets/app.js by %s, which is not the version of a file the lane holds" % sha(b"older app")[:16]])

    def test_a_file_that_is_not_there_is_said(self):
        self.put("index.html", ('<img src="assets/gone.webp?v=%s">' % sha(b"gone")).encode())
        self.assertEqual(len(self.lines()), 1)
        self.assertIn("assets/gone.webp", self.lines()[0])

    def test_sixteen_digits_are_a_version(self):
        self.put("assets/openings/7.json.gz", b"world")
        self.put("shim.js", ('const bank={"7":"assets/openings/7.json.gz?v=%s"}' % sha(b"world")[:16]).encode())
        self.assertEqual(self.lines(), [])
        self.put("shim.js", ('const bank={"7":"assets/openings/7.json.gz?v=%s"}' % sha(b"another")[:16]).encode())
        self.assertEqual(len(self.lines()), 1)

    def test_fewer_digits_are_none_and_are_left_alone(self):
        # A YouTube address is `watch?v=<id>`, and a hand-written `?v=2` is
        # nobody's hash: neither is a reference to a file of the lane.
        self.put("assets/app.js", b"app")
        self.put("index.html", b'<a href="https://www.youtube.com/watch?v=dQw4w9WgXcQ">x</a><script src="assets/app.js?v=2"></script>'
                               b'<script src="assets/app.js?v=0123456789abcde"></script>')
        self.assertEqual(self.lines(), [])

    def test_a_page_in_a_folder_names_its_files_from_there(self):
        self.put("home/assets/art.webp", b"art")
        self.put("assets/app.js", b"app")
        self.put("home/index.html", ('<img src="assets/art.webp?v=%s"><script src="../assets/app.js?v=%s"></script>'
                                     % (sha(b"art"), sha(b"app"))).encode())
        self.assertEqual(self.lines(), [])

    def test_a_script_names_its_files_as_the_page_that_loads_it_does(self):
        # assets/app.js is loaded by the lane's page, and its addresses are
        # read from the page's.
        self.put("assets/atlas.webp", b"atlas")
        self.put("assets/app.js", ('const atlas="assets/atlas.webp?v=%s";' % sha(b"atlas")).encode())
        self.assertEqual(self.lines(), [])

    def test_an_address_out_of_the_lane_is_not_held(self):
        self.put("index.html", ('<script src="../../elsewhere.js?v=%s"></script>' % sha(b"x")).encode())
        self.assertEqual(len(self.lines()), 1)

    def test_the_same_reference_is_said_once_a_file(self):
        wrong = sha(b"wrong")
        self.put("index.html", ('<img src="assets/a.webp?v=%s"><img src="assets/a.webp?v=%s">' % (wrong, wrong)).encode())
        self.put("home/index.html", ('<img src="assets/a.webp?v=%s">' % wrong).encode())
        self.assertEqual([line.split(" asks ")[0] for line in self.lines()], ["home/index.html", "index.html"])

    def test_text_that_is_no_text_is_read_past(self):
        self.put("assets/app.js", b"\xff\xfe\x00 not utf-8 \xc3\x28")
        self.assertEqual(self.lines(), [])

    def test_the_publish_is_told_and_goes_on(self):
        self.put("assets/app.js", b"app")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script>' % sha(b"older app")).encode())
        code, said, failed = self.run_it()
        self.assertEqual((code, failed), (0, ""))
        self.assertIn("::warning title=A version that names no file here::index.html asks for assets/app.js by ", said)
        self.assertIn("no cache keeps it, and it is downloaded on every visit", said)
        self.assertEqual(json.loads((self.lane / "versions.json").read_text()), {"assets/app.js": sha(b"app")})

    def test_every_way_a_page_quotes_an_address_is_read(self):
        # In single quotes, in a template, in a style's `url(`, and a name
        # with a hyphen in it.
        wrong = sha(b"another atlas")
        self.put("assets/feature-atlas.webp", b"atlas")
        self.put("assets/one.webp", b"one")
        self.put("assets/app.js", ("const a = 'assets/one.webp?v=%s';\nconst b = `assets/one.webp?v=%s`;\n"
                                   'const c = "assets/feature-atlas.webp?v=%s";\n' % (wrong, wrong[::-1], sha(b"other"))).encode())
        self.put("index.html", ('<style>.x{background:url(assets/one.webp?v=%s)}</style>' % sha(b"third")).encode())
        said = sorted(line.split(" asks for ")[1].split(" by ")[0] + "@" + line.split(" asks for ")[0] for line in self.lines())
        self.assertEqual(said, ["assets/feature-atlas.webp@assets/app.js", "assets/one.webp@assets/app.js",
                                "assets/one.webp@assets/app.js", "assets/one.webp@index.html"])

    def test_what_is_no_version_is_left_alone(self):
        # More than sixty-four digits, capitals, and a `v` that is no query's
        # first: none is a version a page asks by.
        self.put("assets/app.js", b"app")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script>'
                                '<script src="assets/app.js?v=%s"></script>'
                                '<script src="assets/app.js&v=%s"></script>'
                                % ("ab" * 32 + "c", sha(b"x").upper(), sha(b"y"))).encode())
        self.assertEqual(self.lines(), [])

    def test_an_address_from_the_sites_root_is_left_alone(self):
        # The lanes name their files relative to the page; an address from
        # the root of the site is no file of this lane's to judge.
        self.put("assets/app.js", b"app")
        self.put("index.html", ('<script src="/assets/app.js?v=%s"></script>' % sha(b"older")).encode())
        self.assertEqual(self.lines(), [])

    def test_only_pages_and_scripts_are_read_and_a_folder_is_no_page(self):
        # A folder named like a script or a page is passed by, and so is
        # every file that is not a page or a script, whatever bytes it has.
        (self.lane / "assets" / "openings.js").mkdir(parents=True)
        (self.lane / "old.html").mkdir()
        wrong = ('"assets/app.js?v=%s"' % sha(b"older")).encode()
        self.put("assets/app.js", b"app")
        self.put("assets/style.css", b"a{background:url(" + wrong + b")}")
        self.put("assets/atlas.webp", b"RIFF" + wrong)
        self.assertEqual(self.lines(), [])
        code, said, failed = self.run_it()
        self.assertEqual((code, failed), (0, ""))
        self.assertNotIn("::warning", said)

    def test_a_page_in_any_folder_names_its_files_from_there(self):
        # Not only home/: a page of Charts/ has its own assets/ beside it.
        self.put("charts/general/assets/figure.png", b"figure")
        self.put("assets/figure.png", b"another figure")
        self.put("charts/general/index.html", ('<img src="assets/figure.png?v=%s">' % sha(b"figure")).encode())
        self.assertEqual(self.lines(), [])

    def test_a_script_names_its_files_as_the_home_page_does(self):
        # A script of the lane's assets/ that the landing page loads names
        # the landing page's pictures from home/.
        self.put("home/assets/civvis-sim.webp", b"sim")
        self.put("assets/landing.js", ('const sim = "assets/civvis-sim.webp?v=%s";' % sha(b"sim")).encode())
        self.assertEqual(self.lines(), [])

    def test_a_version_is_the_beginning_of_the_one_held(self):
        # Sixteen digits from inside the version held, or the first sixteen
        # of it and then others: neither is the version of the file.
        held = sha(b"art")
        self.put("assets/art.webp", b"art")
        for version in (held[20:36], held[:16] + ("0" if held[16] != "0" else "1") * 48):
            with self.subTest(version=version):
                self.put("index.html", ('<img src="assets/art.webp?v=%s">' % version).encode())
                self.assertEqual(len(self.lines()), 1)

    def test_a_lane_as_cache_bust_leaves_it_has_no_stranger(self):
        # The real writer of versions, on the lane its own tests version.
        self.put("civvis.wasm", b"wasm-v1")
        self.put("worker.js", b"worker-v1\n")
        self.put("shim.js", SHIM.encode())
        self.put("assets/app.js", APP_JS.encode())
        self.put("assets/atlas.webp", b"atlas-v1")
        self.put("assets/second.webp", b"atlas-v2")
        self.put("index.html", APP_JS_PAGE.encode())
        cache_bust.version_lane(self.lane)
        code, said, _ = self.run_it()
        self.assertEqual(code, 0)
        self.assertNotIn("::warning", said)
        listed = json.loads((self.lane / "versions.json").read_text())
        asked = {}
        for name in ("index.html", "shim.js", "assets/app.js"):
            asked.update(re.findall(r"""["']([a-z./]+)\?v=([0-9a-f]{64})["']""", (self.lane / name).read_text()))
        # Every file the lane has is asked for by a version, and each is the
        # version the list holds of it.
        self.assertEqual(asked, listed)
        self.assertEqual(sorted(listed), ["assets/app.js", "assets/atlas.webp", "assets/second.webp",
                                          "civvis.wasm", "shim.js", "worker.js"])
        # A file changed after the list was written is a stranger to it.
        self.put("assets/atlas.webp", b"atlas-v3")
        self.assertEqual(len(held_versions.strangers(self.lane, listed)), 0)  # the list given is the one read against
        self.assertEqual(len(self.lines()), 1)
        self.assertIn("assets/app.js asks for assets/atlas.webp by ", self.lines()[0])


class AskedForTests(Lane):
    """What a visit asks a lane for by version: each address, as a cache
    knows it. `beta/live_check.py` asks the live site for these."""

    def asked(self, apart=()):
        return held_versions.asked_for(self.lane, held_versions.held(self.lane), apart)

    def test_each_address_once_in_order_with_the_version_as_written(self):
        self.put("assets/app.js", b"app")
        self.put("assets/art.webp", b"art")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script><img src="assets/art.webp?v=%s">'
                                '<img src="assets/art.webp?v=%s">' % (sha(b"app"), sha(b"art"), sha(b"art"))).encode())
        self.put("about.html", ('<script src="assets/app.js?v=%s"></script>' % sha(b"app")).encode())
        self.assertEqual(self.asked(), [("assets/app.js", sha(b"app")), ("assets/art.webp", sha(b"art"))])

    def test_an_address_is_its_version_too(self):
        # Sixteen digits and sixty-four are two addresses to a cache.
        self.put("assets/bank.json.gz", b"bank")
        self.put("index.html", ('<a href="assets/bank.json.gz?v=%s"></a><a href="assets/bank.json.gz?v=%s"></a>'
                                % (sha(b"bank"), sha(b"bank")[:16])).encode())
        self.assertEqual(self.asked(), [("assets/bank.json.gz", sha(b"bank")[:16]), ("assets/bank.json.gz", sha(b"bank"))])

    def test_a_version_the_lane_does_not_hold_is_not_asked_for(self):
        self.put("assets/app.js", b"app")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script><script src="assets/gone.js?v=%s"></script>'
                                % (sha(b"older"), sha(b"gone"))).encode())
        self.assertEqual(self.asked(), [])
        self.assertEqual(len(held_versions.strangers(self.lane, held_versions.held(self.lane))), 2)

    def test_the_address_is_where_the_file_is(self):
        # Named from the page's own folder, from the lane's root by a
        # script, and from home/ by a script the landing page loads.
        self.put("charts/general/assets/figure.png", b"figure")
        self.put("charts/general/index.html", ('<img src="assets/figure.png?v=%s">' % sha(b"figure")).encode())
        self.put("assets/atlas.webp", b"atlas")
        self.put("home/assets/sim.webp", b"sim")
        self.put("assets/landing.js", ('const a = "assets/atlas.webp?v=%s", b = "assets/sim.webp?v=%s";'
                                       % (sha(b"atlas"), sha(b"sim"))).encode())
        landing = (self.lane / "assets" / "landing.js").read_bytes()
        self.put("home/index.html", ('<script src="../assets/landing.js?v=%s"></script>' % sha(landing)).encode())
        self.assertEqual(self.asked(), [("assets/atlas.webp", sha(b"atlas")), ("assets/landing.js", sha(landing)),
                                        ("charts/general/assets/figure.png", sha(b"figure")), ("home/assets/sim.webp", sha(b"sim"))])

    def test_a_folder_that_is_another_lane_is_no_part_of_this_one(self):
        # The tree a publish uploads has the head lane as a folder of the
        # stable one: its pages are not read as this lane's, and its files
        # are not this lane's to be asked for.
        self.put("assets/app.js", b"app")
        self.put("assets/new.js", b"new")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script><script src="test/assets/only.js?v=%s"></script>'
                                % (sha(b"app"), sha(b"only"))).encode())
        self.put("test/assets/only.js", b"only")
        self.put("test/index.html", ('<script src="../assets/new.js?v=%s"></script><script src="assets/only.js?v=%s"></script>'
                                     % (sha(b"new"), sha(b"only"))).encode())
        self.assertEqual(self.asked(), [("assets/app.js", sha(b"app")), ("assets/new.js", sha(b"new")),
                                        ("test/assets/only.js", sha(b"only"))])
        self.assertEqual(self.asked(apart=["test"]), [("assets/app.js", sha(b"app"))])
        self.assertEqual(self.asked(apart=["tes"]), self.asked())
        # A file named like the folder is a file.
        self.put("test.js", b"t")
        self.put("about.html", ('<script src="test.js?v=%s"></script>' % sha(b"t")).encode())
        self.assertIn(("test.js", sha(b"t")), self.asked(apart=["test"]))

    def test_what_a_reference_is_read_as(self):
        self.put("assets/app.js", b"app")
        self.put("home/index.html", ('<script src="../assets/app.js?v=%s"></script><script src="../assets/app.js?v=%s"></script>'
                                     % (sha(b"app"), sha(b"app"))).encode())
        # A page's, from where the page is; a script's, from where the
        # script is, from the lane's root and from home/.
        self.assertEqual(list(held_versions.references(self.lane)),
                         [("home/index.html", "../assets/app.js", sha(b"app"), ["assets/app.js"])])
        self.assertEqual(list(held_versions.references(self.lane, ["home"])), [])
        self.put("charts/chart.js", ('const art = "assets/art.webp?v=%s";' % sha(b"art")).encode())
        self.assertEqual(list(held_versions.references(self.lane, ["home"])),
                         [("charts/chart.js", "assets/art.webp", sha(b"art"),
                           ["charts/assets/art.webp", "assets/art.webp", "home/assets/art.webp"])])

    def test_a_page_names_its_files_from_its_own_folder_alone(self):
        # A browser reads a page's addresses from where the page is. A page
        # of Charts/ that names the lane's own assets/ as the front page
        # does asks for a file that is not there: said in the publish, and
        # not asked of the site as if it were the lane's file.
        self.put("assets/app.js", b"app")
        self.put("charts/general/index.html", ('<script src="assets/app.js?v=%s"></script>' % sha(b"app")).encode())
        self.assertEqual(self.asked(), [])
        self.assertEqual(held_versions.strangers(self.lane, held_versions.held(self.lane)),
                         ["charts/general/index.html asks for assets/app.js by %s, which is not the version of a file "
                          "the lane holds" % sha(b"app")[:16]])
        self.put("charts/general/index.html", ('<script src="../../assets/app.js?v=%s"></script>' % sha(b"app")).encode())
        self.assertEqual(self.asked(), [("assets/app.js", sha(b"app"))])
        self.assertEqual(held_versions.strangers(self.lane, held_versions.held(self.lane)), [])

    def test_a_reference_after_one_written_twice_is_read(self):
        self.put("assets/app.js", b"app")
        self.put("assets/art.webp", b"art")
        self.put("index.html", ('<script src="assets/app.js?v=%s"></script><script src="assets/app.js?v=%s"></script>'
                                '<img src="assets/art.webp?v=%s">' % (sha(b"app"), sha(b"app"), sha(b"art"))).encode())
        self.assertEqual(self.asked(), [("assets/app.js", sha(b"app")), ("assets/art.webp", sha(b"art"))])

    def test_a_page_s_own_folder_comes_first(self):
        # Where the same bytes are at two places a name can mean, the one a
        # browser asks: the page's own folder, and once.
        self.put("assets/a.png", b"same")
        self.put("charts/x/assets/a.png", b"same")
        self.put("charts/x/index.html", ('<img src="assets/a.png?v=%s">' % sha(b"same")).encode())
        self.assertEqual(self.asked(), [("charts/x/assets/a.png", sha(b"same"))])

    def test_with_nothing_apart_every_folder_is_the_lane_s(self):
        self.put("test/assets/only.js", b"only")
        self.put("test/index.html", ('<script src="assets/only.js?v=%s"></script>' % sha(b"only")).encode())
        listed = held_versions.held(self.lane)
        self.assertEqual(held_versions.asked_for(self.lane, listed), [("test/assets/only.js", sha(b"only"))])
        self.assertEqual([written_in for written_in, *_ in held_versions.references(self.lane)], ["test/index.html"])


class WhenItIsWrittenTests(unittest.TestCase):
    """`beta/publish.sh` writes the list when no file it names changes again."""

    def setUp(self):
        self.script = (HERE / "publish.sh").read_text(encoding="utf-8")
        self.step = 'python3 "$repo_root/beta/held_versions.py" "$out"'
        self.assertEqual(self.script.count(self.step), 1)
        self.at = self.script.index(self.step)

    def test_after_everything_that_writes_a_versioned_file(self):
        for writer in ('"$repo_root/beta/cache_bust.py" "$out"', '"$repo_root/beta/bake_openings.mjs" "$out"',
                       '"$repo_root/beta/engine_delta.mjs" "$out"', '"$repo_root/beta/minify_html.py" "$out"',
                       "esbuild", 'brotli -q 11 --lgwin=24 -f -o "$file.br" "$file"',
                       'gzip -9 -n -c "$out/civvis.wasm" > "$out/civvis.wasm.gz"'):
            with self.subTest(writer=writer):
                self.assertIn(writer, self.script)
                self.assertLess(self.script.rindex(writer), self.at, f"{writer} runs after the list is written")

    def test_nothing_after_it_writes_a_file_it_names(self):
        # What is written into the lane after the list: each by its name.
        after = self.script[self.at:]
        written = set(re.findall(r'(?:>|\bmv\s+\S+|\bcp\s+\S+|-o)\s+"\$out/([^"$]+)"', after))
        self.assertIn("build.json", written)  # the test reads what it thinks it reads
        for name in sorted(written):
            with self.subTest(name=name):
                self.assertFalse(held_versions.versioned(name), f"publish.sh writes {name} after versions.json lists it")
        # And no tool that rewrites the lane's files runs again.
        for tool in ("cache_bust.py", "bake_openings.mjs", "engine_delta.mjs", "minify_html.py", "esbuild"):
            self.assertNotIn(tool, "\n".join(line for line in after.splitlines() if not line.lstrip().startswith("#")))

    def test_a_failure_costs_what_the_list_says_and_not_the_publish(self):
        step = self.script[self.at:self.script.index("\n}\n", self.at)]
        self.assertTrue(step.startswith(self.step + " || {\n"))
        # An empty list, and not no list: a lane with no file there is read
        # the file Pages kept of the lane before it.
        self.assertIn("""printf '{}\\n' > "$out/versions.json\"""", step)
        self.assertNotIn("rm ", step)
        self.assertIn("::warning title=No list of what the lane holds::", step)
        self.assertNotIn("exit", step)

    def test_no_visitor_downloads_it(self):
        # The Worker reads the list where it runs. It is no file of the game
        # page: it has no brotli copy and no part in the download's size.
        begins = self.script.index("viewer_files() {")
        viewer = self.script[begins:self.script.index("\n}\n", begins)]
        self.assertIn('"$out/civvis.wasm" "$out/index.html" "$out/shim.js" "$out/worker.js" "$out/assets"', viewer)
        self.assertNotIn("versions.json", viewer)
        self.assertNotIn('find "$out" ', viewer)


if __name__ == "__main__":
    unittest.main()
