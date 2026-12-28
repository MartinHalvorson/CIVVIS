"""Check real TSV row shapes without a running game."""
import json
import unittest

from workshop_outcomes import inspect


def frame(turn, *rows, seat=1, index=0):
    header = json.dumps(dict(turn=turn, seat=seat, frame=index)).encode()
    reply = f"{turn}\t{index}\t{len(rows)}\n" + "".join(row + "\n" for row in rows)
    return header + b"\n", reply.encode()


def tally(total, verified, failed=0, unknown=0, turn=5):
    counts = f"issued={total} verified={verified} failed={failed} unverifiable={unknown}"
    return f"turn_verified\t{turn}\t{counts}\t\t"


MOVE = "unit\t7\tMOVE_TO\t4\t9"
MOVED = "order_verified\t7\tunit:MOVE_TO\t5\t-1"
REFUSED = "order_failed\t7\tunit:MOVE_TO blocked\t5\t-1"


class OutcomeTests(unittest.TestCase):
    def test_previous_turn_and_replans_leave_the_last_board_pending(self):
        report = inspect({
            1: [frame(5, MOVE, "combat_policy\t\tpolicy\t\t"),
                frame(5, MOVE, "produce_next\t72\tUNIT_SCOUT\t\t", index=1),
                frame(6, MOVE, MOVED, REFUSED, "order_verified\t\tcombat_policy:policy\t5\t-1",
                      tally(4, 2, 1, 1))],
            2: [frame(5, MOVE, seat=2), frame(6, MOVED, tally(1, 1), seat=2)],
        })
        self.assertEqual(report["seat_turns_checked"], 2)
        self.assertEqual(report["by_kind"], {
            "combat_policy": {"verified": 1}, "produce_next": {"unverifiable": 1},
            "unit:MOVE_TO": {"verified": 2, "failed": 1, "pending": 1},
        })
        self.assertEqual(report["failures"], [
            dict(seat=1, turn=5, kind="unit:MOVE_TO", count=1, superseded=False),
        ])

    def test_no_success_implied_by_zero_verdicts(self):
        self.assertEqual(inspect({1: [frame(5), frame(6, tally(0, 0))]})["by_kind"], {})
        report = inspect({1: [frame(5, MOVE), frame(6, tally(1, 0, 0, 1))]})
        self.assertEqual(report["by_kind"], {"unit:MOVE_TO": {"unverifiable": 1}})

    def test_require_matching_seat_turn_label_subject_and_counts(self):
        for bad in [frame(4), frame(6), frame(6, tally(1, 0, 0, 1), seat=2),
                    frame(6, MOVED, tally(1, 1, turn=6)),
                    frame(6, MOVED, tally(1, 1), tally(1, 1)),
                    frame(6, MOVED, tally(1, 1).replace("issued", "applied")),
                    frame(6, MOVED, tally(1, 0, 0, 1)),
                    frame(6, MOVED, MOVED, tally(2, 2)),
                    frame(6, REFUSED, REFUSED, tally(2, 0, 2)),
                    frame(6, REFUSED.replace("MOVE_TO", "ATTACK"), tally(1, 0, 1)),
                    frame(6, MOVED.replace("\t7\t", "\t8\t"), tally(1, 1)),
                    frame(6, MOVED.replace("\t5\t", "\t6\t"), tally(1, 1)),
                    frame(6, MOVED.replace("\t-1", "\t0"), tally(1, 1))]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                inspect({1: [frame(5, MOVE), bad]})

    def test_only_a_later_confirmed_choice_explains_a_failed_tech(self):
        first = "research\t\tTECH_ANIMAL_HUSBANDRY\t\t"
        next_tech = "research\t\tTECH_SAILING\t\t"
        old = "order_failed\t\tresearch:TECH_ANIMAL_HUSBANDRY research=TECH_SAILING\t5\t-1"
        new = "order_verified\t\tresearch:TECH_SAILING\t5\t-1"
        for before, after, expected in [
            ([frame(5, first), frame(5, next_tech, index=1)], [old, new, tally(2, 1, 1)], True),
            ([frame(5, first, next_tech)], [old, new, tally(2, 1, 1)], False),
            ([frame(5, next_tech), frame(5, first, index=1)], [old, new, tally(2, 1, 1)], False),
            ([frame(5, first), frame(5, next_tech, index=1)], [old, tally(2, 0, 1, 1)], False),
            ([frame(5, first), frame(5, next_tech, index=1)],
             [old.replace("TECH_SAILING", "nothing"), new, tally(2, 1, 1)], False),
        ]:
            with self.subTest(after=after, expected=expected):
                result = inspect({1: before + [frame(6, *after)]})
                self.assertIs(result["failures"][0]["superseded"], expected)
                self.assertEqual(result["by_kind"]["research"]["failed"], 1)

    def test_cannot_borrow_another_seats_orders_or_a_verdict_from_a_replan(self):
        with self.assertRaises(ValueError):
            inspect({1: [frame(5, MOVE)], 2: [frame(5, seat=2), frame(6, MOVED, tally(1, 1), seat=2)]})
        with self.assertRaises(ValueError):
            inspect({1: [frame(5, MOVE), frame(5, MOVED, tally(1, 1), index=1)]})

    def test_failed_move_and_revised_destination_keep_distinct_counts(self):
        redirected = "unit\t7\tMOVE_TO\t2\t3"
        message, verdict = frame(6, REFUSED, MOVED, tally(2, 1, 1))
        for units, reached in (([dict(id=7, x=2, y=3)], True), ([dict(id=7, x=4, y=9)], False), ([], None)):
            last = message + json.dumps(dict(kind="state", units=units)).encode(), verdict
            proof = inspect({1: [frame(5, MOVE), frame(5, redirected, index=1), last]})
            self.assertEqual(proof["redirects"], [dict(seat=1, turn=5, unit=7, at_final_target=reached)])
            self.assertEqual(proof["by_kind"]["unit:MOVE_TO"], {"verified": 1, "failed": 1})
            self.assertFalse(proof["failures"][0]["superseded"])
            self.assertEqual(inspect({1: [frame(5, MOVE, redirected), last]})["redirects"], [])
            self.assertEqual(inspect({1: [frame(5, MOVE), frame(5, MOVE, index=1), last]})["redirects"], [])

    def test_private_free_text_does_not_travel_in_the_report(self):
        private = "an offer with several words"
        report = inspect({1: [frame(5, f"offer\t2\t{private}\t\t"),
                              frame(6, f"order_failed\t2\toffer:{private} refused\t5\t-1", tally(1, 0, 1))]})
        self.assertNotIn(private, json.dumps(report))
        self.assertEqual(report["by_kind"]["offer"]["failed"], 1)


class MoveReceipts(unittest.TestCase):
    @staticmethod
    def refusal(**edits):
        record = dict(kind="order_refused", verb="MOVE_TO", turn=5, issued_frame=0, unit=7,
                      issued_want=[4, 9], why="builder_barbarian_capture_hold")
        return dict(record, **edits)

    @staticmethod
    def with_events(batch, *events):
        request, reply = batch
        return request + b"".join(json.dumps(e).encode() + b"\n" for e in events), reply

    def test_hold_before_replan_and_noop_before_next_turn_keep_original_verdicts(self):
        again = self.with_events(frame(5, MOVE, index=1), self.refusal())
        noop = dict(kind="move_noop", turn=5, unit=7, issued_frame=1, issued_want=[4, 9], why="zoc")
        later = self.with_events(frame(6, REFUSED, MOVED, tally(2, 1, 1)), noop)
        result = inspect({1: [frame(5, MOVE), again, later]})
        self.assertEqual(result["move_signals"]["matched"], {"builder_safety_hold": 1, "zone_of_control": 1})
        self.assertEqual(result["by_kind"]["unit:MOVE_TO"], {"verified": 1, "failed": 1})
        self.assertEqual(result["move_signals"]["failed"], {"other": 1})

    def test_no_guesses_for_stale_missing_foreign_or_ambiguous_receipts(self):
        bad = [dict(unit=9), dict(issued_want=[9, 4]), dict(turn=4), dict(issued_frame=1),
               dict(after_fallback=True), dict(issued_want=None), dict(issued_frame=False),
               dict(run="embedded-p3"), dict(issued_want=[4, 9, 0])]
        first = self.with_events(frame(5, MOVE), self.refusal())
        last = self.with_events(frame(6, MOVED, tally(1, 1)), *(self.refusal(**x) for x in bad))
        result = inspect({1: [first, last]})["move_signals"]
        self.assertEqual(result["unmatched"], len(bad) + 1)
        self.assertEqual(result["matched"], {})
        twice = self.with_events(frame(6, MOVED, MOVED, tally(2, 2)), self.refusal())
        self.assertEqual(inspect({1: [frame(5, MOVE, MOVE), twice]})["move_signals"]["unmatched"], 1)

    def test_repeat_receipts_count_once_and_private_error_text_is_never_copied(self):
        reason = "a private message"
        stop = self.refusal(why=reason)
        late = self.with_events(frame(6, REFUSED.replace("blocked", reason), tally(1, 0, 1)), stop, stop)
        result = inspect({1: [frame(5, MOVE), late]})
        self.assertNotIn(reason, json.dumps(result))
        self.assertEqual(result["move_signals"]["matched"], {"other_refusal": 1})
        both = self.with_events(frame(6, MOVED, tally(1, 1)), stop, self.refusal())
        signals = inspect({1: [frame(5, MOVE), both]})["move_signals"]
        self.assertEqual(signals["matched"], {"multiple_reasons": 1})
