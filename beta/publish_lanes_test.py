#!/usr/bin/env python3
"""A lane is one revision's site and nothing else: `publish.sh`, run for real.

The site is two whole sets of pages, the promoted revision's at `/` and
main's at `/test` (operator 2026-11-22: "1 test set of everything and 1 real
prod set of everything"). Until that day the script that builds a lane took
several things from the tree it was run from, which is main's, whatever
revision the lane named: `shim.js` and `worker.js`, the scripts that fill the
pages' figures, most of the data those read, and the whole of any page the
lane's revision did not have. So the front page moved with every merge, and
the AI Interpretability page answered there the day it was written, with
nobody having promoted it.

The same holds for where a page is served. Since 2026-11-23 an address
follows the page's name in the site list (operator: "clean up the URL please.
standardized. please remove research from the url"), so the pages of Charts/
sit under `charts/` and Tournaments at `tournaments`. Each page states its
own address and every link in it is relative to that, so the promoted revision
here is one from before the move, and its lane has to keep the layout its
pages were written for while main's takes the new one.

None of that shows in a pull request's checks unless the script is run: the
deploy that runs it (`to-test-auto-30`) runs on main only. So this builds a
small repository of two revisions, an earlier one standing for the promoted
revision and a later one for main, and publishes lanes from it with
`publish.sh` as it ships. The engine build is the one step stood in for (a
`cargo` on the path that writes an empty module), because what is asked here
is where every other file of a lane comes from.

    python3 beta/publish_lanes_test.py
"""

from __future__ import annotations

import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import textwrap
import time
import unittest

BETA = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(BETA))

import verify  # noqa: E402  (the publish check, for how it reads a lane's pages)

#: A page's figures, written by a stand-in for the scripts that fill the real
#: pages. It says which revision's copy of the script ran and which revision's
#: data it read, which are the two things the lane rule is about. A copy
#: marked `fails` stands for a script that cannot read today's ledger.
FILLER = textwrap.dedent(
    '''\
    import pathlib, sys
    REVISION = "{revision}"
    source, page = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    if {fails}:
        sys.exit("this revision's script cannot read the ledger any more")
    data = (source / "data" / "figures.txt").read_text(encoding="utf-8").strip()
    text = page.read_text(encoding="utf-8")
    page.write_text(text + f"<!-- {{pathlib.Path(__file__).name}}: script {{REVISION}}, data {{data}} -->\\n", encoding="utf-8")
    '''
)

#: The scripts `publish.sh` fills pages with, by name.
FILLERS = (
    "home_rankings.py",
    "tournaments_page.py",
    "self_play_page.py",
    "research_page.py",
    "elo_page.py",
    "civs_page.py",
    "performance_page.py",
    "interpretability_page.py",
    "insights_page.py",
)

#: A filler's page, for the fillers of pages a revision may not have yet.
FILLED = {
    "interpretability_page.py": "interpretability",
    "elo_page.py": "elo",
    "civs_page.py": "civs",
    "insights_page.py": "insights",
}

#: The viewer, as little of it as the script's own checks ask for: one
#: `<head>`, a root-absolute script for the lane rewrite to make relative, and
#: links to other pages of the site.
VIEWER = textwrap.dedent(
    """\
    <!doctype html>
    <html><head><title>viewer of {revision}</title></head>
    <body>
    <a href="/home">Home</a> <a href="/{charts}">Charts</a>
    <script src="/assets/app.js"></script>
    <script data-lazy-script="/assets/app_later.js"></script>
    </body></html>
    """
)

#: Where main's pages say they live, by file name: an address follows the
#: page's name in the site list. The promoted revision is from before pages
#: said so, and its lane keeps the addresses the script knew them by.
ADDRESSES = {
    "landing": "home",
    "tournaments": "tournaments",
    "research": "charts/win-analytics",
    "elo": "charts/elo-rankings",
    "civs": "charts/civ-analytics",
    "performance": "charts/civvis-performance",
    "interpretability": "charts/civ-ai-interpretability",
    "insights": "charts/ai-insights",
    "random": "charts/unreviewed-gen-ai-charts",
    "chronology": "charts/project-chronology",
    "general": "charts/general",
    "battle": "steam-mod-civvis-ai-fix",
    "download": "download",
}

#: A page the tree has and no lane carries: Wizard Chess, set aside on
#: 2026-11-24 (operator: "lets set aside wizard chess right now. please remove
#: from civvis.ai"). It was published at this address from 2026-11-23. Its
#: page and its parts stay in `beta/`, and `publish.sh` leaves them there.
SET_ASIDE = {"chess": "wizard-chess"}
#: A page taken off the site and out of the tree: Chaos Monkey, published at
#: this address on 2026-11-25 and taken off on 2026-11-26 (operator: "remove
#: chaos monkey for now"). Main has no such page; a revision from that day
#: has it, and the front page is pinned to such a revision until the next
#: promotion.
TAKEN_OFF = {"chaos": "chaos-monkey"}

SHIM = textwrap.dedent(
    """\
    // shim of {revision}
    const here = document.currentScript.src;
    const WASM_URL = new URL("civvis.wasm", here).href;
    const WORKER_URL = new URL("worker.js", here).href;
    """
)


def page(name: str, revision: str, address: str | None = None, home: str | None = None) -> str:
    """A page of the site: its title, a link to the viewer and one to Home.

    A page that states its `address` links from there, as many directories up
    as the address is deep; one that does not is a page from before the move,
    one directory deep. `home` overrides the link to Home, for a page written
    for the wrong depth."""
    up = "../" * ((address or name).count("/") + 1)
    stated = f'<link rel="canonical" href="https://civvis.ai/{address}/">\n' if address else ""
    return (
        f"<!doctype html>\n<title>{name} of {revision}</title>\n{stated}"
        f'<a href="{up}">viewer</a> <a href="{home or up + "home/"}">Home</a>\n'
    )


class Lanes(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.scratch = pathlib.Path(tempfile.mkdtemp(prefix="civvis-lanes-"))
        cls.repo = cls.scratch / "repo"
        home = cls.scratch / "home"
        tools = home / ".cargo" / "bin"
        tools.mkdir(parents=True)
        # `publish.sh` puts `$HOME/.cargo/bin` first on its path, so these
        # are the `cargo` and `rustup` it finds. The module is the smallest
        # there is: the magic number and the version.
        (tools / "cargo").write_text(
            "#!/bin/sh\n"
            'target="${CARGO_TARGET_DIR:-$PWD/target}/wasm32-unknown-unknown/release"\n'
            'mkdir -p "$target" && printf \'\\000asm\\001\\000\\000\\000\' > "$target/civvis.wasm"\n',
            encoding="utf-8",
        )
        (tools / "rustup").write_text("#!/bin/sh\necho wasm32-unknown-unknown\n", encoding="utf-8")
        for tool in tools.iterdir():
            tool.chmod(0o755)
        cls.env = {
            # Nothing but the system's own tools and this Python: a machine's
            # npx, wasm-opt or brotli would only make the build slower, and
            # none of them decides where a lane's files come from.
            "PATH": os.pathsep.join([str(pathlib.Path(sys.executable).parent), "/usr/bin", "/bin"]),
            "HOME": str(home),
            "CARGO_TARGET_DIR": str(cls.scratch / "target"),
            # The gene prune reads the engine's source, and there is none here.
            "CIVVIS_PRUNE_GENES": "0",
            # Synthetic fixtures keep provenance markers in comments and ship no
            # engine_delta.mjs or network access, so skip minification and deltas.
            "CIVVIS_MINIFY": "0",
            "CIVVIS_ENGINE_DELTAS": "0",
            # The engine here is eight bytes, and plays no game to count.
            "CIVVIS_ENGINE_HINTS": "0",
            "GIT_AUTHOR_NAME": "lanes test",
            "GIT_AUTHOR_EMAIL": "lanes@example.invalid",
            "GIT_COMMITTER_NAME": "lanes test",
            "GIT_COMMITTER_EMAIL": "lanes@example.invalid",
            "GIT_CONFIG_NOSYSTEM": "1",
        }
        cls.git("init", "--quiet", str(cls.repo), cwd=cls.scratch)

        # The promoted revision: five pages, and no ELO Rankings, Civ
        # Analytics, Civ AI Interpretability or AI Insights page.
        # Its Performance script is one that fails.
        # Its pages are from before a page stated its address.
        cls.write_revision("promoted", pages=("landing", "download", "tournaments", "research", "performance"),
                           failing=("performance_page.py",))
        cls.promoted = cls.commit("the promoted revision")
        # A revision between the two, whose pages have moved to their new
        # addresses with one link left as it was: Win Analytics, now two
        # directories deep, still reaches for Home one directory up.
        cls.write_revision("misplaced", pages=tuple(ADDRESSES), addresses=ADDRESSES,
                           home={"research": "../home/"})
        cls.misplaced = cls.commit("a link written for the old depth")
        # A revision from the day Wizard Chess was on the site (2026-11-23 to
        # 2026-11-24): its page and parts are in the tree, and its viewer
        # and its home page list it. The front page was pinned to such a
        # revision when the page was set aside.
        cls.write_revision("listed", pages=tuple(ADDRESSES), addresses=ADDRESSES)
        for name, address in SET_ASIDE.items():
            (cls.repo / "beta" / f"{name}.html").write_text(page(name, "listed", address), encoding="utf-8")
            (cls.repo / "beta" / name).mkdir()
            (cls.repo / "beta" / name / "game.js").write_text("// parts of listed\n", encoding="utf-8")
            viewer = cls.repo / "web" / "index.html"
            viewer.write_text(viewer.read_text(encoding="utf-8").replace(
                "</a>\n<script", f'</a> <a href="/{address}" target="_top">Wizard Chess</a>\n<script'), encoding="utf-8")
            landing = cls.repo / "beta" / "landing.html"
            landing.write_text(
                landing.read_text(encoding="utf-8") + f'<a href="../{address}/">Wizard Chess</a>\n', encoding="utf-8")
        # And Chaos Monkey, which main has taken out of the tree, is on the
        # site in that revision too: its page, its button in the viewer and
        # on the home page.
        for name, address in TAKEN_OFF.items():
            (cls.repo / "beta" / f"{name}.html").write_text(page(name, "listed", address), encoding="utf-8")
            viewer = cls.repo / "web" / "index.html"
            viewer.write_text(viewer.read_text(encoding="utf-8").replace(
                "</a>\n<script", f'</a> <a href="/{address}" target="_top">Chaos Monkey</a>\n<script'), encoding="utf-8")
            landing = cls.repo / "beta" / "landing.html"
            landing.write_text(
                landing.read_text(encoding="utf-8") + f'<a href="../{address}/">Chaos Monkey</a>\n', encoding="utf-8")
        cls.listed_revision = cls.commit("Wizard Chess is on the site")
        # Main: every script, page and figure has moved on, there are four more
        # pages, and every page says where it lives.
        cls.write_revision("main", pages=tuple(ADDRESSES), addresses=ADDRESSES)
        # And main still has the page that is set aside, and its parts.
        for name, address in SET_ASIDE.items():
            (cls.repo / "beta" / f"{name}.html").write_text(page(name, "main", address), encoding="utf-8")
            (cls.repo / "beta" / name).mkdir()
            (cls.repo / "beta" / name / "game.js").write_text("// parts of main\n", encoding="utf-8")
        cls.main = cls.commit("main")

        # The two lanes as the deploy builds them: from main's tree, the
        # stable lane pinned to the promoted revision and the test lane to
        # main's own.
        cls.stable, cls.stable_said = cls.publish(cls.promoted, "lane-stable")
        cls.test, cls.test_said = cls.publish(cls.main, "lane-test")
        # And the stable lane as it was the day the page was set aside:
        # pinned to a revision that lists it.
        cls.listed, cls.listed_said = cls.publish(cls.listed_revision, "lane-listed", check=False)

    @classmethod
    def tearDownClass(cls):
        shutil.rmtree(cls.scratch, ignore_errors=True)

    @classmethod
    def git(cls, *args, cwd=None):
        return subprocess.run(
            ["git", *args], cwd=cwd or cls.repo, env=cls.env, check=True, capture_output=True, text=True
        ).stdout.strip()

    @classmethod
    def write_revision(cls, revision: str, *, pages, failing=(), addresses=None, home=None):
        beta, web = cls.repo / "beta", cls.repo / "web"
        for directory in (beta, web):
            shutil.rmtree(directory, ignore_errors=True)
        (web / "assets").mkdir(parents=True)
        beta.mkdir()
        (cls.repo / "data").mkdir(exist_ok=True)
        # What a lane is assembled by, which is the invoking tree's in both
        # lanes: the script itself and the pass that versions a lane's files.
        shutil.copy(BETA / "publish.sh", beta / "publish.sh")
        shutil.copy(BETA / "cache_bust.py", beta / "cache_bust.py")
        shutil.copy(BETA / "minify_html.py", beta / "minify_html.py")
        shutil.copy(BETA / "link_preview.py", beta / "link_preview.py")
        shutil.copy(BETA / "touch_words.py", beta / "touch_words.py")
        shutil.copy(BETA / "bake_openings.mjs", beta / "bake_openings.mjs")
        shutil.copy(BETA / "held_versions.py", beta / "held_versions.py")
        # The serving shell, one per deployment.
        (beta / "_worker.js").write_text(f"// shell of {revision}\n", encoding="utf-8")
        (beta / "404.html").write_text(f"<!-- shell of {revision} -->\n", encoding="utf-8")
        for name in ("_routes.json", "_redirects", "_headers"):
            (beta / name).write_text(f"{name} of {revision} for __CIVVIS_REPOSITORY__\n", encoding="utf-8")
        # What a lane is.
        # Main's shim can make a build's engine out of the one a browser
        # holds (`ENGINE_DELTAS`, beta/engine_delta.mjs); a revision promoted
        # before that cannot.
        (beta / "shim.js").write_text(
            SHIM.format(revision=revision) + ("const ENGINE_DELTAS = null;\n" if revision == "main" else ""),
            encoding="utf-8")
        (beta / "worker.js").write_text(f"// worker of {revision}\n", encoding="utf-8")
        addresses, home = addresses or {}, home or {}
        (web / "index.html").write_text(
            VIEWER.format(revision=revision, charts=addresses.get("research", "research")), encoding="utf-8")
        (web / "assets" / "app.js").write_text(f"// viewer script of {revision}\n", encoding="utf-8")
        (web / "assets" / "app_later.js").write_text(f"// later script of {revision}\n", encoding="utf-8")
        (cls.repo / "data" / "figures.txt").write_text(f"{revision}\n", encoding="utf-8")
        for name in pages:
            (beta / f"{name}.html").write_text(
                page(name, revision, addresses.get(name), home.get(name)), encoding="utf-8")
        for name in FILLERS:
            if name in FILLED and FILLED[name] not in pages:
                continue
            (beta / name).write_text(
                FILLER.format(revision=revision, fails=name in failing), encoding="utf-8")

    @classmethod
    def commit(cls, message: str) -> str:
        cls.git("add", "--all")
        cls.git("commit", "--quiet", "-m", message)
        return cls.git("rev-parse", "HEAD")

    @classmethod
    def publish(cls, revision: str, name: str, check: bool = True):
        out = cls.scratch / name
        done = subprocess.run(
            ["bash", str(cls.repo / "beta" / "publish.sh"), "--commit", revision, "--out", str(out)],
            cwd=cls.repo, env=cls.env, capture_output=True, text=True,
        )
        said = done.stdout + done.stderr
        if check and done.returncode != 0:
            raise AssertionError(f"publish.sh --commit {revision[:9]} failed:\n{said}")
        return out, (said if check else (done.returncode, said))

    def read(self, lane: pathlib.Path, relative: str) -> str:
        return (lane / relative).read_text(encoding="utf-8")

    # ------------------------------------------------------------ the pages

    def test_a_lane_carries_the_pages_its_revision_has_and_no_others(self):
        # The page only main has is in the test lane and not in the stable
        # lane: nothing reaches the front page except by a promotion.
        self.assertTrue((self.test / "charts" / "civ-ai-interpretability" / "index.html").is_file())
        self.assertTrue((self.test / "charts" / "ai-insights" / "index.html").is_file())
        self.assertFalse((self.stable / "interpretability").exists())
        self.assertFalse((self.stable / "charts").exists())
        self.assertIn("published without: general ai-insights interpretability civ-analytics elo-rankings unreviewed-gen-ai-charts project-chronology battle-civvis-ai-in-civ-6\n", self.stable_said)
        # And each lane says which pages it carries, by address, for the
        # checks and for the router.
        self.assertEqual(
            json.loads(self.read(self.stable, "build.json"))["pages"],
            ["home", "tournaments", "research", "performance", "download"],
        )
        self.assertEqual(
            json.loads(self.read(self.test, "build.json"))["pages"],
            # In the order of Charts/ (since 2026-11-24: AI Insights, Civ AI
            # Interpretability, Civ Analytics, Win Analytics, ELO Rankings,
            # CIVVIS Performance; Unreviewed Gen AI Charts since 2026-11-26
            # and Project Chronology since 2026-11-28), because the router
            # opens a folder's first page in this list. General, the last
            # from 2026-12-11, is the first page of Charts/ since 2026-12-20
            # and so stands before every other page of it here: `/charts`
            # opens it, as Charts/ does in the list.
            ["home", "charts/general", "tournaments", "charts/ai-insights", "charts/civ-ai-interpretability", "charts/civ-analytics",
             "charts/win-analytics", "charts/elo-rankings", "charts/civvis-performance", "charts/unreviewed-gen-ai-charts",
             "charts/project-chronology", "steam-mod-civvis-ai-fix", "download"],
        )
        # And the publish check reads each list in the order it was written.
        # It asks a folder for the first page the list has in it, which is
        # what the router opens. While it sorted the list into an order of
        # its own, reordering Charts/ here made the two disagree and no
        # publish got through (2026-11-24, 06:24Z on); nothing in a pull
        # request's checks runs the check itself, so this holds the reading.
        for lane in (self.stable, self.test):
            build = json.loads(self.read(lane, "build.json"))
            self.assertEqual(verify.lane_pages(build), build["pages"])

    def test_a_page_set_aside_is_in_no_lane(self):
        # Main's tree has Wizard Chess's page and its parts, and neither lane
        # has anything of them: not the page, not its directory, not its
        # address in the list the router and the checks read. A lane is not
        # said to be "without" it either; that is said of a page a revision
        # does not have yet.
        for name, address in SET_ASIDE.items():
            self.assertIn(f"{name} of main", self.git("show", f"{self.main}:beta/{name}.html"))
            self.assertIn("parts of main", self.git("show", f"{self.main}:beta/{name}/game.js"))
            for lane, said in ((self.stable, self.stable_said), (self.test, self.test_said)):
                self.assertFalse((lane / address).exists(), lane.name)
                self.assertEqual([found for found in lane.rglob("*") if name in found.name], [], lane.name)
                self.assertNotIn(address, json.loads(self.read(lane, "build.json"))["pages"])
                self.assertNotIn(address, said)

    def test_a_lane_pinned_to_a_revision_that_lists_the_page_set_aside_is_published(self):
        # The first publish after the page was set aside (#5793) failed, and
        # so would every one after it: the front page was pinned to a
        # revision whose viewer links `/wizard-chess`, the script made a
        # viewer's links lane-relative only for the pages it carries, and a
        # root-absolute link left in a viewer stops the publish. Nothing in
        # a pull request's checks builds a lane from such a revision, so
        # this does.
        code, said = self.listed_said
        self.assertEqual(code, 0, said)
        for name, address in SET_ASIDE.items():
            self.assertIn(f"{name} of listed", self.git("show", f"{self.listed_revision}:beta/{name}.html"))
            # The viewer's link stays in its lane, like every other.
            viewer = self.read(self.listed, "index.html")
            self.assertIn(f'<a href="{address}/" target="_top">Wizard Chess</a>', viewer)
            self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', viewer), [])
            # The lane is that revision's in everything else and has no such
            # page, so the link reaches the lane's 404 until a promotion
            # brings a viewer without it. The home page's link is reported.
            self.assertIn("landing of listed", self.read(self.listed, "home/index.html"))
            self.assertFalse((self.listed / address).exists())
            self.assertEqual([found for found in self.listed.rglob("*") if name in found.name], [])
            self.assertNotIn(address, json.loads(self.read(self.listed, "build.json"))["pages"])
            warned = re.search(r"::warning::home/index\.html links (.*), which this lane does not have", said)
            self.assertIsNotNone(warned, said)
            self.assertIn(f"../{address}/", warned.group(1).split(", "))

    def test_a_lane_pinned_to_a_revision_with_a_page_taken_off_is_published(self):
        # Chaos Monkey's page is out of main's tree, and main's publish.sh
        # copies nothing of it whatever the revision has. A lane pinned to a
        # revision from the day it was on the site is still published: its
        # viewer's button stays in the lane and reaches the 404, and the home
        # page's is reported, like a page set aside.
        code, said = self.listed_said
        self.assertEqual(code, 0, said)
        for name, address in TAKEN_OFF.items():
            self.assertNotIn(f"beta/{name}.html", self.git("ls-tree", "-r", "--name-only", self.main, "beta").split())
            self.assertIn(f"{name} of listed", self.git("show", f"{self.listed_revision}:beta/{name}.html"))
            viewer = self.read(self.listed, "index.html")
            self.assertIn(f'<a href="{address}/" target="_top">Chaos Monkey</a>', viewer)
            self.assertEqual(re.findall(r'(?:href|src)="(/[^"]*)"', viewer), [])
            for lane in (self.listed, self.stable, self.test):
                self.assertFalse((lane / address).exists(), lane.name)
                self.assertNotIn(address, json.loads(self.read(lane, "build.json"))["pages"])
            warned = re.search(r"::warning::home/index\.html links (.*), which this lane does not have", said)
            self.assertIsNotNone(warned, said)
            self.assertIn(f"../{address}/", warned.group(1).split(", "))

    def test_every_page_of_a_lane_is_its_own_revisions(self):
        for name in ("landing", "download", "tournaments", "research", "performance"):
            before = "home" if name == "landing" else name
            self.assertIn(f"{name} of promoted", self.read(self.stable, f"{before}/index.html"))
            self.assertIn(f"{name} of main", self.read(self.test, f"{ADDRESSES[name]}/index.html"))

    def test_a_page_is_served_where_its_own_revision_says(self):
        # This script is main's and lays out both lanes, and a page's links
        # are right at one depth only. Main's pages are at the addresses they
        # state; the promoted revision's, which state none, are where they
        # were written for, with nothing of main's layout beside them.
        self.assertEqual(
            sorted(str(found.relative_to(self.test)) for found in self.test.glob("**/index.html")),
            ["charts/ai-insights/index.html", "charts/civ-ai-interpretability/index.html",
             "charts/civ-analytics/index.html", "charts/civvis-performance/index.html",
             "charts/elo-rankings/index.html", "charts/general/index.html", "charts/project-chronology/index.html",
             "charts/unreviewed-gen-ai-charts/index.html", "charts/win-analytics/index.html",
             "download/index.html", "home/index.html", "index.html", "steam-mod-civvis-ai-fix/index.html", "tournaments/index.html"],
        )
        self.assertEqual(
            sorted(str(found.relative_to(self.stable)) for found in self.stable.glob("**/index.html")),
            ["download/index.html", "home/index.html", "index.html", "performance/index.html",
             "research/index.html", "tournaments/index.html"],
        )
        # So every link still lands: one directory up from a page of the
        # promoted lane, two from a page of main's Charts/.
        self.assertIn('<a href="../">viewer</a> <a href="../home/">Home</a>',
                      self.read(self.stable, "research/index.html"))
        self.assertIn('<a href="../../">viewer</a> <a href="../../home/">Home</a>',
                      self.read(self.test, "charts/win-analytics/index.html"))
        self.assertNotIn("::warning::", self.test_said)

    def test_a_link_that_lands_nowhere_stops_mains_own_publish(self):
        # A page two directories deep that reaches for `../home/` stays
        # inside its lane and finds nothing. Published from its own revision
        # that is main's to mend, before it is a page of dead links.
        self.git("checkout", "--quiet", "--detach", self.misplaced)
        try:
            _, (code, said) = self.publish(self.misplaced, "lane-own-dead-link", check=False)
        finally:
            self.git("checkout", "--quiet", "--detach", self.main)
        self.assertNotEqual(code, 0, said)
        self.assertIn(
            "charts/win-analytics/index.html links ../home/, which this lane does not have", said)

    def test_a_pinned_revisions_dead_link_is_reported_not_fatal(self):
        # The same revision as a pinned lane cannot be mended, only promoted
        # past: it is published as it is, and the build says what is dead.
        lane, said = self.publish(self.misplaced, "lane-pinned-dead-link")
        self.assertIn(
            "::warning::charts/win-analytics/index.html links ../home/, which this lane does not have",
            said)
        self.assertIn("research of misplaced", self.read(lane, "charts/win-analytics/index.html"))

    # ----------------------------------------------------------- the figures

    def test_a_page_is_filled_by_its_own_revisions_script_from_its_own_revisions_data(self):
        for name, script in (("landing", "home_rankings.py"), ("tournaments", "tournaments_page.py"),
                             ("tournaments", "self_play_page.py"), ("tournaments", "home_rankings.py"),
                             ("research", "research_page.py"), ("research", "home_rankings.py")):
            before = "home" if name == "landing" else name
            self.assertIn(f"<!-- {script}: script promoted, data promoted -->",
                          self.read(self.stable, f"{before}/index.html"))
            self.assertIn(f"<!-- {script}: script main, data main -->",
                          self.read(self.test, f"{ADDRESSES[name]}/index.html"))
        self.assertIn("<!-- interpretability_page.py: script main, data main -->",
                      self.read(self.test, "charts/civ-ai-interpretability/index.html"))
        self.assertIn("<!-- insights_page.py: script main, data main -->",
                      self.read(self.test, "charts/ai-insights/index.html"))
        # Nothing of main's is in the promoted lane's pages.
        for filled in self.stable.glob("**/index.html"):
            self.assertNotIn("main", filled.read_text(encoding="utf-8"), filled)

    def test_a_pinned_revisions_failing_script_costs_its_page_the_figures_not_the_deploy(self):
        # A revision that is not the invoking tree's cannot be mended, only
        # promoted past, and its script runs on a ledger written after it.
        # The page goes out as it came, and the build says so.
        performance = self.read(self.stable, "performance/index.html")
        self.assertIn("performance of promoted", performance)
        self.assertNotIn("performance_page.py: script", performance)
        self.assertIn("::warning::", self.stable_said)
        self.assertIn("beta/performance_page.py failed on performance/index.html", self.stable_said)

    def test_the_invoking_trees_own_failing_script_stops_the_publish(self):
        # The same failing script, published from its own revision: that is
        # main's fault to mend, and a lane must not go out without figures
        # for it.
        self.git("checkout", "--quiet", "--detach", self.promoted)
        try:
            _, (code, said) = self.publish(self.promoted, "lane-own-failure", check=False)
        finally:
            self.git("checkout", "--quiet", "--detach", self.main)
        self.assertNotEqual(code, 0, said)
        self.assertIn("cannot read the ledger", said)

    # ------------------------------------------------------------ the viewer

    def test_the_viewer_and_its_scripts_are_the_lanes_own(self):
        for lane, revision, other in ((self.stable, "promoted", "main"), (self.test, "main", "promoted")):
            for relative in ("index.html", "shim.js", "worker.js", "assets/app.js"):
                text = self.read(lane, relative)
                self.assertIn(f"of {revision}", text, relative)
                self.assertNotIn(f"of {other}", text, relative)

    def test_every_lane_carries_its_engine_again_in_gzip(self):
        # `beta/upload_tree.py` leaves the engine itself out of what is
        # uploaded, and the site then serves it from its copies. The gzip one
        # needs nothing but the system's gzip, so a lane always has it: of
        # the lane's own engine as published, and not counted in its bundle.
        import gzip
        for lane in (self.stable, self.test):
            engine = (lane / "civvis.wasm").read_bytes()
            copy = (lane / "civvis.wasm.gz").read_bytes()
            self.assertEqual(gzip.decompress(copy), engine)
            self.assertEqual(copy[4:8], b"\0\0\0\0", "the copy carries the time it was made")
            counted = sum(
                path.stat().st_size for path in lane.rglob("*")
                if path.is_file() and path.suffix != ".br" and path.name != "civvis.wasm.gz"
                and "engine-deltas" not in path.parts and path.name != "build.json")
            self.assertEqual(json.loads(self.read(lane, "build.json"))["bundle_bytes"], counted)

    def test_only_a_lane_that_cannot_patch_its_engine_has_the_page_ask_for_it(self):
        # The page asking for the whole engine is what a visit that makes
        # the engine from the one its browser holds must not do, so a lane
        # whose shim can do that has no such request; a revision from before
        # keeps the one it was published with, at low priority.
        preload = ('<link rel="preload" href="civvis.wasm?v={}" as="fetch" '
                   'type="application/wasm" crossorigin fetchpriority="low">')
        engine = lambda lane: hashlib.sha256((lane / "civvis.wasm").read_bytes()).hexdigest()  # noqa: E731
        self.assertIn(preload.format(engine(self.stable)), self.read(self.stable, "index.html"))
        self.assertNotIn('href="civvis.wasm', self.read(self.test, "index.html"))
        # Both start the shim first, by an address made from its bytes, and
        # name it to the server by that address before anything else, so a
        # server that sends a page's preloads ahead of the page sends the
        # shim ahead of the viewer's scripts.
        for lane in (self.stable, self.test):
            shim = hashlib.sha256((lane / "shim.js").read_bytes()).hexdigest()
            page = self.read(lane, "index.html")
            named = f'<head>\n<link rel="preload" href="shim.js?v={shim}" as="script">'
            self.assertIn(named, page)
            self.assertIn(f'{named}\n<script src="shim.js?v={shim}"></script>'
                          if lane == self.test else f'<script src="shim.js?v={shim}"></script>', page)
            self.assertEqual(page.count("shim.js?v="), 2, lane.name)
            self.assertLess(page.index(named), page.index('href="assets/'), lane.name)

    def test_a_lanes_links_stay_inside_it(self):
        # Each viewer links its own revision's pages, at that revision's
        # addresses, from the lane's root.
        for lane, charts in ((self.stable, "research"), (self.test, "charts/win-analytics")):
            viewer = self.read(lane, "index.html")
            self.assertIn('href="home/"', viewer)
            self.assertIn(f'href="{charts}/"', viewer)
            self.assertNotIn('href="/', viewer)
            self.assertNotIn('src="/', viewer)

    # ------------------------------------------------ what a lane holds, by version

    def test_every_lane_says_what_it_holds_by_version(self):
        # `versions.json` is what `_worker.js` reads before it tells a
        # browser to keep a versioned file for a year: only an answer whose
        # version is the one asked for is kept (beta/held_versions.py). So
        # the list has to be of the lane as it is published. A step that
        # changes a file after the list is written leaves a lane whose
        # visitors ask about that file on every visit, with nothing to say so.
        sys.path.insert(0, str(BETA))
        import held_versions
        for lane in (self.stable, self.test):
            listed = json.loads(self.read(lane, "versions.json"))
            self.assertEqual(listed, held_versions.held(lane), f"{lane.name}: a file changed after its list was written")
            for name in ("civvis.wasm", "shim.js", "worker.js", "assets/app.js"):
                self.assertEqual(listed[name], hashlib.sha256((lane / name).read_bytes()).hexdigest(), name)
            self.assertFalse([name for name in listed if name.endswith(".br") or name in ("_worker.js", "versions.json")])
            # Every version a page or a script of the lane asks by is one it
            # holds, and the publish had nothing to say of it.
            self.assertEqual(held_versions.strangers(lane, listed), [])
            page = self.read(lane, "index.html")
            self.assertIn(f'shim.js?v={listed["shim.js"]}', page)
            self.assertIn(f'assets/app.js?v={listed["assets/app.js"]}', page)
            self.assertIn(f'civvis.wasm?v={listed["civvis.wasm"]}', self.read(lane, "shim.js"))
        for said in (self.stable_said, self.test_said):
            self.assertIn("files a versioned address can name, in versions.json", said)
            self.assertNotIn("A version that names no file here", said)
            self.assertNotIn("No list of what the lane holds", said)
        # No visitor downloads the list, and it has no copy.
        for lane in (self.stable, self.test):
            self.assertFalse((lane / "versions.json.br").exists())

    def test_a_lane_whose_list_cannot_be_written_is_published_with_an_empty_one(self):
        # A lane that lists nothing is a lane nothing is kept of for a year:
        # slower for a visitor who comes back, and no worse than a site
        # without the rule. Not worth a publish.
        # The file is there all the same: Pages answers an address with no
        # file at it with the file the deployment before had there, for up
        # to a week, and that list would be read as this lane's.
        tool = self.repo / "beta" / "held_versions.py"
        kept = tool.read_text(encoding="utf-8")
        tool.write_text(
            "import pathlib, sys\n"
            "pathlib.Path(sys.argv[1], 'versions.json').write_text('{\"half\": ')\n"
            "raise SystemExit('no list today')\n", encoding="utf-8")
        try:
            lane, said = self.publish(self.main, "lane-no-list")
        finally:
            tool.write_text(kept, encoding="utf-8")
        self.assertIn("::warning title=No list of what the lane holds::", said)
        self.assertIn("no list today", said)
        self.assertEqual(self.read(lane, "versions.json"), "{}\n", "half a list, or none, was left in the lane")
        self.assertTrue(json.loads(self.read(lane, "build.json"))["bundle_bytes"] > 0)
        self.assertEqual(self.git("status", "--porcelain"), "")

    # ------------------------------------------------------- a tool of its own

    def with_tool(self, name: str, tool: str, script: str, *, revision: str | None = None, **env: str):
        """The lane of `revision`, main's if none is named, built with `script` as its `tool`.

        It goes in `$HOME/.cargo/bin`, the one folder `publish.sh` looks in
        before `/opt/homebrew/bin`: on a Mac with the real tool, a stand-in put
        on `PATH` is never run."""
        tools = self.scratch / f"{name}-home" / ".cargo" / "bin"
        shutil.copytree(self.scratch / "home" / ".cargo" / "bin", tools)
        (tools / tool).write_text(script, encoding="utf-8")
        (tools / tool).chmod(0o755)
        out = self.scratch / name
        done = subprocess.run(
            ["bash", str(self.repo / "beta" / "publish.sh"), "--commit", revision or self.main, "--out", str(out)],
            cwd=self.repo, env={**self.env, "HOME": str(tools.parent.parent), **env},
            capture_output=True, text=True, timeout=120)
        return out, done

    # ------------------------------------------------- the engine's brotli copy

    def with_brotli(self, name: str, engine: str = 'cp "$file" "$out"'):
        """Main's lane, built with a `brotli` that copies what it is given and
        writes down its calls. `engine` is what it does with the engine."""
        calls = self.scratch / f"{name}-calls"
        out, done = self.with_tool(name, "brotli", textwrap.dedent(f"""\
            #!/bin/bash
            echo "$*" >> "{calls}"
            for file; do :; done
            while [ "$#" -gt 0 ]; do
              case "$1" in -o) out="$2"; shift ;; -c) exec cat "$file" ;; esac
              shift
            done
            case "$file" in */civvis.wasm) {engine} ;; *) cp "$file" "$out" ;; esac
            """))
        return out, done, calls.read_text(encoding="utf-8").splitlines()

    def test_the_engines_copy_is_whole_and_made_once(self):
        # It is started long before the lane is done, so this is what says
        # that nothing changed the engine after, and that the script waited.
        lane, done, calls = self.with_brotli("lane-brotli", 'sleep 3; cp "$file" "$out"')
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        for name in ("civvis.wasm", "shim.js", "worker.js", "assets/app.js"):
            with self.subTest(name=name):
                self.assertEqual((lane / f"{name}.br").read_bytes(), (lane / name).read_bytes())
                made = [call for call in calls if call.endswith(f"/{name}")]
                self.assertEqual(len(made), 1, made)
                self.assertTrue(made[0].startswith("-q 11 --lgwin=24 "), made[0])

    def test_every_page_has_its_copy_and_the_lane_says_so(self):
        # `_worker.js` sends a page's copy only from a lane that says it has
        # them, so a lane built without brotli says that it does not.
        lane, done, calls = self.with_brotli("lane-page-copies")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        build = json.loads(self.read(lane, "build.json"))
        self.assertIs(build["page_copies"], True)
        self.assertTrue(build["pages"])
        for page in ["", *(f"{page}/" for page in build["pages"])]:
            with self.subTest(page=page):
                # As the page went out: minified, versioned and filled.
                self.assertEqual((lane / f"{page}index.html.br").read_bytes(), (lane / f"{page}index.html").read_bytes())
                self.assertEqual(len([call for call in calls if call.endswith(f"/lane-page-copies/{page}index.html")]), 1)
        listed = json.loads(self.read(lane, "versions.json"))
        self.assertFalse([name for name in listed if name.endswith(".br")])

    def test_a_lane_built_without_brotli_says_it_has_no_page_copies(self):
        # `publish.sh` looks in Homebrew's folder too, whatever `PATH` it is given.
        if shutil.which("brotli", path=os.pathsep.join(["/opt/homebrew/bin", self.env["PATH"]])):
            self.skipTest("this machine has a brotli")
        self.assertIs(json.loads(self.read(self.test, "build.json"))["page_copies"], False)
        self.assertFalse(list(self.test.rglob("index.html.br")))

    def test_an_engine_that_cannot_be_compressed_stops_the_publish(self):
        # `_worker.js` answers every request for the engine from its copies,
        # and the engine itself is left out of the upload.
        _, done, _ = self.with_brotli("lane-no-brotli", 'echo "no room left" >&2; exit 1')
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("no room left", done.stderr)
        self.assertIn("the engine's brotli copy could not be written", done.stderr)

    # --------------------------------------------- the engine beside the pages

    def with_cargo(self, name, build, *, revision=None):
        """A lane built with a cargo that runs `build` in place of compiling,
        given the lane's folder as `$lane` and the module's as `$module`."""
        return self.with_tool(name, "cargo", textwrap.dedent(f"""\
            #!/bin/bash
            lane="{self.scratch / name}"
            module="$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/civvis.wasm"
            """) + textwrap.dedent(build), revision=revision,
            CARGO_TARGET_DIR=str(self.scratch / f"{name}-target"))

    def test_the_pages_are_filled_while_the_engine_is_made(self):
        # The compiler takes minutes of one core, and nothing a page is filled
        # with is in what it makes. This one makes nothing until the last page
        # is there, so a publish that fills them after it never ends.
        lane, done = self.with_cargo("lane-beside", """\
            for _ in $(seq 600); do [ -f "$lane/download/index.html" ] && break; sleep 0.1; done
            [ -f "$lane/download/index.html" ] || { echo "no page came" >&2; exit 9; }
            mkdir -p "$(dirname "$module")" && printf '\\000asm\\001\\000\\000\\000' > "$module"
            """)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        # And the lane is the one a quick compiler leaves, but for its hour.
        self.assertEqual({path.relative_to(lane) for path in lane.rglob("*")}, {path.relative_to(self.test) for path in self.test.rglob("*")})
        for path in lane.rglob("*"):
            if path.is_file() and path.name != "build.json":
                self.assertEqual(path.read_bytes(), (self.test / path.relative_to(lane)).read_bytes(), path)

    def test_an_engine_that_cannot_be_made_stops_the_publish(self):
        lane, done = self.with_cargo("lane-no-engine", 'echo "error: could not compile" >&2; exit 101\n')
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("error: could not compile", done.stderr)
        self.assertIn("the engine could not be made", done.stderr)
        self.assertFalse((lane / "build.json").exists())

    def test_a_publish_that_stops_stops_its_compiler(self):
        # Of main's own, a page's script that fails stops the publish while
        # the engine is being compiled, which goes on for minutes by itself.
        mark = self.scratch / "compiler"
        self.addCleanup(self.git, "reset", "--quiet", "--hard", self.main, cwd=self.repo)
        (self.repo / "beta" / "research_page.py").write_text(textwrap.dedent(f"""\
            import pathlib, time
            while not pathlib.Path({str(mark)!r}).exists():
                time.sleep(0.05)
            raise SystemExit("no figures")
            """), encoding="utf-8")
        broken = self.commit("a script that fails")
        _, done = self.with_cargo("lane-stopped", f"""\
            sleep 60 &
            echo "$$ $!" > "{mark}.part" && mv "{mark}.part" "{mark}"
            wait
            """, revision=broken)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("no figures", done.stderr)
        for pid in mark.read_text(encoding="utf-8").split():
            for _ in range(50):
                if subprocess.run(["ps", "-p", pid, "-o", "stat="], capture_output=True, text=True).stdout.strip() in ("", "Z"):
                    break
                time.sleep(0.1)
            else:
                self.fail(f"process {pid} of the compiler is still running")

    # ------------------------------------------------- what is asked for early

    def test_every_page_but_the_viewer_fetches_the_engine_ahead(self):
        # Discovered, as cache_bust.py discovers them: every page below the
        # lane root, from as many directories up as it is deep, by the
        # engine's own content version.
        for lane in (self.stable, self.test):
            version = hashlib.sha256((lane / "civvis.wasm").read_bytes()).hexdigest()
            self.assertNotIn("data-engine-prefetch", self.read(lane, "index.html"))
            pages = sorted(lane.glob("*/**/index.html"))
            self.assertTrue(pages, f"{lane.name} has no pages to check")
            for found in pages:
                up = "../" * (len(found.relative_to(lane).parts) - 1)
                self.assertEqual(found.read_text(encoding="utf-8").count("data-engine-prefetch"), 1, found)
                self.assertIn(f'new URL("{up}civvis.wasm?v={version}", location.href)',
                              found.read_text(encoding="utf-8"), found)

    def test_the_viewer_names_its_scripts_in_its_head(self):
        head = self.read(self.test, "index.html").split("</head>", 1)[0]
        self.assertRegex(head, r'<link rel="preload" href="assets/app\.js\?v=[0-9a-f]{64}" as="script">')

    # ------------------------------------------------------------- the shell

    def test_the_scripts_the_viewer_names_are_compiled_as_they_download(self):
        hint = "//# allFunctionsCalledOnLoad\n"
        for lane, revision in ((self.stable, "promoted"), (self.test, "main")):
            # First in the file, or the browser does not read it, and once.
            self.assertEqual(self.read(lane, "assets/app.js"), f"{hint}// viewer script of {revision}\n")
            # A script the page writes a tag for later compiles as it is called.
            self.assertEqual(self.read(lane, "assets/app_later.js"), f"// later script of {revision}\n")

    def test_the_serving_shell_is_the_invoking_trees_in_both_lanes(self):
        # A deployment has one request handler and one 404 page, so they
        # cannot be a lane's: the deploy keeps the root copy, which is main's.
        for lane in (self.stable, self.test):
            self.assertEqual(self.read(lane, "_worker.js"), "// shell of main\n")
            self.assertEqual(self.read(lane, "404.html"), "<!-- shell of main -->\n")
            for name in ("_routes.json", "_headers"):
                self.assertEqual(self.read(lane, name), f"{name} of main for __CIVVIS_REPOSITORY__\n")


class Script(unittest.TestCase):
    def test_engine_parts_are_reused_only_if_the_lane_copy_decodes_exactly(self):
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        start = publish.index("pack_engine_part() {")
        function = publish[start:publish.index("\n}", start) + 2]
        # A copy stands in for brotli. Corruption, stale content and a decoder
        # failing after writing all the right bytes must each force a repack.
        script = r"""
set -euo pipefail
brotli() {
    if [ "$1" = -d ]; then
        cat "$3"
        return "$decode"
    fi
    echo "$*" >> packed
    cp "$7" "$6"
}
engine_cache="engine cache"
commit_ref=stable
decode=0
mkdir "$engine_cache"
file="lane part.wasm"
printf 'first' > "$file"
pack_engine_part "$file"
rm "$file.br"
pack_engine_part "$file"
cmp "$file.br" "$file"
test "$(wc -l < packed)" -eq 1
printf 'other' > "$file"
pack_engine_part "$file"
cmp "$file.br" "$file"
test "$(wc -l < packed)" -eq 2
decode=1
pack_engine_part "$file"
test "$(wc -l < packed)" -eq 3
decode=0
commit_ref=""
pack_engine_part "$file"
test "$(wc -l < packed)" -eq 4
"""
        with tempfile.TemporaryDirectory() as directory:
            subprocess.run(["bash", "-c", function + script], cwd=directory, check=True)

    def test_the_engine_is_compressed_while_the_pages_are_made(self):
        # The slowest file to compress, on one core: started last, it was
        # most of a minute at the end of each lane with nothing beside it.
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        started = publish.index('brotli -q 11 --lgwin=24 -f -o "$scratch/civvis.wasm.br" "$out/civvis.wasm"')
        self.assertLess(publish.rindex('-o "$out/civvis.wasm"'), started, "the engine is written after its copy is begun")
        self.assertLess(publish.index('wait "$engine_pid" || '), started, "the copy is begun before the engine is whole")
        for later in ('python3 - "$source_tree/web/index.html" "$out/index.html"', 'echo "==> baking the opening worlds"',
                      'wait "$engine_br_pid"', 'mv "$scratch/civvis.wasm.br" "$out/civvis.wasm.br"'):
            with self.subTest(later=later):
                self.assertLess(started, publish.index(later))

    def test_nothing_a_lane_serves_is_read_from_the_invoking_tree(self):
        # What `publish.sh` may take from `$repo_root`, the tree it is run
        # from: itself, the tools that assemble a lane, and the serving
        # shell. Everything a visitor is served is read from `$source_tree`.
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        taken = sorted(
            {
                line.split('"$repo_root/', 1)[1].split('"', 1)[0]
                for line in publish.splitlines()
                if '"$repo_root/' in line and not line.lstrip().startswith("#")
            }
        )
        self.assertEqual(
            taken,
            [
                "beta/404.html",
                "beta/_headers",
                "beta/_redirects",
                "beta/_routes.json",
                "beta/_worker.js",
                "beta/bake_openings.mjs",
                "beta/cache_bust.py",
                "beta/dist",
                "beta/engine_delta.mjs",
                # The lane's own engine, taken apart in two for a first visit
                # (beta/engine_halves_test.py).
                "beta/engine_halves.mjs",
                # Lists what the lane holds, by the sha256 of each file as
                # the lane ends: of the lane, whatever revision it is.
                "beta/held_versions.py",
                # Repeats a page's own title and description as the tags a
                # shared link is drawn from (beta/link_preview_test.py).
                "beta/link_preview.py",
                "beta/minify_html.py",
                # Writes the lane's own app_touch.js into its pages, and does
                # nothing in a lane from before it (beta/touch_words_test.py).
                "beta/touch_words.py",
                # Runs the engine's build, or names the engine a run kept of
                # exactly that build; what it names was compiled from the
                # lane's own revision (tools/test_engine_cache.py).
                "tools/engine_cache.py",
                # Has the engine's own checks stop it without a message each:
                # where it stops stays as it is (tools/test_engine_checks.py).
                "tools/engine_checks.mjs",
                # Says to the browser which branches of the finished engine a
                # game hardly takes; the code it is about stays as it is
                # (tools/test_engine_hints.py).
                "tools/engine_hints.mjs",
                # What that build is told of how often a game runs each part of
                # the engine, never what it does (tools/test_engine_profile.py).
                "tools/engine_profile.py",
                "tools/site_wasm_symbols.py",
                "tools/wasm_function_sizes.py",
                "tools/wasm_gene_prune.py",
            ],
        )


if __name__ == "__main__":
    unittest.main()
