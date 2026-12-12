#!/usr/bin/env python3
"""The host fault marker: hold the lane until a restart, a configured game, or an hour.
And the measured hold: a host too slow to play is held, and told what to fix."""

from __future__ import annotations

import io
import json
import sys
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

from civ6_control import host_health  # noqa: E402

TOOLS = Path(__file__).resolve().parent
# What System Events said on 2026-11-04 and on 2026-10-16.
GONE = 'execution error: System Events got an error: Can’t get process "Civ6_Exe_Child". (-1728)'
SYNTAX = '49:50: syntax error: Expected end of line but found “"”. (-2741)'


class MarkerTest(unittest.TestCase):
    def setUp(self) -> None:
        self.dir = TemporaryDirectory()
        self.path = Path(self.dir.name) / "host-needs-restart"
        boot = mock.patch.object(host_health, "boot_time", return_value=1_000)
        boot.start()
        self.addCleanup(boot.stop)
        self.addCleanup(self.dir.cleanup)

    def test_a_recorded_fault_holds_the_lane_and_says_how_to_fix_it(self) -> None:
        host_health.record(SYNTAX, tag="civvis-x", now=5_000, path=self.path)
        reason = host_health.hold(now=5_060, path=self.path)
        self.assertIsNotNone(reason)
        self.assertIn("-2741", reason)
        self.assertIn("restart this Mac", reason)
        self.assertIn("civvis-x", reason)

    def test_no_marker_is_no_hold(self) -> None:
        self.assertIsNone(host_health.hold(now=5_000, path=self.path))

    def test_a_restart_clears_the_marker(self) -> None:
        host_health.record(GONE, now=5_000, path=self.path)
        with mock.patch.object(host_health, "boot_time", return_value=9_999):
            self.assertIsNone(host_health.hold(now=5_060, path=self.path))
        self.assertFalse(self.path.exists())

    def test_an_unknown_boot_keeps_the_hold(self) -> None:
        host_health.record(GONE, now=5_000, path=self.path)
        with mock.patch.object(host_health, "boot_time", return_value=None):
            self.assertIsNotNone(host_health.hold(now=5_060, path=self.path))

    def test_one_retry_an_hour_is_let_through(self) -> None:
        host_health.record(GONE, now=5_000, path=self.path)
        self.assertIsNotNone(host_health.hold(
            now=5_000 + host_health.RETRY_AFTER_S - 1, path=self.path))
        self.assertIsNone(host_health.hold(
            now=5_000 + host_health.RETRY_AFTER_S, path=self.path))
        # The marker stays: a retry that fails again rewrites it, and only a
        # configured game or a restart removes it.
        self.assertTrue(self.path.exists())

    def test_clear_reports_whether_there_was_a_fault(self) -> None:
        self.assertFalse(host_health.clear(self.path))
        host_health.record(GONE, now=5_000, path=self.path)
        self.assertTrue(host_health.clear(self.path))
        self.assertIsNone(host_health.read(self.path))

    def test_the_marker_is_json_with_its_boot(self) -> None:
        host_health.record(GONE, tag="t", now=5_000, path=self.path)
        data = json.loads(self.path.read_text())
        self.assertEqual(data["boot"], 1_000)
        self.assertEqual(data["retry_after"], 5_000 + host_health.RETRY_AFTER_S)
        self.assertEqual(data["detected_utc"], "1970-01-01T01:23:20Z")

    def test_a_corrupt_marker_does_not_hold(self) -> None:
        self.path.write_text("{not json")
        self.assertIsNone(host_health.hold(now=5_000, path=self.path))


class RemedyTest(unittest.TestCase):
    def test_launch_services_faults_need_a_restart(self) -> None:
        for error in (GONE, SYNTAX, "Application isn’t running. (-600)"):
            self.assertIn("restart this Mac", host_health.remedy(error))

    def test_a_missing_privacy_grant_is_not_told_to_restart(self) -> None:
        error = "osascript is not allowed assistive access. (-25211)"
        self.assertIn("Accessibility", host_health.remedy(error))
        self.assertNotIn("restart", host_health.remedy(error))


class BootTimeTest(unittest.TestCase):
    def test_reads_the_seconds_out_of_sysctl(self) -> None:
        out = "{ sec = 1793757239, usec = 364781 } Tue Oct 27 11:22:58 2026\n"
        with mock.patch.object(host_health.subprocess, "run",
                               return_value=mock.Mock(stdout=out)):
            self.assertEqual(host_health.boot_time(), 1793757239)

    def test_an_unreadable_host_is_unknown(self) -> None:
        with mock.patch.object(host_health.subprocess, "run", side_effect=OSError):
            self.assertIsNone(host_health.boot_time())


class CommandLineTest(unittest.TestCase):
    """The supervisor reads `--hold` by exit status; status reads `--show`."""

    def run_main(self, path: Path, *argv: str, share: float = 1.0,
                 found: dict | None = None, load: float = 8.0) -> tuple[int, str]:
        """`share` is what every busy loop reads and `load` the load average on
        18 cores; a fast, quiet host by default."""
        out = io.StringIO()
        self.measured = 0

        def measure(*args, **kwargs) -> float:
            self.measured += 1
            return share

        with mock.patch.object(host_health, "MARKER", path), \
                mock.patch.object(host_health, "boot_time", return_value=1_000), \
                mock.patch.object(host_health, "core_share", measure), \
                mock.patch.object(host_health, "power", lambda runner=None: dict(found or {})), \
                mock.patch.object(host_health, "load_share", lambda: spread(load)), \
                redirect_stdout(out):
            # `too_slow` bound its defaults at import; give it the patched ones.
            slow = host_health.too_slow
            with mock.patch.object(
                    host_health, "too_slow",
                    lambda *a, **k: slow(*a, share=measure, loaded=lambda: spread(load),
                                         powered=lambda: dict(found or {}), **k)):
                return host_health.main(list(argv)), out.getvalue()

    def test_hold_exits_zero_and_prints_only_while_holding(self) -> None:
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "m"
            self.assertEqual(self.run_main(path, "--hold"), (1, ""))
            with mock.patch.object(host_health, "boot_time", return_value=1_000):
                host_health.record(GONE, path=path)
            code, text = self.run_main(path, "--hold")
            self.assertEqual(code, 0)
            self.assertIn("-1728", text)
            self.assertEqual(self.run_main(path, "--show")[0], 0)
            self.assertEqual(self.run_main(path, "--clear"), (0, "cleared\n"))
            self.assertEqual(self.run_main(path, "--show")[0], 1)


    def test_a_slow_host_holds_with_no_marker_at_all(self) -> None:
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "m"
            code, text = self.run_main(path, "--hold", share=0.10, found=THIRTY_WATTS)
            self.assertEqual(code, 0)
            self.assertIn("an ordinary thread gets 10% of a core at best", text)
            self.assertIn("It is on a 30 W adapter, battery 7% charging.", text)
            self.assertIn("plug in the charger it shipped with", text)
            self.assertEqual(self.measured, host_health.SPEED_PROBES)
            self.assertFalse(path.exists(), "a slow host records nothing")
            shown = self.run_main(path, "--show", share=0.10, found=THIRTY_WATTS)
            self.assertEqual(shown, (0, text))

    def test_a_fast_host_is_measured_once_and_launches(self) -> None:
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "m"
            self.assertEqual(self.run_main(path, "--hold", share=0.97), (1, ""))
            self.assertEqual(self.measured, 1)
            self.assertEqual(self.run_main(path, "--show", share=0.97), (1, ""))

    def test_a_recorded_fault_is_said_first_and_nothing_is_measured(self) -> None:
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "m"
            with mock.patch.object(host_health, "boot_time", return_value=1_000):
                host_health.record(GONE, path=path)
            code, text = self.run_main(path, "--hold", share=0.10)
            self.assertEqual(code, 0)
            self.assertIn("-1728", text)
            self.assertNotIn("too slow", text)
            self.assertEqual(self.measured, 0)

    def test_speed_prints_the_measurement_and_exits_by_it(self) -> None:
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "m"
            self.assertEqual(
                self.run_main(path, "--speed", share=0.09, found=THIRTY_WATTS, load=180.0),
                (1, "an ordinary thread gets 9% of a core (a game needs 33%); load average "
                    "180 on 18 cores leaves a thread 10%; this Mac is on a 30 W adapter, "
                    "battery 7% charging\n"))
            code, text = self.run_main(path, "--speed", share=1.0)
            self.assertEqual((code, text),
                             (0, "an ordinary thread gets 100% of a core (a game needs 33%); "
                                 "load average 8 on 18 cores leaves a thread 100%\n"))
            self.assertEqual(self.run_main(path, "--speed", share=1.0, load=190.0)[0], 1,
                             "a flattered busy loop does not make a crowded host fast")

    def test_a_crowded_host_holds_even_when_the_busy_loop_is_flattered(self) -> None:
        """14:48Z on 2026-12-12: the supervisor's own check let a fourth game through."""
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "m"
            code, text = self.run_main(path, "--hold", share=0.97, found=THIRTY_WATTS,
                                       load=190.0)
            self.assertEqual(code, 0)
            self.assertIn("its load average is 190 on 18 cores, which leaves a thread 9% of "
                          "one (a busy loop here got 97%)", text)
            self.assertIn("It is on a 30 W adapter, battery 7% charging.", text)


# What `pmset` printed on 2026-12-12, on the adapter that emptied the battery.
THIRTY_WATTS = {"watts": 30, "source": "AC Power", "percent": 7, "state": "charging"}
PMSET_AC = " Wattage = 30W\n Current = 1500mA\n Voltage = 20000mV\n AdapterID = 28675\n"
PMSET_BATT = ("Now drawing from 'AC Power'\n -InternalBattery-0 (id=7209059)\t7%; charging; "
              "20:00 remaining present: true\n")
PMSET_ON_BATTERY = ("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=7209059)\t61%; "
                    "discharging; 1:12 remaining present: true\n")


LOAD_SHARE = host_health.load_share      # the real one; tests below patch the name


def spread(load: float, cores: int = 18):
    """What `load_share` returns for a steady load average on `cores` cores."""
    return LOAD_SHARE(load=lambda: (load, load, load), cores=lambda: cores)


QUIET = lambda: spread(8.0)          # noqa: E731  the load every healthy game ran at


def pmset(ac: str, batt: str):
    def run(argv, **kwargs):
        return mock.Mock(stdout=ac if argv[-1] == "ac" else batt, returncode=0)
    return run


class SpeedTest(unittest.TestCase):
    """2026-12-12: a 30 W adapter, an empty battery, a tenth of a core."""

    def shares(self, *values: float):
        left = list(values)
        self.asked = 0

        def share() -> float:
            self.asked += 1
            return left.pop(0)
        return share

    def test_the_share_is_cpu_time_over_wall_time(self) -> None:
        ticks = iter(range(1_000_000))
        clock = lambda: next(ticks) * 0.01          # noqa: E731  each look costs 10 ms
        used = iter([5.0, 5.05])
        self.assertAlmostEqual(
            host_health.core_share(0.5, clock=clock, cpu=lambda: next(used)), 0.05 / 0.51,
            places=3)

    def test_this_process_gets_some_of_a_core(self) -> None:
        share = host_health.core_share(0.05)
        self.assertGreater(share, 0.0)
        self.assertLess(share, 1.5)

    def test_one_measurement_that_reaches_the_floor_is_enough(self) -> None:
        asked_power = []
        self.assertIsNone(host_health.too_slow(0.33, share=self.shares(0.97), loaded=QUIET,
                                               powered=lambda: asked_power.append(1) or {}))
        self.assertEqual((self.asked, asked_power), (1, []))

    def test_the_best_of_three_counts_so_one_busy_instant_is_not_a_slow_host(self) -> None:
        self.assertIsNone(host_health.too_slow(0.33, share=self.shares(0.10, 0.12, 0.40),
                                               powered=dict, loaded=QUIET))
        self.assertEqual(self.asked, 3)

    def test_three_slow_measurements_hold_and_say_what_to_fix(self) -> None:
        said = host_health.too_slow(0.33, share=self.shares(0.10, 0.12, 0.09),
                                    powered=lambda: dict(THIRTY_WATTS), loaded=QUIET)
        self.assertEqual(
            said,
            "this host is too slow to play: an ordinary thread gets 12% of a core at best, "
            "and under 33% the rivals' turns outlast the 30 s stall limit. It is on a 30 W "
            "adapter, battery 7% charging. Fix: a 30 W adapter cannot carry this Mac under "
            "load: plug in the charger it shipped with. Games resume by themselves once it "
            "is fixed.")

    def test_a_floor_of_zero_measures_nothing(self) -> None:
        self.assertIsNone(host_health.too_slow(0, share=self.shares(), powered=dict,
                                               loaded=lambda: spread(500.0)))
        self.assertEqual(self.asked, 0)

    def test_the_remedy_follows_the_power(self) -> None:
        on_battery = {"source": "Battery Power", "percent": 61, "state": "discharging"}
        self.assertEqual(host_health.describe_power(on_battery),
                         "on battery, battery 61% discharging")
        self.assertIn("plug this Mac in", host_health.speed_remedy(on_battery))
        full = {"watts": 140, "source": "AC Power", "percent": 100, "state": "charged"}
        self.assertEqual(host_health.describe_power(full), "on a 140 W adapter, battery 100% charged")
        self.assertIn("lower the load", host_health.speed_remedy(full))
        self.assertIn("lower the load", host_health.speed_remedy({}))
        self.assertEqual(host_health.describe_power({}), "")
        said = host_health.too_slow(0.33, share=self.shares(0.2, 0.2, 0.2), powered=dict,
                                    loaded=QUIET)
        self.assertNotIn("It is", said)
        self.assertIn("Fix: lower the load on this host", said)

    # -- the load average: the whole host's, whoever asks -----------------------

    def test_the_load_average_leaves_a_thread_its_share_of_the_cores(self) -> None:
        self.assertEqual(spread(8.0), (1.0, 8.0, 18))
        self.assertEqual(spread(18.0), (1.0, 18.0, 18))
        left, load, cores = spread(180.0)
        self.assertAlmostEqual(left, 0.10)
        self.assertEqual((load, cores), (180.0, 18))

    def test_the_lower_of_one_and_five_minutes_is_what_counts(self) -> None:
        burst = host_health.load_share(load=lambda: (90.0, 12.0, 9.0), cores=lambda: 18)
        self.assertEqual(burst, (1.0, 12.0, 18), "a burst at the boundary is not a slow host")
        recovered = host_health.load_share(load=lambda: (10.0, 150.0, 190.0), cores=lambda: 18)
        self.assertEqual(recovered, (1.0, 10.0, 18), "nor is a host that has just recovered")

    def test_a_host_that_cannot_say_its_load_is_judged_by_the_busy_loop_alone(self) -> None:
        def unreadable():
            raise OSError("no load average")
        self.assertIsNone(host_health.load_share(load=unreadable))
        self.assertIsNone(host_health.load_share(load=lambda: (1.0, 1.0, 1.0), cores=lambda: None))
        self.assertIsNone(host_health.too_slow(0.33, share=self.shares(0.97), powered=dict,
                                               loaded=lambda: None))
        self.assertIsNotNone(host_health.too_slow(0.33, share=self.shares(0.1, 0.1, 0.1),
                                                  powered=dict, loaded=lambda: None))

    def test_a_crowded_host_holds_whatever_the_busy_loop_got(self) -> None:
        said = host_health.too_slow(0.33, share=self.shares(0.97), powered=dict,
                                    loaded=lambda: spread(190.0))
        self.assertEqual(
            said,
            "this host is too slow to play: its load average is 190 on 18 cores, which leaves "
            "a thread 9% of one (a busy loop here got 97%), and under 33% the rivals' turns "
            "outlast the 30 s stall limit. Fix: lower the load on this host (`uptime`, then "
            "what is running): the game cannot get a core. Games resume by themselves once "
            "it is fixed.")
        self.assertEqual(self.asked, 1)

    def test_the_loads_every_healthy_game_ran_at_do_not_hold(self) -> None:
        """5 to 21 across the twelve runs with no stall; 151 to 245 through the outage."""
        for load in (5.0, 21.0, 38.0):
            self.assertIsNone(host_health.too_slow(0.33, share=self.shares(0.97), powered=dict,
                                                   loaded=lambda load=load: spread(load)), load)
        for load in (151.0, 245.0):
            self.assertIsNotNone(host_health.too_slow(0.33, share=self.shares(0.97),
                                                      powered=dict,
                                                      loaded=lambda load=load: spread(load)))

    def test_this_host_can_say_its_load(self) -> None:
        left, load, cores = host_health.load_share()
        self.assertGreater(cores, 0)
        self.assertGreaterEqual(load, 0.0)
        self.assertTrue(0.0 < left <= 1.0)

    def test_power_is_read_from_pmset(self) -> None:
        self.assertEqual(host_health.power(runner=pmset(PMSET_AC, PMSET_BATT)), THIRTY_WATTS)
        self.assertEqual(host_health.power(runner=pmset("No adapter attached.\n", PMSET_ON_BATTERY)),
                         {"source": "Battery Power", "percent": 61, "state": "discharging"})

    def test_a_host_with_no_pmset_says_nothing(self) -> None:
        def missing(argv, **kwargs):
            raise FileNotFoundError("pmset")
        self.assertEqual(host_health.power(runner=missing), {})
        self.assertEqual(host_health.power(runner=pmset("", "")), {})

    def test_the_floor_leaves_the_slowest_ordinary_turn_inside_the_stall_limit(self) -> None:
        """p99 of the rivals' turns was 8 s; the mod calls a turn stalled at 30 s."""
        self.assertLessEqual(8.0 / host_health.SPEED_FLOOR, 30.0)
        self.assertGreater(host_health.SPEED_FLOOR, 0.12, "2026-12-12 measured 9-12% and could not play")


class SupervisorHoldTest(unittest.TestCase):
    """A known host fault still holds new launches before preparing the build."""

    def test_the_hold_comes_before_preparing_a_new_launch(self) -> None:
        script = (TOOLS / "ops" / "civvis-game-supervisor.sh").read_text()
        hold = script.index('host_health.py" --hold')
        self.assertLess(script.index("verification_intent_running; then"), hold)
        self.assertLess(hold, script.index('  PIN=$(cat "$PINFILE"'))
        self.assertLess(hold, script.index("  LAUNCH_UNOWNED_PID="))
        block = script[hold:script.index("# <<< host fault hold")]
        self.assertIn("HOST NEEDS AN OPERATOR", block)
        self.assertIn("continue", block)

    def test_status_names_the_fault(self) -> None:
        script = (TOOLS / "ops" / "civvis-games.sh").read_text()
        self.assertIn('host_health.py" --show', script)

    def test_the_same_hold_asks_whether_the_host_is_fast_enough(self) -> None:
        source = (TOOLS / "civ6_control" / "host_health.py").read_text()
        self.assertIn("reason = hold() or too_slow()", source)
        self.assertIn("reason = describe(data) if data is not None else too_slow()", source)


if __name__ == "__main__":
    unittest.main()
