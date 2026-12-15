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
import urllib.request
import zlib
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import live_check  # noqa: E402
from live_check import (  # noqa: E402
    Unlearned, asked, brotli_decoded, check, fetch, judged, lane_of, requests_for, shows)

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
        how = {"fetcher": self.site.fetch, "wait": 0, "every": 0, "pause": 0, "confirm": 0,
               "decode_brotli": unbrotli, "sleep": lambda seconds: None}
        how.update(more)
        return check(self.site.root, base, **how)

    def command(self, check=None, argv=None, **more):
        """`main`'s exit code, out and err, with `check` (by default this
        test's site) in the place of the real one."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            original = live_check.check
            live_check.check = check or (lambda site, url, wait: self.check(**more))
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
        self.check(confirm=20, sleep=slept.append)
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
        right, unlearned, wrong = self.check(confirm=7, sleep=slept.append)
        self.assertEqual((len(right), unlearned, wrong), (8, [], []))
        self.assertEqual(slept, [7])
        self.assertTrue(right[-1].startswith(
            "/test/civvis.wasm asked for no encoding: the engine at the second asking, 7 s after an answer "
            "that was not (sent "), right[-1])
        self.assertEqual(self.site.asked.count(("/test/civvis.wasm", None)), 2)

    def test_the_command_says_so_and_passes(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            original = live_check.check
            live_check.check = lambda site, url, wait: self.check()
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
        right, unlearned, wrong = self.check(confirm=7, sleep=slept.append)
        self.assertEqual((len(right), unlearned, len(wrong)), (7, [], 1))
        self.assertIn(f"sent {len(second):,} bytes", wrong[0])
        self.assertEqual(slept, [7])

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
            live_check.check = lambda site, url, wait: self.check()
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
            live_check.check = lambda site, url, wait: ([], ["the site\ndoes not show this run's builds"], [])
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

            def broken(site, url, wait):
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
                def broken(site, url, wait, fault=fault):
                    raise fault

                code, out, err = self.command(check=broken)
                self.assertEqual((code, err), (0, ""))
                self.assertTrue(out.startswith(f"::warning title=The live site was not checked::beta/live_check.py "
                                               f"failed by itself: {type(fault).__name__}: "), out)

    def test_the_command_gives_the_site_the_wait_it_is_told_to(self):
        waits = []

        def spy(site, url, wait):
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
        self.assertTrue(5 <= live_check.CONFIRM_SECONDS <= 60, live_check.CONFIRM_SECONDS)

    def test_the_whole_check_takes_under_half_an_hour_whatever_the_site_does(self):
        self.assertTrue(0 < live_check.SOCKET_SECONDS < live_check.REQUEST_SECONDS < live_check.BUDGET_SECONDS)
        one_asking = live_check.TRIES * live_check.REQUEST_SECONDS + (live_check.TRIES - 1) * 2.0
        worst = (live_check.WAIT_SECONDS + 2 * live_check.REQUEST_SECONDS  # the wait, and its last round
                 + live_check.BUDGET_SECONDS + 2 * one_asking + live_check.CONFIRM_SECONDS)  # and one request asked twice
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
