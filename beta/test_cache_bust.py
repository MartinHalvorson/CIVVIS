#!/usr/bin/env python3
from __future__ import annotations

import hashlib
import pathlib
import shutil
import subprocess
import tempfile
import unittest

import json
import re

from cache_bust import content_version, version_lane


SHIM = """(function () {
  const here = new URL(".", document.currentScript.src);
  const WASM_URL = new URL("civvis.wasm", here).href;
  const WORKER_URL = new URL("worker.js", here).href;
})();
"""

PAGE = """<!doctype html><html><head>
<link rel="preload" href="civvis.wasm" as="fetch" type="application/wasm">
<script src="shim.js"></script>
</head><body><script>
const atlas = "assets/atlas.webp";
const second = 'assets/second.webp';
</script></body></html>
"""


APP_JS_PAGE = """<!doctype html><html><head>
<link rel="preload" href="civvis.wasm" as="fetch" type="application/wasm">
<script src="shim.js"></script>
</head><body><script src="assets/app.js"></script></body></html>
"""

APP_JS = """const atlas = "assets/atlas.webp";
const second = 'assets/second.webp';
"""


class CacheBustTests(unittest.TestCase):
    # The plain lane models a revision from before the viewer's script moved
    # into assets/app.js (#1289) — its atlas references live inline in the
    # page. The stable lane is routinely pinned to such a revision, so both
    # shapes must stay publishable.
    def make_lane(self, root: pathlib.Path) -> pathlib.Path:
        lane = root / "lane"
        (lane / "assets").mkdir(parents=True)
        (lane / "index.html").write_text(PAGE, encoding="utf-8")
        (lane / "shim.js").write_text(SHIM, encoding="utf-8")
        (lane / "worker.js").write_text("worker-v1\n", encoding="utf-8")
        (lane / "civvis.wasm").write_bytes(b"wasm-v1")
        (lane / "assets" / "atlas.webp").write_bytes(b"atlas-v1")
        (lane / "assets" / "second.webp").write_bytes(b"atlas-v2")
        return lane

    def make_app_js_lane(self, root: pathlib.Path) -> pathlib.Path:
        lane = self.make_lane(root)
        (lane / "index.html").write_text(APP_JS_PAGE, encoding="utf-8")
        (lane / "assets" / "app.js").write_text(APP_JS, encoding="utf-8")
        return lane

    def test_versions_the_atlases_inside_the_viewer_script(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_app_js_lane(pathlib.Path(directory))
            atlas_version = content_version(lane / "assets" / "atlas.webp")
            second_version = content_version(lane / "assets" / "second.webp")

            version_lane(lane)

            appjs = (lane / "assets" / "app.js").read_text(encoding="utf-8")
            self.assertIn(f'"assets/atlas.webp?v={atlas_version}"', appjs)
            self.assertIn(f"'assets/second.webp?v={second_version}'", appjs)
            # The page requests the script by the hash of its rewritten bytes,
            # so an atlas change rolls the script's URL too.
            page = (lane / "index.html").read_text(encoding="utf-8")
            rewritten_version = content_version(lane / "assets" / "app.js")
            self.assertIn(f'src="assets/app.js?v={rewritten_version}"', page)

    def test_versions_every_build_dependency_by_its_content(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            wasm_version = content_version(lane / "civvis.wasm")
            worker_version = content_version(lane / "worker.js")
            atlas_version = content_version(lane / "assets" / "atlas.webp")
            second_version = content_version(lane / "assets" / "second.webp")

            version_lane(lane)

            shim = (lane / "shim.js").read_text(encoding="utf-8")
            self.assertIn(f'civvis.wasm?v={wasm_version}', shim)
            self.assertIn(f'worker.js?v={worker_version}', shim)
            shim_version = content_version(lane / "shim.js")

            page = (lane / "index.html").read_text(encoding="utf-8")
            self.assertIn(f'href="civvis.wasm?v={wasm_version}"', page)
            self.assertIn(f'src="shim.js?v={shim_version}"', page)
            self.assertIn(f'"assets/atlas.webp?v={atlas_version}"', page)
            self.assertIn(f"'assets/second.webp?v={second_version}'", page)

    def test_dependency_change_rolls_the_generated_shim_url(self) -> None:
        with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second:
            first_lane = self.make_lane(pathlib.Path(first))
            second_lane = self.make_lane(pathlib.Path(second))
            (second_lane / "worker.js").write_text("worker-v2\n", encoding="utf-8")

            version_lane(first_lane)
            version_lane(second_lane)

            first_page = (first_lane / "index.html").read_text(encoding="utf-8")
            second_page = (second_lane / "index.html").read_text(encoding="utf-8")
            self.assertNotEqual(first_page, second_page)
            self.assertNotEqual(
                content_version(first_lane / "shim.js"),
                content_version(second_lane / "shim.js"),
            )

    def test_versions_the_landing_photographs_and_replaces_stale_hand_hashes(self) -> None:
        # The lane is the whole unit: home/index.html's photographs are
        # versioned by the same pass as the viewer, resolved against the
        # page's own directory. A reference that already carries a ?v= — an
        # older pinned revision's hand-written hash — is re-derived from the
        # actual bytes rather than trusted.
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            (lane / "home" / "assets").mkdir(parents=True)
            (lane / "home" / "assets" / "photo.jpg").write_bytes(b"photo-v1")
            (lane / "home" / "assets" / "plain.jpg").write_bytes(b"photo-v2")
            (lane / "home" / "index.html").write_text(
                '<img src="assets/photo.jpg?v=deadbeef"><img src="assets/plain.jpg">',
                encoding="utf-8",
            )
            photo_version = content_version(lane / "home" / "assets" / "photo.jpg")
            plain_version = content_version(lane / "home" / "assets" / "plain.jpg")

            version_lane(lane)

            landing = (lane / "home" / "index.html").read_text(encoding="utf-8")
            self.assertIn(f'src="assets/photo.jpg?v={photo_version}"', landing)
            self.assertIn(f'src="assets/plain.jpg?v={plain_version}"', landing)
            self.assertNotIn("deadbeef", landing)

    def test_a_lane_without_extra_pages_still_versions(self) -> None:
        # publish.sh always emits home/ and download/, but the versioner keeps
        # accepting a bare viewer lane — the shape its own older tests build.
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            version_lane(lane)
            page = (lane / "index.html").read_text(encoding="utf-8")
            self.assertIn("?v=", page)

    def test_a_page_that_does_not_ask_for_the_engine_still_versions(self) -> None:
        # The page as publish.sh writes it now: the shim starts the engine's
        # thread and that asks for the engine, so the page names it nowhere.
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            page_path = lane / "index.html"
            page_path.write_text(
                page_path.read_text(encoding="utf-8").replace(
                    '<link rel="preload" href="civvis.wasm" as="fetch" type="application/wasm">\n', ""),
                encoding="utf-8")
            version_lane(lane)
            page = page_path.read_text(encoding="utf-8")
            self.assertNotIn("civvis.wasm", page)
            self.assertIn(f'src="shim.js?v={content_version(lane / "shim.js")}"', page)
            # The engine's address is still made from its bytes, where it is asked for.
            self.assertIn(f'civvis.wasm?v={content_version(lane / "civvis.wasm")}',
                          (lane / "shim.js").read_text(encoding="utf-8"))

    def test_a_shim_named_to_the_server_has_the_address_of_its_tag(self) -> None:
        # publish.sh names the shim in a preload link ahead of its tag, so a
        # server that sends preloads before the page sends the shim first.
        # The two are one address, or a browser fetches the shim twice.
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            page_path = lane / "index.html"
            page_path.write_text(
                page_path.read_text(encoding="utf-8").replace(
                    '<script src="shim.js"></script>',
                    '<link rel="preload" href="shim.js" as="script">\n<script src="shim.js"></script>'),
                encoding="utf-8")
            version_lane(lane)
            page = page_path.read_text(encoding="utf-8")
            shim_version = content_version(lane / "shim.js")
            self.assertIn(f'<link rel="preload" href="shim.js?v={shim_version}" as="script">\n'
                          f'<script src="shim.js?v={shim_version}"></script>', page)
            self.assertNotIn('"shim.js"', page)

    def test_the_shim_carries_the_worker_it_starts(self) -> None:
        # The real files: the shim as it ships has the slot, and what is
        # written into it is worker.js to the byte, as a JavaScript string.
        here = pathlib.Path(__file__).resolve().parent
        worker = (here / "worker.js").read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            (lane / "shim.js").write_text((here / "shim.js").read_text(encoding="utf-8"), encoding="utf-8")
            (lane / "worker.js").write_text(worker, encoding="utf-8")
            version_lane(lane)
            shim = (lane / "shim.js").read_text(encoding="utf-8")
            carried = re.findall(r"^  const WORKER_SOURCE = (.*);$", shim, re.M)
            self.assertEqual(len(carried), 1, "the shim has one worker source slot")
            self.assertEqual(json.loads(carried[0]), worker)
            # Its address stays beside it, for a page that cannot start a
            # worker from a copy.
            self.assertIn(f'worker.js?v={content_version(lane / "worker.js")}', shim)

    def test_a_shim_without_the_slot_starts_its_worker_from_the_file(self) -> None:
        # A lane pinned to a revision from before the shim carried its worker.
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            version_lane(lane)
            shim = (lane / "shim.js").read_text(encoding="utf-8")
            self.assertNotIn("WORKER_SOURCE", shim)
            self.assertIn("worker.js?v=", shim)

    def test_minified_shim_versions_and_carries_worker(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            (lane / "shim.js").write_text(
                '(()=>{const here=document.currentScript.src;'
                'const WASM_URL=new URL("civvis.wasm",here).href;'
                'const WORKER_URL=new URL("worker.js",here).href;'
                'const WORKER_SOURCE=null;})();\n',
                encoding="utf-8",
            )
            (lane / "worker.js").write_text("onmessage=()=>{};", encoding="utf-8")
            version_lane(lane)
            shim = (lane / "shim.js").read_text(encoding="utf-8")
            self.assertIn(f'civvis.wasm?v={content_version(lane / "civvis.wasm")}', shim)
            self.assertIn(f'worker.js?v={content_version(lane / "worker.js")}', shim)
            self.assertIn('const WORKER_SOURCE = "onmessage=()=>{};";', shim)

    def test_syntax_minified_comma_joined_shim_versions_and_carries_worker(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            (lane / "shim.js").write_text(
                '(()=>{const here=document.currentScript.src,'
                'WASM_URL=new URL("civvis.wasm",here).href,'
                'WORKER_URL=new URL("worker.js",here).href,'
                'WORKER_SOURCE=null,ENGINE_SCRIPT=WORKER_SOURCE;})();\n',
                encoding="utf-8",
            )
            (lane / "worker.js").write_text("onmessage=()=>{};", encoding="utf-8")
            version_lane(lane)
            shim = (lane / "shim.js").read_text(encoding="utf-8")
            self.assertIn(f'civvis.wasm?v={content_version(lane / "civvis.wasm")}', shim)
            self.assertIn(f'worker.js?v={content_version(lane / "worker.js")}', shim)
            self.assertIn(',WORKER_SOURCE="onmessage=()=>{};",ENGINE_SCRIPT', shim)

    def test_missing_referenced_asset_fails_closed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            lane = self.make_lane(pathlib.Path(directory))
            (lane / "assets" / "atlas.webp").unlink()
            with self.assertRaisesRegex(FileNotFoundError, "assets/atlas.webp"):
                version_lane(lane)



class ThePageAPointerRestsOnIsFetchedAhead(unittest.TestCase):
    """2026-12-23: every page of a lane carries speculation rules, so the
    page behind a link is in the browser by the time it is pressed. Measured
    in Chrome against a server answering in 300 ms with this site's own
    `Cache-Control`: the next page's first paint fell from 320 ms to 12 ms."""

    def rules(self) -> dict:
        import cache_bust

        opened, body, closed, rest = cache_bust.PAGE_PREFETCH.split("\n")
        self.assertEqual((opened, closed, rest), ('<script type="speculationrules" data-page-prefetch>', "</script>", ""))
        return json.loads(body)

    def test_the_rules_fetch_a_page_of_this_site_and_never_run_it(self):
        rules = self.rules()
        # The document alone: a prerendered simulator would start its world.
        self.assertEqual(list(rules), ["prefetch"])
        (rule,) = rules["prefetch"]
        self.assertEqual(rule["eagerness"], "moderate")
        this_site, no_query, plain = rule["where"]["and"]
        self.assertEqual(this_site, {"href_matches": "/*"})
        # An address that asks for something is not fetched for a hover: a
        # query of one character or more, `(.+)`; `*` would match none at all
        # and shut every link out.
        self.assertEqual(no_query, {"not": {"href_matches": "/*\\?(.+)"}})
        self.assertEqual(plain, {"not": {"selector_matches": "[download], [target=_blank]"}})

    def test_every_page_of_the_lane_carries_them_once(self):
        import cache_bust

        with tempfile.TemporaryDirectory() as temporary:
            lane = pathlib.Path(temporary)
            pages = ["index.html", "home/index.html", "charts/elo-rankings/index.html"]
            for name in pages:
                (lane / name).parent.mkdir(parents=True, exist_ok=True)
                (lane / name).write_text("<!doctype html><html><body><a href='/home/'>Home</a></body></html>", encoding="utf-8")
            (lane / "assets" / "kit").mkdir(parents=True)
            (lane / "assets" / "kit" / "index.html").write_text("<html><body></body></html>", encoding="utf-8")
            # Discovered, not listed; the simulator's page too; no asset.
            self.assertEqual(cache_bust.prefetch_pages(lane), len(pages))
            for name in pages:
                text = (lane / name).read_text(encoding="utf-8")
                self.assertEqual(text.count("data-page-prefetch"), 1, name)
                self.assertLess(text.index("data-page-prefetch"), text.index("</body>"), name)
            self.assertNotIn("speculationrules", (lane / "assets" / "kit" / "index.html").read_text(encoding="utf-8"))
            # A second pass adds nothing.
            self.assertEqual(cache_bust.prefetch_pages(lane), 0)

    def test_the_minifier_leaves_the_rules_as_they_are(self):
        import cache_bust
        import minify_html

        page = "<!doctype html><html><body><p>x</p>" + cache_bust.PAGE_PREFETCH + "</body></html>"
        self.assertFalse(minify_html.is_inline_js('<script type="speculationrules" data-page-prefetch>'))
        with tempfile.TemporaryDirectory() as temporary:
            lane = pathlib.Path(temporary)
            (lane / "index.html").write_text(page, encoding="utf-8")
            minify_html.minify_lane(lane, esbuild_cmd=None)
            self.assertIn(cache_bust.PAGE_PREFETCH.split("\n")[1], (lane / "index.html").read_text(encoding="utf-8"))

    def test_the_whole_lane_is_given_them_when_it_is_versioned(self):
        source = (pathlib.Path(__file__).resolve().parent / "cache_bust.py").read_text(encoding="utf-8")
        self.assertIn("    prefetch_engine(lane, wasm_version)\n    prefetch_pages(lane)\n", source)


#: A page of a browser that keeps what it is told to: runs the script the
#: pages carry, lets every fetch it asks for end well, and says what it asked
#: for and what it noted.
A_PAGE = r"""
const notes = new Map(Object.entries(NOTES)), asked = [], waiting = [];
globalThis.window = globalThis; globalThis.location = {href: "https://civvis.ai/test/home/"};
Object.defineProperty(globalThis, "navigator", {value: {connection: LINE}, configurable: true});
globalThis.localStorage = {getItem: (key) => notes.get(key) ?? null, setItem: (key, value) => notes.set(key, value)};
globalThis.requestIdleCallback = (then) => then();
globalThis.document = {readyState: "complete", createElement: () => ({}), head: {appendChild: (hint) => {
  asked.push(hint.href.replace("https://civvis.ai/test/", "")); waiting.push(hint); }}};
SCRIPT
(async () => {
  const turn = () => new Promise((then) => setTimeout(then));
  await turn();
  const began = asked.length, as = waiting.map((hint) => hint.as), early = Object.fromEntries(notes);
  for (; waiting.length; await turn()) {
    const hint = waiting.shift();
    hint[LOST.test(hint.href) ? "onerror" : "onload"]();
  }
  console.log(JSON.stringify({began, as, early, asked, notes: Object.fromEntries(notes)}));
})();
"""


class APageNamesTheEnginesPartsWhereTheyAre(unittest.TestCase):
    """The checks of a publish read every address a page writes from where the
    page is. One written from the lane's root failed every publish."""

    def test_the_publish_finds_each_part_from_the_page(self):
        import cache_bust
        import held_versions

        with tempfile.TemporaryDirectory() as temporary:
            lane = pathlib.Path(temporary)
            (lane / "assets" / "engine-halves").mkdir(parents=True)
            parts = []
            for module in (b"first", b"second", b"third", b"fourth", b"fifth"):
                version = hashlib.sha256(module).hexdigest()
                parts.append(f"assets/engine-halves/{version[:16]}.bin?v={version}")
                (lane / parts[-1].split("?")[0]).write_bytes(module)
            (lane / "civvis.wasm").write_bytes(b"whole")
            (lane / "shim.js").write_text('x=1,ENGINE_HALVES={first:"%s",second:"%s",third:"%s",fourth:"%s",fifth:"%s"},OPENING_BANK={seeds:{7:"%s"}};'
                                          % (*parts, hashlib.sha256(b"world").hexdigest()[:16]), encoding="utf-8")
            (lane / "assets" / "openings").mkdir()
            (lane / "assets" / "openings" / "7.json.gz").write_bytes(b"world")
            (lane / "index.html").write_text('<script src="shim.js?v=%s"></script>' % hashlib.sha256((lane / "shim.js").read_bytes()).hexdigest(), encoding="utf-8")
            pages = [lane / "home" / "index.html", lane / "charts" / "general" / "index.html"]
            for page in pages:
                page.parent.mkdir(parents=True)
                page.write_text("<html><body><p>x</p></body></html>", encoding="utf-8")
            self.assertEqual(cache_bust.prefetch_engine(lane, hashlib.sha256(b"whole").hexdigest()), 2)
            self.assertEqual(held_versions.strangers(lane, held_versions.held(lane)), [])
            for page in pages:
                text = page.read_text(encoding="utf-8")
                self.assertEqual([text.count(name) for name in ("engine-halves/", "/openings/7.json.gz?v=", "../shim.js?v=")], [5, 1, 1])
                # What verify.py takes for a picture beside the page.
                self.assertEqual(re.findall(r"""["'](assets/[^"']+)["']""", text), [])


@unittest.skipUnless(shutil.which("node"), "node is not installed")
class APlainPageFetchesTheEngineAhead(unittest.TestCase):
    WHOLE = "https://civvis.ai/test/civvis.wasm?v=" + "a" * 64
    NAMES = ("first", "second", "third", "fourth", "fifth")
    PARTS = [f"assets/engine-halves/{at}.bin?v={at}" for at in (1, 2, 3, 4, 5)]
    NOTED = {"whole": WHOLE, **{name: "https://civvis.ai/test/" + part for name, part in zip(NAMES, PARTS)}}
    SHIMS = {"as it is written": 'const ENGINE_HALVES = {"first":"%s","second":"%s","third":"%s","fourth":"%s","fifth":"%s","bytes":[1,2,3,4,5]};' % tuple(PARTS),
             "minified": 'x=1,ENGINE_HALVES={first:"%s",second:"%s",third:"%s",fourth:"%s",fifth:"%s",bytes:[1,2,3,4,5]},y=2' % tuple(PARTS)}
    #: As lanes of older revisions have it.
    OLDER = {2: 'x=1,ENGINE_HALVES={first:"%s",second:"%s",bytes:[1,2]},y=2' % tuple(PARTS[:2]),
             3: 'x=1,ENGINE_HALVES={first:"%s",second:"%s",third:"%s",bytes:[1,2,3],turns:[30,100]},y=2' % tuple(PARTS[:3]),
             4: 'x=1,ENGINE_HALVES={first:"%s",second:"%s",third:"%s",fourth:"%s",bytes:[1,2,3,4],turns:[30,50,100]},y=2' % tuple(PARTS[:4])}

    #: The simulator's page with a script of its own and one it fetches later, and a
    #: bank as `bake_openings.mjs` writes it and as the minifier leaves it.
    VIEWER = ('<html><head><link rel="preload" href="assets/app.js?v=ab" as="script"><script src="shim.js?v=cd"></script></head>'
              '<body><script src="assets/app.js?v=ab"></script><script data-lazy-script="/assets/app_late.js?v=ef"></script></body></html>')
    FILES = ["shim.js?v=cd", "assets/app.js?v=ab"]
    BANKS = ('const OPENING_BANK = {"settings": {"ms": 0}, "engine_pace": 0, "seeds": {"7": "aa"}, "modes": {"play": {"at": "x-", "seeds": {"8": "bb"}}}};',
             'y=1,OPENING_BANK={settings:{ms:0},engine_pace:0,seeds:{7:"aa"},modes:{play:{at:"x-",seeds:{"8":"bb"}}}};')
    WORLD = "assets/openings/7.json.gz?v=aa"

    def visit(self, shim: str = "", notes: dict | None = None, line: str = "null", viewer: str = "", lost: str = "(?!)") -> dict:
        import cache_bust

        with tempfile.TemporaryDirectory() as temporary:
            lane = pathlib.Path(temporary)
            (lane / "home").mkdir()
            (lane / "home" / "index.html").write_text("<html><body><p>x</p></body></html>", encoding="utf-8")
            (lane / "shim.js").write_text(shim or "const ENGINE_HALVES = null;", encoding="utf-8")
            if viewer:
                (lane / "index.html").write_text(viewer, encoding="utf-8")
            self.assertEqual(cache_bust.prefetch_engine(lane, "a" * 64), 1)
            page = (lane / "home" / "index.html").read_text(encoding="utf-8")
        script = re.search(r"<script data-engine-prefetch>(.*?)</script>", page, re.S).group(1)
        source = A_PAGE.replace("NOTES", json.dumps(notes or {})).replace("LINE", line).replace("SCRIPT", script).replace("LOST", f"/{lost}/")
        done = subprocess.run(["node", "-"], input=source, capture_output=True, text=True, encoding="utf-8", timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr)
        return json.loads(done.stdout)

    def test_an_older_lane_has_fewer_parts(self):
        for count, shim in self.OLDER.items():
            with self.subTest(count):
                got = self.visit(shim)
                self.assertEqual(got["asked"], self.PARTS[:count])
                noted = {name: self.NOTED[name] for name in ("whole", *self.NAMES[:count])}
                self.assertEqual(json.loads(got["notes"]["civvis-engine-parts"]), {**noted, "ahead": True})
                self.assertEqual(self.visit(shim, {"civvis-engine-parts": json.dumps(noted)})["asked"], [])
                self.assertEqual(self.visit(self.SHIMS["minified"], {"civvis-engine-parts": json.dumps(noted)})["asked"], self.PARTS)

    def test_one_part_after_the_other_noted_as_the_shim_notes_them(self):
        for how, shim in self.SHIMS.items():
            with self.subTest(how):
                got = self.visit(shim)
                self.assertEqual((got["began"], got["asked"]), (1, self.PARTS))
                self.assertEqual(list(got["notes"]), ["civvis-engine-parts"])
                # And that no simulator has been opened with them (`ENGINE_AHEAD` in shim.js).
                self.assertEqual(json.loads(got["notes"]["civvis-engine-parts"]), {**self.NOTED, "ahead": True})

    def test_what_the_simulator_draws_first_comes_before_its_engine(self):
        for bank in self.BANKS:
            with self.subTest(bank):
                shim = self.SHIMS["minified"] + ";" + bank
                got = self.visit(shim, viewer=self.VIEWER)
                self.assertEqual((got["began"], got["as"]), (3, ["script", "script", "fetch"]))
                self.assertEqual(got["asked"], [*self.FILES, self.WORLD, *self.PARTS])
                # Only a world that has come is noted, for the simulator to open on.
                self.assertEqual(got["early"], {})
                self.assertEqual(got["notes"]["civvis-world-ahead"], "https://civvis.ai/test/" + self.WORLD)
                # The engine comes though one of them does not.
                got = self.visit(shim, viewer=self.VIEWER, lost="openings|app")
                self.assertEqual((got["asked"][3:], list(got["notes"])), (self.PARTS, ["civvis-engine-parts"]))
                # A browser that has the engine opens on a world of its own. The scripts are
                # another build's more often than the engine is.
                for notes, whole in (({"civvis-engine-parts": json.dumps(self.NOTED)}, []),
                                     ({"civvis-engine-seen": self.WHOLE}, ["civvis.wasm?v=" + "a" * 64])):
                    self.assertEqual(self.visit(shim, notes, viewer=self.VIEWER)["asked"], self.FILES + whole)
                self.assertEqual(self.visit(shim, line="{saveData: true}", viewer=self.VIEWER)["asked"], [])
        # The bank of a lane that has worlds for its other pages only.
        got = self.visit(self.SHIMS["minified"] + ';const OPENING_BANK={seeds:{},modes:{play:{seeds:{"8":"bb"}}}};')
        self.assertEqual(got["asked"], self.PARTS)

    def test_a_part_that_does_not_come_is_the_last_asked_for_and_nothing_is_noted(self):
        got = self.visit(self.SHIMS["minified"], lost="halves.2")
        self.assertEqual((got["asked"], got["notes"]), (self.PARTS[:2], {}))

    def test_the_engine_whole_from_a_lane_that_has_no_parts(self):
        got = self.visit()
        self.assertEqual(got["asked"], ["civvis.wasm?v=" + "a" * 64])
        self.assertEqual(got["notes"], {"civvis-engine-seen": self.WHOLE})

    def test_a_browser_that_has_this_engine_is_sent_no_other_form_of_it(self):
        shim = self.SHIMS["minified"]
        noted = json.dumps(self.NOTED)
        self.assertEqual(self.visit(shim, {"civvis-engine-parts": noted})["asked"], [])
        self.assertEqual(self.visit(shim, {"civvis-engine-parts": json.dumps({**self.NOTED, "ahead": True})})["asked"], [])
        self.assertEqual(self.visit("", {"civvis-engine-parts": noted})["asked"], [])
        # Whole: asked for as before, which its cache answers.
        self.assertEqual(self.visit(shim, {"civvis-engine-seen": self.WHOLE})["asked"], ["civvis.wasm?v=" + "a" * 64])

    def test_the_parts_of_another_build_are_not_this_ones(self):
        for other in ({**self.NOTED, "whole": "https://civvis.ai/test/civvis.wasm?v=b"},
                      {**self.NOTED, "first": "https://civvis.ai/test/assets/engine-halves/0.bin?v=0"}):
            got = self.visit(self.SHIMS["minified"], {"civvis-engine-parts": json.dumps(other)})
            self.assertEqual(got["asked"], self.PARTS)

    def test_nothing_on_a_line_that_asks_to_save_data(self):
        for line in ("{saveData: true}", "{effectiveType: '3g'}"):
            self.assertEqual(self.visit(self.SHIMS["minified"], line=line)["asked"], [])


if __name__ == "__main__":
    unittest.main()
