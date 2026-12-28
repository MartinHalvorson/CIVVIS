#!/usr/bin/env python3
"""The fires gate's own gate.

`AGENTS.md`: *a guard you add runs in the same change that adds it.*
`test_the_ratchet_is_green_now` is that clause — it runs the real
`--max 0` over the real repository, so the tool cannot ship documenting a
ratchet nobody has ever satisfied, which is precisely what `civvis_inert.py`
did for months while Poland's Winged Hussar shipped with no unique ability.

The rest holds the two halves of the tool honest: that a zero-width screen row
is read as *never fired* rather than as a measurement, and that a waiver cannot
outlive the reason it was written for.
"""

import contextlib
import json
import copy
import hashlib
import io
import re
import subprocess
import tarfile
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import mock

import gene_fires


def _screen(rows):
    return {"kind": "gene_screen_analysis", "genes": rows}


def _row(tag, **stats):
    row = {"tag": tag, "pairs": 1800}
    for key in gene_fires.STATISTICS:
        row[key] = 0.0
    row.update(stats)
    return row


class Discovery(unittest.TestCase):
    """The gene set comes from the binary's own tables, not from a list here."""

    def test_every_screenable_kind_is_read(self):
        genes = gene_fires.gene_tables()
        self.assertGreater(len(genes), 90, "the scrape found almost nothing")
        # One known inhabitant of each screenable kind, so a scrape that
        # silently lost a kind fails here instead of under-reporting forever.
        self.assertEqual(genes["camp-party"], "Kind::Repair(Axis::War)")
        self.assertEqual(genes["strategic-wonders"], "Kind::Production")
        self.assertEqual(genes["lane-great-people"], "Kind::OptIn")
        self.assertNotIn("land-grab", genes, "a plain host-only gene is never screened")

    def test_a_new_row_reaches_the_gate_without_touching_this_tool(self):
        """The property that makes the gate survive the next gene."""
        registry = gene_fires.REGISTRY.read_text(encoding="utf-8")
        anchor = '    Gene { tag: "promote-when-wounded",'
        added = registry.replace(
            anchor,
            '    Gene { tag: "a-brand-new-gene", field: "a_brand_new_gene", kind: Kind::OptIn, '
            "enable: AdvancedAi::enable_a_brand_new_gene, disable: AdvancedAi::disable_a_brand_new_gene },\n"
            + anchor)
        self.assertNotEqual(added, registry, "the anchor row moved; fix this test")
        with TemporaryDirectory() as tmp:
            fake = Path(tmp) / "genes.rs"
            fake.write_text(added, encoding="utf-8")
            with mock.patch.object(gene_fires, "REGISTRY", fake):
                self.assertIn("a-brand-new-gene", gene_fires.gene_tables())

    def test_a_broken_scrape_raises_rather_than_reporting_zero(self):
        with TemporaryDirectory() as tmp:
            empty = Path(tmp) / "genes.rs"
            empty.write_text("// nothing here\n", encoding="utf-8")
            with mock.patch.object(gene_fires, "REGISTRY", empty):
                with self.assertRaises(SystemExit):
                    gene_fires.gene_tables()


class WhatCountsAsFiring(unittest.TestCase):
    """A zero-width interval is the never-fired signature, not a null."""

    def _evidence(self, rows):
        with TemporaryDirectory() as tmp:
            screens = Path(tmp)
            (screens / "probe.json").write_text(json.dumps(_screen(rows)),
                                                encoding="utf-8")
            with mock.patch.object(gene_fires, "SCREENS", screens):
                return gene_fires.firing_evidence()

    def test_a_row_that_moved_is_proof(self):
        fired, flat = self._evidence([_row("moved", win_se_pp=0.7)])
        self.assertIn("moved", fired)
        self.assertEqual(flat, [])

    def test_only_the_score_share_moving_is_still_proof(self):
        """A gene can fire and not change who won. That is still firing."""
        fired, _ = self._evidence([_row("shared", share_delta_pp=0.29)])
        self.assertIn("shared", fired)

    def test_a_zero_width_row_is_not_proof_and_is_reported(self):
        fired, flat = self._evidence([_row("flat")])
        self.assertNotIn("flat", fired)
        self.assertEqual([tag for _, tag in flat], ["flat"])

    def test_a_row_with_no_statistics_is_neither(self):
        """A screen file written before these fields existed says nothing."""
        fired, flat = self._evidence([{"tag": "silent", "pairs": 10}])
        self.assertNotIn("silent", fired)
        self.assertEqual(flat, [])

    def test_the_committed_screens_prove_a_gene_the_ledger_measured(self):
        fired, _ = gene_fires.firing_evidence({"escort-unstick"})
        self.assertIn("escort-unstick", fired)

    def test_a_reading_ends_when_every_tag_it_was_asked_for_is_proven(self):
        """The newest batch, then what is not a batch, then the older ones:
        `read` is every file opened, and the verdict is the full reading's."""
        batch = "2026-12-{0}-standard-continuous-60000-total-seats-202612{0}T040214Z-7dd9.json".format
        with TemporaryDirectory() as tmp:
            screens = Path(tmp)
            for name, rows in ((batch(22), [_row("old", win_se_pp=0.7), _row("flat")]),
                               (batch(24), [_row("new", win_se_pp=0.7)]),
                               (batch(23), [_row("new", win_se_pp=0.7), _row("old", win_se_pp=0.7)]),
                               ("another.json", [_row("else", win_se_pp=0.7)]),
                               ("probed.json", [_row("probed", win_se_pp=0.7)])):
                (screens / name).write_text(json.dumps(_screen(rows)), encoding="utf-8")
            with mock.patch.object(gene_fires, "SCREENS", screens), \
                    mock.patch.object(gene_fires, "_screen_evidence", wraps=gene_fires._screen_evidence) as asked:
                def read(wanted):
                    asked.reset_mock()
                    fired, _ = gene_fires.firing_evidence(wanted)
                    return set(fired) & (wanted or set(fired)), [call.args[0].name for call in asked.call_args_list]

                self.assertEqual(read({"new"}), ({"new"}, [batch(24)]))
                self.assertEqual(read({"new", "probed"}), ({"new", "probed"}, [batch(24), "probed.json"]))
                self.assertEqual(read({"old"}), ({"old"}, [batch(24), "another.json", "probed.json", batch(23)]))
                # What nothing proves is known after the last file and not before.
                self.assertEqual(read({"new", "flat"}), ({"new"}, [batch(24), "another.json", "probed.json", batch(23), batch(22)]))
                self.assertEqual(len(read(None)[1]), 5)

    def test_a_waived_tag_sends_no_reading_back_through_the_old_batches(self):
        """Nothing proves it, and that is known without the last file: only a
        screen that names it is read, and none a sparse checkout left out."""
        batch = "2026-12-{0}-standard-continuous-60000-total-seats-202612{0}T040214Z-7dd9.json".format
        with TemporaryDirectory() as tmp:
            screens = Path(tmp)
            for name, rows in ((batch(23), [_row("new", win_se_pp=0.7), _row("live-only")]),
                               (batch(24), [_row("new", win_se_pp=0.7), _row("live-only")]),
                               ("another.json", [_row("else", win_se_pp=0.7)]),
                               ("probed.json", [_row("probed", win_se_pp=0.7)])):
                (screens / name).write_text(json.dumps(_screen(rows)), encoding="utf-8")
            with mock.patch.object(gene_fires, "SCREENS", screens), \
                    mock.patch.object(gene_fires, "_bring_the_rest", return_value=False) as brought, \
                    mock.patch.object(gene_fires, "_screen_evidence", wraps=gene_fires._screen_evidence) as asked:
                def read(wanted, waived):
                    asked.reset_mock()
                    fired, flat = gene_fires.firing_evidence(wanted, frozenset(waived))
                    return fired, flat, [call.args[0].name for call in asked.call_args_list]

                fired, flat, opened = read({"new"}, {"live-only"})
                self.assertEqual((set(fired), flat, opened), ({"new"}, [(batch(24), "live-only")], [batch(24)]))
                # A screen that proves it is found, whatever proved the others.
                fired, _, opened = read({"new"}, {"live-only", "probed"})
                self.assertEqual((fired["probed"], opened), (["probed.json"], [batch(24), "probed.json"]))
                brought.assert_not_called()
                # A tag with no waiver still has every file read for it.
                _, _, opened = read({"new", "nowhere"}, {"live-only"})
                self.assertEqual(sorted(opened), sorted(path.name for path in screens.iterdir()))
                brought.assert_called_once_with()

    def test_a_tag_is_not_called_unproven_while_a_screen_is_left_out(self):
        """In a sparse checkout the screens on disk are not all there are."""
        with TemporaryDirectory() as tmp:
            screens = Path(tmp)
            (screens / "here.json").write_text(json.dumps(_screen([_row("here", win_se_pp=0.7)])), encoding="utf-8")

            def bring():
                (screens / "absent.json").write_text(json.dumps(_screen([_row("absent", win_se_pp=0.7)])), encoding="utf-8")
                return True
            with mock.patch.object(gene_fires, "SCREENS", screens), \
                    mock.patch.object(gene_fires, "_bring_the_rest", side_effect=bring) as brought:
                gene_fires.firing_evidence({"here"})
                brought.assert_not_called()
                fired, _ = gene_fires.firing_evidence({"here", "absent"})
                self.assertEqual(fired, {"here": ["here.json"], "absent": ["absent.json"]})

    def test_the_ratchet_reads_no_further_than_its_verdict(self):
        """The newest batch proves nearly every gene, and the ratchet read
        nine hundred more files."""
        with mock.patch.object(gene_fires, "survey", wraps=gene_fires.survey) as asked:
            the_ratchet_run("--max", "0")
        asked.assert_called_once_with(whole=False)

    def test_a_screen_is_read_once_and_again_only_when_it_changes(self):
        """The committed screens are hundreds of megabytes and several tests
        here ask for them; one reading has to serve them all, and a file that
        is rewritten must still be read again."""
        with TemporaryDirectory() as tmp:
            screens = Path(tmp)
            probe = screens / "probe.json"
            probe.write_text(json.dumps(_screen([_row("flat")])), encoding="utf-8")
            with mock.patch.object(gene_fires, "SCREENS", screens):
                first = gene_fires.firing_evidence()
                with mock.patch.object(gene_fires.json, "loads",
                                       side_effect=AssertionError("read twice")):
                    self.assertEqual(gene_fires.firing_evidence(), first)
                self.assertEqual(first, ({}, [("probe.json", "flat")]))
                # Same path, different content of a different length.
                probe.write_text(
                    json.dumps(_screen([_row("moved", win_se_pp=0.7), _row("flat")])),
                    encoding="utf-8")
                fired, flat = gene_fires.firing_evidence()
                self.assertEqual(fired, {"moved": ["probe.json"]})
                self.assertEqual(flat, [("probe.json", "flat")])
                # The caller's copy is its own: changing it changes no later answer.
                fired["moved"].append("not a screen")
                self.assertEqual(gene_fires.firing_evidence()[0],
                                 {"moved": ["probe.json"]})


class ProbesAreNotLedgerSources(unittest.TestCase):
    """Three map pairs must never price a gene, and only a name stops them.

    A single-gene probe runs at the screen's own profile, so its file says
    `"shape": "standard"` and `tools/genes.py`'s shape guard — the one
    that refuses a probe — would let it through. What actually keeps it out is
    that the ledger takes its sources by name. That is a convention until
    something checks it, and eighteen seat pairs entering the ledger would
    move a default.
    """

    def test_no_fires_probe_is_a_ledger_source(self):
        ledger = json.loads(
            (gene_fires.ROOT / "docs" / "gene_ledger.json").read_text(
                encoding="utf-8"))
        sources = [source["path"] for source in ledger["sources"]]
        probes = [path for path in sources if "/fires/" in path]
        self.assertEqual(
            probes, [],
            "a fires probe is being used to price genes; it is three map "
            "pairs and proves only that the gene moves a game: " + str(probes))

    def test_a_probe_is_small_enough_that_this_matters(self):
        """If a probe ever grows into a real screen, revisit the guard above."""
        directory = gene_fires.SCREENS / "fires"
        if not directory.is_dir():
            self.skipTest("no probes committed yet")
        for path in sorted(directory.glob("*.json")):
            with self.subTest(probe=path.name):
                probe = json.loads(path.read_text(encoding="utf-8"))
                if probe.get("kind") == "captured_native_action_pairs_v1":
                    # Captured reads count proposals, not played seats.
                    self.assertNotIn("seats", probe)
                    continue
                # The screen's unit is the seat (#2349); a legacy probe
                # recorded pairs, two seats each.
                seats = (probe["seats"] if "seats" in probe
                         else 2 * probe["complete_pairs"])
                self.assertLess(seats, 400)


class CapturedActionPairs(unittest.TestCase):
    def record(self):
        off = {"arm": "off", "exit": 0, "argv": ["frozen-decider", "--mirror", "/off"],
               "genome": {"treatments": ["old"], "forced": ["old"], "lane": "domination"},
               "payload": {"orders": [{"op": "hold"}]}}
        on = copy.deepcopy(off)
        on.update(arm="on", argv=["frozen-decider", "--mirror", "/on", "--with", "new"])
        on["genome"]["treatments"].append("new")
        on["genome"]["forced"].append("new")
        on["payload"]["orders"] = [{"op": "spy_travel"}]
        return {"complete": True, "reads": [{"complete": True, "bytes": 123,
                "sha256": "a" * 64, "arms": [off, on]}]}

    def evidence(self, record, artifact_change=None, corrupt=False, then=(), before_reading=None):
        """What the screens say of `record`, and of the records `then` that
        the same screen names after it."""
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "raw.tar.xz"
            records = {"result.json": record}
            records.update((f"then-{place}.json", later) for place, later in enumerate(then))
            with tarfile.open(archive, "w:xz") as tar:
                for name, each in records.items():
                    raw = json.dumps(each).encode()
                    info = tarfile.TarInfo(name)
                    info.size = len(raw)
                    tar.addfile(info, io.BytesIO(raw))
            artifact = {"kind": "captured_native_action_pairs_v1", "tag": "new",
                        "archive": {"path": "raw.tar.xz", "sha256": hashlib.sha256(archive.read_bytes()).hexdigest()},
                        "members": list(records)}
            if artifact_change:
                artifact_change(artifact)
            screens = root / "screens"
            screens.mkdir()
            (screens / "pair.json").write_text(json.dumps(artifact))
            if corrupt:
                archive.write_bytes(archive.read_bytes() + b"changed")
            with mock.patch.object(gene_fires, "ROOT", root), mock.patch.object(gene_fires, "SCREENS", screens):
                if before_reading:
                    before_reading(artifact)
                return gene_fires.firing_evidence()

    def test_raw_changed_order_proves_recorded_activation(self):
        fired, flat = self.evidence(self.record())
        self.assertIn("new", fired)
        self.assertEqual(flat, [])

    def test_an_archive_the_checkout_left_out_is_brought_and_a_missing_one_is_not(self):
        """`repository-ratchets` checks out without the archives
        (`tools/checkout_reports.py`)."""
        held = {}

        def take_away(artifact):
            path = gene_fires.ROOT / artifact["archive"]["path"]
            held[path.name] = path.read_bytes()
            path.unlink()

        def evidence(left_out):
            with mock.patch.object(gene_fires.checkout_reports, "left_out", side_effect=lambda root, *folders: left_out if folders else []), \
                    mock.patch.object(gene_fires.checkout_reports, "bring",
                                      side_effect=lambda root, paths: [(root / path).write_bytes(held[path]) for path in paths]):
                return self.evidence(self.record(), before_reading=take_away)

        self.assertIn("new", evidence(["raw.tar.xz"])[0])
        with self.assertRaises(SystemExit):
            evidence([])

    def test_identical_orders_or_only_journal_changes_do_not_prove_activation(self):
        record = self.record()
        record["reads"][0]["arms"][1]["payload"] = copy.deepcopy(record["reads"][0]["arms"][0]["payload"])
        record["reads"][0]["arms"][1]["journal"] = ["new fired"]
        self.assertNotIn("new", self.evidence(record)[0])

    def test_bad_controls_fail_closed(self):
        changes = [
            lambda r: r.update(complete=False),
            lambda r: r["reads"][0].update(sha256="missing"),
            lambda r: r["reads"][0].update(bytes=0),
            lambda r: r["reads"][0]["arms"][1].update(exit=1),
            lambda r: r["reads"][0]["arms"][1]["genome"]["treatments"].append("also-new"),
            lambda r: r["reads"][0]["arms"][1]["genome"].update(lane="science"),
            lambda r: r["reads"][0]["arms"][1]["argv"].append("--other-option"),
            lambda r: r["reads"][0]["arms"][1]["argv"].__setitem__(0, "different-binary"),
        ]
        for change in changes:
            with self.subTest(change=change):
                record = self.record()
                change(record)
                with self.assertRaises(SystemExit):
                    self.evidence(record)

    def test_corrupt_or_escaping_archive_fails_closed(self):
        with self.assertRaises(SystemExit):
            self.evidence(self.record(), corrupt=True)
        with self.assertRaises(SystemExit):
            self.evidence(self.record(), lambda a: a["archive"].update(path="../raw.tar.xz"))

    def test_missing_member_fails_closed(self):
        with self.assertRaises(SystemExit):
            self.evidence(self.record(), lambda a: a.update(members=["missing.json"]))

    def unchanged(self):
        record = self.record()
        record["reads"][0]["arms"][1]["payload"] = copy.deepcopy(record["reads"][0]["arms"][0]["payload"])
        return record

    def test_every_member_the_screen_names_is_judged_and_not_the_first_alone(self):
        self.assertNotIn("new", self.evidence(self.unchanged(), then=[self.unchanged()])[0])
        self.assertIn("new", self.evidence(self.unchanged(), then=[self.unchanged(), self.record()])[0])

    def test_bad_controls_in_a_later_member_fail_closed_too(self):
        bad = self.record()
        bad["reads"][0]["arms"][1].update(exit=1)
        with self.assertRaises(SystemExit):
            self.evidence(self.record(), then=[self.record(), bad])


class TheArchiveIsReadOnce(unittest.TestCase):
    """`archive_members`: the members a screen names, from one walk of the
    archive, and the same ones `getmember` would have given."""

    def archive(self, *members, mode="w:xz"):
        """A tar archive of `(name, content)` in this order. Content that is
        one of `NOT_FILES` makes a member of that kind and not a regular file."""
        made = io.BytesIO()
        with tarfile.open(fileobj=made, mode=mode) as tar:
            for name, content in members:
                info = tarfile.TarInfo(name)
                if content in self.NOT_FILES:
                    info.type = content
                    tar.addfile(info)
                else:
                    info.size = len(content)
                    tar.addfile(info, io.BytesIO(content))
        return made.getvalue()

    NOT_FILES = (tarfile.DIRTYPE, tarfile.SYMTYPE, tarfile.FIFOTYPE)

    FILLER = ("big.bin", b"\0" * 300_000)

    def test_the_named_members_come_back_under_their_names(self):
        raw = self.archive(("a.json", b"A"), self.FILLER, ("b.json", b"B"), ("c.json", b"C"))
        self.assertEqual(gene_fires.archive_members(raw, ["a.json", "c.json"]),
                         {"a.json": b"A", "c.json": b"C"})

    def test_the_order_asked_for_is_the_order_given_whatever_the_archives(self):
        raw = self.archive(("a.json", b"A"), self.FILLER, ("b.json", b"B"), ("c.json", b"C"))
        self.assertEqual(list(gene_fires.archive_members(raw, ["c.json", "a.json", "b.json"])),
                         ["c.json", "a.json", "b.json"])

    def test_every_compression_the_archives_use_is_read(self):
        for mode in ("w:xz", "w:gz", "w:bz2", "w:"):
            with self.subTest(mode=mode):
                raw = self.archive(self.FILLER, ("a.json", b"A"), mode=mode)
                self.assertEqual(gene_fires.archive_members(raw, ["a.json"]), {"a.json": b"A"})

    def test_the_last_member_of_a_name_is_the_one_as_getmember_had_it(self):
        raw = self.archive(("a.json", b"first"), self.FILLER, ("a.json", b"last"))
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:*") as tar:
            before = tar.extractfile(tar.getmember("a.json")).read()
        self.assertEqual(before, b"last")
        self.assertEqual(gene_fires.archive_members(raw, ["a.json"]), {"a.json": b"last"})

    def test_a_name_the_archive_does_not_hold_is_a_missing_key(self):
        raw = self.archive(("a.json", b"A"))
        with self.assertRaisesRegex(KeyError, "filename 'b.json' not found"):
            gene_fires.archive_members(raw, ["a.json", "b.json"])

    def test_a_member_that_is_not_a_regular_file_is_refused(self):
        for kind in self.NOT_FILES:
            with self.subTest(kind=kind):
                raw = self.archive(("a.json", kind))
                with self.assertRaises(ValueError):
                    gene_fires.archive_members(raw, ["a.json"])

    def test_it_is_the_last_member_of_the_name_that_must_be_a_file(self):
        raw = self.archive(("a.json", tarfile.DIRTYPE), ("a.json", b"a file after all"))
        self.assertEqual(gene_fires.archive_members(raw, ["a.json"]), {"a.json": b"a file after all"})
        raw = self.archive(("a.json", b"a file at first"), ("a.json", tarfile.DIRTYPE))
        with self.assertRaises(ValueError):
            gene_fires.archive_members(raw, ["a.json"])

    def test_a_member_over_the_limit_is_refused_and_one_at_it_is_read(self):
        self.assertEqual(gene_fires.MEMBER_LIMIT, 16 * 1024 * 1024)
        raw = self.archive(("a.json", b"12345678"))
        with mock.patch.object(gene_fires, "MEMBER_LIMIT", 8):
            self.assertEqual(gene_fires.archive_members(raw, ["a.json"]), {"a.json": b"12345678"})
        with mock.patch.object(gene_fires, "MEMBER_LIMIT", 7), self.assertRaises(ValueError):
            gene_fires.archive_members(raw, ["a.json"])

    def test_a_member_over_the_limit_is_never_read(self):
        raw = self.archive(("a.json", b"12345678"))
        with mock.patch.object(gene_fires, "MEMBER_LIMIT", 7), \
                mock.patch.object(tarfile.TarFile, "extractfile") as read, \
                self.assertRaises(ValueError):
            gene_fires.archive_members(raw, ["a.json"])
        read.assert_not_called()

    def test_a_member_nobody_asked_for_is_never_read(self):
        raw = self.archive(self.FILLER, ("a.json", b"A"))
        real = tarfile.TarFile.extractfile
        read = []

        def extractfile(tar, member):
            read.append(member.name)
            return real(tar, member)

        with mock.patch.object(tarfile.TarFile, "extractfile", extractfile):
            gene_fires.archive_members(raw, ["a.json"])
        self.assertEqual(read, ["a.json"])

    def test_the_archive_is_walked_and_not_asked_for_members_by_name(self):
        """`getmember` lists the whole archive first, which leaves every
        member behind the place the decompressor has reached."""
        raw = self.archive(("a.json", b"A"), self.FILLER, ("b.json", b"B"))
        with mock.patch.object(tarfile.TarFile, "getmember", side_effect=AssertionError("by name")), \
                mock.patch.object(tarfile.TarFile, "getmembers", side_effect=AssertionError("listed")), \
                mock.patch.object(tarfile.TarFile, "getnames", side_effect=AssertionError("listed")):
            self.assertEqual(gene_fires.archive_members(raw, ["b.json", "a.json"]),
                             {"b.json": b"B", "a.json": b"A"})

    def test_the_decompressor_is_never_sent_back_to_the_start(self):
        """The whole point. A member asked for out of the archive's order is
        still read in the one walk."""
        import lzma

        raw = self.archive(("a.json", b"A"), self.FILLER, ("b.json", b"B"), self.FILLER, ("c.json", b"C"))
        real = lzma.LZMAFile.seek
        rewinds = []

        def seek(stream, offset, whence=io.SEEK_SET):
            if whence == io.SEEK_SET and offset < stream.tell():
                rewinds.append((stream.tell(), offset))
            return real(stream, offset, whence)

        with mock.patch.object(lzma.LZMAFile, "seek", seek):
            gene_fires.archive_members(raw, ["c.json", "a.json", "b.json"])
        self.assertEqual(rewinds, [])
        # And the reading it replaces did rewind, so the spy sees what it is for.
        with mock.patch.object(lzma.LZMAFile, "seek", seek), \
                tarfile.open(fileobj=io.BytesIO(raw), mode="r:*") as tar:
            for name in ("c.json", "a.json", "b.json"):
                tar.extractfile(tar.getmember(name)).read()
        self.assertTrue(rewinds)

    def test_it_is_not_the_mode_that_passes_over_members_in_python(self):
        """`r|*` reads one pass too, and took 36 CPU seconds over an archive
        this reads in one: see `archive_members`."""
        raw = self.archive(("a.json", b"A"))
        with mock.patch.object(tarfile, "open", wraps=tarfile.open) as opened:
            gene_fires.archive_members(raw, ["a.json"])
        self.assertEqual(opened.call_args.kwargs["mode"], "r:*")

    def test_a_damaged_archive_is_invalid_evidence_and_not_a_traceback(self):
        """One byte wrong, anywhere, under a screen whose hash agrees with it.
        The decompressor's own error is not one of tarfile's, and it is the
        error most of an archive's bytes give."""
        import lzma

        whole = self.archive(("big.bin", bytes(range(256)) * 2000), ("result.json", b"{}"))
        errors = set()
        for at in range(len(whole)):
            damaged = bytearray(whole)
            damaged[at] ^= 0xFF
            damaged = bytes(damaged)
            try:
                gene_fires.archive_members(damaged, ["result.json"])
            except Exception as error:  # noqa: BLE001 - which ones is the question
                errors.add(type(error))
            with TemporaryDirectory() as tmp:
                root = Path(tmp)
                (root / "raw.tar.xz").write_bytes(damaged)
                artifact = {"kind": "captured_native_action_pairs_v1", "tag": "new",
                            "archive": {"path": "raw.tar.xz", "sha256": hashlib.sha256(damaged).hexdigest()},
                            "members": ["result.json"]}
                with mock.patch.object(gene_fires, "ROOT", root), \
                        self.assertRaisesRegex(SystemExit, "invalid captured action-pair evidence"):
                    gene_fires.captured_action_pair_fired(artifact)
        self.assertIn(lzma.LZMAError, errors, "no byte of the archive reached the decompressor damaged")

    def test_a_truncated_archive_is_invalid_evidence_and_not_a_traceback(self):
        whole = self.archive(self.FILLER, ("result.json", b"{}"))
        for cut in (len(whole) // 2, len(whole) - 8, 40):
            with self.subTest(cut=cut), TemporaryDirectory() as tmp:
                root = Path(tmp)
                (root / "raw.tar.xz").write_bytes(whole[:cut])
                artifact = {"kind": "captured_native_action_pairs_v1", "tag": "new",
                            "archive": {"path": "raw.tar.xz",
                                        "sha256": hashlib.sha256(whole[:cut]).hexdigest()},
                            "members": ["result.json"]}
                with mock.patch.object(gene_fires, "ROOT", root), \
                        self.assertRaisesRegex(SystemExit, "invalid captured action-pair evidence"):
                    gene_fires.captured_action_pair_fired(artifact)


class TheAuthorIsTold(unittest.TestCase):
    """`record_advice`: what the gate will say, on the machine the rule is
    written on."""

    RULE = ('    Gene {{ tag: "{0}", field: "x", kind: Kind::OptIn, '
            'enable: AdvancedAi::enable_x, disable: AdvancedAi::disable_x }},\n')

    def setUp(self):
        temporary = TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.repo = Path(temporary.name)
        self.git("init", "-q", "-b", "main")
        self.waive()
        self.registry("old-rule")
        self.commit()
        self.git("branch", "trunk")

    def git(self, *args):
        subprocess.run(("git", "-c", "user.name=t", "-c", "user.email=noreply@anthropic.com",
                        "-c", "commit.gpgsign=false", *args), cwd=self.repo, check=True,
                       capture_output=True)

    def write(self, name, text):
        path = self.repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def registry(self, *tags):
        self.write(str(gene_fires.genes.REGISTRY), "pub const GENES: &[Gene] = &[\n"
                   + "".join(self.RULE.format(tag) for tag in tags) + "];\n")

    def waive(self, **reasons):
        # The committed file's own shape: its reasons are one level down.
        self.write("tools/gene_fire_waivers.json",
                   json.dumps({"_doc": [], "waivers": {tag.replace("_", "-"): why for tag, why in reasons.items()}}))

    def record(self, tag, **stats):
        self.write(f"docs/gene_screens/fires/{tag}.json", json.dumps(_screen([_row(tag, **stats)])))

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "work")

    def said(self):
        return gene_fires.record_advice(self.repo, "trunk")

    def test_a_new_rule_without_a_record_is_named_with_what_makes_one(self):
        self.registry("old-rule", "new-rule")
        self.commit()
        self.assertIn("no committed record shows that new-rule ever changes a game", self.said())
        self.assertIn("--genes new-rule ", self.said())
        # The build line builds: this binary is behind a feature.
        self.assertIn("--features developer-tools --bin gene_screen\n", self.said())
        self.assertRegex((gene_fires.ROOT / "Cargo.toml").read_text(encoding="utf-8"),
                         r'name = "gene_screen"\npath = [^\n]*\nrequired-features = \["developer-tools"\]')
        self.assertIn("--json docs/gene_screens/fires/new-rule.json", self.said())
        self.assertNotIn("old-rule", self.said())

    def test_a_record_counts_once_it_is_committed_and_shows_a_change(self):
        self.registry("old-rule", "new-rule")
        self.record("new-rule")
        self.commit()
        self.assertIn("new-rule", self.said(), "a row of zeroes is a rule that never fired")
        self.git("rm", "-q", "docs/gene_screens/fires/new-rule.json")
        self.commit()
        self.record("new-rule", win_delta_pp=1.5)
        self.assertIn("new-rule", self.said(), "the gate reads what is pushed")
        self.commit()
        self.assertEqual(self.said(), "")

    def test_a_reason_excuses_a_rule(self):
        self.registry("old-rule", "new-rule")
        self.waive(new_rule="why")
        self.commit()
        self.assertEqual(self.said(), "")
        self.assertEqual(self.stopped(), (0, ""))
        self.assertEqual(json.loads(gene_fires.WAIVERS.read_text(encoding="utf-8")).keys(), {"_doc", "waivers"})

    def test_nothing_is_said_of_other_work_or_where_it_cannot_look(self):
        self.assertEqual(self.said(), "")
        self.write("notes.txt", "text")
        self.commit()
        self.assertEqual(self.said(), "")
        self.registry("old-rule", "new-rule")
        self.record("new-rule", win_delta_pp=1.5)
        self.commit()
        (self.repo / "docs/gene_screens/fires/new-rule.json").unlink()
        self.assertEqual(self.said(), "", "a sparse checkout left the record out")
        self.assertEqual(gene_fires.record_advice(self.repo, "no-such-branch"), "")

    def stopped(self, base="trunk"):
        """What the gate's Rust jobs begin with: its exit code and its notice."""
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = gene_fires.added_since(self.repo, base)
        return code, "".join(line for line in out.getvalue().splitlines() if line.startswith("::")) + err.getvalue()

    def test_the_gate_stops_for_the_same_rules_the_author_was_told_of(self):
        self.assertEqual(self.stopped(), (0, ""))
        self.registry("old-rule", "new-rule")
        self.commit()
        code, notice = self.stopped()
        self.assertEqual(code, 1)
        self.assertIn("::error title=A new rule has no record that it fires::new-rule.", notice)
        self.assertIn("--genes new-rule ", notice)
        self.record("new-rule")
        self.commit()
        self.assertEqual(self.stopped()[0], 1, "a row of zeroes is a rule that never fired")
        self.record("new-rule", win_delta_pp=1.5)
        self.commit()
        self.assertEqual(self.stopped(), (0, ""))

    def test_a_rule_that_is_back_is_left_to_the_whole_ratchet(self):
        """Its old screens still prove it, and they are not among the files
        the branch brings."""
        for remembered in ("docs/gene_ledger.json", "docs/gene_screens/fires/back-again.json"):
            with self.subTest(remembered=remembered):
                self.setUp()
                self.write(remembered, json.dumps({"genes": [{"tag": "back-again"}]}))
                self.commit()
                self.git("branch", "-f", "trunk")
                self.registry("old-rule", "back-again")
                self.commit()
                self.assertEqual(self.stopped(), (0, ""))
                self.registry("old-rule", "back-again", "new-rule")
                self.commit()
                self.assertIn("::new-rule.", self.stopped()[1])

    def test_a_rule_that_only_became_screenable_is_not_new(self):
        with mock.patch.object(gene_fires.genes, "genes_from_text",
                               side_effect=lambda text: [mock.Mock(tag="old-rule", screenable="new-rule" in text)]):
            self.registry("old-rule", "new-rule")
            self.commit()
            self.assertEqual(self.stopped(), (0, ""))

    def test_the_gate_goes_on_where_it_cannot_tell(self):
        self.registry("old-rule", "new-rule")
        self.commit()
        self.assertEqual(self.stopped("no-such-commit"), (0, ""))
        self.write("docs/gene_screens/fires/new-rule.json", "not JSON")
        self.commit()
        self.assertEqual(self.stopped(), (0, ""), "`repository-ratchets` says what is wrong with it")

    def test_the_gate_fetches_a_record_its_checkout_left_out(self):
        """The Rust jobs check out no screens at all."""
        self.registry("old-rule", "new-rule")
        self.record("new-rule", win_delta_pp=1.5)
        self.commit()
        self.git("sparse-checkout", "set", "--no-cone", "/*", "!/docs/gene_screens/")
        self.assertFalse((self.repo / "docs/gene_screens/fires/new-rule.json").exists())
        self.assertEqual(self.said(), "", "nothing is fetched for a note")
        self.assertFalse((self.repo / "docs/gene_screens/fires/new-rule.json").exists())
        self.assertEqual(self.stopped(), (0, ""))
        self.assertTrue((self.repo / "docs/gene_screens/fires/new-rule.json").exists(), "it was read, not passed over")

    def test_every_rust_job_asks_before_it_fetches_a_toolchain(self):
        action = (gene_fires.ROOT / ".github/actions/rust-gate-scope/action.yml").read_text(encoding="utf-8")
        step = action.split("    - name: Every rule this change adds has its record that it fires\n")[1]
        self.assertIn('run: python3 tools/gene_fires.py --added-since "$MERGED_MAIN"\n', step)
        self.assertIn("MERGED_MAIN: ${{ steps.scope.outputs.merged_main }}\n", step)
        # A push has no such commit, and a change without Rust adds no rule.
        self.assertIn("if: steps.scope.outputs.rust_gate == 'true' && steps.scope.outputs.merged_main != ''\n", step)
        jobs = re.split(r"(?m)^  (?=[\w-]+:$)", (gene_fires.ROOT / ".github/workflows/tests.yml").read_text(encoding="utf-8"))
        asking = [job for job in jobs if "uses: ./.github/actions/rust-gate-scope\n" in job]
        self.assertEqual(len(asking), 5)
        for job in asking:
            before, after = job.split("uses: ./.github/actions/rust-gate-scope\n")
            self.assertNotRegex(before, r"(?m)^      - uses: .*toolchain|^        run: .*cargo ")
            self.assertIn("toolchain", after)
        # The whole ratchet still runs, on every change.
        self.assertIn("        run: python3 tools/gene_fires.py --max 0\n", "".join(jobs))


class Waivers(unittest.TestCase):
    # The committed waivers stay beside the one a test adds: a gene with
    # neither proof nor waiver has every screen read for it, 1.2 GB of them.
    COMMITTED = gene_fires.waivers()

    def test_every_waiver_names_a_gene_that_exists(self):
        genes = gene_fires.gene_tables()
        for tag in gene_fires.waivers():
            self.assertIn(tag, genes,
                          f"{tag} is waived but is not a gene any more")

    def test_every_waiver_gives_a_reason(self):
        for tag, reason in gene_fires.waivers().items():
            self.assertGreater(
                len(reason.strip()), gene_fires.REASON_CHARACTERS,
                f"{tag}'s waiver is too short to be a reason")

    def test_a_waiver_goes_stale_when_its_gene_is_proven(self):
        with mock.patch.object(gene_fires, "waivers",
                               lambda: {**self.COMMITTED, "escort-unstick": "x" * 60}):
            found = gene_fires.survey(whole=False)
        self.assertEqual([tag for tag, _ in found["stale_waivers"]],
                         ["escort-unstick"])

    def test_a_waiver_for_a_departed_gene_goes_stale(self):
        with mock.patch.object(gene_fires, "waivers",
                               lambda: {**self.COMMITTED, "a-gene-that-left": "x" * 60}):
            found = gene_fires.survey(whole=False)
        self.assertEqual([tag for tag, _ in found["stale_waivers"]],
                         ["a-gene-that-left"])


class PruningProvenWaivers(unittest.TestCase):
    def test_only_waivers_a_screen_proves_are_deleted(self):
        with TemporaryDirectory() as temporary:
            waivers = Path(temporary) / "gene_fire_waivers.json"
            waivers.write_text(json.dumps({"_doc": ["kept"], "waivers": {
                "proven-gene": "x" * 50, "still-waived": "y" * 50, "retired-gene": "z" * 50,
            }}, indent=2) + "\n", encoding="utf-8")
            found = {"stale_waivers": [("proven-gene", "now proven by batch.json"),
                                       ("retired-gene", "no longer a gene")]}
            with mock.patch.object(gene_fires, "WAIVERS", waivers), \
                    mock.patch.object(gene_fires, "survey", return_value=found):
                self.assertEqual(gene_fires.prune_proven_waivers(), ["proven-gene"])
            data = json.loads(waivers.read_text(encoding="utf-8"))
            self.assertEqual(data["_doc"], ["kept"])
            self.assertEqual(set(data["waivers"]), {"still-waived", "retired-gene"})
            self.assertTrue(waivers.read_text(encoding="utf-8").endswith("}\n"))

    def test_nothing_proven_leaves_the_file_untouched(self):
        with TemporaryDirectory() as temporary:
            waivers = Path(temporary) / "gene_fire_waivers.json"
            waivers.write_text('{"waivers": {"a": "b"}}', encoding="utf-8")
            with mock.patch.object(gene_fires, "WAIVERS", waivers), \
                    mock.patch.object(gene_fires, "survey", return_value={"stale_waivers": []}):
                self.assertEqual(gene_fires.prune_proven_waivers(), [])
            self.assertEqual(waivers.read_text(encoding="utf-8"), '{"waivers": {"a": "b"}}')


def the_ratchet_run(*argv):
    """Run the ratchet as CI does. Returns its verdict and what it said that
    bears on it: each failure with its remedy first, then its count and the
    genes and waivers it named.

    ⚠ The verdict alone is `1 != 0`, and that was all a red run showed: the
    gene and the command to run were printed somewhere else in the log. This
    test failed on four branches on 2026-12-13, and each had to go and find
    them. The zero-width rows the tool lists after those are a report, not a
    failure, and are left out so that what failed is not buried under them.
    """
    printed, complained = io.StringIO(), io.StringIO()
    with mock.patch("sys.argv", ["gene_fires.py", *argv]), \
            contextlib.redirect_stdout(printed), contextlib.redirect_stderr(complained):
        verdict = gene_fires.main()
    said = complained.getvalue().splitlines()
    for line in printed.getvalue().splitlines():
        if "zero-width screen rows" in line:
            break
        said.append(line)
    return verdict, "\n".join(said)


class TheRatchet(unittest.TestCase):
    def test_the_ratchet_is_green_now(self):
        """The guard runs in the change that adds it. See the module docstring."""
        self.assertEqual(gene_fires.main.__module__, "gene_fires")
        verdict, said = the_ratchet_run("--max", "0")
        self.assertEqual(verdict, 0, "the repository does not satisfy its own ratchet:\n" + said)

    def test_a_failed_ratchet_says_what_failed_it_and_what_to_run(self):
        found = {"genes": 3, "proven": ["a"], "waived": ["old"], "unproven": ["brand-new-gene"],
                 "stale_waivers": [("old", "a committed screen now proves it")],
                 "reasonless_waivers": ["terse"],
                 "zero_width_rows": [("fires/never.json", "never-fired")]}
        with mock.patch.object(gene_fires, "survey", return_value=found):
            verdict, said = the_ratchet_run("--max", "0")
        self.assertEqual(verdict, 1)
        lines = said.splitlines()
        # The remedies lead: a reader of a cut-short message still gets them.
        self.assertTrue(lines[0].startswith("FAIL: 1 genes have no evidence"))
        self.assertIn(": brand-new-gene. ", lines[0])
        self.assertEqual([line.split()[0] for line in lines[1:4]],
                         ["cargo", "target/ci/gene_screen", "target/ci/gene_screen"])
        self.assertIn("--genes brand-new-gene ", lines[2])
        self.assertIn("--json docs/gene_screens/fires/brand-new-gene.json", lines[3])
        self.assertIn("tools/gene_fire_waivers.json", lines[4])
        lines = lines[:1] + lines[5:]
        self.assertEqual([line[:5] for line in lines[1:3]], ["FAIL:"] * 2)
        self.assertIn("must be deleted", lines[1])
        self.assertIn("`python3 tools/gene_fires.py --prune-proven`", lines[1])
        self.assertIn("give no reason", lines[2])
        self.assertEqual(lines[3], "3 genes in the tables, 1 shown to fire, 1 waived, 1 with neither")
        self.assertEqual([line.split()[0] for line in lines[4:]], ["brand-new-gene", "stale", "waiver"])
        self.assertIn("stale waiver old", lines[5])
        self.assertIn("a committed screen now proves it", lines[5])
        self.assertTrue(lines[6].endswith("terse"))
        self.assertNotIn("never-fired", said)
        self.assertNotIn("zero-width", said)

    def test_the_red_test_itself_carries_all_of_that(self):
        """What a red run shows is this test's failure and nothing else of
        the file, so the explanation has to be in it."""
        found = {"genes": 2, "proven": ["a"], "waived": [], "unproven": ["brand-new-gene"],
                 "stale_waivers": [], "reasonless_waivers": [], "zero_width_rows": []}
        result = unittest.TestResult()
        with mock.patch.object(gene_fires, "survey", return_value=found):
            TheRatchet("test_the_ratchet_is_green_now").run(result)
        self.assertEqual((len(result.failures), len(result.errors)), (1, 0))
        failure = result.failures[0][1]
        self.assertIn("the repository does not satisfy its own ratchet:\nFAIL: 1 genes have no evidence", failure)
        self.assertIn("--genes brand-new-gene --start-seed 1", failure)
        self.assertIn("\n  brand-new-gene ", failure)

    def test_a_green_ratchet_prints_nothing_into_the_run(self):
        found = {"genes": 1, "proven": ["a"], "waived": [], "unproven": [], "stale_waivers": [],
                 "reasonless_waivers": [], "zero_width_rows": []}
        printed = io.StringIO()
        with mock.patch.object(gene_fires, "survey", return_value=found), \
                contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
            verdict, said = the_ratchet_run("--max", "0")
        self.assertEqual((verdict, said, printed.getvalue()),
                         (0, "1 genes in the tables, 1 shown to fire, 0 waived, 0 with neither", ""))

    def test_an_unproven_gene_fails_the_ratchet(self):
        with mock.patch.object(gene_fires, "waivers", dict):
            with mock.patch.object(
                    gene_fires, "firing_evidence", lambda *_: ({}, [])):
                verdict, said = the_ratchet_run("--max", "0")
        self.assertEqual(verdict, 1)
        # Every gene is unproven here. The failure names a few of them.
        self.assertRegex(said.splitlines()[0], r"^FAIL: \d+ genes .*: \S+(, \S+){4} and \d+ more\. ")
        self.assertEqual(said.count("--start-seed 1"), 5)

    def test_the_report_without_a_ratchet_never_fails(self):
        with mock.patch.object(gene_fires, "waivers", dict):
            with mock.patch.object(
                    gene_fires, "firing_evidence", lambda *_: ({}, [])):
                self.assertEqual(the_ratchet_run()[0], 0)

    def test_no_test_of_this_file_prints_a_verdict_into_the_log(self):
        """Two did, and a red run ended in 1,700 lines that called all 854
        rules unproven, with the one that was at line 368."""
        text = Path(__file__).read_text(encoding="utf-8")
        self.assertEqual(text.count("gene_fires.main" + "()"), 1, "call it through the_ratchet_run")


class AgentsAreToldBeforeTheyPush(unittest.TestCase):
    """A rule pushed without its record is red here whatever else the push
    holds, and the gate's other jobs run all the same: 47 of 80 red gate runs
    in six hours of 2026-12-26. The author can know before the push, so
    `AGENTS.md` says so, with the command the gate runs and where the record's
    recipe is."""

    ROOT = Path(__file__).resolve().parent.parent

    def read(self, name):
        return (self.ROOT / name).read_text(encoding="utf-8")

    def test_the_guidance_names_the_command_the_gate_runs(self):
        command = "python3 tools/gene_fires.py --max 0"
        self.assertIn(f"run: {command}\n", self.read(".github/workflows/tests.yml"))
        told = " ".join(self.read("AGENTS.md").split())
        self.assertIn("A new rule is pushed with its record that it fires.", told)
        self.assertIn(f"`{command}`", told)

    def test_the_recipe_is_where_the_guidance_points(self):
        told = " ".join(self.read("AGENTS.md").split())
        heading = "And since 2026-08-23 a gate says so"
        self.assertIn(f'`docs/GENE_SCREEN.md`, "{heading}"', told)
        recipe = self.read("docs/GENE_SCREEN.md")
        section = recipe[recipe.index(f"### {heading}"):]
        section = section[:section.index("\n## ", 1)] if "\n## " in section[1:] else section
        self.assertIn("--json docs/gene_screens/fires/<tag>.json", section)
        self.assertIn("before the first push that has the rule in the registry", " ".join(section.split()))


if __name__ == "__main__":
    unittest.main()
