#!/usr/bin/env python3
"""Focused contracts for the published browser verifier."""

import dataclasses
import gzip
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import tempfile
import threading
import time
import unittest
import urllib.request
from unittest import mock

import cache_bust
import verify


class WorkflowScriptsTests(unittest.TestCase):
    """A workflow step that runs `./beta/verify.py` runs the file itself, so
    the file has to be executable in the tree the runner checks out. On
    2026-12-06 a change to `verify.py` was written to a new file and moved
    over the old one, which left it 0644: every publish failed at "Check the
    stable lane plays" with `Permission denied`, and no pull request's
    checks had run that step to see it."""

    ROOT = pathlib.Path(__file__).resolve().parent.parent

    def committed_mode(self, path: str) -> str:
        """The mode git holds for `path`, which is what a runner checks out;
        the file's own where this is not a checkout."""
        try:
            listed = subprocess.run(
                ["git", "ls-files", "--stage", "--", path],
                cwd=self.ROOT, capture_output=True, text=True, timeout=30, check=True,
            ).stdout.split()
        except (OSError, subprocess.SubprocessError):
            listed = []
        if listed:
            return listed[0]
        return "100755" if os.access(self.ROOT / path, os.X_OK) else "100644"

    def test_every_script_a_workflow_runs_by_its_path_is_executable(self):
        named = set()
        for workflow in sorted((self.ROOT / ".github" / "workflows").glob("*.yml")):
            named.update(re.findall(
                r"(?<![\w./])\./((?:beta|tools)/[\w./-]+\.(?:py|sh|mjs))",
                workflow.read_text(encoding="utf-8"),
            ))
        self.assertIn("beta/verify.py", named, "the publish workflows no longer run ./beta/verify.py by its path")
        self.assertIn("beta/publish.sh", named)
        for path in sorted(named):
            with self.subTest(path=path):
                self.assertEqual(
                    self.committed_mode(path), "100755",
                    f"a workflow runs ./{path}, and the file is not executable",
                )


class ShimTablesTests(unittest.TestCase):
    """The tables a published shim carries (its baked openings, its engine
    differences) are written into it as JSON, and the publish then prints the
    whole file again without comments or whitespace (`esbuild
    --minify-whitespace`, beta/publish.sh). The gate reads them after that.
    On 2026-12-06 it read them as JSON, met a mode page's request written
    `'{"spectate":false,…}'`, and every publish failed at "Check the test
    lane plays": the pass was new, and no pull request's checks had run the
    two together. The last test here does."""

    ROOT = pathlib.Path(__file__).resolve().parent.parent

    BANK = {
        "settings": {"ms": 0, "between_game_countdown_ms": 5000, "share": 0.5, "lean": -0.25},
        "engine_pace": 0,
        "seeds": {"3319925984": "26f87e1ed9debe4c", "638006000": "0f1e2d3c4b5a6978"},
        "turns": {"3319925984": "61ba62850926f0de"},
        "modes": {"play": {
            "preset": '{"spectate":false,"map_topology":"flat","force":true}',
            "at": "df2189a7fb22-",
            "seeds": {"2907983591": "9118bc9a45dfeed5"},
        }},
        "said": ["it's \"both\"", "a\x1b\nb", "·…", "\U0001F600", 1234567890123456, True, False, None],
    }
    TABLE = {"c6a76b9e" * 8: "assets/engine-deltas/c6a76b9ec6a76b9e.bin.gz?v=0123456789abcdef"}

    def test_a_table_reads_as_it_was_written(self) -> None:
        shim = (f"const OPENING_BANK = {json.dumps(self.BANK)};\n"
                f"const ENGINE_DELTAS = null;\nconst WORKER_SOURCE = {json.dumps('let a = `${b}`;')};\n")
        self.assertEqual(verify.shim_constants(shim, "OPENING_BANK"), [self.BANK])
        self.assertEqual(verify.shim_constants(shim, "ENGINE_DELTAS"), [None])
        self.assertEqual(verify.shim_constants(shim, "WORKER_SOURCE"), ["let a = `${b}`;"])
        self.assertEqual(verify.shim_constants(shim, "ENGINE_DELTA"), [])
        self.assertEqual(verify.shim_constants(shim + "const ENGINE_DELTAS={};", "ENGINE_DELTAS"), [None, {}])

    def test_the_bank_that_stopped_the_publish_reads(self) -> None:
        # The start of the bank in the lane of 2026-12-06 06:22Z, as printed.
        printed = r"""const OPENING_BANK={"settings":{"ms":0,"between_game_countdown_ms":5e3},"engine_pace":0,"seeds":{"976600211":"26f87e1ed9debe4c"},"modes":{"play":{"preset":'{"spectate":false,"map_topology":"flat","force":true}',"at":"df2189a7fb22-","seeds":{"7":"61ba62850926f0de"}}}};const NEXT=1;"""
        self.assertEqual(verify.shim_constants(printed, "OPENING_BANK"), [{
            "settings": {"ms": 0, "between_game_countdown_ms": 5000},
            "engine_pace": 0,
            "seeds": {"976600211": "26f87e1ed9debe4c"},
            "modes": {"play": {
                "preset": '{"spectate":false,"map_topology":"flat","force":true}',
                "at": "df2189a7fb22-",
                "seeds": {"7": "61ba62850926f0de"},
            }},
        }])

    def test_each_way_the_minifier_writes_a_value(self) -> None:
        # Each of these is esbuild 0.24.0's own printing of the value beside it.
        for printed, meant in (
            ("""'{"a":false}'""", '{"a":false}'),
            ("""`it's "both"`""", "it's \"both\""),
            (r'"\x1B\n"', "\x1b\n"),
            ("5e3", 5000),
            (".5", 0.5),
            ("-.25", -0.25),
            ("0x462d53c8abac0", 1234567890123456),
            ("1e-7", 1e-7),
            ("[]", []),
            ("{}", {}),
            ("[true,false,null,!0,!1]", [True, False, None, True, False]),
            ("{a:1,$b:[2],3:\"c\"}", {"a": 1, "$b": [2], "3": "c"}),
            ("{ \"a\" : [ 1 , 2 ] ,\n \"b\" : { } }", {"a": [1, 2], "b": {}}),
            (r'"😀 · \u{1F600} \'\v\0"', "\U0001F600 · \U0001F600 '\v\0"),
            ("\"a\\\nb\"", "ab"),
            ("`a\nb`", "a\nb"),
        ):
            with self.subTest(printed=printed):
                text = f"const A={printed};"
                self.assertEqual(verify.read_js_literal(text, 8), (meant, 8 + len(printed)))
        self.assertIs(type(verify.read_js_literal("5e3", 0)[0]), int)
        self.assertIs(type(verify.read_js_literal("1.5e3", 0)[0]), int)
        self.assertIs(type(verify.read_js_literal(".5", 0)[0]), float)

    def test_a_seed_that_ends_in_zeros_keeps_its_name(self) -> None:
        # On 2026-12-25 a page's world had the seed 638006000. The publish
        # printed it `638006e3`, the gate looked for a file of that name, and
        # the promotion failed. A browser reads the same name in both.
        printed = 'const OPENING_BANK={seeds:{638006e3:"26f87e1ed9debe4c",1e3:"a",976600211:"b",0:"c"}};'
        self.assertEqual(verify.shim_constants(printed, "OPENING_BANK"), [
            {"seeds": {"638006000": "26f87e1ed9debe4c", "1000": "a", "976600211": "b", "0": "c"}}])

    def test_what_is_not_a_table_written_out_is_refused(self) -> None:
        for printed in (
            'fetch("bank.json")',
            "bank",
            "`a${b}`",
            '{"a":b}',
            '{"a":1',
            '{"a" 1}',
            "[1,2",
            "[1 2]",
            '"abc',
            '"a\nb"',
            r'"\u00zz"',
            r'"\x1"',
            "5px",
            "nullish",
            "",
        ):
            with self.subTest(printed=printed):
                with self.assertRaises(ValueError):
                    verify.read_js_literal(f"const A={printed}", 8)
                with self.assertRaises(ValueError):
                    verify.shim_constants(f"const A={printed}", "A")

    def test_the_publishs_own_pass_over_the_shim_leaves_tables_the_gate_reads(self) -> None:
        npx = shutil.which("npx")
        if not npx:
            self.skipTest("no npx here; neither does a publish on this machine print the shim again")
        publish = (self.ROOT / "beta" / "publish.sh").read_text(encoding="utf-8")
        package = re.search(r'^ESBUILD="([^"]+)"$', publish, re.MULTILINE)
        shim_call = re.search(r'npx --yes "\$ESBUILD" "\$out/shim\.js"((?:[ \t]*\\\n|[ \t]+--\S+)+)', publish)
        worker_call = re.search(r'npx --yes "\$ESBUILD" "\$out/worker\.js"((?:[ \t]*\\\n|[ \t]+--\S+)+)', publish)
        self.assertTrue(
            package and shim_call and worker_call,
            "beta/publish.sh no longer prints shim.js and worker.js the way this test follows; make it follow",
        )
        shim_flags = [flag for flag in shim_call.group(1).replace("\\\n", " ").split() if not flag.startswith("--outdir")]
        worker_flags = [flag for flag in worker_call.group(1).replace("\\\n", " ").split() if not flag.startswith("--outdir")]
        self.assertTrue(shim_flags and worker_flags, (shim_call.group(0), worker_call.group(0)))
        shim = (self.ROOT / "beta" / "shim.js").read_text(encoding="utf-8")
        # Filled the way `bake_openings.mjs` and `engine_delta.mjs` fill them.
        for name, table in (("OPENING_BANK", self.BANK), ("ENGINE_DELTAS", self.TABLE)):
            placeholder = f"const {name} = null;"
            self.assertEqual(shim.count(placeholder), 1, placeholder)
            written = json.dumps(table, ensure_ascii=False, separators=(",", ":"))
            shim = shim.replace(placeholder, f"const {name} = {written};")
        with tempfile.TemporaryDirectory(prefix="civvis-shim-printed-") as work:
            (pathlib.Path(work) / "shim.js").write_text(shim, encoding="utf-8")
            shutil.copy(self.ROOT / "beta" / "worker.js", pathlib.Path(work) / "worker.js")
            for target, flags in (("shim.js", shim_flags), ("worker.js", worker_flags)):
                ran = subprocess.run(
                    [npx, "--yes", package.group(1), target, *flags, "--outdir=printed"],
                    cwd=work, capture_output=True, text=True, timeout=600,
                )
                if ran.returncode != 0 and "[ERROR]" not in ran.stderr:
                    self.skipTest(f"the minifier could not be had here: {ran.stderr.strip()[:300]}")
                self.assertEqual(ran.returncode, 0, ran.stderr)
            printed = (pathlib.Path(work) / "printed" / "shim.js").read_text(encoding="utf-8")
            printed_worker = (pathlib.Path(work) / "printed" / "worker.js").read_text(encoding="utf-8")
        self.assertLess(len(printed), len(shim), "the pass printed nothing shorter")
        self.assertLess(len(printed_worker), len((self.ROOT / "beta" / "worker.js").read_text(encoding="utf-8")))
        self.assertEqual(verify.shim_constants(printed, "OPENING_BANK"), [self.BANK])
        self.assertEqual(verify.shim_constants(printed, "ENGINE_DELTAS"), [self.TABLE])
        # What stopped the publish is in what was read: a JSON reader does not get through this bank.
        declared = re.search(r"(?:\bconst\s+|,\s*)OPENING_BANK\s*=\s*", printed)
        with self.assertRaises(ValueError):
            json.JSONDecoder().raw_decode(printed, declared.end())


def map_report(
    *, full_frames=1, patch_frames=1, full_tiles=100, patch_tiles=5,
    full_bytes=1_000, patch_bytes=100,
):
    return {
        "fullMapFrames": full_frames,
        "patchFrames": patch_frames,
        "fullMapTiles": full_tiles,
        "patchTiles": patch_tiles,
        "fullMapBytes": full_bytes,
        "patchBytes": patch_bytes,
    }


class UncaughtTests(unittest.TestCase):
    def test_a_thrown_error_fails_and_a_warning_does_not(self):
        thrown = "TypeError: bad value\n    at tone (app_moments.js:41:17)"
        self.assertEqual(verify.uncaught_problems(["a warning", "another"]), [])
        problems = verify.uncaught_problems(["a warning", thrown, thrown])
        self.assertEqual(len(problems), 1)
        self.assertIn("threw 2 time(s)", problems[0])
        self.assertIn("TypeError: bad value", problems[0])

    def test_the_check_runs_with_sound_on(self):
        source = open(verify.__file__, encoding="utf-8").read()
        self.assertIn('"--autoplay-policy=no-user-gesture-required"', source)

    def test_the_check_builds_no_audio_context(self):
        # On a runner with no sound device this hung and failed every deploy.
        source = open(verify.__file__, encoding="utf-8").read()
        self.assertNotIn("await Promise.race", source)


class MapCanvasTests(unittest.TestCase):
    def test_the_painted_check_reads_the_map_canvas_by_id(self):
        # The first canvas in the document became the WebGL surface under the
        # map, which has no 2D context: every publish failed with -1 colours.
        self.assertIn("document.getElementById('map')", verify.MAP_CANVAS_COLOURS_JS)
        self.assertNotIn("querySelector('canvas')", verify.MAP_CANVAS_COLOURS_JS)

    def test_the_viewer_still_names_its_map_canvas(self):
        index = verify.pathlib.Path(verify.__file__).resolve().parent.parent
        html = (index / "web" / "index.html").read_text(encoding="utf-8")
        self.assertEqual(html.count('<canvas id="map">'), 1)


class MapDeliveryTests(unittest.TestCase):
    def test_current_lane_requires_a_patch(self):
        problems = verify.map_delivery_problems(
            map_report(patch_frames=0, patch_tiles=0, patch_bytes=0)
        )
        self.assertEqual(
            problems,
            ["the browser never received a map patch after its first frame"],
        )

    def test_pinned_stable_lane_may_predate_patches(self):
        problems = verify.map_delivery_problems(
            map_report(patch_frames=0, patch_tiles=0, patch_bytes=0),
            allow_legacy_full_map=True,
        )
        self.assertEqual(problems, [])

    def test_every_lane_still_requires_an_initial_complete_map(self):
        problems = verify.map_delivery_problems(
            map_report(full_frames=0, full_tiles=0, patch_frames=0),
            allow_legacy_full_map=True,
        )
        self.assertEqual(
            problems,
            ["the browser never received its initial complete map"],
        )

    def test_inefficient_patches_are_never_exempt(self):
        problems = verify.map_delivery_problems(
            map_report(patch_tiles=100, patch_bytes=1_000),
            allow_legacy_full_map=True,
        )
        self.assertEqual(len(problems), 2)
        self.assertIn("tiles per frame", problems[0])
        self.assertIn("bytes per frame", problems[1])

    def test_compact_patches_pass(self):
        self.assertEqual(verify.map_delivery_problems(map_report()), [])


class ScriptAheadTests(unittest.TestCase):
    """A simulator page's own script is asked for from the page's head by
    the address its loader asks for, or the gate says why not."""

    SCRIPT = "assets/app_debugger.js?v=" + "ab" * 32
    READS = """<script>const ahead = document.querySelector('meta[name="civvis-script-ahead"]');</script>"""

    def page(self, given, loader, reads: bool = True) -> str:
        return (
            "<head>"
            + (f'<meta name="civvis-script-ahead" content="{given}">' if given is not None else "")
            + (self.READS if reads else "")
            + "</head><body>"
            + (f'<script data-lazy-script="{loader}">load()</script>' if loader is not None else "")
            + "</body>")

    def test_a_page_given_its_loaders_address_passes(self) -> None:
        self.assertIsNone(verify.ahead_problem(self.page(self.SCRIPT, self.SCRIPT)))

    def test_a_page_from_before_it_asked_passes_as_it_was_published(self) -> None:
        self.assertIsNone(verify.ahead_problem(self.page(None, self.SCRIPT, reads=False)))

    def test_a_page_that_asks_and_is_given_nothing_is_refused(self) -> None:
        self.assertIn("not given the one script", verify.ahead_problem(self.page(None, self.SCRIPT)))
        self.assertIn("not given the one script", verify.ahead_problem(self.page(self.SCRIPT, None)))

    def test_another_address_than_the_loaders_is_a_second_download(self) -> None:
        other = "assets/app_debugger.js?v=" + "cd" * 32
        self.assertIn("one script, twice", verify.ahead_problem(self.page(other, self.SCRIPT)))

    def test_an_address_with_no_version_is_refused(self) -> None:
        bare = "assets/app_debugger.js"
        self.assertIn("not a content-versioned script", verify.ahead_problem(self.page(bare, bare)))

    def test_an_address_nothing_reads_is_refused(self) -> None:
        self.assertIn("never reads", verify.ahead_problem(self.page(self.SCRIPT, self.SCRIPT, reads=False)))

    def test_an_address_after_the_script_that_reads_it_is_refused(self) -> None:
        late = (
            "<head>" + self.READS + f'<meta name="civvis-script-ahead" content="{self.SCRIPT}">'
            + f'</head><body><script data-lazy-script="{self.SCRIPT}">load()</script></body>')
        self.assertIn("runs before the address", verify.ahead_problem(late))

    def test_the_viewer_reads_the_address_the_publish_writes(self) -> None:
        root = pathlib.Path(verify.__file__).resolve().parent.parent
        viewer = (root / "web" / "index.html").read_text(encoding="utf-8")
        publish = (root / "beta" / "publish.sh").read_text(encoding="utf-8")
        self.assertIn('meta[name="civvis-script-ahead"]', viewer)
        self.assertIn('<meta name="civvis-script-ahead" content="{lazy[0]}">', publish)
        # One definition of which pages run the script before their first
        # frame: the head asks for it on those, and the loader writes its tag
        # on those.
        self.assertEqual(viewer.count("window.CIVVIS_DEBUGGER_AHEAD"), 3)
        self.assertIn("if (window.CIVVIS_DEBUGGER_AHEAD) {", viewer)


class SheetsAfterTheWorldTests(unittest.TestCase):
    """A first visit's picture sheets are asked for once its world's file is
    in, or the gate says how early they were."""

    def test_sheets_asked_for_after_the_file_pass(self) -> None:
        self.assertIsNone(verify.sheets_problem({"world": 640.0, "sheets": [641.5, 641.5, 642.0, 642.1]}))

    def test_a_sheet_asked_for_while_the_file_is_on_its_way_is_named(self) -> None:
        problem = verify.sheets_problem({"world": 640.0, "sheets": [180.2, 180.4, 650.0, 651.0]})
        self.assertIn("2 of its first frame's 4 picture sheets", problem)
        self.assertIn("at 180 ms, the file in at 640 ms", problem)

    def test_a_visit_with_no_file_or_no_sheet_is_not_a_pass(self) -> None:
        self.assertIn("no world's file", verify.sheets_problem(None))
        self.assertIn("no world's file", verify.sheets_problem({"world": None, "sheets": [5.0]}))
        self.assertIn("none of its first frame's picture sheets", verify.sheets_problem({"world": 640.0, "sheets": []}))

    def test_the_gates_server_holds_a_worlds_file_and_nothing_else(self) -> None:
        root = pathlib.Path(tempfile.mkdtemp(prefix="civvis-held-"))
        self.addCleanup(shutil.rmtree, root, ignore_errors=True)
        bank = root / "assets" / "openings"
        bank.mkdir(parents=True)
        (bank / "7.json.gz").write_bytes(b"world")
        (root / "assets" / "sheet.webp").write_bytes(b"sheet")
        handler = __import__("functools").partial(verify.Handler, directory=str(root))
        server = verify.Server(("127.0.0.1", 0), handler)
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(setattr, verify.Handler, "world_seconds", 0.0)
        verify.Handler.world_seconds = 0.4

        def seconds(path: str) -> float:
            began = time.monotonic()
            with urllib.request.urlopen(f"http://127.0.0.1:{server.server_address[1]}{path}", timeout=10) as answer:
                answer.read()
            return time.monotonic() - began

        self.assertGreaterEqual(seconds("/assets/openings/7.json.gz?v=1"), 0.4)
        self.assertLess(seconds("/assets/sheet.webp?v=1"), 0.3)
        verify.Handler.world_seconds = 0.0
        self.assertLess(seconds("/assets/openings/7.json.gz?v=1"), 0.3)


class NoRecordingTests(unittest.TestCase):
    """A page is shown no turn its own engine has not played (operator
    2026-12-09: "we don't want a recording. we want the simulation to start
    immediately and be blazingly fast, but nothing from a precomputed
    recording"). The gate refuses a build that carries a recording, and a
    page that moves while it has no engine."""

    BANK = {"settings": {"ms": 0}, "engine_pace": 500, "seeds": {"7": "0123456789abcdef"},
            "modes": {"fronts": {"preset": "{}", "at": "0e1f2a3b4c5d-", "view": 0, "seeds": {"9": "fedcba9876543210"}}}}
    FILES = {"7.json.gz", "7.json.br", "0e1f2a3b4c5d-9.json.gz", "0e1f2a3b4c5d-9.json.br"}

    def test_a_bank_of_worlds_alone_passes(self) -> None:
        self.assertIsNone(verify.recording_problem(self.BANK, self.FILES))
        self.assertIsNone(verify.recording_problem({}, set()))

    def test_a_bank_that_names_a_recording_is_refused(self) -> None:
        problem = verify.recording_problem({**self.BANK, "turns": {"7": "aaaaaaaaaaaaaaaa"}}, self.FILES)
        self.assertIn("names a recording of a world's turns for its first visit", problem)
        modes = {"fronts": {**self.BANK["modes"]["fronts"], "turns": {"9": "bbbbbbbbbbbbbbbb"}}}
        problem = verify.recording_problem({**self.BANK, "modes": modes}, self.FILES)
        self.assertIn("for its fronts page", problem)

    def test_a_recording_left_in_the_folder_is_refused(self) -> None:
        for name in ("7.turns.json.gz", "7.turns.json.br", "0e1f2a3b4c5d-9.turns.json.gz"):
            problem = verify.recording_problem(self.BANK, self.FILES | {name})
            self.assertIn("carries 1 files of a world's recorded turns", problem, name)
            self.assertIn(name, problem)

    DRAWN = {"ready": False, "turns": 1, "lastTurn": 1, "played": {}, "opening": {"baked": True},
             "awaited": True, "loading": True, "note": None, "recordings": 0}
    STILL = {**DRAWN, "note": "Loading the game engine \u00b7 4%"}

    def still(self, later, *, drawn=None, noted=True):
        return verify.still_problem(drawn or self.DRAWN, later, "a first visit", noted=noted)

    def test_a_world_that_stood_still_and_said_why_passes(self) -> None:
        self.assertIsNone(self.still(self.STILL))
        # A shim from before the note, the stopwatch and the held globe says
        # nothing of them, and is held to standing still.
        old = {**self.DRAWN, "awaited": None, "loading": None}
        self.assertIsNone(self.still(old, drawn=old, noted=False))

    def test_a_turn_shown_with_no_engine_is_named(self) -> None:
        problem = self.still({**self.STILL, "turns": 8, "lastTurn": 8})
        self.assertIn("was shown turns no engine of its own had played", problem)
        self.assertIn("turn 1 when its world was drawn, turn 8", problem)
        # As a shim that played recordings said it: by its own count too.
        problem = self.still({**self.STILL, "turns": 8, "lastTurn": 8, "played": {"frames": 32, "turns": 7}})
        self.assertIn("7 of them from a recording", problem)
        self.assertIn("no engine of its own", self.still({**self.STILL, "played": {"turns": 1}}))
        # Another frame of the same turn is a turn's worth of play as well.
        self.assertIn("no engine of its own", self.still({**self.STILL, "lastTurn": 2}))

    def test_a_recording_asked_for_or_spoken_of_is_named(self) -> None:
        self.assertIn("asked for 1 files of recorded turns", self.still({**self.STILL, "recordings": 1}))
        problem = self.still({**self.STILL, "note": "Loading the game engine \u00b7 4%First turns from a recording"})
        self.assertIn("says its turns are from a recording", problem)

    def test_a_page_that_runs_its_clock_or_turns_its_world_is_named(self) -> None:
        self.assertIn("started its stopwatch", self.still({**self.STILL, "awaited": False}))
        self.assertIn("let its world turn", self.still({**self.STILL, "loading": False}))

    def test_a_still_world_that_does_not_say_why_is_named(self) -> None:
        self.assertIn("did not say why", self.still({**self.STILL, "note": None}))
        self.assertIn("did not say why", self.still({**self.STILL, "note": "One moment"}))
        self.assertIsNone(self.still({**self.STILL, "note": None}, noted=False))

    def test_a_visit_that_shows_nothing_of_a_world_with_no_engine_is_not_a_pass(self) -> None:
        self.assertIn("could not be read", self.still({}))
        self.assertIn("could not be read", verify.still_problem({}, self.STILL, "a first visit", noted=True))
        self.assertIn("engine was in while it was being held back", self.still({**self.STILL, "ready": True}))


class MarkerSizeTests(unittest.TestCase):
    """The build marker's size is expected in the units the viewer's own
    source prints, whatever the minifier named that source's variables."""

    SOURCE = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets" / "app.js"
    NAMED = "function formatBuildSize(bytes){return!Number.isSafeInteger(bytes)||bytes<=0?\"\":`${(bytes/1e6).toFixed(1)} MB`}"
    #: The same function as esbuild 0.24.0 prints it with --minify-identifiers,
    #: which the publish has asked for since #8478.
    SHORT = "function formatBuildSize(e){return!Number.isSafeInteger(e)||e<=0?\"\":`${(e/1e6).toFixed(1)} MB`}"

    def test_a_viewer_that_prints_megabytes_is_held_to_megabytes(self):
        current = self.SOURCE.read_text(encoding="utf-8")
        for name, source in (("as written", current), ("white space out", self.NAMED), ("names shortened", self.SHORT),
                             ("a name with a dollar", self.SHORT.replace("(e)", "($e)").replace("(e/", "($e/"))):
            with self.subTest(name):
                self.assertEqual(verify.marker_size('<span class="buildmark-size">' + source, 5087019), "Build 5.1 MB")

    def test_a_pinned_viewer_that_prints_mebibytes_is_held_to_those(self):
        old = "function formatBuildSize(bytes) { return `${(bytes / 1048576).toFixed(1)} MiB`; }"
        self.assertEqual(verify.marker_size("Build size" + old, 5087019), "Build size 4.9 MiB")
        # Another function's megabytes are not the marker's.
        other = "function formatBinarySize(n){return`${(n/1e6).toFixed(1)} MB`}"
        self.assertEqual(verify.marker_size("Build size" + old + other, 5087019), "Build size 4.9 MiB")


class RestFileTests(unittest.TestCase):
    def test_a_page_that_asks_for_a_file_has_it_beside_it(self):
        with tempfile.TemporaryDirectory() as scratch:
            lane = pathlib.Path(scratch)
            for name, text in (("home", "<p>no file</p>"), ("charts/civ-analytics", '{"tables":{},"rest":"tables.json"}')):
                (lane / name).mkdir(parents=True)
                (lane / name / "index.html").write_text(text, encoding="utf-8")
            pages, rest = ["home", "charts/civ-analytics", "charts/not-in-this-lane"], lane / "charts/civ-analytics/tables.json"
            self.assertIn("it is not there", verify.rest_problem(lane, pages))
            rest.write_text('{"tables": {"8/any/', encoding="utf-8")
            self.assertIn("cannot be read", verify.rest_problem(lane, pages))
            rest.write_text('{"tables": {}}', encoding="utf-8")
            self.assertIn("holds no tables", verify.rest_problem(lane, pages))
            rest.write_text('{"tables": {"8/any/all": {}}}', encoding="utf-8")
            self.assertIsNone(verify.rest_problem(lane, pages))

            # Other chart sidecar JSONs (e.g. details.json, genomes.json, games.json)
            # are validated as non-empty JSON payloads without requiring a `tables` key.
            interp = lane / "charts/civ-ai-interpretability"
            interp.mkdir(parents=True)
            (interp / "index.html").write_text('{"rest":"details.json"}', encoding="utf-8")
            pages.append("charts/civ-ai-interpretability")
            details = interp / "details.json"
            self.assertIn("it is not there", verify.rest_problem(lane, pages))
            details.write_text("{}", encoding="utf-8")
            self.assertIn("is empty", verify.rest_problem(lane, pages))
            details.write_text('{"genes":[]}', encoding="utf-8")
            self.assertIsNone(verify.rest_problem(lane, pages))


class LaneTests(unittest.TestCase):
    """The checks of a lane's files, each on a lane that holds what it reads."""

    def lane(self, *, page="", shim="", build=None, pages=(), files=None) -> verify.Lane:
        folder = pathlib.Path(tempfile.mkdtemp(prefix="civvis-lane-"))
        self.addCleanup(shutil.rmtree, folder, ignore_errors=True)
        for name, held in (files or {}).items():
            (folder / name).parent.mkdir(parents=True, exist_ok=True)
            (folder / name).write_bytes(held.encode("utf-8"))
        return verify.Lane("", folder, build or {"short": "0123456789"}, list(pages), page, shim)

    def refused(self, check, *given) -> tuple:
        with self.assertRaises(verify.Refused) as raised:
            check(*given)
        return raised.exception.args

    def test_a_file_is_asked_for_by_the_version_its_bytes_have(self):
        lane = self.lane(files={"worker.js": "work"})
        asks = lambda version: (f'"worker.js?v={version}"', r'"worker\.js\?v=([0-9a-f]+)"', "worker.js", "worker")
        lane.require_version(*asks(lane.digest("worker.js")))
        self.assertIn("gives worker version 00, but its bytes are", self.refused(lane.require_version, *asks("00"))[0])
        self.assertEqual(self.refused(lane.require_version, "", *asks("00")[1:]),
                         ("the published viewer has no content-versioned worker",))

    def test_a_picture_is_there_by_its_version_or_refused(self):
        lane = self.lane(files={"assets/a.webp": "a", "home/assets/b.webp": "b"})
        a, b = (f"assets/{name}.webp?v={hashlib.sha256(name.encode()).hexdigest()}" for name in "ab")
        self.assertTrue(lane.holds_picture(a) and lane.holds_picture(b, "home/"))
        for asked in (b, a[:-1] + "x", "assets/a.webp", a.replace("a.webp", "gone.webp")):
            self.assertFalse(lane.holds_picture(asked), asked)

    def test_home_prefetches_the_lanes_engine_but_still_needs_its_own_photographs(self):
        def version(name, data):
            return name + "?v=" + hashlib.sha256(data.encode()).hexdigest()

        files = {"assets/a.webp": "atlas", "home/assets/b.webp": "photo"}
        photo = version("assets/b.webp", "photo")
        files["home/index.html"] = f'<img src="{photo}">'
        parts = {}
        for part in verify.ENGINE_PARTS:
            data = ("\0asm" if part == "first" else "CVD1") + part
            name = f"assets/engine-halves/{hashlib.sha256(data.encode()).hexdigest()[:16]}.bin"
            files[name] = data
            parts[part] = version(name, data)
        parts["bytes"] = [9, 10, 9, 10, 9]
        shim = files["shim.js"] = f"const ENGINE_HALVES = {json.dumps(parts)};"
        lane = self.lane(page=f'"{version("assets/a.webp", "atlas")}"', shim=shim, pages=["home"], files=files)
        self.assertEqual(cache_bust.prefetch_engine(lane.folder, "a" * 64), 1)
        verify.check_engine_halves(lane)
        verify.check_pictures(lane)

        home = lane.folder / "home/index.html"
        published = home.read_text(encoding="utf-8")
        first = "../" + parts["first"]
        self.assertIn(first, published)
        for wrong in ("../" + parts["second"], parts["first"], "../" + first, "/test/" + first, "missing.wasm"):
            with self.subTest(address=wrong):
                home.write_text(published.replace(first, wrong), encoding="utf-8")
                self.assertIn("engine", self.refused(verify.check_pictures, lane)[0])
        home.write_text(published.replace("const parts = [", "const parts = [invalid,"), encoding="utf-8")
        self.assertIn("unreadable engine parts", self.refused(verify.check_pictures, lane)[0])
        # A previously built lane adds the prefix while the script runs.
        old = published.replace('"../assets/', '"assets/').replace('new URL(part,', 'new URL("../" + part,')
        home.write_text(old, encoding="utf-8")
        verify.check_pictures(lane)
        home.write_text(old.replace(parts["first"], parts["second"]), encoding="utf-8")
        self.assertIn("engine", self.refused(verify.check_pictures, lane)[0])
        for broken in ("assets/b.webp", version("assets/b.webp", "stale"), parts["first"]):
            home.write_text(published.replace(photo, broken), encoding="utf-8")
            self.assertIn("photograph", self.refused(verify.check_pictures, lane)[0])

    def test_home_can_prefetch_a_whole_engine_from_a_lane_without_parts(self):
        atlas = f'"assets/a.webp?v={hashlib.sha256(b"a").hexdigest()}"'
        for shim in ("", "const ENGINE_HALVES = null;"):
            with self.subTest(shim=shim):
                lane = self.lane(page=atlas, shim=shim, pages=["home"], files={
                    "assets/a.webp": "a", "home/index.html": "<body></body>", "shim.js": shim,
                })
                self.assertEqual(cache_bust.prefetch_engine(lane.folder, "a" * 64), 1)
                verify.check_engine_halves(lane)
                verify.check_pictures(lane)

    def test_a_table_the_shim_does_not_state_once_is_refused(self):
        self.assertEqual(self.lane(shim="const T = {a: 1};").shim_table("T", "no table"), {"a": 1})
        self.assertEqual(self.refused(self.lane(shim="").shim_table, "T", "no table"), ("no table",))
        self.assertEqual(self.refused(self.lane(shim="const T = 1; const T = 2;").shim_table, "T", "no table"), ("no table",))
        unread, said = self.refused(self.lane(shim="const T = make();").shim_table, "T", "no table")
        self.assertIn("T is not a table written out", unread)
        self.assertEqual(said, "no table")

    def test_a_lane_published_without_differences_or_worlds_has_no_files_of_them(self):
        shim = "const ENGINE_DELTAS = null; const OPENING_BANK = null;"
        verify.check_engine_deltas(self.lane(shim=shim))
        self.assertEqual(verify.check_openings(self.lane(shim=shim)), verify.Openings())
        left = self.lane(shim=shim, files={"assets/engine-deltas/0.bin.gz": "x", "assets/openings/0.json.gz": "x"})
        self.assertEqual(self.refused(verify.check_engine_deltas, left),
                         ("the lane carries engine differences its shim does not name",))
        self.assertEqual(self.refused(verify.check_openings, left),
                         ("the lane carries baked openings its shim does not name",))

    @staticmethod
    def staged(*stages: bytes) -> bytes:
        """Stages of a part in one file, as beta/engine_halves.mjs lays them."""
        return b"CVS1" + bytes([len(stages)]) + b"".join(len(one).to_bytes(4, "little") for one in stages) + b"".join(stages)

    def test_a_start_from_an_older_engine_is_the_files_the_shim_names(self):
        held, module = "5e" * 32, b"\0asm first"
        first = hashlib.sha256(module).hexdigest()
        raw = {"": b"CVD1 whole", ".first": b"CVD1 first", ".second": b"CVD1 second", ".third": b"CVD1 third"}
        packed = {name: gzip.compress(sent, mtime=0) for name, sent in raw.items()}
        at = {name: f"assets/engine-deltas/{held[:16]}{name}.bin.gz?v={hashlib.sha256(sent).hexdigest()[:16]}"
              for name, sent in packed.items()}

        def lane(starts, names=tuple(raw), deltas=None, sent=module, sizes=len(module)):
            made = self.lane(files={"civvis.wasm": "engine"}, shim="const ENGINE_DELTAS = %s; const ENGINE_STARTS = %s; const ENGINE_HALVES = %s;" % (
                json.dumps({held: at[""]} if deltas is None else deltas), json.dumps(starts), json.dumps({"first": "a.wasm?v=0", "bytes": [sizes]})))
            (made.folder / "a.wasm").write_bytes(sent)
            folder = made.folder / "assets" / "engine-deltas"
            folder.mkdir(parents=True)
            for name in names:
                (folder / f"{held[:16]}{name}.bin.gz").write_bytes(packed[name])
            index = {"engine": hashlib.sha256(b"engine").hexdigest(), "deltas": {held: {}}}
            (folder / "index.json").write_text(json.dumps(index), encoding="utf-8")
            return made

        def start_of(*names):
            return {"parts": [at[name] for name in names], "bytes": [len(raw[name]) for name in names]}

        start = start_of(".first", ".second", ".third")
        starts = {"turns": [10, 30], "cut": 2, "versions": [first, "cd" * 32, "ef" * 32], "from": {held: start}}
        verify.check_engine_deltas(lane(starts))
        # A lane from before 2026-12-31's noon has two.
        verify.check_engine_deltas(lane({"turns": [30], "versions": [first, "cd" * 32], "from": {held: start_of(".first", ".second")}},
                                        names=("", ".first", ".second")))
        verify.check_engine_deltas(lane(None, names=("",)))
        # The first part in stages, and its difference as well.
        raw[".first"] = self.staged(b"CVD1 one", b"CVD1 the second", b"CVD1 3")
        packed[".first"] = gzip.compress(raw[".first"], mtime=0)
        at[".first"] = f"assets/engine-deltas/{held[:16]}.first.bin.gz?v={hashlib.sha256(packed['.first']).hexdigest()[:16]}"
        stages = {"turns": [1, 3, 10, 30], "cut": 4, "versions": [first, *(f"{n}{n}" * 32 for n in range(4))],
                  "from": {held: {**start, "parts": [at[".first"], *start["parts"][1:]], "bytes": [[8, 15, 6], *start["bytes"][1:]]}}}
        part = {"sent": self.staged(module, b"CVD1", b"CVD1 x"), "sizes": [len(module), 4, 6]}
        verify.check_engine_deltas(lane(stages, **part))
        for wrong, more, said in (
                ({**stages, "turns": [1, 10, 30]}, part, "the start from 5e5e5e5e5e5e5e5e is not in as many parts as it has turns to go on them"),
                ({**stages, "from": {held: {**stages["from"][held], "bytes": [[8, 14, 7], *start["bytes"][1:]]}}}, part,
                 "the first part's difference from 5e5e5e5e5e5e5e5e is not the file its address names"),
                (stages, {**part, "sizes": [len(module) + 1, 3, 6]}, "the engine's starts are not of the first part the shim names"),
                ({**stages, "versions": ["ee" * 32, *stages["versions"][1:]]}, part, "the engine's starts are not of the first part the shim names")):
            with self.subTest(said=said):
                self.assertEqual(self.refused(verify.check_engine_deltas, lane(wrong, **more)), (said,))
        raw[".first"] = b"CVD1 first"
        packed[".first"] = gzip.compress(raw[".first"], mtime=0)
        for wrong, names, deltas, said in (
                (starts, ("", ".first", ".third"), None, "the second part's difference from 5e5e5e5e5e5e5e5e is not where the shim says"),
                (starts, (".first", ".second", ".third"), {}, "the first part's difference from 5e5e5e5e5e5e5e5e is not where the shim says"),
                (None, tuple(raw), None, "the lane carries engine differences its shim does not name"),
                ({**starts, "from": {held: {**start, "bytes": [1, 2, 3]}}}, tuple(raw), None,
                 "the first part's difference from 5e5e5e5e5e5e5e5e is not the file its address names"),
                ({**starts, "from": {held: {**start, "bytes": [1, 2]}}}, tuple(raw), None,
                 "the start from 5e5e5e5e5e5e5e5e is not in as many parts as it has turns to go on them"),
                ({**starts, "versions": ["ee" * 32, "cd" * 32, "ef" * 32]}, tuple(raw), None,
                 "the engine's starts are not of the first part the shim names")):
            with self.subTest(said=said):
                self.assertEqual(self.refused(verify.check_engine_deltas, lane(wrong, names, deltas)), (said,))

    def test_a_difference_to_the_first_part_alone_is_the_file_the_shim_names(self):
        held, module, sent = "5e" * 8, b"\0asm first", b"CVD1 first"
        first = hashlib.sha256(module).hexdigest()
        packed = gzip.compress(sent, mtime=0)
        version = hashlib.sha256(packed).hexdigest()[:16]
        firsts = {"version": first, "from": {held: [version, len(sent)]}}
        whole = {held * 4: f"assets/engine-deltas/{held}.bin.gz?v={version}"}

        def lane(told, files=(f"{held}.first",), deltas=None, engine=b"engine"):
            made = self.lane(files={"civvis.wasm": "engine"}, shim="const ENGINE_DELTAS = %s; const ENGINE_FIRSTS = %s; const ENGINE_HALVES = %s;" % (
                json.dumps(deltas or {}), json.dumps(told), json.dumps({"first": "a.wasm?v=0", "bytes": [len(module)]})))
            (made.folder / "a.wasm").write_bytes(module)
            folder = made.folder / "assets" / "engine-deltas"
            folder.mkdir(parents=True)
            for name in files:
                (folder / f"{name}.bin.gz").write_bytes(packed)
            index = {"engine": hashlib.sha256(engine).hexdigest(), "deltas": deltas or {}}
            (folder / "index.json").write_text(json.dumps(index), encoding="utf-8")
            return made

        verify.check_engine_deltas(lane(firsts))
        # Of a part in stages every version is told, and the first is held against it.
        verify.check_engine_deltas(lane({"versions": [first, "cd" * 32], "from": firsts["from"]}))
        verify.check_engine_deltas(lane(None, files=()))
        missing = f"the first part's difference from {held} is not where the shim says"
        for wrong, more, said in (
                (firsts, {"files": ()}, missing),
                (firsts, {"files": (held, f"{held}.first"), "deltas": whole}, missing),
                ({**firsts, "from": {held + "/..": [version, len(sent)]}}, {}, f"the first part's difference from {held}/.. is not where the shim says"),
                (None, {}, "the lane carries engine differences its shim does not name"),
                (firsts, {"engine": b"another"}, "the engine differences' index is not this lane's"),
                ({**firsts, "from": {held: ["0" * 16, len(sent)]}}, {}, f"the first part's difference from {held} is not the file its address names"),
                ({**firsts, "from": {held: [version, 1]}}, {}, f"the first part's difference from {held} is not the file its address names"),
                ({"versions": ["ee" * 32, first], "from": firsts["from"]}, {}, "the differences to the first part alone are not to the one the shim names"),
                ({**firsts, "version": "ee" * 32}, {}, "the differences to the first part alone are not to the one the shim names")):
            with self.subTest(said=said, more=more):
                self.assertEqual(self.refused(verify.check_engine_deltas, lane(wrong, **more)), (said,))

    def test_an_older_engine_a_lane_carries_is_the_one_it_is_named_for(self):
        old = b"an engine of before"
        held, packed = hashlib.sha256(old).hexdigest(), gzip.compress(old, mtime=0)
        told = {"file": f"{held[:16]}.engine.gz", "v": hashlib.sha256(packed).hexdigest()[:16]}
        other = gzip.compress(b"another", mtime=0)

        def folder(engines, file=packed):
            at = self.lane(shim="const ENGINE_DELTAS = null;").folder
            if file is not None:
                (at / f"{held[:16]}.engine.gz").write_bytes(file)
            (at / "index.json").write_text(json.dumps({"engines": engines}), encoding="utf-8")
            return at

        verify.check_past_engines(folder({held: told}))
        verify.check_past_engines(folder({}, file=None))
        for engines, file, said in (
                ({held: told}, None, f"the older engine {held[:16]} is not where the index says"),
                ({held: {**told, "file": "x.engine.gz"}}, packed, f"the older engine {held[:16]} is not where the index says"),
                ({held: told}, other, f"the older engine {held[:16]} is another"),
                ({held: {**told, "v": hashlib.sha256(other).hexdigest()[:16]}}, other, f"the older engine {held[:16]} is another"),
                ({}, packed, "the lane carries older engines its index does not name")):
            with self.subTest(said=said):
                self.assertEqual(self.refused(verify.check_past_engines, folder(engines, file)), (said,))

    def test_the_page_starts_the_thread_its_shim_takes_with_the_part_its_shim_names(self):
        part, other = (f"assets/engine-halves/{digit * 16}.bin?v={digit * 64}" for digit in "ab")
        script = '<script data-thread-first>{{const s={};}}</script>'.format
        tag, takes = '<script src="shim.js?v=00"></script>', "window.civvisThread;"
        named = f'const ENGINE_HALVES = {{"first": "{part}"}};'
        for page, shim, problem in (
                (script(f'"{part}"') + tag, takes + named, None),
                (script("null") + tag, takes + "const ENGINE_HALVES = null;", None),
                (tag, named, None),
                (tag, takes + named, "the published viewer does not start its engine's thread before its shim"),
                (tag + script(f'"{part}"'), takes + named, "the published viewer does not start its engine's thread before its shim"),
                (script("null") + tag, named, "the published viewer starts a thread for its engine that its shim does not take"),
                (script(f'"{other}"') + tag, takes + named, "the published viewer asks for another first part of its engine than its shim"),
                (script("null") + tag, takes + named, "the published viewer asks for another first part of its engine than its shim")):
            with self.subTest(page=page, shim=shim):
                lane = self.lane(page=page, shim=shim)
                if problem:
                    self.assertEqual(self.refused(verify.check_thread_first, lane), (problem,))
                else:
                    verify.check_thread_first(lane)

    def test_an_engine_in_parts_is_the_files_the_shim_names(self):
        module = b"\0asm\1\0\0\0"
        parts = {name: (module if name == "first" else b"CVD1") + name.encode() for name in verify.ENGINE_PARTS}
        table = {name: "assets/engine-halves/{0:.16}.bin?v={0}".format(hashlib.sha256(part).hexdigest())
                 for name, part in parts.items()}

        def lane(shim_table, *names):
            made = self.lane(shim=f"const ENGINE_HALVES = {json.dumps(shim_table)};")
            for name in names:
                file = made.folder / table[name].split("?")[0]
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_bytes(parts[name])
            return made

        def sized(*names):
            return {**{name: table[name] for name in names}, "bytes": [len(parts[name]) for name in names]}

        verify.check_engine_halves(lane(sized(*parts), *parts))
        self.assertEqual(self.refused(verify.check_engine_halves, lane(sized(*parts), "first", "second", "fourth")),
                         ("the engine's third part is not where the shim says",))
        verify.check_engine_halves(lane(sized(*list(parts)[:4]), *list(parts)[:4]))
        # The first in stages: the engine and the differences from it, in one file.
        one, of_one = parts["first"], table["first"]
        for made, sizes, good in (((module, b"CVD1 b", b"CVD1 cc"), [8, 6, 7], True), ((module, b"CVD1 b", b"CVD1 cc"), [8, 7, 6], False),
                                  ((module, module), [8, 8], False), ((b"CVD1 aaa", b"CVD1 b"), [8, 6], False), ((module, b"CVD1 b"), 27, False)):
            parts["first"] = self.staged(*made)
            table["first"] = "assets/engine-halves/{0:.16}.bin?v={0}".format(hashlib.sha256(parts["first"]).hexdigest())
            told = {**sized(*parts), "bytes": [sizes, *(len(parts[name]) for name in list(parts)[1:])]}
            with self.subTest(sizes=sizes):
                if good:
                    verify.check_engine_halves(lane(told, *parts))
                else:
                    self.assertEqual(self.refused(verify.check_engine_halves, lane(told, *parts)), ("the engine's first part is not the file its address names",))
        parts["first"], table["first"] = one, of_one
        # A lane of an older revision has three or two, and each is a module;
        # one of this has the later ones as differences.
        self.assertEqual(self.refused(verify.check_engine_halves, lane(sized("first", "second"), "first", "second")),
                         ("the engine's second part is not the file its address names",))
        for name in parts:
            parts[name] = module + name.encode()
            table[name] = "assets/engine-halves/{0:.16}.bin?v={0}".format(hashlib.sha256(parts[name]).hexdigest())
        self.assertEqual(self.refused(verify.check_engine_halves, lane(sized(*parts), *parts)),
                         ("the engine's second part is not the file its address names",))
        verify.check_engine_halves(lane(sized("first", "second", "third"), "first", "second", "third"))
        whole = sized("first", "second")
        verify.check_engine_halves(lane(whole, "first", "second"))
        table = {name: table[name] for name in ("first", "second")}
        # The step failed, or the shim is from before it.
        verify.check_engine_halves(lane(None))
        verify.check_engine_halves(self.lane(shim="const ENGINE_DELTAS = null;"))
        for shim_table, names, said in (
                (whole, ("first",), "the engine's second part is not where the shim says"),
                ({**whole, "bytes": [1, 2]}, ("first", "second"), "the engine's first part is not the file its address names"),
                ({**whole, "first": whole["second"].replace("?v=", "?v=0")}, ("first", "second"),
                 "the engine's first part is not where the shim says"),
                (None, ("first",), "the lane carries parts of an engine its shim does not name"),
                (table, ("first", "second"), "the lane carries parts of an engine its shim does not name")):
            self.assertEqual(self.refused(verify.check_engine_halves, lane(shim_table, *names)), (said,))

    def test_every_download_the_page_links_that_no_job_builds_is_named(self):
        links = lambda *names: {"download/index.html": "".join(f'"releases/latest/download/{name}"' for name in names)}
        lane = self.lane(pages=["download"], files=links("toaster.zip", "kettle.zip"))
        self.assertEqual(self.refused(verify.check_downloads, lane), tuple(
            f"the download page links {name}.zip, which no release job builds" for name in ("kettle", "toaster")))
        self.assertEqual(self.refused(verify.check_downloads, self.lane(pages=["download"], files=links())),
                         ("the download page links no release assets at all",))

    def test_the_marker_says_the_commit_its_age_the_builds_and_the_size_in_that_order(self):
        lane = self.lane(page="formatBuildSize server_artifact_bytes buildmark-size", shim="download_bytes",
                         build={"short": "0123456789", "wasm_bytes": 9 << 20, "download_bytes": 3 << 20})
        parts = ["0123456", "Commit is 1h old", "Build is 2m old", "Build 3.0 MiB"]
        self.assertEqual(verify.marker_problems(lane, " ".join(parts)), [])
        self.assertIn("order is not commit, commit age, build age, build size",
                      verify.marker_problems(lane, " ".join(parts[::-1]))[0])
        unsized = verify.marker_problems(lane, " ".join(parts[:3]))
        self.assertEqual(len(unsized), 2)
        self.assertIn("does not show 'Build 3.0 MiB'", unsized[0])
        # A shim from before the manifest counted the download shows the engine's own size.
        older = dataclasses.replace(lane, shim="")
        self.assertEqual(verify.marker_problems(older, " ".join([*parts[:3], "Build 9.0 MiB"])), [])


class BankCopiesTests(unittest.TestCase):
    """The bank a first visit's world comes from is gzip the page decodes
    itself, and the site sends a browser that reads brotli each file's text
    in brotli in its place. The check's own server does the same, so its
    visits read what a visitor's browser is sent, and each copy is held to
    its file's text."""

    def setUp(self) -> None:
        self.root = pathlib.Path(tempfile.mkdtemp(prefix="civvis-bank-"))
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.bank = self.root / "assets" / "openings"
        self.bank.mkdir(parents=True)
        self.text = json.dumps({"state": {"seed": 7}, "rules": {}}).encode()
        (self.bank / "7.json.gz").write_bytes(gzip.compress(self.text))

    def ask(self, port: int, path: str, accepts: str):
        request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", headers={"Accept-Encoding": accepts})
        with urllib.request.urlopen(request, timeout=10) as answer:
            return answer.read(), answer.headers

    def test_the_checks_server_sends_a_bank_file_as_the_site_does(self) -> None:
        (self.bank / "7.json.br").write_bytes(b"the text, in brotli")
        (self.bank / "8.json.gz").write_bytes(b"a file with no copy")
        elsewhere = self.root / "assets" / "other"
        elsewhere.mkdir()
        (elsewhere / "7.json.gz").write_bytes(b"no file of the bank")
        (elsewhere / "7.json.br").write_bytes(b"and no copy of one")
        port = verify.free_port()
        httpd = verify.serve(self.root, port)
        self.addCleanup(httpd.server_close)
        self.addCleanup(httpd.shutdown)
        sent = verify.Handler.bank_copies_sent

        body, headers = self.ask(port, "/assets/openings/7.json.gz?v=abc", "gzip, deflate, br")
        self.assertEqual(body, b"the text, in brotli")
        self.assertEqual(headers["Content-Encoding"], "br")
        self.assertEqual(headers["Content-Type"], "application/json")
        self.assertEqual(headers["Vary"], "Accept-Encoding")
        self.assertEqual(headers["Content-Length"], str(len(body)))
        self.assertEqual(verify.Handler.bank_copies_sent, sent + 1)

        for path, accepts, why in (
                ("/assets/openings/7.json.gz?v=abc", "gzip, deflate", "a browser that reads no brotli"),
                ("/assets/openings/7.json.gz", "brotli", "an encoding that is not br"),
                ("/assets/openings/8.json.gz", "br", "a file with no copy"),
                ("/assets/other/7.json.gz", "br", "a file that is not the bank's")):
            body, headers = self.ask(port, path, accepts)
            self.assertEqual(body, (self.root / path.split("?")[0].lstrip("/")).read_bytes(), why)
            self.assertIsNone(headers["Content-Encoding"], why)
        self.assertEqual(verify.Handler.bank_copies_sent, sent + 1)

    @unittest.skipUnless(shutil.which("node"), "needs node, which writes the copies")
    def test_a_copy_is_held_to_its_files_text(self) -> None:
        copy = lambda text: subprocess.run(
            ["node", "-e", "process.stdout.write(require('node:zlib').brotliCompressSync(require('node:fs').readFileSync(0)))"],
            input=text, capture_output=True, check=True).stdout
        (self.bank / "0e1f2a3b4c5d-9.json.gz").write_bytes(gzip.compress(b'{"state":{}}'))
        names = ["7.json.gz", "0e1f2a3b4c5d-9.json.gz"]
        (self.bank / "7.json.br").write_bytes(copy(self.text))
        (self.bank / "0e1f2a3b4c5d-9.json.br").write_bytes(copy(b'{"state":{}}'))
        self.assertIsNone(verify.bank_copies_problem(self.bank, names))

        (self.bank / "0e1f2a3b4c5d-9.json.br").write_bytes(copy(b'{"state":{"turn":1}}'))
        self.assertIn("0e1f2a3b4c5d-9.json.br is not the text", verify.bank_copies_problem(self.bank, names))
        (self.bank / "0e1f2a3b4c5d-9.json.br").write_bytes(b"not brotli")
        self.assertIn("0e1f2a3b4c5d-9.json.br is not the text", verify.bank_copies_problem(self.bank, names))
        (self.bank / "0e1f2a3b4c5d-9.json.br").unlink()
        self.assertIn("0e1f2a3b4c5d-9.json.br is not the text", verify.bank_copies_problem(self.bank, names))

    def test_copies_cannot_be_read_without_node(self) -> None:
        with mock.patch.object(verify.shutil, "which", return_value=None):
            self.assertIn("without node", verify.bank_copies_problem(self.bank, ["7.json.gz"]))


if __name__ == "__main__":
    unittest.main()
