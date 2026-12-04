"""A trailing local row or an incomplete journal cannot prove a replay end."""
import gzip
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import civ6_verified_terminal_replay as terminal
import live_t9_status


TAG = "civvis-t9-20261203T181627Z"
LEADER = "LEADER_GILGAMESH"
REVISION = "b" * 40
ORIGIN = "a" * 40
ORIGINAL_SHA = "1" * 64


def facts(victory="VICTORY_SCORE"):
    last = 250 if victory == "VICTORY_SCORE" else 88
    row = {"tag": TAG, "game": TAG, "leader": LEADER, "turns": last,
           "difficulty": "DIFFICULTY_DEITY", "outcome": "win", "victory": victory, "utc": "2026-12-03T18:31:22Z"}
    agent = {"ctx": "agent", "run": TAG}
    summary = {"seat": {**live_t9_status.PROFILE, **agent, "kind": "seat", "leader": LEADER},
               "outcome": {**agent, "kind": "victory", "won": True, "victory_type": victory,
                           "turn": last + (victory == "VICTORY_SCORE"), "turns_played": last},
               "last_turn": last, "decider_revisions": [REVISION],
               "decider_binaries": [{"revision": REVISION, "binary_revision": REVISION,
                                     "binary_sha256": ORIGINAL_SHA}]}
    ack = [{**agent, "kind": "orders", "source": "civvis", "turn": t, "frame": f}
           for t, f in ((1, 0), (last, 0), (last, 1))]
    return row, summary, [summary["seat"], *ack, {**agent, "kind": "state", "terminal_snapshot": True,
                                                  "turn": summary["outcome"]["turn"], "frame": 0}, summary["outcome"]]


def archive(events):
    return gzip.compress("".join(json.dumps(e) + "\n" for e in events).encode())


def observed(digest=ORIGINAL_SHA, revision=REVISION):
    return {"provenance": {"revision": revision, "sha256": digest}, "binary_sha256": digest,
            "processes": [{"argv": ["/exact/decider"]}]}


def receipt(turn, frame, **updates):
    capture = {"schema": 1, "complete": True, "error": None,
               "archive": "bytes.bin", "index": "snapshots.jsonl", "directory": "/capture", "source": "/journal",
               "reads": [{"count": 1, "snapshot_id": 0}]}
    row = {"run": TAG, "binary": "/exact/decider", "binary_on_disk_sha256": ORIGINAL_SHA,
           "decision": {"turn": turn, "frame": frame}, "orders": [], "input_capture": capture, **updates}
    row["sha256"] = terminal.replay.sha(json.dumps(row, sort_keys=True, separators=(",", ":")).encode())
    return row


class VerifiedTerminalReplayTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.folder = Path(temporary.name)
        self.path = self.folder / "decisions.jsonl"
        self.row, self.summary, self.events = facts()
        self.history = self.inspect(self.events)
        self.records = [receipt(*key) for key in self.history.acknowledged]

    def inspect(self, events):
        return terminal.inspect_history(self.row, self.summary, archive(events), ORIGIN)

    def select(self, records, history=None, context=None):
        self.path.write_text("".join(json.dumps(r) + "\n" for r in records), encoding="utf-8")
        return terminal.select_terminal_records(self.path, history or self.history, context or observed())

    def test_scoreboard_end_does_not_need_a_request_on_turn_251(self):
        self.assertEqual(self.history.acknowledged[-1], (250, 1))
        self.assertEqual(self.select(self.records), (self.records, False))
        self.assertEqual(self.select([*self.records, receipt(251, 0)]), (self.records, True))

    def test_normal_domination_terminal_also_closes_at_final_acknowledgement(self):
        row, summary, events = facts("VICTORY_CONQUEST")
        history = terminal.inspect_history(row, summary, archive(events), ORIGIN)
        decisions = [receipt(*key) for key in history.acknowledged]
        self.assertEqual(self.select(decisions, history), (decisions, False))
        with self.assertRaisesRegex(ValueError, "differs"):
            self.select([*decisions, receipt(89, 0)], history)

    def test_agreeing_local_receipts_do_not_attest_a_different_build_of_same_revision(self):
        other_sha = "e" * 64
        changed = [receipt(*key, binary_on_disk_sha256=other_sha) for key in self.history.acknowledged]
        with self.assertRaisesRegex(ValueError, "published original executable"):
            self.select(changed, context=observed(other_sha))

    def test_terminal_requires_one_verified_published_binary_identity(self):
        good, = self.summary["decider_binaries"]
        for bad in (None, [], [{**good, "binary_sha256": "?"}], [{**good, "binary_revision": None}],
                    [{**good, "revision": "not_the_runtime_revision"}],
                    [good, {**good, "binary_sha256": "e" * 64}]):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, "published.*(?:executable|binary)"):
                terminal.inspect_history(self.row, {**self.summary, "decider_binaries": bad},
                                         archive(self.events), ORIGIN)

    def test_explicit_binary_revision_can_differ_from_the_controller_revision(self):
        self.summary["decider_binaries"][0]["binary_revision"] = "f" * 40
        history = self.inspect(self.events)
        self.assertEqual(history.binary_sha256, ORIGINAL_SHA)
        self.assertEqual(self.select(self.records, history, observed(revision="f" * 40)), (self.records, False))
        with self.assertRaisesRegex(ValueError, "original revision"):
            self.select(self.records, history)

    def test_cli_rejects_build_mismatch_before_opening_the_local_executable(self):
        other_sha = "e" * 64
        self.path.write_text("".join(json.dumps(receipt(*key, binary_on_disk_sha256=other_sha)) + "\n"
                                    for key in self.history.acknowledged), encoding="utf-8")
        context = self.folder / "other-build.json"
        context.write_text(json.dumps(observed(other_sha)), encoding="utf-8")
        out = self.folder / "rejected"
        with mock.patch.object(terminal, "load_history", return_value=self.history), \
             mock.patch.object(terminal.replay, "replay_command") as preflight, \
             mock.patch.object(terminal.replay, "run_control", return_value={"passed": True}) as control:
            result = terminal.main(["--tag", TAG, "--context", str(context), "--decisions", str(self.path),
                                    "--out", str(out)])
        self.assertEqual(result, 2)
        preflight.assert_not_called()
        control.assert_not_called()
        self.assertIn("published original executable", json.loads((out / "qualification.json").read_text())["error"])

    def test_incomplete_or_corrupted_local_histories_are_refused(self):
        context = observed()
        for records, message in (
            (self.records[:-1], "before the final"), (self.records[::2], "acknowledged frames"),
            ([*self.records, receipt(252, 0)], "acknowledged frames"),
            ([*self.records, receipt(251, 0), receipt(251, 1)], "acknowledged frames"),
            ([receipt(1, 0, run="foreign"), *self.records[1:]], "different run"),
            ([receipt(1, 0, binary="/different"), *self.records[1:]], "different executable"),
            ([{**self.records[0], "orders": [{"verb": "changed"}]}, *self.records[1:]], "digest differs"),
            ([receipt(1, 0, input_capture=None), *self.records[1:]], "invalid input capture"),
        ):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                self.select(records)
        context["provenance"]["revision"] = "c" * 40
        with self.assertRaisesRegex(ValueError, "original revision"):
            self.select(self.records, context=context)

    def test_local_board_or_metadata_alone_cannot_fake_native_terminal(self):
        ack = self.events[-3]
        for events, message in (
            (self.events[:-1], "no matching native terminal"),
            ([*self.events[:-1], {**self.events[-1], "amount": 10}], "conflicting"),
            ([*self.events, ack], "post-terminal acknowledgement"),
            ([*self.events[:2], self.events[1], *self.events[2:]], "unordered"),
            (self.events[1:], "invalid"),
            ([{**self.events[0], "leader": "wrong"}, *self.events[1:]], "seat differs"),
        ):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                self.inspect(events)

    def test_native_ledger_is_pinned_once_and_offline_only(self):
        def git(*words):
            return subprocess.check_output(("git", "-C", str(self.folder), *words), stderr=subprocess.PIPE)

        git("init", "-q")
        (self.folder / "results.jsonl").write_text(json.dumps(self.row) + "\n", encoding="utf-8")
        run = self.folder / "runs" / TAG
        run.mkdir(parents=True)
        (run / "summary.json").write_text(json.dumps(self.summary), encoding="utf-8")
        (run / "events.jsonl.gz").write_bytes(archive(self.events))
        git("add", "--", "results.jsonl", str(run.relative_to(self.folder)))
        git("-c", "core.hooksPath=/dev/null", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "-m", "test ledger")
        commit = git("rev-parse", "HEAD").decode().strip()
        with mock.patch.object(terminal.live_status, "resolve", wraps=terminal.live_status.resolve) as resolve:
            got = terminal.load_history(self.folder, "HEAD", TAG)
        resolve.assert_called_once_with(self.folder, "HEAD")
        self.assertEqual(got.ledger, commit)
        self.assertEqual(got.acknowledged, self.history.acknowledged)
        self.assertEqual(got.binary_sha256, ORIGINAL_SHA)
        with self.assertRaisesRegex(ValueError, "original, canonical"):
            terminal.load_history(self.folder, "HEAD", TAG + "-cont1")
        with self.assertRaisesRegex(ValueError, "resolve"):
            terminal.load_history(self.folder, "unknown-ref", TAG)

    def test_pairing_runs_only_after_two_exact_native_controls(self):
        context = self.folder / "context.json"
        pins = self.folder / "pins.json"
        context.write_text(json.dumps(observed()), encoding="utf-8")
        pins.write_text("{}", encoding="utf-8")
        self.select(self.records)
        for native_second, paired, passed in ((False, True, False), (True, False, False), (True, True, True)):
            with self.subTest(native_second=native_second, paired=paired):
                out = self.folder / f"{native_second}-{paired}"
                with (
                    mock.patch.object(terminal, "load_history", return_value=self.history),
                    mock.patch.object(terminal.replay, "replay_command"),
                    mock.patch.object(terminal.replay, "comparison_contexts", return_value={"as_recorded": {}}, create=True),
                    mock.patch.object(terminal.replay, "seal_captures", return_value=({}, [])),
                    mock.patch.object(terminal.replay, "run_control", side_effect=[{"passed": True}, {"passed": native_second}]),
                    mock.patch.object(terminal.replay, "compare_pins", return_value={"qualified": paired}, create=True) as compare,
                ):
                    exit_code = terminal.main(["--tag", TAG, "--context", str(context), "--decisions", str(self.path),
                                               "--out", str(out), "--compare-pins", str(pins)])
                report = json.loads((out / "qualification.json").read_text())
                self.assertEqual(exit_code, 0 if passed else 2)
                self.assertIs(report["native_controls_passed"], native_second)
                self.assertIs(report["passed"], passed)
                self.assertEqual(compare.call_count, int(native_second))


if __name__ == "__main__":
    unittest.main()
