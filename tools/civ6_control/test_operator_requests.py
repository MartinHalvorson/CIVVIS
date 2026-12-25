"""The operator's requests reach the control mod (`operator_requests`)."""

from __future__ import annotations

import contextlib
import io
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from civ6_control import operator_requests  # noqa: E402

RUN = Path("/unused/civvis-test")
DB = RUN / "orders.sqlite"


class _Relayed(unittest.TestCase):
    def setUp(self) -> None:
        self.clock = 1000.0
        self.patch(operator_requests.time, "monotonic", side_effect=lambda: self.clock)
        self.said = io.StringIO()
        for redirect in (contextlib.redirect_stdout, contextlib.redirect_stderr):
            self.enterContext(redirect(self.said))

    def patch(self, target, name: str, *args, **kwargs):
        return self.enterContext(mock.patch.object(target, name, *args, **kwargs))


class RetireRelayTests(_Relayed):
    def setUp(self) -> None:
        super().setUp()
        self.request = {"tag": "civvis-test", "requested_utc": "u1", "reason": "weak", "restart": True}
        self.pending = self.patch(operator_requests.operator_retire, "read_pending_request",
                                  side_effect=lambda *_args: self.request)
        self.recorded = self.patch(operator_requests.operator_retire, "record_attempt")
        self.mode = self.patch(operator_requests.restart_handoff, "restart_mode", return_value=1)
        self.order = self.patch(operator_requests, "request_retire", return_value=True)
        self.relay = operator_requests.RetireRelay(RUN, "civvis-test", DB)

    def test_a_request_is_written_once_and_again_only_when_it_is_due(self) -> None:
        self.assertIs(self.relay.pass_on(40), self.request)
        self.order.assert_called_once_with(DB, "civvis-test", 40, "weak", restart=True)
        self.recorded.assert_called_once_with(
            RUN, self.request, "wrote native retire order; awaiting control-mod acknowledgement")
        self.clock += operator_requests.RETIRE_RETRY_S - 0.1
        self.assertIs(self.relay.pass_on(41), self.request, "still standing, not due")
        self.assertEqual(self.order.call_count, 1)
        self.clock += 0.1
        self.relay.pass_on(41)
        self.assertEqual(self.order.call_count, 2)
        # A newer request does not wait for the older one's retry.
        self.request = {**self.request, "requested_utc": "u2"}
        self.relay.pass_on(41)
        self.assertEqual(self.order.call_count, 3)

    def test_nothing_asked_for_writes_nothing(self) -> None:
        self.request = None
        self.assertIsNone(self.relay.pass_on(40))
        self.order.assert_not_called()

    def test_a_game_without_a_turn_waits(self) -> None:
        for turn in (None, -1):
            self.clock += 60
            self.assertIs(self.relay.pass_on(turn), self.request)
        self.order.assert_not_called()
        self.assertIn("[retire] waiting: no in-run turn", self.said.getvalue())

    def test_a_restart_is_asked_for_only_where_one_can_happen(self) -> None:
        self.mode.return_value = operator_requests.restart_handoff.MODE_OFF
        self.relay.pass_on(40)
        self.assertFalse(self.order.call_args.kwargs["restart"])
        self.mode.return_value = 1
        attached = operator_requests.RetireRelay(RUN, "civvis-test", DB, speaker="attach",
                                                 can_restart=False)
        attached.pass_on(40)
        self.assertFalse(self.order.call_args.kwargs["restart"])
        self.assertIn("[attach] requested: wrote native retire order", self.said.getvalue())

    def test_a_full_disk_does_not_end_the_game(self) -> None:
        self.recorded.side_effect = OSError("disk full")
        self.assertIs(self.relay.pass_on(40), self.request)
        self.assertIn("could not record retirement state: disk full", self.said.getvalue())


class HoldRelayTests(_Relayed):
    def setUp(self) -> None:
        super().setUp()
        self.wanted = self.patch(operator_requests.live_pause, "requested", return_value=False)
        self.pace = self.patch(operator_requests.live_pause, "requested_pace_ms", return_value=0)
        self.write_pause = self.patch(operator_requests, "set_operator_pause", return_value=True)
        self.write_pace = self.patch(operator_requests, "set_operator_pace", return_value=True)
        self.relay = operator_requests.HoldRelay("civvis-test", DB)

    def test_a_new_run_clears_what_the_last_one_left_without_a_word(self) -> None:
        self.assertFalse(self.relay.pass_on(None))
        self.write_pause.assert_called_once_with(DB, "civvis-test", None, False)
        self.write_pace.assert_called_once_with(DB, "civvis-test", 0)
        self.clock += 60
        self.relay.pass_on(3)
        self.assertEqual((self.write_pause.call_count, self.write_pace.call_count), (1, 1))
        self.assertEqual(self.said.getvalue(), "")

    def test_a_pause_is_written_and_lifted(self) -> None:
        self.relay.pass_on(3)
        self.wanted.return_value = True
        self.assertTrue(self.relay.pass_on(3), "asked for at once")
        self.assertEqual(self.write_pause.call_count, 1, "written at most once a second")
        self.clock += operator_requests.HOLD_RETRY_S
        self.relay.pass_on(4)
        self.assertEqual(self.write_pause.call_args.args, (DB, "civvis-test", 4, True))
        self.wanted.return_value = False
        self.clock += operator_requests.HOLD_RETRY_S
        self.assertFalse(self.relay.pass_on(4))
        said = self.said.getvalue()
        self.assertLess(said.index("asked for a pause"), said.index("lifted the pause"))

    def test_a_pace_that_could_not_be_written_is_tried_again(self) -> None:
        self.pace.return_value = 2000
        self.write_pace.return_value = False
        self.relay.pass_on(3)
        self.clock += operator_requests.HOLD_RETRY_S
        self.write_pace.return_value = True
        self.relay.pass_on(3)
        self.assertEqual(self.write_pace.call_count, 2)
        self.pace.return_value = 0
        self.clock += operator_requests.HOLD_RETRY_S
        self.relay.pass_on(3)
        said = self.said.getvalue()
        self.assertEqual(said.count("watch pace 2000 ms per turn"), 1)
        self.assertIn("watch pace lifted", said)


if __name__ == "__main__":
    unittest.main()
