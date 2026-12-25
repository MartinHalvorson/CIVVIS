#!/usr/bin/env python3
"""`beta/live_check.py` against sites that answer rightly and wrongly.

    python3 beta/live_check_test.py

No network: the site is a function here, answering from a tree like the one
a publish uploads, with each fault this is for switched on in turn. The first
of them is the one it was written after (2026-12-15): a lane whose engine
was left out of the upload, and a site that answers the plain address with
an earlier deployment's engine to a request that reads no compression.
"""

from __future__ import annotations

import contextlib
import gzip
import hashlib
import http.client
import inspect
import io
import itertools
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
import urllib.error
import urllib.parse
import urllib.request
import zlib
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import live_check  # noqa: E402
from live_check import (  # noqa: E402
    Unlearned, asked, brotli_decoded, check, fetch, files_of, judged, judged_file, judged_other, keeping, lane_of,
    not_held, requests_for, shows)

BASE = "https://site.example"


def engine_of(name: str) -> bytes:
    return b"\0asm\x01\0\0\0" + (name.encode() * 400)


def brotli_of(engine: bytes) -> bytes:
    """Stands for a brotli copy: bytes that are not the engine and that only
    `unbrotli` below reads."""
    return b"BR:" + engine[::-1]


def unbrotli(data: bytes) -> bytes:
    """Reads what `brotli_of` writes, as `brotli_decoded` reads brotli: what
    it cannot read is a `ValueError`."""
    if not data.startswith(b"BR:"):
        raise ValueError("not brotli")
    return data[3:][::-1]


class Site:
    """A tree as a publish uploads it, and a site that serves it: the stable
    lane with its engine, the head lane at test/ with its engine left out."""

    def __init__(self, root: Path):
        self.root = root
        self.engines = {"": engine_of("stable"), "/test": engine_of("head")}
        self.versions = {"": "a" * 64, "/test": "b" * 64}
        for at, engine in self.engines.items():
            lane = self.lane(at)
            lane.mkdir(parents=True, exist_ok=True)
            (lane / "build.json").write_text(json.dumps(
                {"commit": ("1" if at else "2") * 40, "short": "head123" if at else "stable1",
                 "built_at": "2026-12-15T10:24:01Z"}), encoding="utf-8")
            (lane / "civvis.wasm.br").write_bytes(brotli_of(engine))
            (lane / "civvis.wasm.gz").write_bytes(gzip.compress(engine, mtime=0))
            (lane / "shim.js").write_text(f'const ENGINE="civvis.wasm?v={self.versions[at]}";', encoding="utf-8")
            if not at:
                (lane / "civvis.wasm").write_bytes(engine)
        # What the site does. Each is a fault, or a state, to switch on.
        self.stale = {}        # (address, accepts) -> an earlier engine, or a list of them answered one by one
        self.status = {}       # (address, accepts) -> a status to answer with
        self.kind = "application/wasm"
        self.stamps = None     # address -> a stamp the site shows instead
        self.down = 0          # how many requests fail before one is answered
        self.failure = OSError("connection reset")  # how they fail
        self.reencoded = False  # brotli answers that are not the stored copy
        self.asked = []

    def lane(self, at: str) -> Path:
        return self.root / at.strip("/") if at else self.root

    def fetch(self, url: str, accepts):
        assert url.startswith(BASE), url
        address = url[len(BASE):]
        path = address.split("?")[0]
        self.asked.append((address, accepts))
        if path.endswith("/build.json"):
            at = path[:-len("/build.json")]
            stamp = json.loads((self.lane(at) / "build.json").read_text(encoding="utf-8"))
            if self.stamps and at in self.stamps:
                stamp = self.stamps[at]
            return 200, {"content-type": "application/json"}, json.dumps(stamp).encode()
        if self.down > 0:
            self.down -= 1
            raise self.failure
        at = path[:-len("/civvis.wasm")]
        key = (address, accepts)
        if key in self.status:
            return self.status[key], {"content-type": "text/html"}, b"<!doctype html>"
        stale = self.stale.get(key)
        if isinstance(stale, list):
            stale = stale.pop(0) if stale else None
        engine = self.engines[at] if stale is None else stale
        headers = {"content-type": self.kind}
        if accepts == "br":
            body = brotli_of(engine)
            if self.reencoded:
                body = b"BR:" + b"\0" + engine[::-1]
            return 200, {**headers, "content-encoding": "br"}, body
        if accepts == "gzip":
            return 200, {**headers, "content-encoding": "gzip"}, gzip.compress(engine, compresslevel=1)
        return 200, headers, engine


class Checked(unittest.TestCase):
    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.site = Site(Path(self.scratch.name))

    def check(self, base=BASE, **more):
        how = {"fetcher": self.site.fetch, "wait": 0, "every": 0, "pause": 0, "confirm": (0,),
               "decode_brotli": unbrotli, "sleep": lambda seconds: None}
        how.update(more)
        return check(self.site.root, base, **how)

    def command(self, check=None, argv=None, **more):
        """`main`'s exit code, out and err, with `check` (by default this
        test's site) in the place of the real one."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            original = live_check.check
            live_check.check = check or (lambda site, url, wait, files=False: self.check(files=files, **more))
            try:
                code = live_check.main([str(self.site.root), "--url", BASE] + (argv or []))
            finally:
                live_check.check = original
        return code, out.getvalue(), err.getvalue()

    def lanes(self):
        return [lane_of(self.site.root, ""), lane_of(self.site.root, "test")]

    def engine_requests(self):
        return [one for one in self.site.asked if "civvis.wasm" in one[0]]

    def stamp_requests(self):
        return [one for one in self.site.asked if "build.json" in one[0]]


class ASiteThatServesWhatWasBuilt(Checked):
    def test_every_request_is_confirmed_and_nothing_else_is_said(self):
        right, unlearned, wrong = self.check()
        self.assertEqual((unlearned, wrong), ([], []))
        self.assertEqual(len(right), 8)
        self.assertIn("/test/civvis.wasm asked for no encoding: the engine", right[-1])

    def test_each_lane_is_asked_at_its_page_s_address_and_three_ways_at_the_plain_one(self):
        self.check()
        engines = [one for one in self.site.asked if "civvis.wasm" in one[0]]
        self.assertEqual(engines, [
            (f"/civvis.wasm?v={'a' * 64}", "br"), ("/civvis.wasm", "br"), ("/civvis.wasm", "gzip"), ("/civvis.wasm", None),
            (f"/test/civvis.wasm?v={'b' * 64}", "br"), ("/test/civvis.wasm", "br"), ("/test/civvis.wasm", "gzip"),
            ("/test/civvis.wasm", None),
        ])

    def test_nothing_that_was_the_engine_is_asked_for_twice_or_waited_on(self):
        slept = []
        self.check(confirm=(20,), sleep=slept.append)
        self.assertEqual(len(self.engine_requests()), 8)
        self.assertEqual(slept, [])

    def test_a_lane_left_out_of_the_upload_is_held_to_the_engine_its_gzip_copy_is(self):
        self.assertFalse((self.site.root / "test" / "civvis.wasm").exists())
        self.assertEqual(lane_of(self.site.root, "test")["engine"], self.site.engines["/test"])
        self.assertEqual(lane_of(self.site.root, "")["engine"], self.site.engines[""])

    def test_a_lane_with_its_engine_is_held_to_it_and_not_to_its_gzip_copy(self):
        (self.site.root / "civvis.wasm.gz").write_bytes(gzip.compress(engine_of("another")))
        self.assertEqual(lane_of(self.site.root, "")["engine"], self.site.engines[""])

    def test_gzip_at_another_setting_than_the_stored_copy_is_still_the_engine(self):
        stored = (self.site.root / "civvis.wasm.gz").read_bytes()
        _, _, sent = self.site.fetch(BASE + "/civvis.wasm", "gzip")
        self.assertNotEqual(sent, stored)
        self.assertEqual(self.check()[2], [])

    def test_brotli_at_another_setting_than_the_stored_copy_is_still_the_engine(self):
        self.site.reencoded = True
        right, unlearned, wrong = self.check(decode_brotli=lambda data: data[4:][::-1])
        self.assertEqual((unlearned, wrong), ([], []))
        self.assertEqual(len(right), 8)

    def test_every_brotli_answer_is_decoded_the_lane_s_own_copy_too(self):
        read = []

        def decoder(data):
            read.append(data)
            return unbrotli(data)

        right, unlearned, wrong = self.check(decode_brotli=decoder)
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertEqual(read, [(self.site.root / "civvis.wasm.br").read_bytes()] * 2
                         + [(self.site.root / "test" / "civvis.wasm.br").read_bytes()] * 2)

    def test_an_answer_said_to_be_identity_is_read_as_it_is(self):
        lane = lane_of(self.site.root, "")
        said = {"content-encoding": "identity", "content-type": "application/wasm"}
        self.assertEqual(judged(lane, "x", (200, said, self.site.engines[""])), (None, None))
        wrong, unknown = judged(lane, "x", (200, said, engine_of("earlier")))
        self.assertTrue(wrong.startswith("x: sent "), wrong)
        self.assertIsNone(unknown)

    def test_an_empty_answer_is_not_the_engine(self):
        # As it is, or brotli that reads as nothing: no bytes are other bytes.
        lane = lane_of(self.site.root, "")
        for headers, decoder in (({"content-type": "application/wasm"}, unbrotli),
                                 ({"content-type": "application/wasm", "content-encoding": "br"}, lambda data: b"")):
            with self.subTest(headers=headers):
                wrong, unknown = judged(lane, "x", (200, headers, b""), decoder)
                self.assertTrue((wrong or "").startswith("x: sent 0 bytes (sha256 "), wrong)
                self.assertIsNone(unknown)

    def test_an_encoding_is_read_whatever_its_case_and_spacing(self):
        lane = lane_of(self.site.root, "")
        engine = self.site.engines[""]
        for encoding, body in (("GZIP", gzip.compress(engine)), (" Br ", brotli_of(engine)), ("Identity", engine)):
            with self.subTest(encoding=encoding):
                answer = (200, {"content-encoding": encoding, "content-type": "application/wasm"}, body)
                self.assertEqual(judged(lane, "x", answer, unbrotli), (None, None))

    def test_a_type_with_parameters_or_in_capitals_is_still_webassembly(self):
        lane = lane_of(self.site.root, "")
        for kind in ("application/wasm; charset=binary", "Application/WASM", " application/wasm ;q=1"):
            with self.subTest(kind=kind):
                self.assertEqual(judged(lane, "x", (200, {"content-type": kind}, self.site.engines[""])), (None, None))

    def test_an_address_given_with_a_slash_at_the_end(self):
        right, unlearned, wrong = self.check(base=BASE + "/")
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertFalse([one for one in self.site.asked if one[0].startswith("//")])

    def test_an_answer_that_was_not_the_engine_and_is_at_the_second_asking_passes_and_says_so(self):
        # An edge machine still on the deployment before, for a moment.
        self.site.stale[("/test/civvis.wasm", None)] = [engine_of("before")]
        slept = []
        right, unlearned, wrong = self.check(confirm=(7,), sleep=slept.append)
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertEqual(slept, [7])
        self.assertTrue(right[-1].startswith(
            "/test/civvis.wasm asked for no encoding: the engine at the second asking, 7 s after an answer "
            "that was not (sent "), right[-1])
        self.assertEqual(self.site.asked.count(("/test/civvis.wasm", None)), 2)

    def test_an_edge_that_is_slow_to_change_over_is_asked_until_it_has(self):
        # 2026-12-23T21:57Z: the engine before, 20 s after it was first met.
        self.site.stale[("/test/civvis.wasm", None)] = [engine_of("before"), engine_of("before"), engine_of("before")]
        slept = []
        right, unlearned, wrong = self.check(confirm=(20, 40, 60), sleep=slept.append)
        self.assertEqual((len(right), unlearned, wrong, slept), (8, [], [], [20, 40, 60]))
        self.assertIn("asked for no encoding: the engine at the fourth asking, 120 s after an answer that was not (sent ", right[-1])

    def test_the_command_says_so_and_passes(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            original = live_check.check
            live_check.check = lambda site, url, wait, files=False: self.check(files=files)
            try:
                code = live_check.main([str(self.site.root), "--url", BASE])
            finally:
                live_check.check = original
        self.assertEqual(code, 0)
        self.assertEqual(err.getvalue(), "")
        self.assertEqual(out.getvalue().count("    ok  "), 8)
        self.assertIn(f"{BASE} serves the engines this run built, every way they were asked for.", out.getvalue())
        self.assertNotIn("::", out.getvalue())


class ASiteThatServesSomethingElse(Checked):
    def test_an_earlier_deployment_s_engine_at_the_plain_address_is_what_this_is_for(self):
        # 2026-12-15: the head lane's engine was not uploaded, Pages went on
        # answering its address with the engine it had served there, and the
        # Worker asked for the file first. Only a request that read neither
        # copy was sent it, and only at the plain address.
        earlier = engine_of("the deployment before")
        self.site.stale[("/test/civvis.wasm", None)] = earlier
        right, unlearned, wrong = self.check()
        self.assertEqual(unlearned, [])
        self.assertEqual(len(right), 7)
        self.assertEqual(len(wrong), 1)
        self.assertIn("/test/civvis.wasm asked for no encoding: sent ", wrong[0])
        self.assertIn(f"{len(earlier):,} bytes", wrong[0])
        self.assertIn(f"where the engine is {len(self.site.engines['/test']):,}", wrong[0])
        self.assertEqual(self.site.asked.count(("/test/civvis.wasm", None)), 2)

    def test_and_every_other_request_would_have_been_named_the_same_way(self):
        for at in ("", "/test"):
            for address, accepts in ((f"{at}/civvis.wasm?v={self.site.versions[at]}", "br"),
                                     (f"{at}/civvis.wasm", "br"), (f"{at}/civvis.wasm", "gzip"),
                                     (f"{at}/civvis.wasm", None)):
                with self.subTest(address=address, accepts=accepts):
                    self.site.stale = {(address, accepts): engine_of("another")}
                    right, unlearned, wrong = self.check()
                    self.assertEqual((len(right), unlearned, len(wrong)), (7, [], 1))
                    self.assertTrue(wrong[0].startswith(f"{address} asked for {accepts or 'no encoding'}: sent "), wrong[0])

    def test_an_answer_wrong_at_both_askings_is_named_by_the_second(self):
        first, second = engine_of("before"), engine_of("before that")
        self.site.stale[("/test/civvis.wasm", None)] = [first, second]
        slept = []
        right, unlearned, wrong = self.check(confirm=(7,), sleep=slept.append)
        self.assertEqual((len(right), unlearned, len(wrong)), (7, [], 1))
        self.assertIn(f"sent {len(second):,} bytes", wrong[0])
        self.assertEqual(slept, [7])

    def test_the_edge_is_given_its_two_minutes_once(self):
        self.site.engines["/test"] = self.site.engines[""]
        slept = []
        right, unlearned, wrong = self.check(confirm=(20, 40, 60), sleep=slept.append)
        self.assertEqual((len(right), unlearned, len(wrong)), (4, [], 4))
        self.assertEqual(slept, [20, 40, 60, 20, 20, 20])

    def test_a_third_asking_waits_on_the_check_having_time(self):
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("before")
        slept, ticks = [], itertools.count()
        # `shows` reads the clock once, `check` once for its budget and once a
        # request; the next is before the third asking.
        right, unlearned, wrong = self.check(confirm=(20, 40, 60), sleep=slept.append, budget=9, clock=lambda: float(next(ticks)))
        self.assertEqual((len(right), unlearned, len(wrong), slept), (7, [], 1, [20]))

    def test_one_lane_s_engine_in_the_other_lane_s_place(self):
        self.site.engines["/test"] = self.site.engines[""]
        self.assertEqual(len(self.check()[2]), 4)

    def test_a_tree_whose_brotli_copy_is_not_its_engine_is_wrong_where_that_copy_is_sent(self):
        other = engine_of("some other build")
        (self.site.root / "civvis.wasm.br").write_bytes(brotli_of(other))
        for address in (f"/civvis.wasm?v={'a' * 64}", "/civvis.wasm"):
            self.site.stale[(address, "br")] = other
            # The site sends the tree's brotli copy as it is.
            self.assertEqual(self.site.fetch(BASE + address, "br")[2], (self.site.root / "civvis.wasm.br").read_bytes())
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned), (6, []))
        self.assertEqual([line.split(":")[0] for line in wrong],
                         [f"/civvis.wasm?v={'a' * 64} asked for br", "/civvis.wasm asked for br"])

    def test_an_engine_that_is_not_there(self):
        self.site.status[("/civvis.wasm", None)] = 404
        _, unlearned, wrong = self.check()
        self.assertEqual(unlearned, [])
        self.assertEqual(wrong, ["/civvis.wasm asked for no encoding: answered 404, not the engine"])

    def test_an_engine_that_is_gone(self):
        self.site.status[("/test/civvis.wasm", "gzip")] = 410
        _, unlearned, wrong = self.check()
        self.assertEqual(unlearned, [])
        self.assertEqual(wrong, ["/test/civvis.wasm asked for gzip: answered 410, not the engine"])

    def test_the_engine_said_to_be_something_a_browser_will_not_compile(self):
        self.site.kind = "application/octet-stream"
        right, _, wrong = self.check()
        self.assertEqual((right, len(wrong)), ([], 8))
        self.assertIn("the engine, said to be application/octet-stream and not application/wasm", wrong[0])

    def test_an_answer_said_to_be_gzip_that_is_not(self):
        wrong, unknown = judged(lane_of(self.site.root, ""), "x", (200, {"content-encoding": "gzip"}, b"plain"))
        self.assertEqual((wrong, unknown), ("x: said to be gzip and is not (5 bytes)", None))

    def test_an_answer_said_to_be_gzip_whose_stream_is_broken(self):
        broken = gzip.compress(self.site.engines[""])[:10] + b"\xff\xff\xff\xff" + bytes(8)
        with self.assertRaises(zlib.error):
            gzip.decompress(broken)
        wrong, unknown = judged(lane_of(self.site.root, ""), "x", (200, {"content-encoding": "gzip"}, broken))
        self.assertEqual((wrong, unknown), ("x: said to be gzip and is not (22 bytes)", None))

    def test_an_answer_said_to_be_brotli_that_is_not(self):
        wrong, unknown = judged(lane_of(self.site.root, ""), "x", (200, {"content-encoding": "br"}, b"plain"), unbrotli)
        self.assertEqual((wrong, unknown), ("x: said to be brotli and is not (5 bytes)", None))

    def test_a_request_that_cannot_be_judged_hides_no_other(self):
        self.site.stale[("/civvis.wasm", None)] = engine_of("earlier")

        def fetcher(url, accepts):
            if url.endswith("/test/civvis.wasm") and accepts == "gzip":
                raise RuntimeError("something\nodd")
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), len(wrong)), (6, 1))
        self.assertEqual(unlearned, ["/test/civvis.wasm asked for gzip: could not be judged (RuntimeError: something odd)"])
        code, out, err = self.command(fetcher=fetcher)
        self.assertEqual(code, 1)
        self.assertEqual(err.count("::error "), 1)
        self.assertEqual(out.count("::warning "), 1)

    def test_the_command_fails_and_names_each(self):
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("earlier")
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            original = live_check.check
            live_check.check = lambda site, url, wait, files=False: self.check(files=files)
            try:
                code = live_check.main([str(self.site.root), "--url", BASE])
            finally:
                live_check.check = original
        self.assertEqual(code, 1)
        self.assertEqual(err.getvalue().count("::error title=The live site does not serve the engine that was built::"), 1)
        self.assertIn("is serving an engine this run did not build, at 1 of the requests above", err.getvalue())
        self.assertEqual(out.getvalue().count("    ok  "), 7)
        self.assertNotIn("serves the engines this run built", out.getvalue())


class WhatCouldNotBeLearnedIsNeverAFailure(Checked):
    def test_a_site_that_does_not_show_this_run_s_builds_is_not_asked_for_engines(self):
        self.site.stamps = {"/test": {"commit": "9" * 40, "short": "later99", "built_at": "2026-12-15T11:00:00Z"}}
        right, unlearned, wrong = self.check()
        self.assertEqual((right, wrong), ([], []))
        self.assertEqual(len(unlearned), 1)
        self.assertIn("the site does not show this run's builds: /test shows later99 built at 2026-12-15T11:00:00Z "
                      "where this run built head123 at 2026-12-15T10:24:01Z", unlearned[0])
        self.assertFalse([one for one in self.site.asked if "civvis.wasm" in one[0]])

    def test_it_is_waited_for_and_asked_again_until_it_does(self):
        lanes = [lane_of(self.site.root, ""), lane_of(self.site.root, "test")]
        self.site.stamps = {"/test": {"short": "before"}}
        slept = []

        def sleep(seconds):
            slept.append(seconds)
            if len(slept) == 3:
                self.site.stamps = None

        now = iter(range(0, 1000, 5))
        shows(BASE, lanes, self.site.fetch, wait=60, every=5, clock=lambda: next(now), sleep=sleep)
        self.assertEqual(slept, [5, 5, 5])
        with self.assertRaisesRegex(Unlearned, "after 20 s the site does not show"):
            self.site.stamps = {"": {"short": "old"}}
            now = iter(range(0, 1000, 5))
            shows(BASE, lanes, self.site.fetch, wait=20, every=5, clock=lambda: next(now), sleep=lambda s: None)

    def test_it_gives_up_at_the_deadline_and_not_a_round_later(self):
        self.site.stamps = {"": {"short": "old"}}
        slept = []
        now = iter(range(0, 1000, 5))
        with self.assertRaises(Unlearned):
            shows(BASE, self.lanes(), self.site.fetch, wait=20, every=5, clock=lambda: next(now), sleep=slept.append)
        self.assertEqual(len(slept), 3)
        self.assertEqual(len(self.stamp_requests()), 8)

    def test_a_stamp_that_cannot_be_read_yet_is_waited_for(self):
        for failure in ((200, {"content-type": "text/html"}, b"<!doctype html><form>"),
                        http.client.IncompleteRead(b"{", 40), OSError("connection reset")):
            with self.subTest(failure=failure):
                failures = [failure]

                def fetcher(url, accepts):
                    if failures:
                        one = failures.pop()
                        if isinstance(one, Exception):
                            raise one
                        return one
                    return self.site.fetch(url, accepts)

                slept = []
                shows(BASE, self.lanes(), fetcher, wait=60, every=5, clock=lambda: 0, sleep=slept.append)
                self.assertEqual(slept, [5])

    def test_the_wait_is_paced_and_timed_as_the_check_is_told(self):
        self.site.stamps = {"/test": {"short": "before"}}
        slept = []

        def sleep(seconds):
            slept.append(seconds)
            self.site.stamps = None

        right, unlearned, wrong = self.check(wait=60, every=0.25, sleep=sleep, clock=itertools.count(0, 10).__next__)
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertEqual(slept, [0.25])

        self.site.stamps = {"/test": {"short": "before"}}

        def sleep_a_while(seconds):
            slept.append(seconds)
            if len(slept) > 5:
                raise RuntimeError("waited past the clock it was given")

        right, unlearned, wrong = self.check(wait=60, sleep=sleep_a_while, clock=iter([0.0, 100.0]).__next__)
        self.assertEqual((right, wrong), ([], []))
        self.assertIn("after 60 s the site does not show this run's builds", unlearned[0])

    def test_a_stamp_is_asked_for_past_every_cache_each_time(self):
        self.check()
        stamps = [address for address, _ in self.site.asked if "build.json" in address]
        self.assertEqual(len(stamps), 2)
        self.assertTrue(all("build.json?fresh=" in address for address in stamps), stamps)

    def test_a_stamp_is_asked_for_as_it_is(self):
        self.check()
        self.assertEqual({accepts for _, accepts in self.stamp_requests()}, {None})

    def test_a_request_that_fails_is_sent_again(self):
        self.site.down = 2
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))

    def test_a_request_that_fails_any_way_a_request_fails_is_sent_again(self):
        for failure in (OSError("reset"), TimeoutError("slow"), ValueError("unknown url type"),
                        http.client.IncompleteRead(b"half", 10), http.client.BadStatusLine("?")):
            with self.subTest(failure=failure):
                answers = [failure, (200, {}, b"engine")]
                calls = []

                def fetcher(url, accepts):
                    calls.append(url)
                    one = answers.pop(0)
                    if isinstance(one, Exception):
                        raise one
                    return one

                self.assertEqual(asked(fetcher, BASE + "/civvis.wasm", None, pause=0), (200, {}, b"engine"))
                self.assertEqual(len(calls), 2)

    def test_a_connection_cut_short_is_sent_again_in_the_check_too(self):
        self.site.down = 2
        self.site.failure = http.client.IncompleteRead(b"half", 10)
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))

    def test_and_one_that_keeps_failing_is_a_warning(self):
        self.site.down = 3
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong), (7, []))
        self.assertEqual(len(unlearned), 1)
        self.assertIn("could not be read: connection reset", unlearned[0])

    def test_so_is_a_site_that_says_it_cannot_answer(self):
        calls = []

        def fetcher(url, accepts):
            calls.append(url)
            return 503, {}, b""

        with self.assertRaisesRegex(Unlearned, "could not be read: status 503"):
            asked(fetcher, BASE + "/civvis.wasm", None, pause=0)
        self.assertEqual(len(calls), live_check.TRIES)

    def test_a_site_that_says_not_now_is_asked_again(self):
        for status in (408, 425, 429, 500, 503, 599):
            with self.subTest(status=status):
                answers = [(status, {}, b""), (200, {}, b"engine")]
                self.assertEqual(asked(lambda url, accepts: answers.pop(0), BASE + "/civvis.wasm", None, pause=0),
                                 (200, {}, b"engine"))
                with self.assertRaisesRegex(Unlearned, f"could not be read: status {status}"):
                    asked(lambda url, accepts: (status, {}, b""), BASE + "/civvis.wasm", None, pause=0)

    def test_any_other_answer_is_taken_at_once(self):
        for status in (200, 301, 403, 404, 410, 499):
            with self.subTest(status=status):
                calls = []

                def fetcher(url, accepts):
                    calls.append(url)
                    return status, {}, b""

                self.assertEqual(asked(fetcher, BASE + "/civvis.wasm", None, pause=0)[0], status)
                self.assertEqual(len(calls), 1)

    def test_the_asking_pauses_between_tries_and_not_after_the_last(self):
        slept = []
        with self.assertRaises(Unlearned):
            asked(lambda url, accepts: (503, {}, b""), BASE + "/civvis.wasm", None, pause=1.5, sleep=slept.append)
        self.assertEqual(slept, [1.5] * (live_check.TRIES - 1))

    def test_the_pause_between_tries_is_the_check_s(self):
        self.site.down = 2
        slept = []
        right, _, _ = self.check(pause=0.5, sleep=slept.append)
        self.assertEqual(len(right), 8)
        self.assertEqual(slept, [0.5, 0.5])

    def test_a_status_that_says_nothing_of_the_engine(self):
        for status in (403, 401, 206, 300):
            with self.subTest(status=status):
                self.site.status = {("/test/civvis.wasm", None): status}
                self.site.asked = []
                right, unlearned, wrong = self.check()
                self.assertEqual((len(right), wrong), (7, []))
                self.assertEqual(unlearned, [
                    f"/test/civvis.wasm asked for no encoding: answered {status}, which says nothing of the engine"])
                self.assertEqual(self.site.asked.count(("/test/civvis.wasm", None)), 1)

    def test_an_answer_wrong_once_and_unreadable_the_second_time_is_unlearned(self):
        self.site.stale[("/test/civvis.wasm", None)] = [engine_of("before")]

        def fetcher(url, accepts):
            if url.endswith("/test/civvis.wasm") and accepts is None and ("/test/civvis.wasm", None) in self.site.asked:
                return 503, {}, b""
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong), (7, []))
        self.assertEqual(len(unlearned), 1)
        self.assertIn("/test/civvis.wasm (identity) could not be read: status 503", unlearned[0])

    def test_a_deployment_that_came_while_it_was_asked_is_not_this_run_s_fault(self):
        later = {"commit": "9" * 40, "short": "later99", "built_at": "2026-12-15T11:00:00Z"}
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("the deployment after")

        def fetcher(url, accepts):
            answer = self.site.fetch(url, accepts)
            if url.endswith("/test/civvis.wasm") and accepts is None:
                self.site.stamps = {"/test": later}
            return answer

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong), (7, []))
        self.assertEqual(len(unlearned), 1)
        self.assertTrue(unlearned[0].startswith(
            "the site stopped showing this run's builds while it was being asked "
            "(/test shows later99 built at 2026-12-15T11:00:00Z where this run built head123 at 2026-12-15T10:24:01Z): "
            "1 answer was not this run's engine, the first: /test/civvis.wasm asked for no encoding: sent "), unlearned[0])

        self.site.stamps, self.site.stale = None, {}
        self.site.engines["/test"] = self.site.engines[""]
        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong, len(unlearned)), (4, [], 1))
        self.assertIn("): 4 answers were not this run's engine, the first: /test/civvis.wasm?v=", unlearned[0])

    def test_the_stamps_are_read_again_once_and_not_waited_for(self):
        later = {"commit": "9" * 40, "short": "later99", "built_at": "2026-12-15T11:00:00Z"}
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("the deployment after")

        def fetcher(url, accepts):
            answer = self.site.fetch(url, accepts)
            if url.endswith("/test/civvis.wasm") and accepts is None:
                self.site.stamps = {"/test": later}
            return answer

        slept = []
        right, unlearned, wrong = self.check(fetcher=fetcher, wait=60, every=5, sleep=slept.append,
                                             clock=itertools.count(0, 1).__next__)
        self.assertEqual((len(right), wrong, len(unlearned)), (7, [], 1))
        self.assertEqual(len(self.stamp_requests()), 4)
        self.assertEqual(slept, [0])

    def test_the_stamps_are_read_again_only_when_something_was_wrong(self):
        self.check()
        self.assertEqual(len(self.stamp_requests()), 2)
        self.site.asked = []
        self.site.stale[("/civvis.wasm", None)] = engine_of("earlier")
        self.assertEqual(len(self.check()[2]), 1)
        self.assertEqual(len(self.stamp_requests()), 4)

    def test_stamps_that_cannot_be_read_again_leave_the_wrong_answers_standing(self):
        self.site.stale[("/civvis.wasm", None)] = engine_of("earlier")

        def fetcher(url, accepts):
            if "build.json" in url and len(self.stamp_requests()) >= 2:
                raise RuntimeError("no stamps today")
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), len(wrong)), (7, 1))
        self.assertEqual(unlearned, [
            "this run's builds could not be asked for again after the engines (RuntimeError: no stamps today)"])

    def test_brotli_nobody_here_can_read(self):
        right, unlearned, wrong = self.check(decode_brotli=lambda data: None)
        self.assertEqual(wrong, [])
        self.assertEqual(len(unlearned), 4)
        self.assertEqual(len(right), 4)
        self.assertIn("bytes of brotli and no brotli here to read them with", unlearned[0])

    def test_a_decoder_that_fails_some_other_way_is_unlearned(self):
        def decoder(data):
            raise OSError("brotli would not start")

        right, unlearned, wrong = self.check(decode_brotli=decoder)
        self.assertEqual((len(right), len(unlearned), wrong), (4, 4, []))
        self.assertTrue(all(line.endswith(": could not be judged (OSError: brotli would not start)")
                            for line in unlearned), unlearned)

    def test_an_encoding_this_does_not_read(self):
        wrong, unknown = judged(lane_of(self.site.root, ""), "x", (200, {"content-encoding": "zstd"}, b"?"))
        self.assertEqual((wrong, unknown), (None, "x: sent as zstd, which this does not read"))

    def test_a_tree_with_no_lane_and_a_lane_with_no_engine(self):
        with tempfile.TemporaryDirectory() as empty:
            self.assertEqual(check(Path(empty), BASE, fetcher=self.site.fetch)[1:],
                             ([f"{empty} has no lane with a build.json: nothing to ask the site for"], []))
        (self.site.root / "test" / "civvis.wasm.gz").unlink()
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong), (4, []))
        self.assertEqual(unlearned, ["/test: the tree has neither the engine nor its gzip copy to hold the site to"])

    def test_a_lane_the_tree_cannot_give_is_said_and_the_other_is_still_asked_for(self):
        (self.site.root / "test" / "civvis.wasm.gz").write_bytes(b"\x1f\x8b broken")
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong, len(unlearned)), (4, [], 1))
        self.assertTrue(unlearned[0].startswith("/test: the tree's copy of this lane could not be read ("), unlearned[0])
        self.assertFalse([one for one in self.site.asked if one[0].startswith("/test/")])

        (self.site.root / "build.json").write_text("{", encoding="utf-8")
        right, unlearned, wrong = self.check()
        self.assertEqual((right, wrong), ([], []))
        self.assertEqual([line.split(":")[0] for line in unlearned], ["/", "/test"])

    def test_a_lane_the_tree_cannot_give_is_still_said_when_the_site_shows_another_build(self):
        (self.site.root / "test" / "civvis.wasm.gz").write_bytes(b"\x1f\x8b broken")
        self.site.stamps = {"": {"short": "later99"}}
        right, unlearned, wrong = self.check()
        self.assertEqual((right, wrong), ([], []))
        self.assertEqual([line.split(":")[0] for line in unlearned],
                         ["/test", "after 0 s the site does not show this run's builds"])

    def test_requests_the_check_has_no_time_left_for_are_not_sent(self):
        now = [1000.0]

        def fetcher(url, accepts):
            if "civvis.wasm" in url:
                now[0] += 2.5
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher, budget=10, clock=lambda: now[0])
        self.assertEqual((len(right), wrong), (4, []))
        self.assertEqual(unlearned, [f"{address} asked for {accepts or 'no encoding'}: not asked: the check had used its 10 s"
                                     for address, accepts in requests_for(lane_of(self.site.root, "test"))])
        self.assertEqual(len(self.engine_requests()), 4)

    def test_the_command_warns_and_passes(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            original = live_check.check
            live_check.check = lambda site, url, wait, files=False: ([], ["the site\ndoes not show this run's builds"], [])
            try:
                code = live_check.main([str(self.site.root)])
            finally:
                live_check.check = original
        self.assertEqual(code, 0)
        self.assertEqual(out.getvalue(),
                         "::warning title=The live site was not checked::the site does not show this run's builds\n")
        self.assertEqual(err.getvalue(), "")

    def test_a_fault_of_the_script_s_own_is_a_warning_too(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            original = live_check.check

            def broken(site, url, wait, files=False):
                raise KeyError("a stamp with\nno commit")

            live_check.check = broken
            try:
                code = live_check.main([str(self.site.root)])
            finally:
                live_check.check = original
        self.assertEqual(code, 0)
        self.assertTrue(out.getvalue().startswith(
            "::warning title=The live site was not checked::beta/live_check.py failed by itself: KeyError: "), out.getvalue())
        self.assertEqual(out.getvalue().count("\n"), 1)

    def test_any_fault_of_the_script_s_own_is_a_warning(self):
        for fault in (http.client.IncompleteRead(b"half", 10), RuntimeError("odd"), zlib.error("bad")):
            with self.subTest(fault=type(fault).__name__):
                def broken(site, url, wait, files=False, fault=fault):
                    raise fault

                code, out, err = self.command(check=broken)
                self.assertEqual((code, err), (0, ""))
                self.assertTrue(out.startswith(f"::warning title=The live site was not checked::beta/live_check.py "
                                               f"failed by itself: {type(fault).__name__}: "), out)

    def test_the_command_gives_the_site_the_wait_it_is_told_to(self):
        waits = []

        def spy(site, url, wait, files=False):
            waits.append(wait)
            return [], [], []

        self.command(check=spy)
        self.command(check=spy, argv=["--wait-seconds", "42"])
        self.assertEqual(waits, [live_check.WAIT_SECONDS, 42.0])


class WhatIsAsked(Checked):
    def test_a_lane_whose_page_names_no_version_is_asked_at_the_plain_address_alone(self):
        (self.site.root / "shim.js").write_text("const ENGINE='civvis.wasm';", encoding="utf-8")
        self.assertEqual(requests_for(lane_of(self.site.root, "")),
                         [("/civvis.wasm", "br"), ("/civvis.wasm", "gzip"), ("/civvis.wasm", None)])

    def test_the_version_is_the_one_the_lane_s_own_page_asks_by(self):
        self.assertEqual(lane_of(self.site.root, "test")["version"], "b" * 64)
        (self.site.root / "test" / "shim.js").unlink()
        (self.site.root / "test" / "index.html").write_text('<link href="civvis.wasm?v=0123456789abcdef">', encoding="utf-8")
        self.assertEqual(lane_of(self.site.root, "test")["version"], "0123456789abcdef")

    def test_a_tree_without_a_lane_has_none_of_it(self):
        with tempfile.TemporaryDirectory() as empty:
            self.assertIsNone(lane_of(Path(empty), "test"))


class Answer:
    """What `urllib.request.urlopen` hands back, with no socket behind it."""

    def __init__(self, status, headers, body):
        self.status = status
        self.headers = http.client.HTTPMessage()
        for name, value in headers.items():
            self.headers[name] = value
        self.body = io.BytesIO(body)
        self.reads = 0

    def read(self, size=-1):
        self.reads += 1
        return self.body.read(size)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False


class TheRequestItself(unittest.TestCase):
    """`fetch`, with `urllib.request.urlopen` answering from memory."""

    def setUp(self):
        self.sent = []
        self.answer = Answer(200, {"Content-Type": "application/wasm"}, b"\0asm")

        def urlopen(request, timeout):
            self.sent.append((request, timeout))
            if isinstance(self.answer, Exception):
                raise self.answer
            return self.answer

        patcher = mock.patch.object(urllib.request, "urlopen", urlopen)
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_a_request_says_what_it_reads_and_identity_when_it_reads_nothing(self):
        fetch(BASE + "/civvis.wasm", None)
        self.answer.body.seek(0)
        fetch(BASE + "/civvis.wasm", "br")
        self.assertEqual([request.full_url for request, _ in self.sent], [BASE + "/civvis.wasm"] * 2)
        self.assertEqual([request.get_header("Accept-encoding") for request, _ in self.sent], ["identity", "br"])
        self.assertEqual([request.get_header("User-agent") for request, _ in self.sent], [live_check.AGENT] * 2)
        self.assertEqual([timeout for _, timeout in self.sent], [live_check.SOCKET_SECONDS] * 2)

    def test_the_answer_is_its_status_its_headers_in_lower_case_and_its_body_as_sent(self):
        body = gzip.compress(b"engine" * 1000)
        self.answer = Answer(200, {"Content-Encoding": "gzip", "Content-Type": "application/wasm"}, body)
        self.assertEqual(fetch(BASE + "/civvis.wasm", "gzip"),
                         (200, {"content-encoding": "gzip", "content-type": "application/wasm"}, body))

    def test_a_status_that_is_not_an_error_is_the_answer_s_own(self):
        self.answer = Answer(206, {"Content-Range": "bytes 0-3/8"}, b"\0asm")
        self.assertEqual(fetch(BASE + "/civvis.wasm", None)[0], 206)

    def test_an_error_status_is_an_answer_too(self):
        headers = http.client.HTTPMessage()
        headers["Content-Type"] = "text/html"
        self.answer = urllib.error.HTTPError(BASE + "/civvis.wasm", 404, "Not Found", headers, io.BytesIO(b"<!doctype html>"))
        self.assertEqual(fetch(BASE + "/civvis.wasm", None), (404, {"content-type": "text/html"}, b"<!doctype html>"))

    def test_an_answer_not_whole_within_its_time_is_a_timeout(self):
        self.answer = Answer(200, {}, b"x" * (2 * live_check.CHUNK + 1))
        now = iter([1000.0, 1050.0, 1100.0, 1150.0, 1200.0])
        with self.assertRaisesRegex(TimeoutError, "no whole answer within 120 s"):
            fetch(BASE + "/civvis.wasm", None, limit=120, clock=lambda: next(now))
        self.assertEqual(self.answer.reads, 2)

    def test_an_answer_whose_last_read_is_at_its_time_is_whole(self):
        body = b"x" * (live_check.CHUNK + 1)
        self.answer = Answer(200, {}, body)
        now = iter([1000.0, 1040.0, 1080.0, 1120.0])
        self.assertEqual(fetch(BASE + "/civvis.wasm", None, limit=120, clock=lambda: next(now))[2], body)


class TheBrotliHere(unittest.TestCase):
    @unittest.skipUnless(shutil.which("brotli"), "no brotli here")
    def test_brotli_is_read_with_the_brotli_here(self):
        engine = engine_of("real")
        packed = subprocess.run([shutil.which("brotli"), "-c"], input=engine, capture_output=True, check=True).stdout
        self.assertNotEqual(packed, engine)
        self.assertEqual(brotli_decoded(packed), engine)

    @unittest.skipUnless(shutil.which("brotli"), "no brotli here")
    def test_what_is_not_brotli_is_said_not_to_be(self):
        with self.assertRaises(ValueError):
            brotli_decoded(engine_of("plain"))

    def test_with_no_brotli_here_nothing_is_said_of_it(self):
        with mock.patch.object(live_check.shutil, "which", return_value=None):
            self.assertIsNone(brotli_decoded(b"anything at all"))


class HowLong(unittest.TestCase):
    def test_the_site_is_given_minutes_and_asked_every_few_seconds(self):
        self.assertGreaterEqual(live_check.WAIT_SECONDS, 60)
        self.assertGreaterEqual(live_check.ASK_EVERY, 1)
        self.assertLessEqual(live_check.ASK_EVERY * 10, live_check.WAIT_SECONDS)

    def test_a_wrong_answer_is_asked_again_after_seconds_and_not_minutes(self):
        # And the edge is given longer than the twenty seconds it has been
        # seen to go on past (2026-12-24).
        self.assertTrue(5 <= live_check.CONFIRM_SECONDS[0] <= 60, live_check.CONFIRM_SECONDS)
        self.assertTrue(60 <= sum(live_check.CONFIRM_SECONDS) <= 180, live_check.CONFIRM_SECONDS)
        self.assertEqual(len(live_check.ASKING), len(live_check.CONFIRM_SECONDS))

    def test_the_whole_check_takes_under_half_an_hour_whatever_the_site_does(self):
        self.assertTrue(0 < live_check.SOCKET_SECONDS < live_check.REQUEST_SECONDS < live_check.BUDGET_SECONDS)
        one_asking = live_check.TRIES * live_check.REQUEST_SECONDS + (live_check.TRIES - 1) * 2.0
        # A request sent just inside the budget is asked twice; a later asking
        # is one that began inside it.
        last = max(2 * one_asking + live_check.CONFIRM_SECONDS[0], one_asking + max(live_check.CONFIRM_SECONDS))
        worst = (live_check.WAIT_SECONDS + 2 * live_check.REQUEST_SECONDS  # the wait, and its last round
                 + live_check.BUDGET_SECONDS + last)
        self.assertLess(worst, 30 * 60)

    def test_each_default_is_the_one_named(self):
        defaults = {name: one.default for name, one in inspect.signature(check).parameters.items()}
        self.assertEqual((defaults["wait"], defaults["every"], defaults["confirm"], defaults["budget"]),
                         (live_check.WAIT_SECONDS, live_check.ASK_EVERY, live_check.CONFIRM_SECONDS,
                          live_check.BUDGET_SECONDS))
        self.assertEqual(inspect.signature(fetch).parameters["limit"].default, live_check.REQUEST_SECONDS)
        self.assertEqual(inspect.signature(asked).parameters["tries"].default, live_check.TRIES)
        waiting = inspect.signature(shows).parameters
        self.assertEqual((waiting["wait"].default, waiting["every"].default), (live_check.WAIT_SECONDS, live_check.ASK_EVERY))


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


KEPT = "public, max-age=31536000, immutable"
ASKED_AGAIN = "public, max-age=0, must-revalidate"
FOUR_HOURS = "public, max-age=14400, must-revalidate"
DELTA = "assets/engine-deltas/0f1e2d3c4b5a6978.bin.gz"


class Held(Site):
    """The same tree, with lanes that say what they hold by version
    (`versions.json`), a page and a script in each that ask for four files
    by it, and a site whose Worker keeps the rule of `versionHeld`: for a
    year when the version asked for is the version of the file it sends,
    and for no cache when it is not. One of the four is gzip already, a
    difference between two engines, named by sixteen digits as the shim
    names it: the site sends that as it is, whatever the request reads."""

    def __init__(self, root: Path):
        super().__init__(root)
        self.files = {}
        for at in self.engines:
            lane, who = self.lane(at), (at or "stable").encode()
            atlas = b"RIFF an atlas of " + who
            delta = gzip.compress(b"what changed in the engine of " + who, mtime=0)
            app = (f'const ATLAS = "assets/atlas.webp?v={sha(atlas)}";\n'
                   f'const ENGINE_DELTAS = {{"0f1e2d3c": "%s?v={sha(delta)[:16]}"}};\n' % DELTA).encode()
            shim = (lane / "shim.js").read_bytes()
            files = {"assets/app.js": app, "assets/atlas.webp": atlas, DELTA: delta, "shim.js": shim}
            for name, data in files.items():
                (lane / name).parent.mkdir(parents=True, exist_ok=True)
                (lane / name).write_bytes(data)
            (lane / "index.html").write_text(
                f'<script src="shim.js?v={sha(shim)}"></script>\n<script src="assets/app.js?v={sha(app)}"></script>\n',
                encoding="utf-8")
            self.files[at] = files
            self.list(at, {**{name: sha(data) for name, data in files.items()}, "civvis.wasm": sha(self.engines[at])})
        self.other = {}  # address → bytes sent in the file's place, as a deployment that holds those would; a list is one answer each
        self.told = {}  # address → what the answer is told, whatever the rule says
        self.rule = True  # off: a Worker from before the rule, which says "for a year" of every versioned answer

    def list(self, at: str, listed) -> None:
        text = listed if isinstance(listed, str) else json.dumps(listed, sort_keys=True)
        (self.lane(at) / "versions.json").write_text(text, encoding="utf-8")

    def address(self, at: str, name: str, digits: int = 64) -> str:
        return f"{at}/{name}?v={sha(self.files[at][name])[:digits]}"

    def addresses(self, at: str):
        return [self.address(at, "assets/app.js"), self.address(at, "assets/atlas.webp"),
                self.address(at, DELTA, 16), self.address(at, "shim.js")]

    def probe(self, at: str) -> str:
        name, version = not_held(lane_of(self.root, at.strip("/")), json.loads((self.lane(at) / "versions.json").read_text()))
        return f"{at}/{urllib.parse.quote(name)}?v={version}"

    def fetch(self, url: str, accepts):
        address = url[len(BASE):]
        path, _, query = address.partition("?")
        at = "/test" if path.startswith("/test/") else ""
        name = urllib.parse.unquote(path[len(at) + 1:])
        if name not in self.files[at]:
            return super().fetch(url, accepts)
        self.asked.append((address, accepts))
        if (address, accepts) in self.status:
            return self.status[(address, accepts)], {"content-type": "text/html"}, b"<!doctype html>"
        data = self.files[at][name]
        other = self.other.get(address)
        if isinstance(other, list):
            other = other.pop(0) if other else None
        if other is not None:
            data = other
        version = query[2:] if query.startswith("v=") else ""
        if not version:
            told = ASKED_AGAIN
        elif not self.rule or sha(data).startswith(version):
            told = KEPT
        else:
            told = "no-store"
        headers = {"content-type": "text/javascript", "cache-control": self.told.get(address, told)}
        if accepts == "br" and not name.endswith(".gz"):
            return 200, {**headers, "content-encoding": "br"}, brotli_of(data)
        return 200, headers, data


class EveryFileAPageAsksForByItsVersion(Checked):
    """The engines are two of some fifty files a visit asks for by version.
    Each is asked for as a page asks for it, and held to being the bytes its
    version names and to being kept for a year."""

    def setUp(self):
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.site = Held(Path(self.scratch.name))

    def check(self, base=BASE, **more):
        more.setdefault("files", True)
        return super().check(base, **more)

    def file_requests(self):
        return [one for one in self.site.asked if "civvis.wasm" not in one[0] and "build.json" not in one[0]]

    def test_each_is_asked_for_once_as_a_browser_asks_after_the_engines(self):
        right, unlearned, wrong = self.check()
        self.assertEqual((unlearned, wrong), ([], []))
        expected = []
        for at in ("", "/test"):
            # Brotli, as a browser asks; the file that is gzip already, as it is.
            expected += [(address, None if ".gz?" in address else "br") for address in self.site.addresses(at)]
            expected.append((self.site.probe(at), "br"))
        self.assertEqual(self.file_requests(), expected)
        self.assertEqual([accepts for _, accepts in expected[:5]], ["br", "br", None, "br", "br"])
        delta = self.site.address("", DELTA, 16)
        self.assertIn(f"{delta} asked for no encoding: the file, kept for a year "
                      f"({len(self.site.files[''][DELTA]):,} bytes sent, as it is)", right)
        self.assertEqual(self.site.asked[-len(expected):], expected)
        self.assertEqual(len(self.engine_requests()), 8)
        self.assertEqual(len(right), 18)
        of_files = [line for line in right if isinstance(line, live_check.Said)]
        self.assertEqual(len(of_files), 10)
        address = self.site.address("/test", "assets/app.js")
        size = len(brotli_of(self.site.files["/test"]["assets/app.js"]))
        self.assertIn(f"{address} asked for br: the file, kept for a year ({size:,} bytes sent, br)", right)
        self.assertIn(f"{self.site.probe('')} asked for br: a version this lane does not hold, sent for no cache", right)

    def test_a_gzip_file_sent_unpacked_is_the_file_and_another_unpacked_is_not(self):
        # Cloudflare's edge holds the brotli copy a browser was sent of what
        # the file holds, and decodes it for a request that reads neither.
        delta = self.site.address("", DELTA, 16)
        self.site.told[delta] = KEPT
        self.site.other[delta] = unpacked = gzip.decompress(self.site.files[""][DELTA])
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (18, [], []))
        self.assertIn(f"{delta} asked for no encoding: the file, kept for a year ({len(unpacked):,} bytes sent, as it is)", right)
        self.site.other[delta] = gzip.decompress(self.site.files["/test"][DELTA])
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, len(wrong)), (17, [], 1))
        self.assertIn(delta, wrong[0])

    def test_only_when_it_is_told_to(self):
        right, unlearned, wrong = check(self.site.root, BASE, fetcher=self.site.fetch, wait=0, every=0, pause=0, confirm=(0,),
                                        decode_brotli=unbrotli, sleep=lambda seconds: None)
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertEqual(self.file_requests(), [])
        self.assertIn("files=True", inspect.getsource(live_check.main))

    def pack_pages(self, at: str, says=True):
        """The lane's pages packed ahead, as a publish leaves them."""
        lane = self.site.lane(at)
        for page in ("home", "charts/general"):
            (lane / page).mkdir(parents=True)
            (lane / page / "index.html").write_text(f"<!doctype html> {page} of {at or 'stable'}", encoding="utf-8")
        pages = {}
        for name in ("", "home/", "charts/general/"):
            page = (lane / name / "index.html").read_bytes()
            (lane / name / "index.html.br").write_bytes(brotli_of(page))
            pages[f"{at}/{name}"] = page
        stamp = json.loads((lane / "build.json").read_text(encoding="utf-8"))
        stamp.update(pages=["home", "charts/general"], page_copies=says)
        (lane / "build.json").write_text(json.dumps(stamp), encoding="utf-8")
        return pages

    def serving(self, pages, sends=brotli_of):
        """The site, answering at each page's address with what `sends` makes
        of the page, and the requests it was sent there."""
        asked_for = []

        def fetcher(url, accepts):
            address = url[len(BASE):]
            if address not in pages:
                return self.site.fetch(url, accepts)
            asked_for.append((address, accepts))
            return 200, {"content-type": "text/html; charset=utf-8", "content-encoding": "br"}, sends(pages[address])
        return fetcher, asked_for

    def test_each_page_packed_ahead_is_asked_for_and_held_to_its_copy(self):
        pages = {**self.pack_pages(""), **self.pack_pages("/test")}
        fetcher, asked_for = self.serving(pages)
        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((unlearned, wrong), ([], []))
        self.assertEqual(asked_for, [(address, "br") for address in pages])
        size = len(brotli_of(pages["/test/charts/general/"]))
        self.assertIn(f"/test/charts/general/ asked for br: the page, as it was packed ({size:,} bytes sent)", right)
        # They are no part of what the last line counts, the files by version.
        self.assertEqual(len([line for line in right if isinstance(line, live_check.Said)]), 10)

    def test_a_page_packed_again_on_its_way_is_a_warning_that_says_by_how_much(self):
        pages = self.pack_pages("/test")
        fetcher, asked_for = self.serving(pages, lambda page: b"BR:looser" + page[::-1])
        _, unlearned, wrong = self.check(
            fetcher=fetcher, decode_brotli=lambda data: unbrotli(data.replace(b"BR:looser", b"BR:", 1)))
        self.assertEqual((len(unlearned), wrong, len(asked_for)), (3, [], 3))
        self.assertEqual({line.under for line in unlearned}, {live_check.PACKED_AGAIN})
        size = len(brotli_of(pages["/test/home/"]))
        self.assertIn(f"/test/home/ asked for br: {size + 6:,} bytes sent, where the copy uploaded is {size:,}", unlearned)

    def test_a_page_that_is_not_the_one_uploaded_is_asked_for_again_and_then_a_warning(self):
        pages = self.pack_pages("/test")
        slept = []
        fetcher, asked_for = self.serving(pages, lambda page: brotli_of(b"the build before's"))
        _, unlearned, wrong = self.check(fetcher=fetcher, confirm=(7,), sleep=slept.append)
        self.assertEqual((len(unlearned), wrong, len(asked_for), slept), (3, [], 6, [7]))
        self.assertEqual({line.under for line in unlearned}, {live_check.NOT_THE_PAGE})
        before = [2]  # the first answers are the deployment before's

        def settles(page):
            before[0] -= 1
            return brotli_of(page if before[0] < 0 else b"the build before's")
        fetcher, asked_for = self.serving(pages, settles)
        _, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((unlearned, wrong, len(asked_for)), ([], [], 5))

    def test_a_lane_that_does_not_say_its_pages_are_packed_is_not_asked_for_them(self):
        pages = self.pack_pages("/test", says=False)
        fetcher, asked_for = self.serving(pages)
        _, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((unlearned, wrong, asked_for), ([], [], []))

    def test_a_lane_that_does_not_say_what_it_holds_is_asked_for_its_engine_alone(self):
        (self.site.root / "versions.json").unlink()
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (13, [], []))
        self.assertEqual([address for address, _ in self.file_requests()],
                         self.site.addresses("/test") + [self.site.probe("/test")])
        (self.site.root / "test" / "versions.json").unlink()
        self.site.asked.clear()
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertEqual(self.file_requests(), [])

    def test_the_engine_is_not_asked_for_again(self):
        # The engine is a file a page asks for by version, and the lane's
        # list names it; it has been asked for four ways by then.
        engine = self.site.engines[""]
        (self.site.root / "shim.js").write_text(f'const ENGINE="civvis.wasm?v={sha(engine)}";', encoding="utf-8")
        self.site.files[""]["shim.js"] = (self.site.root / "shim.js").read_bytes()
        self.site.list("", {**{name: sha(data) for name, data in self.site.files[""].items()}, "civvis.wasm": sha(engine)})
        (self.site.root / "index.html").write_text(f'<script src="shim.js?v={sha(self.site.files[""]["shim.js"])}"></script>'
                                                   f'<script src="assets/app.js?v={sha(self.site.files[""]["assets/app.js"])}"></script>',
                                                   encoding="utf-8")
        self.assertIn(("civvis.wasm", sha(engine)), live_check.asked_for(self.site.root, files_of(self.site.root, "")["holds"], ["test"]))
        self.assertNotIn("civvis.wasm", [address for address, _ in files_of(self.site.root, "")["asks"]])
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (18, [], []))
        self.assertEqual(len(self.engine_requests()), 8)

    def test_the_head_lane_s_pages_are_not_the_stable_lane_s(self):
        # In the tree that is uploaded the head lane is a folder of the
        # stable one. A file both lanes hold alike, which only a page of the
        # head lane asks for, is asked for of the head lane.
        for at in ("", "/test"):
            (self.site.lane(at) / "assets" / "new.js").write_bytes(b"new")
            self.site.files[at]["assets/new.js"] = b"new"
            self.site.list(at, {name: sha(data) for name, data in self.site.files[at].items()})
        with (self.site.root / "test" / "index.html").open("a", encoding="utf-8") as page:
            page.write(f'<script src="assets/new.js?v={sha(b"new")}"></script>\n')
        self.assertNotIn("assets/new.js", [address for address, _ in files_of(self.site.root, "")["asks"]])
        self.assertIn(("assets/new.js", sha(b"new")), files_of(self.site.root, "test")["asks"])
        self.assertEqual([address for address, _ in files_of(self.site.root, "")["asks"] if address.startswith("test/")], [])
        self.check()
        self.assertEqual([address for address, _ in self.file_requests() if "new.js" in address],
                         [f"/test/assets/new.js?v={sha(b'new')}"])

    # --- bytes that are not the version asked for

    def test_other_bytes_twice_are_wrong_and_named(self):
        address = self.site.address("/test", "assets/app.js")
        self.site.other[address] = b"an older app"
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned), (17, []))
        self.assertEqual(wrong, [f"{address} asked for br: sent 12 bytes (sha256 {sha(b'an older app')[:12]}) where the "
                                 f"version asked for is {sha(self.site.files['/test']['assets/app.js'])[:12]}"])
        self.assertEqual(wrong[0].under, live_check.NOT_THE_FILE)
        self.assertEqual([one for one in self.file_requests() if one[0] == address], [(address, "br")] * 2)

    def test_and_told_to_be_kept_for_a_year_they_are_in_a_cache(self):
        address = self.site.address("", "assets/atlas.webp")
        self.site.other[address] = b"an older atlas"
        self.site.told[address] = KEPT
        _, _, wrong = self.check()
        self.assertEqual(len(wrong), 1)
        self.assertTrue(wrong[0].endswith(f"where the version asked for is {sha(self.site.files['']['assets/atlas.webp'])[:12]}, and told "
                                          "to keep it for a year: a cache that took this answer holds it until it is emptied"), wrong[0])

    def test_the_deployment_before_may_answer_once(self):
        # Seconds after a deploy: two files answered by the deployment
        # before, which says rightly that they are for no cache, and by this
        # one when asked again. One pause for both.
        first, second = self.site.address("", "assets/app.js"), self.site.address("/test", "shim.js")
        self.site.other[first] = [b"an older app"]
        self.site.other[second] = [b"an older shim"]
        slept = []
        right, unlearned, wrong = self.check(confirm=(20,), sleep=slept.append)
        self.assertEqual((len(right), unlearned, wrong), (18, [], []))
        self.assertEqual(slept, [20])
        size = len(brotli_of(self.site.files[""]["assets/app.js"]))
        self.assertEqual(right[-2], f"{first} asked for br: the file, kept for a year ({size:,} bytes sent, br) at the second "
                                    f"asking, 20 s after an answer that was not (sent 12 bytes (sha256 {sha(b'an older app')[:12]}) "
                                    f"where the version asked for is {sha(self.site.files['']['assets/app.js'])[:12]})")
        self.assertTrue(right[-1].startswith(f"{second} asked for br: the file, kept for a year ("), right[-1])
        self.assertIsInstance(right[-1], live_check.Said)

    def test_nothing_is_waited_for_when_nothing_is_doubted(self):
        slept = []
        self.check(confirm=(20,), sleep=slept.append)
        self.assertEqual(slept, [])

    def test_no_file_is_wrong(self):
        address = self.site.address("", DELTA, 16)
        self.site.status[(address, None)] = 404
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned), (17, []))
        self.assertEqual(wrong, [f"{address} asked for no encoding: answered 404, not the file"])
        self.assertEqual([one for one in self.file_requests() if one[0] == address], [(address, None)] * 2)
        self.assertEqual(wrong[0].under, live_check.NOT_THE_FILE)

    def test_a_status_that_says_nothing_of_the_file_is_not_a_failure(self):
        address = self.site.address("", "shim.js")
        self.site.status[(address, "br")] = 403
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{address} asked for br: answered 403, which says nothing of the file"])
        self.assertNotIsInstance(unlearned[0], live_check.Said)

    def test_with_no_brotli_here_the_files_are_not_judged_and_the_rule_still_is(self):
        right, unlearned, wrong = self.check(decode_brotli=lambda data: None)
        self.assertEqual(wrong, [])
        of_files = [line for line in unlearned if "civvis.wasm" not in line]
        # Three a lane: the fourth is gzip, asked for as it is, and judged.
        self.assertEqual(len(of_files), 6)
        self.assertEqual(len([line for line in right if ".bin.gz?" in line]), 2)
        self.assertTrue(all(line.endswith("bytes of brotli and no brotli here to read them with") for line in of_files), of_files)
        self.assertEqual([line for line in right if "does not hold" in line],
                         [f"{self.site.probe(at)} asked for br: a version this lane does not hold, sent for no cache" for at in ("", "/test")])

    def test_brotli_that_is_not_is_wrong(self):
        address = self.site.address("", "assets/app.js")

        def fetcher(url, accepts):
            status, headers, body = self.site.fetch(url, accepts)
            return (status, headers, b"not brotli") if url == BASE + address else (status, headers, body)

        _, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((unlearned, wrong), ([], [f"{address} asked for br: said to be brotli and is not (10 bytes)"]))

    # --- what the file is told

    def test_the_file_told_less_than_a_year_is_slow_and_no_failure(self):
        address = self.site.address("/test", "assets/atlas.webp")
        self.site.told[address] = FOUR_HOURS
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{address} asked for br: the file, told `{FOUR_HOURS}` where the version asked for is "
                                     "kept for a year"])
        self.assertEqual(unlearned[0].under, live_check.NOT_KEPT)
        self.assertEqual([one for one in self.file_requests() if one[0] == address], [(address, "br")])

    def test_what_keeping_reads(self):
        for told, expected in (
            (KEPT, (True, False)),
            ("PUBLIC, Max-Age=31536000,  IMMUTABLE", (True, False)),
            ("immutable,max-age=31536000", (True, False)),
            ("public, max-age=31536000", (False, False)),
            ("public, immutable", (False, False)),
            ("public, max-age=31535999, immutable", (False, False)),
            ("public, max-age=63072000, immutable", (True, False)),
            ("public, max-age=31536000, max-age=0, immutable", (False, False)),
            ("public, max-age=soon, immutable", (False, False)),
            ("public, s-maxage=31536000, immutable", (False, False)),
            ("public, max-age=31536000, not-immutable", (False, False)),
            ("no-store", (False, True)),
            ("private, No-Store", (False, True)),
            ("public, max-age=0, must-revalidate", (False, False)),
            ("no-storefront", (False, False)),
            ("", (False, False)),
        ):
            with self.subTest(told=told):
                self.assertEqual(keeping({"cache-control": told})[:2], expected)
        self.assertEqual(keeping({})[2], "nothing")
        self.assertEqual(keeping({"cache-control": "Public,  Max-Age=0"})[2], "public, max-age=0")

    # --- a version the lane does not hold

    def test_the_version_not_held_is_this_run_s_own(self):
        probes = {at: self.site.probe(at) for at in ("", "/test")}
        self.assertTrue(probes[""].startswith("/shim.js?v="), probes)
        self.assertTrue(probes["/test"].startswith("/test/shim.js?v="), probes)
        versions = {at: probe.split("?v=")[1] for at, probe in probes.items()}
        for at, version in versions.items():
            self.assertRegex(version, r"^[0-9a-f]{64}$")
            self.assertNotEqual(version[:16], sha(self.site.files[at]["shim.js"])[:16])
        self.assertNotEqual(versions[""], versions["/test"])
        stamp = json.loads((self.site.root / "build.json").read_text())
        (self.site.root / "build.json").write_text(json.dumps({**stamp, "built_at": "2026-12-15T10:54:01Z"}), encoding="utf-8")
        self.assertNotEqual(self.site.probe("").split("?v=")[1], versions[""])
        self.assertEqual(self.site.probe("/test").split("?v=")[1], versions["/test"])

    def test_one_that_happens_to_be_held_is_not_asked(self):
        lane = lane_of(self.site.root, "")
        name, version = not_held(lane, {"shim.js": "0" * 64})
        self.assertEqual(not_held(lane, {"shim.js": version}), ("shim.js", version[::-1]))
        self.assertEqual(not_held(lane, {"shim.js": version[:16] + "0" * 48}), ("shim.js", version[::-1]))

    def test_it_is_asked_of_the_shim_or_of_the_first_file_listed(self):
        lane = lane_of(self.site.root, "")
        self.assertEqual(not_held(lane, {"civvis.wasm": "1" * 64, "worker.js": "2" * 64, "assets/a b.js": "3" * 64})[0], "assets/a b.js")
        self.assertEqual(not_held(lane, {"worker.js": "2" * 64, "shim.js": "3" * 64, "assets/app.js": "4" * 64})[0], "shim.js")
        self.assertIsNone(not_held(lane, {"civvis.wasm": "1" * 64}))
        self.assertIsNone(not_held(lane, {}))
        self.assertEqual(not_held(lane, {"assets/app.js": 7, "worker.js": "2" * 64})[0], "worker.js")
        self.site.list("", {"assets/a b.js": "3" * 64})
        self.site.files[""]["assets/a b.js"] = b"a b"
        self.check()
        self.assertEqual([address.split("?")[0] for address, _ in self.file_requests() if not address.startswith("/test/")],
                         ["/assets/a%20b.js"])

    def test_a_lane_that_lists_only_its_engine_is_asked_nothing_more(self):
        self.site.list("", {"civvis.wasm": sha(self.site.engines[""])})
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned, wrong), (13, [], []))
        self.assertEqual([address for address, _ in self.file_requests() if not address.startswith("/test/")], [])

    def test_told_to_be_kept_for_a_year_the_rule_is_not_in_force(self):
        self.site.rule = False
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), unlearned), (16, []))
        self.assertEqual(wrong, [f"{self.site.probe(at)} asked for br: a version this lane does not hold, and the answer is told "
                                 f"`{KEPT}`: a browser keeps for a year a file that is not the one its address names"
                                 for at in ("", "/test")])
        self.assertEqual([line.under for line in wrong], [live_check.KEPT_WRONGLY] * 2)

    def test_told_to_be_kept_a_while_it_is_slow(self):
        self.site.told[self.site.probe("")] = FOUR_HOURS
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{self.site.probe('')} asked for br: a version this lane does not hold, told `{FOUR_HOURS}` "
                                     "where such an answer is for no cache"])
        self.assertEqual(unlearned[0].under, live_check.NOT_KEPT)

    def test_not_answered_it_says_nothing(self):
        for status in (404, 403):
            with self.subTest(status=status):
                self.site.status = {(self.site.probe("/test"), "br"): status}
                right, unlearned, wrong = self.check()
                self.assertEqual((len(right), wrong), (17, []))
                self.assertEqual(unlearned, [f"{self.site.probe('/test')} asked for br: answered {status}, which says nothing of "
                                             "what a browser is told to keep"])
                self.assertNotIsInstance(unlearned[0], live_check.Said)

    def test_the_judgments_by_themselves(self):
        data = b"the file"
        answer = (200, {"cache-control": KEPT}, data)
        self.assertEqual(judged_file(sha(data), "x", answer), ("right", "x: the file, kept for a year (8 bytes sent, as it is)"))
        self.assertEqual(judged_file(sha(data)[:16], "x", answer)[0], "right")
        self.assertEqual(judged_file(sha(data)[1:17], "x", answer)[0], "wrong")
        self.assertEqual(judged_file(sha(data)[:16] + "0" * 48, "x", answer)[0], "wrong")
        self.assertEqual(judged_file("0" * 16, "x", (200, {"cache-control": "no-store"}, b""))[0], "wrong")
        self.assertEqual(judged_file(sha(b""), "x", (200, {"cache-control": KEPT}, b""))[0], "right")
        self.assertEqual(judged_file(sha(data), "x", (200, {"cache-control": KEPT, "content-encoding": "gzip"}, gzip.compress(data))),
                         ("right", f"x: the file, kept for a year ({len(gzip.compress(data))} bytes sent, gzip)"))
        self.assertEqual(judged_file(sha(data), "x", (200, {"content-encoding": "zstd"}, data)),
                         ("unlearned", "x: sent as zstd, which this does not read"))
        self.assertEqual(judged_file(sha(data), "x", (410, {}, b"")), ("wrong", "x: answered 410, not the file"))
        self.assertEqual(judged_file(sha(data), "x", (200, {}, data)),
                         ("slow", "x: the file, told `nothing` where the version asked for is kept for a year"))
        self.assertEqual(judged_other("x", (200, {"cache-control": "no-store"}, b"")),
                         ("right", "x: a version this lane does not hold, sent for no cache"))
        self.assertEqual(judged_other("x", (200, {}, b""))[0], "slow")
        self.assertEqual(judged_other("x", (200, {"cache-control": "no-store, max-age=31536000, immutable"}, b""))[0], "wrong")
        self.assertEqual(judged_other("x", (304, {"cache-control": "no-store"}, b""))[0], "unlearned")

    # --- what could not be learned

    def test_a_list_that_cannot_be_read_costs_that_lane_s_files_alone(self):
        for text, fault in (("{", "JSONDecodeError: "), ("[]", "ValueError: versions.json is no list of files by version"),
                            ('"shim.js"', "ValueError: versions.json is no list of files by version")):
            with self.subTest(text=text):
                self.site.asked.clear()
                self.site.list("", text)
                right, unlearned, wrong = self.check()
                self.assertEqual((len(right), wrong), (13, []))
                self.assertEqual(len(unlearned), 1)
                self.assertTrue(unlearned[0].startswith(
                    f"/: what the tree says this lane holds by version could not be read ({fault}"), unlearned[0])
                self.assertEqual(len(self.file_requests()), 5)
        self.site.list("", json.dumps({name: sha(data) for name, data in self.site.files[""].items()}))
        self.site.list("/test", "{")
        _, unlearned, _ = self.check()
        self.assertTrue(unlearned[0].startswith("/test: what the tree says this lane holds by version could not be read ("))

    def test_a_list_whose_names_cannot_be_asked_for_costs_that_lane_s_files_alone(self):
        # A name no address can be made of (a lone surrogate, as json.dumps
        # writes an undecodable file name): the engines' answers stand.
        self.site.list("", json.dumps({"assets/\udcff.js": "3" * 64}))
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong, len(unlearned)), (13, [], 1))
        self.assertTrue(unlearned[0].startswith(
            "/: what the tree says this lane holds by version could not be read (UnicodeEncodeError: "), unlearned[0])

    def test_a_request_that_breaks_the_judging_hides_no_other(self):
        address = self.site.address("", "assets/atlas.webp")

        def fetcher(url, accepts):
            if url == BASE + address:
                raise RuntimeError("odd")
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{address} asked for br: could not be judged (RuntimeError: odd)"])

    def test_a_request_that_keeps_failing_is_not_a_failure(self):
        address = self.site.address("/test", "shim.js")

        def fetcher(url, accepts):
            if url == BASE + address:
                raise OSError("connection reset")
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{BASE}{address} (br) could not be read: connection reset"])

    def test_with_its_time_used_an_answer_that_was_not_is_neither_asked_again_nor_believed(self):
        address = self.site.address("/test", "shim.js")
        self.site.other[address] = b"an older shim"
        ticks = itertools.count()
        # Every address is asked once by the clock's nineteenth reading; the
        # twentieth, before the second asking, is past the budget.
        right, unlearned, wrong = self.check(budget=19, clock=lambda: float(next(ticks)))
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{address} asked for br: not asked for again: the check had used its 19 s, after an "
                                     f"answer that was not (sent 13 bytes (sha256 {sha(b'an older shim')[:12]}) where the "
                                     f"version asked for is {sha(self.site.files['/test']['shim.js'])[:12]})"])
        self.assertEqual([one for one in self.file_requests() if one[0] == address], [(address, "br")])

    def test_a_file_the_edge_is_slow_to_change_over_is_asked_for_until_it_has(self):
        # 2026-12-24T10:27Z: an engine difference, the one before 20 s after
        # it was first met, and right when it was asked for by hand.
        slow, quick = self.site.address("/test", "shim.js"), self.site.address("", "shim.js")
        self.site.other[slow] = [b"an older shim", b"an older shim!"]
        self.site.other[quick] = [b"an older shim"]
        slept = []
        right, unlearned, wrong = self.check(confirm=(20, 40, 60), sleep=slept.append)
        self.assertEqual((len(right), unlearned, wrong, slept), (18, [], [], [20, 40]))
        told = {line.split(" asked")[0]: line for line in right if "asking" in line}
        self.assertIn(" at the second asking, 20 s after an answer that was not (sent 13 bytes", told[quick])
        self.assertIn(" at the third asking, 60 s after an answer that was not (sent 13 bytes", told[slow])
        self.assertEqual(len([one for one in self.file_requests() if one[0] == quick]), 2)

    def test_a_file_that_is_wrong_at_every_asking_is_named_by_the_last(self):
        address = self.site.address("/test", "shim.js")
        self.site.other[address] = [b"1", b"22", b"333", b"4444", b"55555"]
        slept = []
        right, unlearned, wrong = self.check(confirm=(20, 40, 60), sleep=slept.append)
        self.assertEqual((len(right), unlearned, len(wrong), slept), (17, [], 1, [20, 40, 60]))
        self.assertIn("sent 4 bytes", wrong[0])

    def test_one_that_breaks_at_the_second_asking_is_not_a_failure_either(self):
        address = self.site.address("", "shim.js")
        self.site.other[address] = [b"an older shim"]
        seen = []

        def fetcher(url, accepts):
            if url == BASE + address:
                seen.append(url)
                if len(seen) == 2:
                    raise RuntimeError("odd")
            return self.site.fetch(url, accepts)

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, [f"{address} asked for br: could not be judged (RuntimeError: odd)"])

    def test_with_its_time_used_the_rest_is_one_line_a_lane(self):
        ticks = itertools.count()
        # `shows` reads the clock once, `check` once for its budget, and
        # once before each request: the engines' eight and two files.
        right, unlearned, wrong = self.check(budget=11, clock=lambda: float(next(ticks)))
        self.assertEqual(wrong, [])
        self.assertEqual(len(right), 10)
        self.assertEqual(unlearned, ["/: 3 of its 5 versioned addresses were not asked for: the check had used its 11 s",
                                     "/test: 5 of its 5 versioned addresses were not asked for: the check had used its 11 s"])
        self.assertEqual(len(self.file_requests()), 2)

    def test_one_address_left_unasked_is_said_too(self):
        ticks = itertools.count()
        right, unlearned, wrong = self.check(budget=18, clock=lambda: float(next(ticks)))
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(unlearned, ["/test: 1 of its 5 versioned addresses were not asked for: the check had used its 18 s"])

    def test_a_request_that_fails_for_a_moment_is_asked_again_after_a_pause(self):
        address = self.site.address("", "assets/app.js")
        failures = [503, 503]

        def fetcher(url, accepts):
            if url == BASE + address and failures:
                return failures.pop(0), {}, b""
            return self.site.fetch(url, accepts)

        slept = []
        right, unlearned, wrong = self.check(fetcher=fetcher, pause=3, sleep=slept.append)
        self.assertEqual((len(right), unlearned, wrong), (18, [], []))
        self.assertEqual(slept, [3, 3])

    def test_a_request_that_breaks_the_judging_is_not_asked_again(self):
        address = self.site.address("", "assets/atlas.webp")
        seen = []

        def fetcher(url, accepts):
            if url == BASE + address:
                seen.append(url)
                raise RuntimeError("odd")
            return self.site.fetch(url, accepts)

        slept = []
        _, unlearned, wrong = self.check(fetcher=fetcher, confirm=(20,), sleep=slept.append)
        self.assertEqual((len(seen), slept, wrong), (1, [], []))
        self.assertEqual(unlearned, [f"{address} asked for br: could not be judged (RuntimeError: odd)"])

    def test_the_file_at_the_second_asking_and_slow_says_what_came_first(self):
        address = self.site.address("/test", "assets/atlas.webp")
        self.site.other[address] = [b"an older atlas"]
        self.site.told[address] = FOUR_HOURS
        right, unlearned, wrong = self.check()
        self.assertEqual((len(right), wrong, len(unlearned)), (17, [], 1))
        self.assertEqual(unlearned[0].under, live_check.NOT_KEPT)
        self.assertTrue(unlearned[0].startswith(
            f"{address} asked for br: the file, told `{FOUR_HOURS}` where the version asked for is kept for a year at the "
            f"second asking, 0 s after an answer that was not (sent 14 bytes (sha256 {sha(b'an older atlas')[:12]})"), unlearned[0])

    def test_a_deployment_that_came_while_it_was_asked_is_not_this_run_s_fault(self):
        later = {"commit": "9" * 40, "short": "later99", "built_at": "2026-12-15T11:00:00Z"}
        address = self.site.address("/test", "assets/app.js")
        self.site.other[address] = b"the app after"

        def fetcher(url, accepts):
            answer = self.site.fetch(url, accepts)
            if url == BASE + address:
                self.site.stamps = {"/test": later}
            return answer

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong), (17, []))
        self.assertEqual(len(unlearned), 1)
        self.assertIn(f"): 1 answer was not what this run built, the first: {address} asked for br: sent 13 bytes", unlearned[0])
        self.assertNotIsInstance(unlearned[0], live_check.Said)

    def test_with_an_engine_among_them_it_is_still_what_this_run_built(self):
        later = {"commit": "9" * 40, "short": "later99", "built_at": "2026-12-15T11:00:00Z"}
        address = self.site.address("/test", "assets/app.js")
        self.site.other[address] = b"the app after"
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("the deployment after")

        def fetcher(url, accepts):
            answer = self.site.fetch(url, accepts)
            if url == BASE + address:
                self.site.stamps = {"/test": later}
            return answer

        right, unlearned, wrong = self.check(fetcher=fetcher)
        self.assertEqual((len(right), wrong, len(unlearned)), (16, [], 1))
        self.assertIn("): 2 answers were not what this run built, the first: /test/civvis.wasm asked for no encoding: sent ", unlearned[0])

    # --- the command

    def test_the_command_says_how_many_and_passes(self):
        code, out, err = self.command()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out.count("    ok  "), 18)
        self.assertNotIn("::", out)
        self.assertTrue(out.endswith(f"{BASE} serves the engines this run built, every way they were asked for, and the 10 other "
                                     "addresses its pages ask for by version.\n"), out)

    def test_the_command_fails_for_a_file_and_names_it(self):
        address = self.site.address("", "assets/app.js")
        self.site.other[address] = b"an older app"
        code, out, err = self.command()
        self.assertEqual(code, 1)
        self.assertEqual(err.count("::error title=The live site does not serve a file that was built::"), 1)
        self.assertIn(f"::error title=The live site does not serve a file that was built::{address} asked for br: sent 12 bytes", err)
        self.assertIn(f"{BASE} is serving what this run did not build, at 1 of the requests above. The deploy has happened", err)
        self.assertNotIn("serves the engines this run built", out)
        self.assertEqual(out.count("    ok  "), 17)

    def test_the_command_fails_where_the_rule_is_not_in_force(self):
        self.site.rule = False
        code, out, err = self.command()
        self.assertEqual(code, 1)
        self.assertEqual(err.count("::error title=The live site tells a browser to keep a file that is not the one asked for::"), 2)
        # The files are the ones that were built: what is wrong is what is said of them.
        self.assertIn(f"{BASE} tells a browser to keep for a year a file that is not the one it asked for, at 2 of the requests "
                      "above. The deploy has happened", err)
        self.assertNotIn("is serving", err)
        # With a file that is not what was built among them, that is the word.
        self.site.other[self.site.address("", "assets/app.js")] = b"an older app"
        code, out, err = self.command()
        self.assertIn(f"{BASE} is serving what this run did not build, at 3 of the requests above", err)

    def test_an_engine_and_a_file_are_what_this_run_did_not_build(self):
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("another")
        self.site.other[self.site.address("", "assets/app.js")] = b"an older app"
        code, out, err = self.command()
        self.assertEqual(code, 1)
        self.assertIn(f"{BASE} is serving what this run did not build, at 2 of the requests above", err)

    def test_what_was_not_learned_is_a_warning_each_however_many(self):
        # With no brotli here, six files and four engine requests.
        code, out, err = self.command(decode_brotli=lambda data: None)
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out.count("::warning title=The live site was not checked::"), 10)
        self.assertNotIn("    slow  ", out)
        self.assertNotIn("more, in the lines", out)

    def test_an_engine_alone_is_still_called_an_engine(self):
        self.site.stale[("/test/civvis.wasm", None)] = engine_of("another")
        code, out, err = self.command()
        self.assertEqual(code, 1)
        self.assertEqual(err.count("::error title=The live site does not serve the engine that was built::"), 1)
        self.assertIn("is serving an engine this run did not build, at 1 of the requests above", err)

    def test_a_slow_file_is_a_warning_under_its_own_name_and_passes(self):
        address = self.site.address("", "assets/app.js")
        self.site.told[address] = FOUR_HOURS
        code, out, err = self.command()
        self.assertEqual((code, err), (0, ""))
        self.assertIn(f"::warning title=A file the live site serves is not kept as it should be::{address} asked for br: the file, "
                      f"told `{FOUR_HOURS}`", out)
        self.assertEqual(out.count("::warning "), 1)
        self.assertNotIn("serves the engines this run built", out)

    def test_slow_files_by_the_dozen_are_five_warnings_and_a_count(self):
        for at in ("", "/test"):
            for address in self.site.addresses(at):
                self.site.told[address] = FOUR_HOURS
        self.site.status[("/test/civvis.wasm", None)] = 403
        code, out, err = self.command()
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(out.count("::warning title=A file the live site serves is not kept as it should be::"), 6)
        self.assertEqual(out.count("\n    slow  "), 3)
        self.assertIn("::warning title=A file the live site serves is not kept as it should be::and 3 more, in the lines of this "
                      "step marked slow\n", out)
        self.assertEqual(out.count("::warning title=The live site was not checked::"), 1)
        lines = out.splitlines()
        self.assertTrue(lines[-1].startswith("::warning title=A file the live site serves is not kept as it should be::and 3 more"))
        # At the limit, each is shown and nothing is counted.
        self.site.told = {address: FOUR_HOURS for address in self.site.addresses("")}
        self.site.told[self.site.address("/test", "shim.js")] = FOUR_HOURS
        code, out, err = self.command()
        self.assertEqual(out.count("::warning title=A file the live site serves is not kept as it should be::"), 5)
        self.assertNotIn("    slow  ", out)
        self.assertNotIn("more, in the lines", out)


class WhereItRuns(unittest.TestCase):
    """The publish runs it on the tree it uploaded, after the upload."""

    def setUp(self):
        self.workflow = (HERE.parent / ".github" / "workflows" / "to-test-auto-30.yml").read_text(encoding="utf-8")

    def test_after_the_deploy_and_only_when_there_was_one(self):
        step = ("      - name: Check the live site serves the engines that were built\n"
                "        if: ${{ env.WANT_DEPLOY == 'true' && env.CLOUDFLARE_API_TOKEN != '' }}\n"
                "        run: python3 beta/live_check.py site --url https://civvis.ai\n")
        self.assertEqual(self.workflow.count(step), 1)
        deploy = self.workflow.index("      - name: Deploy to Cloudflare Pages\n")
        self.assertGreater(self.workflow.index(step), deploy)
        # The same condition as the deploy's own, to the letter.
        condition = self.workflow[deploy:].split("\n")[1]
        self.assertEqual(condition, step.split("\n")[1])

    def test_last_so_that_nothing_a_run_reports_waits_on_it(self):
        step = self.workflow.index("      - name: Check the live site serves the engines that were built\n")
        self.assertNotIn("      - name: ", self.workflow[step + 10:])

    def test_it_reads_the_lanes_the_upload_step_names(self):
        import upload_tree
        self.assertIs(live_check.LANES, upload_tree.LANES)
        self.assertEqual(live_check.ENGINE, "civvis.wasm")


if __name__ == "__main__":
    unittest.main(verbosity=1)
