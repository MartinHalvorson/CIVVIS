#!/usr/bin/env python3
"""Regression tests for the durable 5,000-completed-game rotation state."""
from __future__ import annotations

import argparse
import contextlib
import datetime as dt
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import continuous_batch_scheduler as scheduler
import self_play_hold

# Fixtures record segments started minutes to hours ago under made-up pids:
# a CI runner may have booted since, and on any host a made-up pid may name a
# real process that started at any time. Read against the real host either
# would decide recorded_process_is_alive. Every test therefore runs with the
# boot time and every process's start time unknown, which leaves the kernel's
# answer (process_is_alive) to decide, as before; RecordedProcessAcrossReboots
# and RecordedProcessAfterAWrap set them where they are the point, and read
# this host's through REAL_HOST_BOOT_TIME and REAL_PROCESS_START_TIME.
REAL_HOST_BOOT_TIME = scheduler.host_boot_time
REAL_PROCESS_START_TIME = scheduler.process_start_time
_UNKNOWN_HOST = (mock.patch.object(scheduler, "host_boot_time", return_value=None),
                 mock.patch.object(scheduler, "process_start_time", return_value=None))


def setUpModule():
    for patcher in _UNKNOWN_HOST:
        patcher.start()


def tearDownModule():
    for patcher in _UNKNOWN_HOST:
        patcher.stop()


def complete_rows(path: Path, *, seed_first: int, target_games: int, complete_games: int) -> None:
    """Write a tiny all-seats ledger; six physical rows represent one game."""
    lines = [
        {
            "kind": "header",
            "all_seats": True,
            "design": "independent",
            "players": 6,
            "batch": {
                "seed_first": seed_first,
                "seed_last": seed_first + target_games - 1,
                "target_games": target_games,
                "target_seats": target_games * 6,
            },
        }
    ]
    for game in range(complete_games):
        seed = seed_first + game
        for seat in range(6):
            lines.append({
                "kind": "game",
                "seed": seed,
                "arm": 0,
                "game": game,
                "seat": seat,
                "win": seat == 0,
                "winner": 0,
            })
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(row) + "\n" for row in lines), encoding="utf-8")


class Reservations(unittest.TestCase):
    def test_worker_cap_is_eighty_five_percent_floor(self):
        self.assertEqual(scheduler.workers_for_cores(18), 15)
        self.assertEqual(scheduler.workers_for_cores(1), 1)
        self.assertEqual(scheduler.workers_for_cores(10), 8)

    def test_interrupted_segment_never_reuses_its_unplayed_tail(self):
        state = scheduler.new_state(171_011_669, 5_000)
        first = scheduler.reserve_segment(state, scheduler.empty_status())
        self.assertEqual((first["seed_first"], first["seed_last"]), (171_011_669, 171_016_668))
        # Imagine the process stopped after 746 games. The next target is the
        # remaining *completed-game* difference, but must start after all 5k
        # seeds already reserved for the interrupted process.
        partial = {"complete_games": 746}
        second = scheduler.reserve_segment(state, partial)
        self.assertEqual(second["seed_first"], 171_016_669)
        self.assertEqual(second["target_games"], 4_254)
        self.assertEqual(state["next_seed"], second["seed_last"] + 1)

    def test_state_rejects_a_next_seed_inside_a_reserved_window(self):
        state = scheduler.new_state(10, 5)
        scheduler.reserve_segment(state, scheduler.empty_status())
        state["next_seed"] = 11
        with self.assertRaisesRegex(scheduler.SchedulerError, "reuses a reserved seed"):
            scheduler.validate_state(state)


class MachineSharing(unittest.TestCase):
    """--cpu-share, --machine-cpu-ceiling and the progress line."""

    def test_worker_share_is_a_percent_floor_that_never_exceeds_the_cap(self):
        self.assertEqual(scheduler.workers_for_cores(18, 50), 9)
        self.assertEqual(scheduler.workers_for_cores(18, 85), 15)
        self.assertEqual(scheduler.workers_for_cores(1, 10), 1)
        with self.assertRaisesRegex(scheduler.SchedulerError, "85% cap"):
            scheduler.workers_for_cores(18, 90)

    def test_jobs_and_cpu_share_are_alternatives(self):
        import contextlib
        import io
        errors = io.StringIO()
        with tempfile.TemporaryDirectory() as temporary, contextlib.redirect_stderr(errors):
            root = Path(temporary)
            (root / ".git").mkdir()
            code = scheduler.main(["run", "--state-dir", str(root), "--repo", str(root),
                                   "--jobs", "4", "--cpu-share", "50"])
        self.assertEqual(code, 2)
        self.assertIn("alternatives", errors.getvalue())

    def test_host_busy_fraction_survives_a_wrapped_mach_counter(self):
        before = (2**32 - 100, 50)
        after = (200, 350)  # busy advanced 300 across the wrap, idle 300
        self.assertAlmostEqual(scheduler.busy_fraction(before, after), 0.5)
        self.assertIsNone(scheduler.busy_fraction((5, 5), (5, 5)))

    def test_cpu_time_reads_the_macos_and_linux_ps_forms(self):
        self.assertAlmostEqual(scheduler.parse_cpu_time("146:12.28"), 8772.28)
        self.assertAlmostEqual(scheduler.parse_cpu_time("0:00.04"), 0.04)
        self.assertEqual(scheduler.parse_cpu_time("01:02:03"), 3723)
        self.assertEqual(scheduler.parse_cpu_time("2-00:00:01"), 172_801)

    def test_overshoot_is_cut_at_once_and_headroom_retaken_by_halves(self):
        # 18 cores, ceiling 90% = 16.2 cores. The games burn 9 running; the
        # rest of the host burns 9, so only 7.2 remain for the games.
        duty, demand = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=1.0, group_cores=9.0, applied_duty=1.0,
            demand_cores=None, previous_duty=1.0)
        self.assertEqual(demand, 9.0)
        self.assertAlmostEqual(duty, 0.8)
        # The rest of the host drops to 5 cores: the full 9 fit again, but the
        # duty climbs half the way per window rather than jumping back.
        duty, demand = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=(5 + 7.2) / 18, group_cores=7.2, applied_duty=0.8,
            demand_cores=demand, previous_duty=duty)
        self.assertAlmostEqual(duty, 0.9)
        self.assertAlmostEqual(demand, 9.0)

    def test_a_host_saturated_by_others_pauses_the_games_and_keeps_their_demand(self):
        duty, demand = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=1.0, group_cores=0.0, applied_duty=0.0,
            demand_cores=9.0, previous_duty=0.3)
        self.assertEqual(duty, 0.0)
        self.assertEqual(demand, 9.0)
        # Headroom returns: a paused group resumes even though it measured nothing.
        duty, _ = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=0.5, group_cores=0.0, applied_duty=0.0,
            demand_cores=demand, previous_duty=duty)
        self.assertAlmostEqual(duty, 0.4)  # half of the (16.2 - 9) / 9 target

    def test_a_starved_measurement_never_shrinks_demand_below_the_workers(self):
        # Nine workers at the lowest priority on a host others saturate: when
        # resumed they were scheduled for 0.35 cores in a 0.2-duty window.
        # Sizing the next duty from that 1.75-core "demand" would let them take
        # all nine cores as soon as the other work paused.
        duty, demand = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=0.8, group_cores=0.35, applied_duty=0.2,
            demand_cores=None, previous_duty=0.2, demand_floor=9.0)
        self.assertEqual(demand, 9.0)
        # 16.2 - (14.4 - 0.35) = 2.15 allowed cores for nine workers.
        self.assertAlmostEqual(duty, 0.2 + 0.5 * (2.15 / 9.0 - 0.2))
        # A group that measures above its worker count keeps its measurement.
        _, demand = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=0.5, group_cores=9.4, applied_duty=1.0,
            demand_cores=demand, previous_duty=1.0, demand_floor=9.0)
        self.assertAlmostEqual(demand, 9.4)

    def test_a_mistimed_window_cannot_latch_the_games_near_zero(self):
        # 2026-10-09..15 on mbp-m5-max-128: seven workers, demand latched at
        # 144.6 cores, so the duty sat near 0.02 -- under 0.1, where demand is
        # never re-measured -- for six days while most of the host stood idle.
        duty, demand = scheduler.governed_duty(
            ceiling=1.0, cores=18, busy=0.75, group_cores=0.06, applied_duty=0.016,
            demand_cores=144.57, previous_duty=0.016, demand_floor=7.0)
        self.assertEqual(demand, 8.0, "seven one-thread workers plus the process's own")
        # 18 - (13.5 - 0.06) = 4.56 allowed cores; half the way from 0.016.
        self.assertAlmostEqual(duty, 0.016 + 0.5 * (4.56 / 8.0 - 0.016))
        # A fresh mis-timed reading (group ran far past its counted slices) is
        # capped the same way rather than re-latching.
        _, demand = scheduler.governed_duty(
            ceiling=1.0, cores=18, busy=0.5, group_cores=7.0, applied_duty=0.1,
            demand_cores=demand, previous_duty=0.5, demand_floor=7.0)
        self.assertEqual(demand, 8.0)

    def test_qos_clamped_process_with_idle_cores_recovers_to_full_duty(self):
        # mbp-m5-pro-64: 18 cores, --jobs 14, --machine-cpu-ceiling 65 (11.7
        # cores). macOS QoS feeds the single gene_screen process ~5.2 cores
        # while running and 4.9 cores of other work leave 10+ cores idle.
        duty = 0.49
        demand: float | None = 14.0
        for _ in range(6):
            group_cores = 5.2 * duty
            busy = (4.9 + group_cores) / 18.0
            duty, demand = scheduler.governed_duty(
                ceiling=0.65, cores=18, busy=busy, group_cores=group_cores,
                applied_duty=duty, demand_cores=demand, previous_duty=duty,
                demand_floor=14.0)
            self.assertAlmostEqual(demand, 5.7)
        self.assertEqual(duty, 1.0)
        # Steady full duty keeps 1.0 instead of oscillating back to 14.0 demand.
        duty, demand = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=(4.9 + 5.2) / 18.0, group_cores=5.2,
            applied_duty=1.0, demand_cores=demand, previous_duty=duty,
            demand_floor=14.0)
        self.assertEqual(duty, 1.0)
        self.assertAlmostEqual(demand, 5.7)

    def test_qos_clamped_process_still_cuts_at_once_on_beside_or_load_spike(self):
        # --beside Civ6_Exe_Child=15 lowers the ceiling to 2.7 cores while rest
        # burns 4.9 cores: duty cuts immediately from 1.0 to 0.0.
        duty, demand = scheduler.governed_duty(
            ceiling=0.15, cores=18, busy=(4.9 + 5.2) / 18.0, group_cores=5.2,
            applied_duty=1.0, demand_cores=5.7, previous_duty=1.0,
            demand_floor=14.0)
        self.assertEqual(duty, 0.0)
        self.assertAlmostEqual(demand, 5.7)
        # Foreign load rises to 9.0 cores under a 65% ceiling (2.7 allowed
        # cores): duty cuts immediately without smoothing lag.
        duty, demand = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=(9.0 + 5.2) / 18.0, group_cores=5.2,
            applied_duty=1.0, demand_cores=5.7, previous_duty=1.0,
            demand_floor=14.0)
        self.assertAlmostEqual(demand, 5.7)
        self.assertAlmostEqual(duty, 2.7 / 5.7)

    def test_qos_demand_floor_holds_under_saturation_and_at_exact_boundaries(self):
        # 2026-09-30 failure: 9 workers starved to 0.46 cores on a 97%-busy
        # host must retain the full 9.0-core floor rather than collapsing.
        duty, demand = scheduler.governed_duty(
            ceiling=0.8, cores=18, busy=17.46 / 18.0, group_cores=0.46,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=9.0)
        self.assertEqual(demand, 9.0)
        self.assertEqual(duty, 0.0)
        # Unclamped 14-worker pool limited only by 8.0 foreign cores (0 idle).
        _, demand = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=1.0, group_cores=10.0,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=14.0)
        self.assertEqual(demand, 14.0)
        # Bursty foreign load (12.6 cores) leaving 2.7 idle cores alongside 9
        # workers burning 2.7 cores fits an unclamped pool (9 * 5.4 / 18 == 2.7).
        _, demand = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=15.3 / 18.0, group_cores=2.7,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=9.0)
        self.assertEqual(demand, 9.0)
        # Brief slice below GOVERNOR_QOS_MIN_DUTY keeps demand_floor; right at
        # GOVERNOR_QOS_MIN_DUTY lowers to the QoS-fed demand.
        _, below_min_duty = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=(2.0 + 5.2 * 0.24) / 18.0,
            group_cores=5.2 * 0.24, applied_duty=0.24, demand_cores=None,
            previous_duty=0.24, demand_floor=14.0)
        self.assertEqual(below_min_duty, 14.0)
        _, at_min_duty = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=(2.0 + 5.2 * 0.25) / 18.0,
            group_cores=5.2 * 0.25, applied_duty=0.25, demand_cores=None,
            previous_duty=0.25, demand_floor=14.0)
        self.assertAlmostEqual(at_min_duty, 5.7)
        # Exact WORKER_QUEUE_CORES (1.5) shortfall threshold on an otherwise
        # idle host: 14.0 - 12.5 == 1.5 lowers to 13.0; 12.6 stays 14.0.
        _, at_queue = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=12.5 / 18.0, group_cores=12.5,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=14.0)
        self.assertAlmostEqual(at_queue, 13.0)
        _, under_queue = scheduler.governed_duty(
            ceiling=0.9, cores=18, busy=12.6 / 18.0, group_cores=12.6,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=14.0)
        self.assertEqual(under_queue, 14.0)
        # More workers configured than host cores cannot run above cores: 7.0
        # of 8 cores used is within 1.0 of playable capacity, not QoS-clamped.
        _, over_cores = scheduler.governed_duty(
            ceiling=0.9, cores=8, busy=7.0 / 8.0, group_cores=7.0,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=12.0)
        self.assertEqual(over_cores, 12.0)
        # Tiny burn on an idle host never drops demand below 1.0 core.
        _, tiny_burn = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=0.3 / 18.0, group_cores=0.3,
            applied_duty=1.0, demand_cores=None, previous_duty=1.0,
            demand_floor=14.0)
        self.assertEqual(tiny_burn, 1.0)
        # Paused window without prior demand defaults to demand_floor.
        _, paused_unknown = scheduler.governed_duty(
            ceiling=0.65, cores=18, busy=0.2, group_cores=0.0,
            applied_duty=0.0, demand_cores=None, previous_duty=0.0,
            demand_floor=14.0)
        self.assertEqual(paused_unknown, 14.0)

    def test_governor_keeps_qos_clamped_single_process_at_full_duty(self):
        import signal as signals
        import threading
        import time

        class Host:
            step = 0

            def ticks(self):
                Host.step += 1
                return (41 * Host.step, 59 * Host.step)  # 41% busy, 10.6 idle cores

        state = {"cpu": 0.0, "running_since": time.monotonic()}

        def send(_group, which):
            now = time.monotonic()
            if which == signals.SIGCONT and state["running_since"] is None:
                state["running_since"] = now
            elif which == signals.SIGSTOP and state["running_since"] is not None:
                state["cpu"] += 5.2 * (now - state["running_since"])
                state["running_since"] = None

        def group_cpu(_group):
            now = time.monotonic()
            if state["running_since"] is not None:
                state["cpu"] += 5.2 * (now - state["running_since"])
                state["running_since"] = now
            return state["cpu"]

        governor = scheduler.CpuGovernor(
            65, cores=18, workers=14, host=Host(), group_cpu=group_cpu, send=send)
        governor.duty = 0.49
        governor.demand = 14.0
        stop = threading.Event()
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.04), \
                mock.patch.object(scheduler, "GOVERNOR_PERIOD_SECONDS", 0.01):
            serving = threading.Thread(target=governor._serve, args=(42, stop), daemon=True)
            serving.start()
            deadline = time.monotonic() + 3.0
            while governor.snapshot().get("next_duty") != 1.0 and time.monotonic() < deadline:
                time.sleep(0.01)
            snapshot = governor.snapshot()
            stop.set()
            serving.join(timeout=3.0)
        self.assertEqual(snapshot.get("mode"), "slices")
        self.assertEqual(snapshot.get("next_duty"), 1.0)
        self.assertLess(snapshot.get("games_demand_cores", 14.0), 10.0)

    def test_governor_counts_the_run_it_really_gave(self):
        # A governor thread that wakes late lets the games run past run_for;
        # applied_duty must report the run they got, not the run requested.
        import threading
        import time

        class Host:
            busy = 0

            def ticks(self):
                Host.busy += 1
                return (Host.busy, 99 * Host.busy)  # a 1%-busy host

        governor = scheduler.CpuGovernor(
            100, cores=18, workers=7, host=Host(), group_cpu=lambda _group: 0.0,
            send=lambda _group, _which: None)
        governor.duty = 0.1
        real_wait = threading.Event.wait

        def slow_wait(event, timeout=None):
            # Every wait overruns by 20 ms, like a starved thread's wake-up.
            return real_wait(event, None if timeout is None else timeout + 0.02)

        stop = threading.Event()
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.2), \
                mock.patch.object(scheduler, "GOVERNOR_PERIOD_SECONDS", 0.05), \
                mock.patch.object(threading.Event, "wait", slow_wait):
            serving = threading.Thread(target=governor._serve, args=(5, stop), daemon=True)
            serving.start()
            deadline = time.monotonic() + 3.0
            while not governor.snapshot() and time.monotonic() < deadline:
                time.sleep(0.01)
            snapshot = governor.snapshot()
            stop.set()
            serving.join(timeout=3.0)
        self.assertTrue(snapshot)
        # Requested 0.1 of each slice (5 ms of 50) but each run lasted ~25 ms:
        # ~0.28 really applied, where counting run_for reported ~0.06.
        self.assertGreater(snapshot["applied_duty"], 0.2)

    def test_governor_pauses_an_overloaded_host_and_always_resumes_on_release(self):
        import signal as signals
        import threading
        import time

        class Host:
            busy = 0

            def ticks(self):
                # Every sample reports a fully busy host.
                Host.busy += 1000
                return (Host.busy, 0)

        sent: list[int] = []
        paused = threading.Event()

        def send(group, which):
            self.assertEqual(group, 4242)
            sent.append(which)
            if which == signals.SIGSTOP:
                paused.set()

        cpu = iter(float(value) for value in range(0, 10_000, 9))
        governor = scheduler.CpuGovernor(
            90, cores=18, host=Host(), group_cpu=lambda _group: next(cpu), send=send)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.05), \
                mock.patch.object(scheduler, "GOVERNOR_PERIOD_SECONDS", 0.01):
            governor.govern(4242)
            self.assertTrue(paused.wait(2.0), "an over-ceiling host must pause the games")
            deadline = time.monotonic() + 2.0
            while not governor.snapshot() and time.monotonic() < deadline:
                time.sleep(0.01)
            governor.release()
        self.assertEqual(sent[0], signals.SIGCONT, "govern must first clear an inherited pause")
        self.assertEqual(sent[-1], signals.SIGCONT, "release must leave the games running")
        self.assertLess(governor.snapshot()["next_duty"], 1.0)

    def test_pmset_power_readings(self):
        on_battery = ("Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1)\t82%; "
                      "discharging; 1:02 remaining present: true\n")
        charging = ("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t4%; "
                    "charging; 2:14 remaining present: true\n")
        losing = ("Now drawing from 'AC Power'\n -InternalBattery-0 (id=1)\t40%; "
                  "discharging; (no estimate) present: true\n")
        desktop = "Now drawing from 'AC Power'\n"
        self.assertTrue(scheduler.battery_is_draining(on_battery))
        self.assertFalse(scheduler.battery_is_draining(charging))
        self.assertTrue(scheduler.battery_is_draining(losing), "an adapter that cannot keep up")
        self.assertFalse(scheduler.battery_is_draining(desktop))
        self.assertIsNone(scheduler.battery_is_draining("garbage"))

    def test_governor_pauses_the_games_on_battery_whatever_the_cpu(self):
        import signal as signals
        import threading
        import time

        class IdleHost:
            busy = 0
            idle = 0

            def ticks(self):
                # A nearly idle host: the ceiling alone would run the games.
                IdleHost.busy += 1
                IdleHost.idle += 99
                return (IdleHost.busy, IdleHost.idle)

        sent: list[int] = []
        snapshot_ready = threading.Event()
        governor = scheduler.CpuGovernor(
            90, cores=18, workers=9, host=IdleHost(), group_cpu=lambda _group: 0.0,
            send=lambda _group, which: sent.append(which), pause_on_battery=True,
            battery=lambda: True)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.05), \
                mock.patch.object(scheduler, "GOVERNOR_PERIOD_SECONDS", 0.01), \
                mock.patch("builtins.print"):
            governor.govern(11)
            deadline = time.monotonic() + 2.0
            while not governor.snapshot() and time.monotonic() < deadline:
                time.sleep(0.01)
            snapshot = governor.snapshot()
            governor.release()
        self.assertTrue(snapshot["on_battery"])
        self.assertEqual(snapshot["next_duty"], 0.0)
        self.assertEqual(snapshot["applied_duty"], 0.0)
        # After the opening SIGCONT that clears an inherited pause, nothing but
        # stops until release resumes the group (the thread and release() both
        # send that final SIGCONT).
        self.assertEqual(sent[0], signals.SIGCONT)
        middle = sent[1:]
        while middle and middle[-1] == signals.SIGCONT:
            middle.pop()
        self.assertTrue(middle)
        self.assertEqual(set(middle), {signals.SIGSTOP})
        self.assertEqual(sent[-1], signals.SIGCONT)

    def test_governor_without_a_measurement_never_pauses(self):
        import signal as signals

        class NoHost:
            def ticks(self):
                return None

        sent: list[int] = []
        governor = scheduler.CpuGovernor(
            90, cores=18, host=NoHost(), group_cpu=lambda _group: 1.0,
            send=lambda _group, which: sent.append(which))
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(7)
            import time
            time.sleep(0.1)
            governor.release()
        self.assertNotIn(signals.SIGSTOP, sent)

    # --- whole workers ---------------------------------------------------

    @staticmethod
    def worker(pid, cpu, *, priority=20, group=77, name="gene_screen", stopped=False):
        return scheduler.ProcessRow(pid=pid, group=group, priority=priority, stopped=stopped,
                                    cpu_seconds=cpu, name=name)

    @staticmethod
    def seen(governor, workers):
        """The workers as the next reading of the process table has them: one
        the governor holds is stopped, and every other runs."""
        import dataclasses

        return [dataclasses.replace(row, stopped=row.pid in governor.held) for row in workers]

    def test_whole_worker_count_follows_the_room_under_the_ceiling(self):
        count = scheduler.governed_workers
        # 80% of 18 cores is 14.4. The rest of the host burns 9 - 5 = 4 cores,
        # so 10.4 are allowed: one more worker a window, not all at once.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.5, group_cores=5.0,
                               running=5, total=14), 6)
        # Half a core over the allowance is tolerated ...
        self.assertEqual(count(ceiling=0.8, cores=18, busy=14.8 / 18, group_cores=5.0,
                               running=5, total=14), 5)
        # ... and so is less than a whole free core.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=13.6 / 18, group_cores=5.0,
                               running=5, total=14), 5)
        # A compile takes eight cores: the whole overshoot goes in one window.
        # Rest 4 + 8 = 12, allowed 2.4, so two workers stay.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=17.0 / 18, group_cores=5.0,
                               running=5, total=14), 2)
        # The rest of the host alone is over the ceiling: nothing runs.
        self.assertEqual(count(ceiling=0.6, cores=18, busy=1.0, group_cores=2.0,
                               running=3, total=9), 0)
        # Never more than there are.
        self.assertEqual(count(ceiling=1.0, cores=18, busy=0.1, group_cores=1.8,
                               running=3, total=3), 3)

    def test_background_band_work_is_not_rest_of_the_host(self):
        count = scheduler.governed_workers
        # 60% of 18 cores is 10.8. A host 62% busy (11.16 cores) with no games
        # running leaves no room ...
        self.assertEqual(count(ceiling=0.6, cores=18, busy=11.16 / 18, group_cores=0.0,
                               running=0, total=13), 0)
        # ... until 1.5 of those cores are media analysis in the background
        # band, which yields to every worker: rest 9.66, room 1.14, one worker.
        self.assertEqual(count(ceiling=0.6, cores=18, busy=11.16 / 18, group_cores=0.0,
                               running=0, total=13, background_cores=1.5), 1)

    def test_background_cores_count_only_what_the_band_burned_between_probes(self):
        between = scheduler.background_cores_between
        # 30 s of CPU over a 20 s window is 1.5 cores.
        self.assertAlmostEqual(between({760: 100.0}, {760: 130.0}, 20.0), 1.5)
        # A process that only now entered the band brings none of its past.
        self.assertAlmostEqual(between({760: 100.0}, {760: 130.0, 85: 5000.0}, 20.0), 1.5)
        # One that left the band (or exited) counts nothing.
        self.assertAlmostEqual(between({760: 100.0, 85: 10.0}, {85: 12.0}, 20.0), 0.1)
        # No reading on either side: nothing is subtracted.
        self.assertEqual(between(None, {760: 130.0}, 20.0), 0.0)
        self.assertEqual(between({760: 100.0}, {760: 130.0}, 0.0), 0.0)

    def test_group_cores_between_ignores_exited_worker_lifetime_drop(self):
        between = scheduler.group_cores_between
        # Worker 11 had 900 s of lifetime CPU and exited; workers 12-14 each
        # burned 2 s during the 2 s window, and replacement worker 15 burned 1 s.
        before = {11: 900.0, 12: 500.0, 13: 400.0, 14: 300.0}
        after = {12: 502.0, 13: 402.0, 14: 302.0, 15: 1.0}
        self.assertAlmostEqual(between(before, after, 2.0), 3.5)
        # No reading or non-positive window returns 0.
        self.assertEqual(between(None, after, 2.0), 0.0)
        self.assertEqual(between(before, None, 2.0), 0.0)
        self.assertEqual(between(before, after, 0.0), 0.0)

    def test_governor_keeps_workers_running_when_a_finished_worker_exits(self):
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                # 4 of 10 cores busy (40%): all 4 game workers, 0 foreign load.
                Host.busy += 4
                Host.idle += 6
                return (Host.busy, Host.idle)

        exited = threading.Event()
        seen_after_exit = threading.Event()
        state = {"t": 0.0}

        def table():
            # Each probe advances synthetic worker CPU by ~window seconds so
            # group_cores stays near the live worker count.
            now = time.monotonic()
            dt = 0.0 if state["t"] == 0.0 else now - state["t"]
            state["t"] = now
            state["cpu"] = state.get("cpu", 0.0) + dt
            c = state["cpu"]
            if not exited.is_set():
                return [
                    self.worker(11, 900.0 + c),
                    self.worker(12, 500.0 + c),
                    self.worker(13, 400.0 + c),
                    self.worker(14, 300.0 + c),
                ]
            seen_after_exit.set()
            state["c15"] = state.get("c15", 0.0) + dt
            return [
                self.worker(12, 500.0 + c),
                self.worker(13, 400.0 + c),
                self.worker(14, 300.0 + c),
                self.worker(15, state["c15"]),
            ]

        governor = scheduler.CpuGovernor(
            90, cores=10, host=Host(), processes=table,
            send=lambda _group, _which: None, send_one=lambda _pid, _which: None)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            deadline = time.monotonic() + 3.0
            while governor.snapshot().get("workers_running") != 4 and time.monotonic() < deadline:
                time.sleep(0.01)
            self.assertEqual(governor.snapshot().get("workers_running"), 4)
            exited.set()
            self.assertTrue(seen_after_exit.wait(2.0))
            # Let at least two windows close across and after the worker exit.
            time.sleep(0.08)
            snapshot = governor.snapshot()
            governor.release()
        self.assertGreater(snapshot["games_cores"], 2.0,
                           f"exited worker's lifetime CPU must not collapse games_cores: {snapshot}")
        self.assertGreaterEqual(snapshot["workers_next"], 3,
                                f"worker exit must not slash workers_next to 1: {snapshot}")

    def test_process_table_names_a_row_by_the_last_part_of_its_path(self):
        rows = scheduler.parse_process_table(
            "  14687 14683  20 RN     64:33.53 /Users/a/sources/abc/target/release/gene_screen\n"
            "  84281 84281  31 S     101:02.10 /Users/a/Sid Meier's Civilization VI/Civ6.app/"
            "Contents/MacOS/Civ6_Exe_Child\n"
            "  14690 14683  20 TN      0:01.00 /usr/bin/caffeinate\n"
            "garbage\n")
        self.assertEqual([row.name for row in rows],
                         ["gene_screen", "Civ6_Exe_Child", "caffeinate"])
        self.assertEqual(rows[0].group, 14683)
        self.assertAlmostEqual(rows[0].cpu_seconds, 64 * 60 + 33.53)
        self.assertEqual([row.stopped for row in rows], [False, False, True])

    def governor_for_workers(self, **keywords):
        import signal as signals

        sent: list[tuple[int, int]] = []
        lifted: list[int] = []
        governor = scheduler.CpuGovernor(
            80, cores=18, processes=lambda: [], send=lambda _group, _which: None,
            send_one=lambda pid, which: sent.append((pid, which)), lift=lifted.append,
            **keywords)
        governor.background_priority = scheduler.BACKGROUND_PRIORITY
        return governor, sent, lifted, signals

    def test_the_worker_furthest_ahead_stops_first_and_the_one_furthest_behind_resumes(self):
        governor, sent, _lifted, signals = self.governor_for_workers()
        workers = [self.worker(1, 500.0), self.worker(2, 900.0), self.worker(3, 100.0),
                   self.worker(4, 700.0)]
        self.assertEqual(governor._apply_workers(workers, 2, now=10.0), 2)
        self.assertEqual(sent, [(2, signals.SIGSTOP), (4, signals.SIGSTOP)])
        self.assertEqual(governor.held, {2, 4})
        del sent[:]
        # Room for one more: the stopped worker with the least CPU time.
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 3, now=12.0), 3)
        self.assertEqual(sent, [(4, signals.SIGCONT)])
        self.assertEqual(governor.held, {2})

    def test_stopped_workers_take_turns_with_running_ones(self):
        governor, sent, _lifted, signals = self.governor_for_workers()
        workers = [self.worker(1, 900.0), self.worker(2, 400.0), self.worker(3, 100.0)]
        governor._apply_workers(workers, 2, now=0.0)
        self.assertEqual(governor.held, {1})
        del sent[:]
        later = [self.worker(1, 900.0), self.worker(2, 1000.0), self.worker(3, 700.0)]
        # Nothing moves before the rotation is due ...
        governor._apply_workers(self.seen(governor, later), 2, now=scheduler.WORKER_ROTATE_SECONDS - 1)
        self.assertEqual(sent, [])
        # ... then the running worker furthest ahead swaps with the held one.
        governor._apply_workers(self.seen(governor, later), 2, now=scheduler.WORKER_ROTATE_SECONDS + 1)
        self.assertEqual(sent, [(2, signals.SIGSTOP), (1, signals.SIGCONT)])
        self.assertEqual(governor.held, {2})
        del sent[:]
        # A swap that would trade places for under a minute of CPU is skipped.
        close = [self.worker(1, 1010.0), self.worker(2, 1000.0), self.worker(3, 1030.0)]
        governor._apply_workers(self.seen(governor, close), 2, now=3 * scheduler.WORKER_ROTATE_SECONDS)
        self.assertEqual(sent, [])

    def test_a_held_worker_that_something_else_resumed_is_stopped_again(self):
        # 2026-11-24: a benchmark stopped three running workers for its own
        # four minutes and resumed them as it left. In between the governor
        # had cut its target to nought and held all three, so they ran
        # outside its count for fifty-two minutes.
        governor, sent, _lifted, signals = self.governor_for_workers()
        workers = [self.worker(1, 500.0), self.worker(2, 900.0), self.worker(3, 100.0)]
        self.assertEqual(governor._apply_workers(workers, 0, now=1.0), 0)
        self.assertEqual(governor.held, {1, 2, 3})
        del sent[:]
        # The next reading shows them stopped: nothing to do.
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 0, now=2.0), 0)
        self.assertEqual(sent, [])
        # Something else resumes 1 and 3. The table shows them running, the
        # governor still holds them, and both are stopped again at once.
        resumed = [self.worker(1, 510.0), self.worker(2, 900.0, stopped=True), self.worker(3, 110.0)]
        self.assertEqual(governor._apply_workers(resumed, 0, now=3.0), 0)
        self.assertEqual(sorted(sent), [(1, signals.SIGSTOP), (3, signals.SIGSTOP)])
        self.assertEqual(governor.held, {1, 2, 3})
        del sent[:]
        # With room for one, the one it then lets run is not stopped again.
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 1, now=4.0), 1)
        self.assertEqual(sent, [(3, signals.SIGCONT)])
        del sent[:]
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 1, now=5.0), 1)
        self.assertEqual(sent, [])

    def test_a_worker_parked_in_the_background_band_is_stopped_and_lifted_when_it_resumes(self):
        governor, sent, lifted, signals = self.governor_for_workers()
        # Another controller parked worker 3 (priority 4): it is not running
        # in any useful sense, so it stops first and is never the first back.
        workers = [self.worker(1, 500.0), self.worker(2, 600.0),
                   self.worker(3, 100.0, priority=4)]
        self.assertEqual(governor._apply_workers(workers, 2, now=1.0), 2)
        self.assertEqual(sent, [(3, signals.SIGSTOP)])
        self.assertEqual(lifted, [])
        del sent[:]
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 1, now=2.0), 1)
        self.assertEqual(sent, [(2, signals.SIGSTOP)])
        del sent[:]
        # Back to two: the worker outside the band first, though it is ahead.
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 2, now=3.0), 2)
        self.assertEqual(sent, [(2, signals.SIGCONT)])
        self.assertEqual(lifted, [])
        del sent[:]
        # Room for the third: it is lifted out of the band as it resumes.
        self.assertEqual(governor._apply_workers(self.seen(governor, workers), 3, now=4.0), 3)
        self.assertEqual(lifted, [3])
        self.assertEqual(sent, [(3, signals.SIGCONT)])

    def test_governor_stops_whole_workers_never_the_group_and_resumes_on_release(self):
        import signal as signals
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                # Every window the host reads 17 of 18 cores busy.
                Host.busy += 17
                Host.idle += 1
                return (Host.busy, Host.idle)

        clock = {"cpu": 0.0}

        def table():
            # Four workers that burn nothing measurable, a launcher, and a
            # stranger in another group: the rest of the host holds the load.
            clock["cpu"] += 0.001
            return [self.worker(pid, 100.0 * pid + clock["cpu"]) for pid in (11, 12, 13, 14)] + [
                self.worker(10, 1.0, name="Python"), self.worker(99, 5.0, group=5)]

        group_signals: list[int] = []
        one: list[tuple[int, int]] = []
        stopped = threading.Event()

        def send_one(pid, which):
            one.append((pid, which))
            if len({p for p, w in one if w == signals.SIGSTOP}) == 4:
                stopped.set()

        governor = scheduler.CpuGovernor(
            80, cores=18, host=Host(), processes=table,
            send=lambda _group, which: group_signals.append(which), send_one=send_one)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            self.assertTrue(stopped.wait(3.0), "an over-ceiling host must stop every worker")
            deadline = time.monotonic() + 2.0
            while governor.snapshot().get("workers_running") != 0 and time.monotonic() < deadline:
                time.sleep(0.01)
            snapshot = governor.snapshot()
            governor.release()
        self.assertEqual(snapshot["mode"], "workers")
        self.assertEqual((snapshot["workers"], snapshot["workers_running"]), (4, 0))
        self.assertEqual({pid for pid, _which in one}, {11, 12, 13, 14},
                         "only gene_screen processes of the governed group are signalled")
        self.assertNotIn(signals.SIGSTOP, group_signals, "whole workers: the group is never sliced")
        self.assertEqual(group_signals[-1], signals.SIGCONT, "release must leave the games running")
        self.assertEqual(governor.held, set())

    def test_work_named_beside_lowers_the_ceiling_while_it_runs(self):
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                # 70% busy: under an 80% ceiling, over a 60% one.
                Host.busy += 7
                Host.idle += 3
                return (Host.busy, Host.idle)

        game_up = threading.Event()

        def table():
            rows = [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13)]
            if game_up.is_set():
                rows.append(self.worker(500, 9.0, group=500, name="Civ6_Exe_Child"))
            return rows

        governor = scheduler.CpuGovernor(
            80, cores=10, host=Host(), processes=table, send=lambda _group, _which: None,
            send_one=lambda _pid, _which: None, beside={"Civ6_Exe_Child": 60, "rustc": 70})

        def reading(want):
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                snapshot = governor.snapshot()
                if snapshot and want(snapshot):
                    return snapshot
                time.sleep(0.01)
            self.fail(f"no such reading; last was {governor.snapshot()}")

        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            # The rest of the host holds seven of ten cores: one worker fits
            # under eight, none under six.
            alone = reading(lambda snapshot: "foreground" not in snapshot
                            and snapshot["workers_running"] == 1)
            self.assertEqual(alone["ceiling_percent"], 80.0)
            self.assertEqual(alone["workers_next"], 1)
            game_up.set()
            beside = reading(lambda snapshot: snapshot.get("foreground") == "Civ6_Exe_Child"
                             and snapshot["workers_running"] == 0)
            self.assertEqual(beside["ceiling_percent"], 60.0)
            governor.release()

    def test_a_sliced_group_that_becomes_several_workers_is_resumed_whole(self):
        # One worker is sliced with the group, launcher included; when the
        # second worker arrives the group must be running again, or the
        # launcher never starts the third.
        import signal as signals
        import threading
        import time

        class Host:
            busy = 0

            def ticks(self):
                Host.busy += 1000
                return (Host.busy, 0)  # a saturated host: the slice plan pauses the group

        second = threading.Event()
        group_signals: list[int] = []
        paused = threading.Event()

        def send(_group, which):
            group_signals.append(which)
            if which == signals.SIGSTOP:
                paused.set()

        def table():
            rows = [self.worker(10, 1.0, name="Python"), self.worker(11, 100.0)]
            if second.is_set():
                rows.append(self.worker(12, 0.0))
            return rows

        governor = scheduler.CpuGovernor(
            80, cores=18, workers=14, host=Host(), processes=table, send=send,
            send_one=lambda _pid, _which: None)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.04), \
                mock.patch.object(scheduler, "GOVERNOR_PERIOD_SECONDS", 0.01):
            governor.govern(77)
            self.assertTrue(paused.wait(3.0), "one worker on a saturated host is sliced")
            second.set()
            deadline = time.monotonic() + 3.0
            while governor.snapshot().get("mode") != "workers" and time.monotonic() < deadline:
                time.sleep(0.01)
            self.assertEqual(governor.snapshot().get("mode"), "workers")
            sent_so_far = list(group_signals)
            governor.release()
        self.assertEqual(sent_so_far[-1], signals.SIGCONT,
                         "whole workers must start from a running group")

    def test_the_load_ceiling_stops_a_worker_at_it_and_adds_none_near_it(self):
        limit = scheduler.load_limited
        # Heading for 17.2 under a ceiling of 15: one worker stops, whatever CPU allows.
        self.assertEqual(limit(7, running=6, projected=17.2, ceiling=15.0), 5)
        # Within one of the ceiling: nobody is added, nobody stops.
        self.assertEqual(limit(7, running=6, projected=14.3, ceiling=15.0), 6)
        # Clear of it: the CPU plan stands.
        self.assertEqual(limit(7, running=6, projected=12.0, ceiling=15.0), 7)
        # It never raises a count the CPU plan lowered, and never goes below none.
        self.assertEqual(limit(2, running=6, projected=12.0, ceiling=15.0), 2)
        self.assertEqual(limit(0, running=0, projected=30.0, ceiling=15.0), 0)

    def test_a_beside_option_may_carry_a_load_ceiling(self):
        options = ["Civ6_Exe_Child=60", "/x/heavy.sh=55/13"]
        self.assertEqual(scheduler.parse_beside(options),
                         {"Civ6_Exe_Child": 60.0, "/x/heavy.sh": 55.0})
        self.assertEqual(scheduler.parse_beside_loads(options), {"/x/heavy.sh": 13.0})
        for bad in ("rustc=55/fast", "rustc=/13"):
            with self.assertRaises(scheduler.SchedulerError):
                scheduler.parse_beside([bad])
        with self.assertRaises(scheduler.SchedulerError):
            scheduler.parse_beside_loads(["rustc=55/0"])
        with self.assertRaises(scheduler.SchedulerError):
            scheduler.CpuGovernor(80, cores=18, load_ceiling=0)

    def test_governor_holds_the_load_under_its_ceiling_though_cpu_has_room(self):
        # An idle host by CPU, a one-minute load of 20: the workers queue
        # behind something CPU does not show. A waiting script tightens the
        # ceiling further, and a load well under it lets a worker back in.
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                Host.busy += 1
                Host.idle += 99
                return (Host.busy, Host.idle)

        load = {"now": 20.0}
        queued = threading.Event()
        governor = scheduler.CpuGovernor(
            80, cores=18, host=Host(),
            processes=lambda: [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13, 14)],
            send=lambda _group, _which: None, send_one=lambda _pid, _which: None,
            load_ceiling=15.0, loadavg=lambda: (load["now"], 0.0, 0.0),
            beside_scripts={"/x/heavy.sh": 55}, beside_script_loads={"/x/heavy.sh": 13.0},
            commands=lambda: (["/bin/zsh /x/heavy.sh 3 cargo build"] if queued.is_set() else []))

        def reading(want):
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                snapshot = governor.snapshot()
                if snapshot and want(snapshot):
                    return snapshot
                time.sleep(0.01)
            self.fail(f"no such reading; last was {governor.snapshot()}")

        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            over = reading(lambda snapshot: snapshot.get("load_ceiling") == 15.0
                           and snapshot["workers_running"] == 0 and snapshot["workers_next"] == 0)
            self.assertEqual(over["load"], 20.0)
            load["now"] = 14.0  # under the host's ceiling of 15, but within one of it
            near = reading(lambda snapshot: snapshot.get("load") == 14.0)
            self.assertEqual(near["workers_next"], 0, "nobody is added within one of the ceiling")
            load["now"] = 5.0
            reading(lambda snapshot: snapshot["workers_running"] == 1)
            queued.set()
            load["now"] = 13.5  # fine for the host, over what the queued script asks
            tight = reading(lambda snapshot: snapshot.get("load_ceiling") == 13.0
                            and snapshot["workers_running"] == 0)
            self.assertEqual(tight["foreground"], "heavy.sh")
            governor.release()

    def test_a_worker_is_added_only_while_the_running_ones_are_fed(self):
        count = scheduler.governed_workers
        # mbp-m5-max-128, 2026-11-23: the host reads 55% busy and the ceiling
        # is 80%, so by CPU alone there is room for many more. But six running
        # workers are receiving 4.7 cores: the class they run in is full.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.55, group_cores=4.7,
                               running=6, total=14), 6, "no seventh worker into a queue")
        # Fourteen running on the same 4.7 cores: nine of them only wait.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.55, group_cores=4.7,
                               running=14, total=14), 6,
                         "one worker stays queued for the next free core, the rest stop")
        # Fed workers grow as before.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.55, group_cores=5.8,
                               running=6, total=14), 7)
        # Starved outright on a saturated host: the ceiling's own cut still rules.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=1.0, group_cores=0.3,
                               running=5, total=14), 0)
        # Starved under the ceiling: one worker keeps waiting.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.5, group_cores=0.2,
                               running=5, total=14), 1)

    def test_a_governor_taking_over_a_running_segment_starts_from_no_workers(self):
        import signal as signals
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                Host.busy += 1
                Host.idle += 99  # an idle host: every worker could run
                return (Host.busy, Host.idle)

        stops: list[int] = []
        first_plan = threading.Event()

        def send_one(pid, which):
            if which == signals.SIGSTOP:
                stops.append(pid)
                if len(set(stops)) == 4:
                    first_plan.set()

        governor = scheduler.CpuGovernor(
            80, cores=18, host=Host(),
            processes=lambda: [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13, 14)],
            send=lambda _group, _which: None, send_one=send_one)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.05):
            governor.govern(77)
            self.assertTrue(first_plan.wait(3.0),
                            "the first window stops every worker of an adopted segment")
            time.sleep(0.01)
            governor.release()
        self.assertEqual(set(stops[:4]), {11, 12, 13, 14})

    def test_room_is_retaken_against_the_recent_peak_of_other_work(self):
        count = scheduler.governed_workers
        # This window the rest of the host used 4 cores (9 - 5): 10.4 allowed,
        # a sixth worker fits. But a moment ago it used 9: against that peak
        # only 5.4 are free, and the games stay where they are.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.5, group_cores=5.0,
                               running=5, total=14), 6)
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.5, group_cores=5.0,
                               running=5, total=14, rest_peak=9.0), 5)
        # The peak never cuts: only the window just ended does.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=0.5, group_cores=5.0,
                               running=5, total=14, rest_peak=13.0), 5)
        # And a burst in this window cuts at once whatever the peak was.
        self.assertEqual(count(ceiling=0.8, cores=18, busy=17.0 / 18, group_cores=5.0,
                               running=5, total=14, rest_peak=1.0), 2)

    def test_named_work_that_stops_keeps_its_ceiling_for_a_while(self):
        # A game between two matches is gone for seconds: its ceiling must
        # outlast the gap, and end once the work has really stopped.
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                Host.busy += 7
                Host.idle += 3
                return (Host.busy, Host.idle)

        game_up = threading.Event()
        game_up.set()

        def table():
            rows = [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13)]
            if game_up.is_set():
                rows.append(self.worker(500, 9.0, group=500, name="Civ6_Exe_Child"))
            return rows

        governor = scheduler.CpuGovernor(
            80, cores=10, host=Host(), processes=table, send=lambda _group, _which: None,
            send_one=lambda _pid, _which: None, beside={"Civ6_Exe_Child": 60},
            linger_seconds=0.5)
        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            deadline = time.monotonic() + 3.0
            while (governor.snapshot().get("ceiling_percent") != 60.0
                   and time.monotonic() < deadline):
                time.sleep(0.01)
            self.assertEqual(governor.snapshot().get("ceiling_percent"), 60.0)
            game_up.clear()
            gone = time.monotonic()
            time.sleep(0.2)
            held = governor.snapshot()
            self.assertEqual(held["ceiling_percent"], 60.0,
                             "0.2 s after the game quit its ceiling still holds")
            self.assertEqual(held["foreground"], "Civ6_Exe_Child")
            deadline = time.monotonic() + 3.0
            while (governor.snapshot().get("ceiling_percent") != 80.0
                   and time.monotonic() < deadline):
                time.sleep(0.01)
            released = time.monotonic() - gone
            self.assertEqual(governor.snapshot().get("ceiling_percent"), 80.0)
            self.assertGreaterEqual(released, 0.5)
            governor.release()

    def test_a_script_is_seen_while_it_runs_or_waits_but_not_in_our_own_options(self):
        lines = [
            "/usr/bin/python3 curated_scheduler.py run --beside-script /x/heavy.sh=55",
            "/bin/zsh /x/heavy.sh 3 cargo test --profile ci",
            "vim /y/heavy.sh.bak",
        ]
        self.assertEqual(scheduler.scripts_running(lines, ["/x/heavy.sh", "/x/other.sh"]),
                         {"/x/heavy.sh"})
        self.assertEqual(scheduler.scripts_running(lines[:1] + lines[2:], ["/x/heavy.sh"]), set())

    def test_a_queued_script_lowers_the_ceiling_though_it_burns_nothing(self):
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                # 70% busy: under an 80% ceiling, over a 55% one.
                Host.busy += 7
                Host.idle += 3
                return (Host.busy, Host.idle)

        queued = threading.Event()
        governor = scheduler.CpuGovernor(
            80, cores=10, host=Host(),
            processes=lambda: [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13)],
            send=lambda _group, _which: None, send_one=lambda _pid, _which: None,
            beside_scripts={"/x/heavy.sh": 55},
            commands=lambda: (["/bin/zsh /x/heavy.sh 3 cargo build"] if queued.is_set() else []))

        def reading(want):
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                snapshot = governor.snapshot()
                if snapshot and want(snapshot):
                    return snapshot
                time.sleep(0.01)
            self.fail(f"no such reading; last was {governor.snapshot()}")

        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            alone = reading(lambda snapshot: "foreground" not in snapshot
                            and snapshot["workers_running"] == 1)
            self.assertEqual(alone["ceiling_percent"], 80.0)
            queued.set()
            beside = reading(lambda snapshot: snapshot.get("foreground") == "heavy.sh"
                             and snapshot["workers_running"] == 0)
            self.assertEqual(beside["ceiling_percent"], 55.0)
            governor.release()

    def test_beside_options_name_a_process_and_a_ceiling(self):
        self.assertEqual(scheduler.parse_beside(["Civ6_Exe_Child=70", "rustc=60"]),
                         {"Civ6_Exe_Child": 70.0, "rustc": 60.0})
        for bad in ("rustc", "=60", "rustc=fast"):
            with self.assertRaises(scheduler.SchedulerError):
                scheduler.parse_beside([bad])
        with self.assertRaises(scheduler.SchedulerError):
            scheduler.CpuGovernor(80, cores=18, beside={"rustc": 0})
        # Work to stand back for can only lower the ceiling.
        governor = scheduler.CpuGovernor(60, cores=18, beside={"rustc": 90})
        self.assertEqual(governor.beside, {"rustc": 0.6})

    def test_progress_line_counts_this_batch_and_every_batch_before_it(self):
        state = scheduler.new_state(1000, 5000)
        state["history"].append({"complete_games": 5000, "complete_seats": 30000})
        report = {"batch": state["current"]["id"], "phase": "running", "complete_games": 120,
                  "complete_seats": 720, "goal_completed_games": 5000,
                  "games_per_hour": 150.0, "eta_at": "2026-10-02T00:00:00Z"}
        log = scheduler.ProgressLog(5)
        line = log.line(state, report, {"host_busy_percent": 88.5, "games_cores": 8.1,
                                        "applied_duty": 0.93}, now=0.0)
        self.assertIn("games=120/5,000 seats=720/30,000", line)
        self.assertIn("all_batches games=5,120 seats=30,720", line)
        self.assertIn("host_cpu=88.5%", line)
        self.assertIsNone(log.line(state, report, now=299.0))
        self.assertIsNotNone(log.line(state, report, now=300.0))

    def test_governor_raises_ceiling_during_valid_reserved_hold_and_restores_on_expiry_or_clear(self):
        import threading
        import time

        # Rest of host burns ~6 of 10 cores (60% busy):
        # - under 65% normal ceiling: 0 workers fit (0.65 * 10 - 6 = 0.5 < 1);
        # - under 95% reserved ceiling: up to 3 workers fit (0.95 * 10 - 6 = 3.5).
        # Normal load ceiling of 12.0 also blocks workers at load=13.5, and lifts
        # cleanly during the reserved window before returning to 12.0 on expiry.
        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                Host.busy += 6
                Host.idle += 4
                return (Host.busy, Host.idle)

        with tempfile.TemporaryDirectory() as temporary:
            hold = Path(temporary) / "reserved.json"
            clock = {"now": 1000.0}
            pid_alive = {"ok": True}
            load = {"now": 13.5}

            governor = scheduler.CpuGovernor(
                65, cores=10, host=Host(),
                processes=lambda: [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13)],
                send=lambda _group, _which: None, send_one=lambda _pid, _which: None,
                load_ceiling=12.0, loadavg=lambda: (load["now"], 0.0, 0.0),
                reserved_hold_file=hold, reserved_ceiling_percent=95.0,
                reserved_hold_probe=lambda: self_play_hold.active_hold(
                    hold, now=clock["now"], alive=lambda _p: pid_alive["ok"]),
            )

            def reading(want):
                deadline = time.monotonic() + 3.0
                while time.monotonic() < deadline:
                    snapshot = governor.snapshot()
                    if snapshot and want(snapshot):
                        return snapshot
                    time.sleep(0.01)
                self.fail(f"no such reading; last was {governor.snapshot()}")

            with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
                governor.govern(77)
                # 1. Normal background window: capped at 65% CPU and load 12.0 -> 0 workers.
                normal = reading(lambda s: s["ceiling_percent"] == 65.0
                                 and s.get("load_ceiling") == 12.0
                                 and s["workers_running"] == 0)
                self.assertNotIn("reserved_self_play", normal)

                # 2. Valid reservation appears -> ceiling jumps to 95%, load cap lifts, workers run.
                hold.write_text(json.dumps({
                    "schema": self_play_hold.HOLD_SCHEMA,
                    "pid": os.getpid(),
                    "expires_epoch": 2000.0,
                }), encoding="utf-8")
                boosted = reading(lambda s: s.get("reserved_self_play") is True
                                  and s["ceiling_percent"] == 95.0
                                  and "load_ceiling" not in s
                                  and s["workers_running"] >= 1)
                self.assertEqual(boosted["ceiling_percent"], 95.0)

                # 3. Reservation expires (TTL reached) -> drops immediately back to 65% / load 12.0 / 0 workers.
                clock["now"] = 2000.0
                expired = reading(lambda s: "reserved_self_play" not in s
                                  and s["ceiling_percent"] == 65.0
                                  and s.get("load_ceiling") == 12.0
                                  and s["workers_running"] == 0)
                self.assertEqual(expired["ceiling_percent"], 65.0)

                # 4. Re-validating (fresh TTL) lifts again; dead PID drops cleanly back.
                clock["now"] = 1500.0
                reading(lambda s: s.get("reserved_self_play") is True
                        and s["ceiling_percent"] == 95.0
                        and s["workers_running"] >= 1)
                pid_alive["ok"] = False
                dead = reading(lambda s: "reserved_self_play" not in s
                               and s["ceiling_percent"] == 65.0
                               and s["workers_running"] == 0)
                self.assertEqual(dead["ceiling_percent"], 65.0)
                governor.release()

    def test_reserved_hold_protects_running_civ6_and_clears_civ6_linger_once_civ6_exits(self):
        import threading
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                Host.busy += 6
                Host.idle += 4
                return (Host.busy, Host.idle)

        civ6_up = threading.Event()
        civ6_up.set()
        reserved = threading.Event()

        def table():
            rows = [self.worker(pid, 100.0 * pid) for pid in (11, 12, 13)]
            if civ6_up.is_set():
                rows.append(self.worker(500, 9.0, group=500, name="Civ6_Exe_Child"))
            return rows

        governor = scheduler.CpuGovernor(
            75, cores=10, host=Host(), processes=table,
            send=lambda _group, _which: None, send_one=lambda _pid, _which: None,
            beside={"Civ6_Exe_Child": 55}, linger_seconds=300.0,
            reserved_ceiling_percent=95.0,
            reserved_hold_probe=lambda: ({"pid": os.getpid(), "expires_epoch": 9e9}
                                         if reserved.is_set() else None),
        )

        def reading(want):
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                snapshot = governor.snapshot()
                if snapshot and want(snapshot):
                    return snapshot
                time.sleep(0.01)
            self.fail(f"no such reading; last was {governor.snapshot()}")

        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02):
            governor.govern(77)
            # 1. Civ VI running + reservation written (waiting for in-flight game to finish):
            #    Civ VI's 55% --beside cap MUST still protect the finishing game.
            reserved.set()
            in_flight = reading(lambda s: s.get("reserved_self_play") is True
                                and s.get("foreground") == "Civ6_Exe_Child"
                                and s["ceiling_percent"] == 55.0)
            self.assertEqual(in_flight["ceiling_percent"], 55.0)

            # 2. Civ VI exits while reserved hold is active: 300s linger clears IMMEDIATELY
            #    (no 5-minute wait) and ceiling rises to 95%.
            civ6_up.clear()
            lifted = reading(lambda s: s.get("reserved_self_play") is True
                             and "foreground" not in s
                             and s["ceiling_percent"] == 95.0)
            self.assertEqual(lifted["ceiling_percent"], 95.0)
            governor.release()

    def test_reserved_hold_respects_battery_pause_and_works_in_slice_mode_and_progress_log(self):
        import time

        class Host:
            busy = 0
            idle = 0

            def ticks(self):
                Host.busy += 7
                Host.idle += 3
                return (Host.busy, Host.idle)

        # Slice mode (group_cpu only, no processes): ceiling lifts from 60% -> 95% and back.
        reserved = {"on": False}
        cpu = {"total": 0.0}
        governor = scheduler.CpuGovernor(
            60, cores=10, workers=4, host=Host(),
            group_cpu=lambda _group: cpu["total"],
            send=lambda _group, _which: None,
            reserved_ceiling_percent=95.0,
            reserved_hold_probe=lambda: ({"pid": os.getpid(), "expires_epoch": 9e9}
                                         if reserved["on"] else None),
        )

        def reading(want):
            deadline = time.monotonic() + 3.0
            while time.monotonic() < deadline:
                snapshot = governor.snapshot()
                if snapshot and want(snapshot):
                    return snapshot
                time.sleep(0.01)
            self.fail(f"no such reading; last was {governor.snapshot()}")

        with mock.patch.object(scheduler, "GOVERNOR_WINDOW_SECONDS", 0.02), \
                mock.patch.object(scheduler, "GOVERNOR_PERIOD_SECONDS", 0.01):
            governor.govern(77)
            reading(lambda s: s["mode"] == "slices" and s["ceiling_percent"] == 60.0)
            reserved["on"] = True
            boosted = reading(lambda s: s.get("reserved_self_play") is True
                              and s["ceiling_percent"] == 95.0)
            self.assertGreater(boosted["next_duty"], 0.0)
            reserved["on"] = False
            restored = reading(lambda s: "reserved_self_play" not in s
                               and s["ceiling_percent"] == 60.0)
            self.assertEqual(restored["ceiling_percent"], 60.0)
            governor.release()

        # Validation of reserved ceiling/load arguments.
        with self.assertRaises(scheduler.SchedulerError):
            scheduler.CpuGovernor(75, cores=10, reserved_ceiling_percent=0)
        with self.assertRaises(scheduler.SchedulerError):
            scheduler.CpuGovernor(75, cores=10, reserved_load_ceiling=0)
        # Never lowers an already higher base ceiling.
        higher = scheduler.CpuGovernor(
            98, cores=10, reserved_hold_file=Path("/tmp/unused"), reserved_ceiling_percent=90)
        self.assertEqual(higher.reserved_ceiling, 0.98)

        # ProgressLog surfaces reserved mode cleanly.
        state = scheduler.new_state(1000, 5000)
        report = {"batch": state["current"]["id"], "phase": "running", "complete_games": 10,
                  "complete_seats": 60, "goal_completed_games": 5000}
        log = scheduler.ProgressLog(5)
        line = log.line(state, report, {
            "host_busy_percent": 92.0, "games_cores": 14.0, "applied_duty": 1.0,
            "ceiling_percent": 95.0, "reserved_self_play": True,
        }, now=0.0)
        self.assertIn("ceiling=95.0%(reserved)", line)


class SourcePreparation(unittest.TestCase):
    def test_pinned_gene_screen_build_enables_developer_tools(self):
        """The scheduler must build the feature-gated tournament binary."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            commit = "a" * 40
            source_dir = root / "sources" / commit
            (source_dir / ".git").mkdir(parents=True)
            binary = source_dir / "target" / "release" / "gene_screen"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"test binary")
            commands: list[list[str]] = []

            def git_output(repo: Path, *args: str) -> str:
                if args == ("rev-parse", "origin/main"):
                    return commit
                if args == ("rev-parse", "HEAD"):
                    self.assertEqual(repo, source_dir)
                    return commit
                if args == ("status", "--porcelain"):
                    self.assertEqual(repo, source_dir)
                    return ""
                self.fail(f"unexpected git command: {args}")

            def run_checked(command, **_kwargs):
                commands.append(list(command))
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "git_output", side_effect=git_output), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run_checked), \
                    mock.patch.object(scheduler, "sha256_file", return_value="b" * 64):
                source = scheduler.ensure_source(root, scheduler.new_state(100, 1), root / "repo")

            self.assertEqual(source["commit"], commit)
            self.assertIn(
                [
                    "cargo", "build", "--release", "--locked", "--features",
                    "developer-tools", "--bin", "gene_screen",
                ],
                commands,
            )

            # A shared machine builds on the games' worker budget.
            commands.clear()
            with mock.patch.object(scheduler, "git_output", side_effect=git_output), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run_checked), \
                    mock.patch.object(scheduler, "sha256_file", return_value="b" * 64):
                scheduler.ensure_source(root, scheduler.new_state(100, 1), root / "repo",
                                        build_jobs=9)
            self.assertIn(
                [
                    "cargo", "build", "--release", "--locked", "--features",
                    "developer-tools", "--bin", "gene_screen", "--jobs", "9",
                ],
                commands,
            )


class ProfileGuidedBuild(unittest.TestCase):
    """The pinned gene_screen is built with a profile of its own games."""

    BUILD = ["cargo", "build", "--release", "--locked", "--features", "developer-tools", "--bin", "gene_screen"]

    def test_an_instrumented_build_plays_then_the_release_build_reads_the_profile(self):
        with tempfile.TemporaryDirectory() as raw:
            source = Path(raw)
            calls = []

            def run(command, **kwargs):
                calls.append((list(command), kwargs.get("env") or {}, kwargs.get("description")))
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "run_checked", side_effect=run):
                built = scheduler.build_gene_screen(source, 3, profdata=Path("/tools/llvm-profdata"))
            self.assertEqual(built, "pgo")
            work = source / "target" / "pgo"
            self.assertEqual([description for _, _, description in calls], [
                "build instrumented gene_screen", "play gene_screen's training games",
                "merge gene_screen's profile", "build pinned gene_screen"])
            self.assertEqual(calls[0][0], [*self.BUILD, "--jobs", "3"])
            self.assertEqual(calls[0][1], {"CARGO_PROFILE_RELEASE_PANIC": "abort",
                                           "RUSTFLAGS": f"-Cprofile-generate={work / 'raw'}",
                                           "CARGO_TARGET_DIR": str(work / "instrumented")})
            self.assertEqual(calls[1][0][0], str(work / "instrumented" / "release" / "gene_screen"))
            self.assertIn("--quiet", calls[1][0])
            self.assertEqual(calls[2][0], ["/tools/llvm-profdata", "merge", "-o", str(work / "merged.profdata"),
                                           str(work / "raw")])
            # The binary the batch pins is the ordinary path, built from the profile.
            self.assertEqual(calls[3][0], [*self.BUILD, "--jobs", "3"])
            self.assertEqual(calls[3][1], {"CARGO_PROFILE_RELEASE_PANIC": "abort",
                                           "RUSTFLAGS": f"-Cprofile-use={work / 'merged.profdata'}"})

    def test_a_failed_step_falls_back_to_the_plain_build(self):
        with tempfile.TemporaryDirectory() as raw:
            calls = []

            def run(command, **kwargs):
                calls.append((list(command), kwargs.get("env"), kwargs.get("description")))
                if kwargs.get("description") == "play gene_screen's training games":
                    raise scheduler.SchedulerError("the training game crashed")
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "run_checked", side_effect=run), \
                    mock.patch("builtins.print"):
                built = scheduler.build_gene_screen(Path(raw), None, profdata=Path("/tools/llvm-profdata"))
            self.assertEqual(built, "plain")
            self.assertEqual(calls[-1], (self.BUILD, scheduler.PINNED_BUILD_ENV, "build pinned gene_screen"))

    def test_without_the_tool_it_is_the_plain_build(self):
        with tempfile.TemporaryDirectory() as raw:
            calls = []

            def run(command, **kwargs):
                calls.append((list(command), kwargs.get("env")))
                return SimpleNamespace(stdout="")

            import io
            from contextlib import redirect_stdout
            said = io.StringIO()
            with mock.patch.object(scheduler, "run_checked", side_effect=run), \
                    mock.patch.object(scheduler, "llvm_profdata", return_value=None), \
                    redirect_stdout(said):
                built = scheduler.build_gene_screen(Path(raw), 2)
            self.assertEqual((built, calls), (
                "plain", [([*self.BUILD, "--jobs", "2"], scheduler.PINNED_BUILD_ENV)]))
            # A plain build is a slower batch; the log says so and how to fix it.
            self.assertIn("without a profile", said.getvalue())
            self.assertIn("rustup component add llvm-tools", said.getvalue())


class RecordedProcessAfterAWrap(unittest.TestCase):
    """A live pid is ours only if that process started when the segment did."""

    STARTED = "2026-12-11T07:30:39Z"

    @staticmethod
    def at(text: str) -> dt.datetime:
        return scheduler.parse_utc_timestamp(text, name="test time")

    def alive(self, begun: dt.datetime | None, *, kernel: bool = True) -> bool:
        reservation = {"launch_state": "running", "pid": 1741, "process_group": 1741,
                       "started_at": self.STARTED}
        with mock.patch.object(scheduler, "process_is_alive", return_value=kernel), \
                mock.patch.object(scheduler, "process_start_time", return_value=begun):
            return scheduler.recorded_process_is_alive(reservation)

    def test_a_process_that_started_after_the_segment_is_a_stranger(self):
        # The pid space wrapped while the daemon was down: 1741 is a build now.
        self.assertFalse(self.alive(self.at("2026-12-11T08:16:28Z")))
        self.assertFalse(self.alive(self.at(self.STARTED) + dt.timedelta(
            seconds=scheduler.PROCESS_START_TOLERANCE_SECONDS + 1)))

    def test_our_process_started_just_before_its_truncated_record(self):
        # Forked at .43 s, recorded as the whole second: still ours.
        self.assertTrue(self.alive(self.at(self.STARTED) + dt.timedelta(seconds=0.43)))
        self.assertTrue(self.alive(self.at("2026-12-11T07:30:38Z")))

    def test_without_a_start_time_or_a_process_the_kernel_decides(self):
        self.assertTrue(self.alive(None))
        self.assertFalse(self.alive(None, kernel=False))
        self.assertFalse(self.alive(self.at(self.STARTED), kernel=False))

    def test_linux_start_is_field_22_after_the_last_parenthesis(self):
        boot = self.at("2026-12-11T04:57:35Z")
        tail = " ".join(["S"] + ["0"] * 18 + ["1500", "999", "7"])
        for comm in ("gene_screen", "gene (screen) x", ") )"):
            with self.subTest(comm=comm):
                self.assertEqual(
                    scheduler.start_time_from_proc_pid_stat(
                        f"4242 ({comm}) {tail}", boot=boot, ticks_per_second=100),
                    boot + dt.timedelta(seconds=15))
        self.assertIsNone(scheduler.start_time_from_proc_pid_stat(
            "4242 (x) S 1 2", boot=boot, ticks_per_second=100))

    @unittest.skipUnless(sys.platform == "darwin", "sysctl(KERN_PROC_PID) is macOS's")
    def test_macos_reads_a_real_childs_start(self):
        import subprocess
        before = dt.datetime.now(dt.timezone.utc)
        child = subprocess.Popen(["/bin/sleep", "30"])
        try:
            after = dt.datetime.now(dt.timezone.utc)
            begun = REAL_PROCESS_START_TIME(child.pid)
            self.assertIsNotNone(begun)
            self.assertLessEqual(before - dt.timedelta(seconds=1), begun)
            self.assertLessEqual(begun, after + dt.timedelta(seconds=1))
        finally:
            child.kill()
            child.wait()

    def test_a_restarted_daemon_retires_a_wrapped_pid_instead_of_governing_it(self):
        state = scheduler.new_state(1_300, 10)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        reservation.update({"launch_state": "running", "pid": 1741, "process_group": 1741,
                            "started_at": self.STARTED})
        governor = mock.Mock()
        with mock.patch.object(scheduler, "process_is_alive", return_value=True), \
                mock.patch.object(scheduler, "process_start_time",
                                  return_value=self.at("2026-12-11T08:16:28Z")), \
                mock.patch.object(scheduler, "atomic_json"), \
                mock.patch.object(scheduler, "refresh_status",
                                  side_effect=RuntimeError("counted the rows")):
            with self.assertRaisesRegex(RuntimeError, "counted the rows"):
                scheduler.tick(
                    Path("/state"), Path("/state/scheduler-state.json"), state,
                    repo=Path("/repo"), jobs=1, machine="machine", agent="agent", publish=True,
                    governor=governor)
        governor.govern.assert_not_called()
        self.assertEqual(reservation["launch_state"], "finished")


class StrandedSegment(unittest.TestCase):
    """status names a segment whose games stopped with no scheduler to resume it."""

    @staticmethod
    def playing(root: Path) -> dict:
        state = scheduler.new_state(6_000, 10)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        started = dt.datetime.now(dt.timezone.utc) - dt.timedelta(hours=1)
        reservation.update({"launch_state": "running", "pid": 424_242,
                            "started_at": scheduler.utc_timestamp(started),
                            "complete_games_at_start": 0})
        batch = state["current"]
        complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                      target_games=10, complete_games=4)
        return state

    def report(self, root: Path, state: dict, *, alive: bool, daemon: bool) -> dict:
        with mock.patch.object(scheduler, "process_is_alive", return_value=alive), \
                mock.patch.object(scheduler, "scheduler_is_running", return_value=daemon):
            return scheduler.status_report(root, state)

    def test_a_dead_segment_without_a_daemon_is_stranded_and_has_no_eta(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.playing(root)
            report = self.report(root, state, alive=False, daemon=False)
            self.assertEqual(report["stranded_segment"]["pid"], 424_242)
            self.assertIsNone(report["eta_at"])
            self.assertIsNone(report["games_per_hour"])

    def test_a_live_segment_or_a_running_daemon_is_not_stranded(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.playing(root)
            for alive, daemon in ((True, False), (False, True), (True, True)):
                with self.subTest(alive=alive, daemon=daemon):
                    report = self.report(root, state, alive=alive, daemon=daemon)
                    self.assertIsNone(report["stranded_segment"])
                    self.assertIsNotNone(report["eta_at"])
            # A finished segment is not a playing one, whatever its pid does.
            reservation = state["current"]["reservations"][0]
            reservation.update({"launch_state": "finished", "returncode": 0})
            self.assertIsNone(self.report(root, state, alive=False,
                                          daemon=False)["stranded_segment"])

    def test_status_text_names_the_way_out(self):
        import io
        from contextlib import redirect_stdout
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.playing(root)
            output = io.StringIO()
            with mock.patch.object(scheduler, "process_is_alive", return_value=False), \
                    mock.patch.object(scheduler, "scheduler_is_running", return_value=False), \
                    redirect_stdout(output):
                scheduler.print_status(root, state)
            text = output.getvalue()
            self.assertIn("⚠ stranded:", text)
            self.assertIn("pid 424242", text)
            self.assertIn("4 games wait", text)
            self.assertIn("write a `cut` first", text)
            self.assertNotIn("boundary ETA", text)

    def test_status_text_at_a_met_boundary_says_to_publish_not_cut(self):
        import io
        from contextlib import redirect_stdout
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(6_000, 10)
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            reservation.update({"launch_state": "running", "pid": 424_242,
                                "started_at": scheduler.utc_now(),
                                "complete_games_at_start": 0})
            complete_rows(root / state["current"]["rows"], seed_first=reservation["seed_first"],
                          target_games=10, complete_games=10)
            output = io.StringIO()
            with mock.patch.object(scheduler, "process_is_alive", return_value=False), \
                    mock.patch.object(scheduler, "scheduler_is_running", return_value=False), \
                    redirect_stdout(output):
                scheduler.print_status(root, state)
            text = output.getvalue()
            self.assertIn("10 games wait. The boundary is already met", text)
            self.assertNotIn("write a `cut` first", text)


class RecordedProcessAcrossReboots(unittest.TestCase):
    """A pid recorded before the host's last boot names a stranger, never our game."""

    BOOT = dt.datetime(2026, 12, 11, 4, 57, 35, 290_657, tzinfo=dt.timezone.utc)

    @staticmethod
    def reservation(started_at: str | None) -> dict:
        reservation = {"launch_state": "running", "pid": 5131, "process_group": 5131}
        if started_at is not None:
            reservation["started_at"] = started_at
        return reservation

    def test_linux_boot_time_is_the_btime_line(self):
        self.assertEqual(
            scheduler.boot_time_from_proc_stat("cpu  1 2 3\nintr 9\nbtime 1796965055\nprocesses 7\n"),
            dt.datetime(2026, 12, 11, 4, 57, 35, tzinfo=dt.timezone.utc))
        self.assertIsNone(scheduler.boot_time_from_proc_stat("cpu 1 2 3\n"))

    @unittest.skipUnless(sys.platform == "darwin", "kern.boottime is macOS's")
    def test_macos_boot_time_matches_sysctl(self):
        import re
        import subprocess
        said = subprocess.run(["/usr/sbin/sysctl", "-n", "kern.boottime"],
                              capture_output=True, text=True, check=True).stdout
        seconds = int(re.search(r"\bsec = (\d+)", said).group(1))
        self.assertEqual(scheduler.darwin_boot_time(),
                         dt.datetime.fromtimestamp(seconds, tz=dt.timezone.utc))

    def test_a_segment_started_before_the_last_boot_is_dead_whatever_has_its_pid(self):
        with mock.patch.object(scheduler, "host_boot_time", return_value=self.BOOT), \
                mock.patch.object(scheduler, "process_is_alive", return_value=True) as alive:
            self.assertFalse(scheduler.recorded_process_is_alive(
                self.reservation("2026-12-11T01:03:18Z")))
            alive.assert_not_called()

    def test_a_segment_started_since_the_boot_asks_the_kernel(self):
        for started in ("2026-12-11T05:57:13Z", "2026-12-11T04:57:35Z", None, "not a time"):
            for kernel in (True, False):
                with self.subTest(started=started, kernel=kernel), \
                        mock.patch.object(scheduler, "host_boot_time", return_value=self.BOOT), \
                        mock.patch.object(scheduler, "process_is_alive", return_value=kernel):
                    self.assertIs(scheduler.recorded_process_is_alive(self.reservation(started)),
                                  kernel)

    def test_an_unreadable_boot_time_asks_the_kernel(self):
        with mock.patch.object(scheduler, "host_boot_time", return_value=None), \
                mock.patch.object(scheduler, "process_is_alive", return_value=True):
            self.assertTrue(scheduler.recorded_process_is_alive(
                self.reservation("2026-12-11T01:03:18Z")))

    def test_this_host_reads_a_boot_time_in_the_past(self):
        boot = REAL_HOST_BOOT_TIME()
        if sys.platform == "darwin" or sys.platform.startswith("linux"):
            self.assertIsNotNone(boot)
            self.assertLess(boot, dt.datetime.now(dt.timezone.utc))

    def test_a_restarted_daemon_retires_a_pre_boot_segment_instead_of_governing_a_stranger(self):
        state = scheduler.new_state(1_300, 10)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        reservation.update(self.reservation("2026-12-11T01:03:18Z"))
        governor = mock.Mock()
        with mock.patch.object(scheduler, "host_boot_time", return_value=self.BOOT), \
                mock.patch.object(scheduler, "process_is_alive", return_value=True), \
                mock.patch.object(scheduler, "atomic_json"), \
                mock.patch.object(scheduler, "refresh_status",
                                  side_effect=RuntimeError("counted the rows")):
            with self.assertRaisesRegex(RuntimeError, "counted the rows"):
                scheduler.tick(
                    Path("/state"), Path("/state/scheduler-state.json"), state,
                    repo=Path("/repo"), jobs=1, machine="machine", agent="agent", publish=True,
                    governor=governor)
        governor.govern.assert_not_called()
        self.assertEqual(reservation["launch_state"], "finished")
        self.assertEqual(reservation["returncode"], "unobserved_after_scheduler_restart")

    def test_terminating_a_pre_boot_segment_signals_nothing(self):
        with mock.patch.object(scheduler, "host_boot_time", return_value=self.BOOT), \
                mock.patch.object(scheduler, "process_is_alive", return_value=True), \
                mock.patch.object(scheduler.os, "killpg") as killpg, \
                mock.patch.object(scheduler.os, "kill") as kill:
            scheduler.terminate_recorded_process(self.reservation("2026-12-11T01:03:18Z"))
        killpg.assert_not_called()
        kill.assert_not_called()

    def test_status_calls_a_pre_boot_segment_stranded(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = StrandedSegment.playing(root)
            live = state["current"]["reservations"][0]
            live["started_at"] = "2026-12-11T01:03:18Z"
            with mock.patch.object(scheduler, "host_boot_time", return_value=self.BOOT), \
                    mock.patch.object(scheduler, "process_is_alive", return_value=True), \
                    mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                report = scheduler.status_report(root, state)
            self.assertEqual(report["stranded_segment"]["pid"], 424_242)


class PublicationOverlap(unittest.TestCase):
    """--overlap-publication: the next batch plays while the last one publishes."""

    SOURCE = {"commit": "a" * 40, "worktree": "/w", "binary": "/w/gene_screen",
              "binary_sha256": "b" * 64, "build": "pgo"}

    def frozen_state(self, root: Path, *, seed: int = 3_000, goal: int = 2) -> dict:
        state = scheduler.new_state(seed, goal)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        reservation.update({"launch_state": "finished", "returncode": 0})
        batch = state["current"]
        complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                      target_games=goal, complete_games=goal)
        (root / batch["analysis"]).write_text("{}", encoding="utf-8")
        batch.update({"phase": "frozen", "source": dict(self.SOURCE),
                      "complete_games": goal, "complete_seats": goal * 6, "wins": goal})
        scheduler.atomic_json(root / "scheduler-state.json", state)
        return state

    def tick(self, root: Path, state: dict, **kwargs) -> str:
        return scheduler.tick(root, root / "scheduler-state.json", state, repo=root, jobs=1,
                              machine="m", agent="a", publish=True, overlap=True, **kwargs)

    def test_a_frozen_batch_is_handed_off_and_its_successor_starts_at_once(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.frozen_state(root)
            frozen = state["current"]
            with mock.patch.object(scheduler, "publish_batch") as publish:
                self.assertEqual(self.tick(root, state), "handed_off")
            publish.assert_not_called()
            successor = state["current"]
            self.assertNotEqual(successor["id"], frozen["id"])
            self.assertEqual((successor["phase"], successor["goal_completed_games"]), ("running", 2))
            child_dir = f"publishing/{frozen['id']}"
            self.assertEqual(state["history"][-1]["publication"],
                             {"stage": "handed_off", "state_dir": child_dir})
            self.assertEqual([entry["batch"] for entry in state["publications"]], [frozen["id"]])
            # The rows and analysis moved with the batch; nothing was copied.
            self.assertFalse((root / frozen["directory"]).exists())
            child_root = root / child_dir
            child = scheduler.load_state(child_root / "scheduler-state.json",
                                         seed_floor=None, goal_games=2)
            self.assertEqual((child["current"]["id"], child["current"]["phase"]),
                             (frozen["id"], "frozen"))
            self.assertEqual(scheduler.refresh_status(child_root, child)["complete_games"], 2)
            # The parent's own durable state says the same after a reload.
            self.assertEqual(scheduler.read_state(root)["publications"], state["publications"])

    def test_a_hand_off_interrupted_at_any_step_finishes_on_the_next_tick(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.frozen_state(root)
            ident = state["current"]["id"]
            path = root / "scheduler-state.json"
            real_replace = scheduler.os.replace
            calls = []

            def replace_then_lose_power(source, target):
                calls.append(target)
                if len(calls) > 1:
                    raise OSError("power cut")
                real_replace(source, target)

            # Interrupted after the child state is written, before the move.
            with mock.patch.object(scheduler.os, "replace", side_effect=replace_then_lose_power):
                with self.assertRaises(OSError):
                    scheduler.hand_off_publication(root, path, state)
            self.assertEqual(state["current"]["id"], ident)
            self.assertTrue((root / "publishing" / ident / "scheduler-state.json").exists())
            self.assertTrue((root / state["current"]["directory"]).exists())
            # The retry moves the batch and closes it exactly once.
            scheduler.hand_off_publication(root, path, state)
            self.assertEqual([entry["batch"] for entry in state["publications"]], [ident])
            self.assertEqual([entry["id"] for entry in state["history"]], [ident])
            self.assertTrue((root / "publishing" / ident / "batches" / ident
                             / "rows-continuous.jsonl").exists())

    def test_publications_run_one_at_a_time_in_order_and_merge_into_history(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = self.frozen_state(root)
            first = state["current"]["id"]
            scheduler.hand_off_publication(root, path, state)
            # The successor plays its two games and is handed off behind it.
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            reservation.update({"launch_state": "finished", "returncode": 0})
            complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                          target_games=2, complete_games=2)
            batch.update({"phase": "frozen", "source": dict(self.SOURCE),
                          "complete_games": 2, "complete_seats": 12, "wins": 2})
            second = batch["id"]
            scheduler.hand_off_publication(root, path, state)
            spawned = []
            queue = scheduler.PublicationQueue(
                repo=root, machine="m", agent="a", publish=True,
                spawn=lambda command, log: spawned.append(command))
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                queue.poll(root, path, state, force=True)
                self.assertEqual(len(spawned), 1)
                command = spawned[0]
                self.assertEqual(command[2], "publish")
                self.assertEqual(command[command.index("--state-dir") + 1],
                                 str((root / "publishing" / first).resolve()))
                self.assertEqual(command[command.index("--goal-games") + 1], "2")
                # Not merged and not running: it waits the retry interval,
                # and the batch behind it is never started meanwhile.
                queue.poll(root, path, state, force=True)
                self.assertEqual(len(spawned), 1)
                child_root = root / "publishing" / first
                child = scheduler.read_state(child_root)
                child["current"].update({"phase": "published",
                                         "publication": {"stage": "merged", "pr_number": 77}})
                scheduler.atomic_json(child_root / "scheduler-state.json", child)
                queue.poll(root, path, state, force=True)
                self.assertEqual([entry["batch"] for entry in state["publications"]], [second])
                merged = next(entry for entry in state["history"] if entry["id"] == first)
                self.assertEqual(merged["publication"]["pr_number"], 77)
                queue.poll(root, path, state, force=True)
                self.assertEqual(len(spawned), 2)
                self.assertEqual(spawned[1][spawned[1].index("--state-dir") + 1],
                                 str((root / "publishing" / second).resolve()))
                # A publication that died is tried again once the interval passed.
                state["publications"][0]["last_attempt_at"] = "2026-01-01T00:00:00Z"
                queue.poll(root, path, state, force=True)
                self.assertEqual(len(spawned), 3)
                self.assertEqual(state["publications"][0]["attempts"], 2)
            # While its publisher holds the lock, nothing is started beside it.
            state["publications"][0]["last_attempt_at"] = "2026-01-01T00:00:00Z"
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=True):
                queue.poll(root, path, state, force=True)
            self.assertEqual(len(spawned), 3)

    def test_the_spawned_command_is_the_publish_command_on_the_handed_off_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / ".git").mkdir()
            path = root / "scheduler-state.json"
            state = self.frozen_state(root)
            ident = state["current"]["id"]
            scheduler.hand_off_publication(root, path, state)
            spawned = []
            queue = scheduler.PublicationQueue(
                repo=root, machine="m", agent="a", publish=True,
                spawn=lambda command, log: spawned.append(command))
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                queue.poll(root, path, state, force=True)
            published = []

            def publish(child_root, child_path, child, **kwargs):
                # This child has no next batch to use a prebuilt binary.
                self.assertFalse(kwargs.get("speculate", False))
                published.append((child_root, child["current"]["id"], kwargs["machine"]))
                child["current"]["phase"] = "published"
                child["current"]["publication"] = {"stage": "merged", "pr_number": 5}
                scheduler.atomic_json(child_path, child)

            with mock.patch.object(scheduler, "publish_batch", side_effect=publish), \
                    mock.patch.object(scheduler, "checkpoint_progress"):
                self.assertEqual(scheduler.main(spawned[0][2:]), 0)
            self.assertEqual(published, [((root / "publishing" / ident).resolve(), ident, "m")])
            queue.poll(root, path, state, force=True)
            self.assertEqual(state["publications"], [])

    def test_without_publication_the_handed_off_batch_waits_for_a_manual_publish(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = self.frozen_state(root)
            ident = state["current"]["id"]
            outcome = scheduler.tick(root, path, state, repo=root, jobs=1, machine="m",
                                     agent="a", publish=False, overlap=True)
            self.assertEqual(outcome, "handed_off")
            spawned = []
            queue = scheduler.PublicationQueue(
                repo=root, machine="m", agent="a", publish=False,
                spawn=lambda command, log: spawned.append(command))
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                queue.poll(root, path, state, force=True)
            self.assertEqual(spawned, [])
            self.assertEqual([entry["batch"] for entry in state["publications"]], [ident])

    def complete_state(self, root: Path, *, seed: int = 4_000, goal: int = 2,
                       deadline_at=None) -> dict:
        """A batch at its boundary whose analysis has not run."""
        state = scheduler.new_state(seed, goal, deadline_at=deadline_at,
                                    next_goal_games=goal if deadline_at else None)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        reservation.update({"launch_state": "finished", "returncode": 0})
        batch = state["current"]
        complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                      target_games=goal, complete_games=goal)
        batch["source"] = dict(self.SOURCE)
        scheduler.atomic_json(root / "scheduler-state.json", state)
        return state

    def test_a_complete_batch_is_handed_off_before_its_analysis(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.complete_state(root)
            ident = state["current"]["id"]
            spawned = []
            queue = scheduler.PublicationQueue(
                repo=root, machine="m", agent="a", publish=True,
                spawn=lambda command, log: spawned.append(command))
            with mock.patch.object(scheduler, "freeze_analysis") as freeze, \
                    mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                self.assertEqual(self.tick(root, state, publications=queue), "handed_off")
            freeze.assert_not_called()
            self.assertEqual(state["current"]["phase"], "running")
            self.assertNotEqual(state["current"]["id"], ident)
            self.assertEqual(state["history"][-1]["complete_games"], 2)
            child = scheduler.read_state(root / "publishing" / ident)
            self.assertEqual(child["current"]["phase"], "running")
            self.assertIsNotNone(child["current"]["completed_at"])
            # The handed-off batch is analysed, then published, by the one
            # command that does both and never plays a game.
            self.assertEqual(len(spawned), 1)
            self.assertEqual(spawned[0][2:6], ["run", "--stop-after-publish", "--jobs", "1"])

    def test_the_handed_off_publication_runs_through_the_daemons_entry_point(self):
        """A wrapper that patches this module patches its children too."""
        scheduler_file = str(Path(scheduler.__file__).resolve())
        self.assertEqual(str(scheduler.CHILD_ENTRYPOINT), scheduler_file)
        for entry in (None, Path("/hosts/own/floor_publish.py")):
            with self.subTest(entry=entry), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state = self.complete_state(root)
                spawned = []
                queue = scheduler.PublicationQueue(
                    repo=root, machine="m", agent="a", publish=True,
                    spawn=lambda command, log: spawned.append(command))
                from contextlib import nullcontext
                patched = (mock.patch.object(scheduler, "CHILD_ENTRYPOINT", entry)
                           if entry is not None else nullcontext())
                with patched, mock.patch.object(scheduler, "freeze_analysis"), \
                        mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                    self.assertEqual(self.tick(root, state, publications=queue), "handed_off")
                self.assertEqual(spawned[0][:2], [sys.executable, str(entry) if entry else scheduler_file])
                self.assertEqual(spawned[0][2:6], ["run", "--stop-after-publish", "--jobs", "1"])

    def test_the_handed_off_run_analyses_publishes_and_stops(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / ".git").mkdir()
            path = root / "scheduler-state.json"
            state = self.complete_state(root)
            ident = state["current"]["id"]
            spawned = []
            queue = scheduler.PublicationQueue(
                repo=root, machine="m", agent="a", publish=True,
                spawn=lambda command, log: spawned.append(command))
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                scheduler.hand_off_publication(root, path, state)
                queue.poll(root, path, state, force=True)
            steps = []

            def freeze(child_root, child, *, state_pathname=None):
                steps.append(("analysed", child["current"]["id"]))
                child["current"]["phase"] = "frozen"

            def publish(child_root, child_path, child, **kwargs):
                steps.append(("published", child["current"]["id"]))
                child["current"]["phase"] = "published"
                child["current"]["publication"] = {"stage": "merged", "pr_number": 9}
                scheduler.atomic_json(child_path, child)

            with mock.patch.object(scheduler, "freeze_analysis", side_effect=freeze), \
                    mock.patch.object(scheduler, "publish_batch", side_effect=publish), \
                    mock.patch.object(scheduler, "ensure_source",
                                      side_effect=AssertionError("built a source")), \
                    mock.patch.object(scheduler, "run_segment",
                                      side_effect=AssertionError("played a game")), \
                    mock.patch.object(scheduler, "checkpoint_progress"):
                self.assertEqual(scheduler.main(spawned[0][2:]), 0)
            self.assertEqual(steps, [("analysed", ident), ("published", ident)])
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                queue.poll(root, path, state, force=True)
            self.assertEqual(state["publications"], [])
            self.assertEqual(state["history"][-1]["publication"]["pr_number"], 9)

    def test_an_unfinished_batch_is_never_handed_off(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = scheduler.new_state(5_000, 2)
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            reservation.update({"launch_state": "finished", "returncode": 0})
            batch = state["current"]
            batch["source"] = dict(self.SOURCE)
            complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                          target_games=2, complete_games=1)
            scheduler.atomic_json(path, state)
            with self.assertRaisesRegex(scheduler.SchedulerError, "boundary"):
                scheduler.hand_off_publication(root, path, state)
            complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                          target_games=2, complete_games=2)
            reservation.update({"launch_state": "running", "returncode": None, "pid": 1})
            with self.assertRaisesRegex(scheduler.SchedulerError, "live segment"):
                scheduler.hand_off_publication(root, path, state)
            self.assertFalse((root / "publishing").exists())
            self.assertEqual(state["current"]["id"], batch["id"])
            self.assertTrue((root / batch["rows"]).exists())

    def test_a_batch_with_a_deadline_is_analysed_before_its_hand_off(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            later = dt.datetime.now(dt.timezone.utc) + dt.timedelta(days=1)
            state = self.complete_state(root, deadline_at=later)
            ident = state["current"]["id"]
            with mock.patch.object(scheduler, "freeze_analysis") as freeze:
                self.assertEqual(self.tick(root, state), "frozen")
            freeze.assert_called_once()
            self.assertEqual(state["current"]["id"], ident)
            self.assertFalse((root / "publishing").exists())

    def test_a_late_cut_does_not_stop_the_successor_before_its_first_game(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = self.complete_state(root)
            ident = state["current"]["id"]
            # The last game finished between the poll for a cut and hand-off.
            scheduler.write_cut_request(root, deadline_at=dt.datetime.now(dt.timezone.utc))
            scheduler.refresh_status(root, state)
            scheduler.hand_off_publication(root, path, state)
            restarted = scheduler.read_state(root)
            self.assertNotEqual(restarted["current"]["id"], ident)
            before = path.read_bytes()
            self.assertIsNone(scheduler.adopt_cut_request(root, path, restarted))
            self.assertEqual(path.read_bytes(), before)
            self.assertNotIn("deadline", restarted["current"])
            self.assertFalse(scheduler.cut_request_path(root).exists())
            [rejected] = root.glob("cut-request.rejected-*.json")
            record = json.loads(rejected.read_text(encoding="utf-8"))
            self.assertIn(ident, record["rejected"])
            self.assertEqual(json.loads(record["request"])["batch_id"], ident)

    def test_a_second_cut_cannot_replace_a_sealed_snapshot_before_hand_off(self):
        from contextlib import redirect_stderr
        import io
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            past = dt.datetime.now(dt.timezone.utc) - dt.timedelta(seconds=10)
            state = self.complete_state(root, deadline_at=past)
            scheduler.seal_deadline_cutoff(root, path, state, analyze=False)
            state = scheduler.read_state(root)
            before = path.read_bytes()
            self.assertEqual(state["current"]["phase"], "running")
            errors = io.StringIO()
            with redirect_stderr(errors):
                self.assertEqual(scheduler.main(["cut", "--state-dir", str(root)]), 2)
            self.assertIn("sealed", errors.getvalue())
            self.assertFalse(scheduler.cut_request_path(root).exists())
            # A request may already be on disk when the daemon restarts.
            scheduler.write_cut_request(root, deadline_at=past)
            self.assertIsNone(scheduler.adopt_cut_request(root, path, state))
            self.assertEqual(path.read_bytes(), before)
            scheduler.check_ready_to_hand_off(state["current"])
            self.assertEqual(state, scheduler.read_state(root))
            self.assertEqual(len(list(root.glob("cut-request.rejected-*.json"))), 1)

    def test_a_sealed_deadline_is_handed_off_before_analysis(self):
        for resume_sealed in (False, True):
            with self.subTest(resume_sealed=resume_sealed), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                path = root / "scheduler-state.json"
                state = scheduler.new_state(
                    6_000, 100,
                    deadline_at=dt.datetime.now(dt.timezone.utc) - dt.timedelta(seconds=10),
                    next_goal_games=3_000,
                )
                batch = state["current"]
                batch["source"] = dict(self.SOURCE)
                reservation = scheduler.reserve_segment(state, scheduler.empty_status())
                reservation.update(launch_state="finished", returncode=0)
                raw = root / batch["rows"]
                complete_rows(raw, seed_first=6_000, target_games=100, complete_games=2)
                raw.write_bytes(raw.read_bytes() + b'{"kind":"game","seed":6002,"arm":0,"seat":0')
                raw_hash = scheduler.sha256_file(raw)
                ident = batch["id"]
                if resume_sealed:
                    scheduler.seal_deadline_cutoff(root, path, state, analyze=False)
                    state = scheduler.read_state(root)
                spawned = []
                queue = scheduler.PublicationQueue(
                    repo=root, machine="m", agent="a", publish=True,
                    spawn=lambda command, log: spawned.append(command))

                with mock.patch.object(scheduler, "freeze_analysis") as freeze, \
                        mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                    self.assertEqual(self.tick(root, state, publications=queue), "handed_off")
                freeze.assert_not_called()
                self.assertEqual(state["goal_completed_games"], 3_000)
                self.assertEqual(state["next_seed"], 6_100)
                self.assertEqual(state["current"]["phase"], "running")
                child_root = root / "publishing" / ident
                child = scheduler.load_state(
                    child_root / "scheduler-state.json", seed_floor=None, goal_games=2)
                deadline = child["current"]["deadline"]
                self.assertEqual(deadline["raw_rows_sha256"], raw_hash)
                self.assertEqual(deadline["original_goal_completed_games"], 100)
                self.assertEqual(deadline["dropped_trailing_records"], 1)
                self.assertEqual(child["current"]["completed_at"], deadline["cutoff_at"])
                self.assertEqual(scheduler.refresh_status(child_root, child)["complete_games"], 2)
                self.assertEqual(len(spawned), 1)
                self.assertEqual(spawned[0][2:6], ["run", "--stop-after-publish", "--jobs", "1"])
                self.assertEqual(spawned[0][spawned[0].index("--goal-games") + 1], "2")

                with mock.patch.object(scheduler, "freeze_analysis") as freeze, \
                        mock.patch.object(scheduler, "run_segment") as run:
                    self.assertEqual(scheduler.tick(
                        child_root, child_root / "scheduler-state.json", child,
                        repo=root, jobs=1, machine="m", agent="a", publish=True), "frozen")
                freeze.assert_called_once()
                run.assert_not_called()

    def test_a_shortened_deadline_snapshot_cannot_launch_games(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = self.complete_state(
                root, deadline_at=dt.datetime.now(dt.timezone.utc) - dt.timedelta(seconds=10))
            scheduler.seal_deadline_cutoff(root, path, state, analyze=False)
            complete_rows(scheduler.rows_path(root, state["current"]), seed_first=4_000,
                          target_games=2, complete_games=1)
            with mock.patch.object(scheduler, "ensure_source") as source:
                with self.assertRaisesRegex(scheduler.SchedulerError, "no longer matches"):
                    self.tick(root, state)
            source.assert_not_called()

    def test_a_crash_after_the_move_keeps_the_batch_counts(self):
        for label, make, overlap in (("frozen", self.frozen_state, True),
                                     ("complete", self.complete_state, True),
                                     ("restarted without the flag", self.frozen_state, False)):
            with self.subTest(label), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                path = root / "scheduler-state.json"
                state = make(root)
                ident = state["current"]["id"]
                real = scheduler.atomic_json

                def lose_power_on_the_parent(target, value):
                    if Path(target) == path:
                        raise OSError("power cut")
                    real(target, value)

                with mock.patch.object(scheduler, "atomic_json",
                                       side_effect=lose_power_on_the_parent), \
                        self.assertRaises(OSError):
                    scheduler.hand_off_publication(root, path, state)
                # The rows left; the parent's own state still names the batch.
                self.assertFalse((root / "batches" / ident).exists())
                state = scheduler.read_state(root)
                self.assertEqual(state["current"]["id"], ident)
                with mock.patch.object(scheduler, "publish_batch",
                                       side_effect=AssertionError("published in place")), \
                        mock.patch.object(scheduler, "freeze_analysis",
                                          side_effect=AssertionError("analysed in place")):
                    outcome = scheduler.tick(root, path, state, repo=root, jobs=1, machine="m",
                                             agent="a", publish=True, overlap=overlap)
                self.assertEqual(outcome, "handed_off")
                closed = state["history"][-1]
                self.assertEqual((closed["id"], closed["complete_games"], closed["wins"]),
                                 (ident, 2, 2))
                self.assertEqual([entry["batch"] for entry in state["publications"]], [ident])
                self.assertEqual(scheduler.read_state(root)["history"][-1]["complete_games"], 2)

    def test_a_blocked_publication_waits_for_its_operator(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = self.frozen_state(root)
            scheduler.hand_off_publication(root, path, state)
            child_root = root / state["publications"][0]["state_dir"]
            child = scheduler.read_state(child_root)
            child["current"]["phase"] = "blocked"
            scheduler.atomic_json(child_root / "scheduler-state.json", child)
            spawned = []
            queue = scheduler.PublicationQueue(
                repo=root, machine="m", agent="a", publish=True,
                spawn=lambda command, log: spawned.append(command))
            with mock.patch.object(scheduler, "scheduler_is_running", return_value=False):
                queue.poll(root, path, state, force=True)
            self.assertEqual(spawned, [])
            self.assertEqual(scheduler.status_report(root, state)["publications"][0]["phase"],
                             "blocked")

    def test_a_cut_batch_hands_its_successor_the_deadline_goal(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.frozen_state(root, goal=2)
            OperatorCommands.consumed_cut_deadline(state["current"])
            state["current"]["deadline"]["next_goal_completed_games"] = 50
            scheduler.validate_state(state)
            scheduler.hand_off_publication(root, root / "scheduler-state.json", state)
            self.assertEqual(state["goal_completed_games"], 50)
            self.assertEqual(state["current"]["goal_completed_games"], 50)
            self.assertNotIn("deadline", state["current"])
            child = scheduler.read_state(root / state["publications"][0]["state_dir"])
            self.assertEqual(child["goal_completed_games"], 2)

    def test_status_lists_each_handed_off_publication(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.frozen_state(root)
            ident = state["current"]["id"]
            scheduler.hand_off_publication(root, root / "scheduler-state.json", state)
            report = scheduler.status_report(root, state)
            self.assertEqual(len(report["publications"]), 1)
            item = report["publications"][0]
            self.assertEqual((item["batch"], item["phase"], item["stage"], item["complete_games"]),
                             (ident, "frozen", "not_started", 2))
            self.assertFalse(item["publisher_running"])

    def test_the_flag_starts_successors_so_it_refuses_stop_after_publish(self):
        import io
        from contextlib import redirect_stderr
        with redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            scheduler.main(["run", "--state-dir", "/nowhere", "--repo", "/nowhere",
                            "--goal-games", "1", "--overlap-publication", "--stop-after-publish"])


class PrebuiltSource(unittest.TestCase):
    """--overlap-publication builds the next batch's source before its boundary."""

    COMMIT = "c" * 40

    def prebuilt(self, root: Path, **changes) -> Path:
        worktree = root / "sources" / self.COMMIT
        binary = worktree / "target" / "release" / "gene_screen"
        binary.parent.mkdir(parents=True, exist_ok=True)
        binary.write_bytes(b"prebuilt binary")
        record = {"schema": scheduler.PREBUILT_SOURCE_SCHEMA, "prepared_at": scheduler.utc_now(),
                  "commit": self.COMMIT, "worktree": str(worktree), "binary": str(binary),
                  "binary_sha256": scheduler.sha256_file(binary), "build": "pgo", **changes}
        path = root / scheduler.PREBUILT_SOURCE_NAME
        scheduler.atomic_json(path, record)
        return path

    def git(self, head: str | None = None, dirty: str = ""):
        def git_output(_repo, *args):
            if args == ("rev-parse", "HEAD"):
                return head or self.COMMIT
            if args == ("status", "--porcelain"):
                return dirty
            self.fail(f"unexpected git command {args}")
        return mock.patch.object(scheduler, "git_output", side_effect=git_output)

    def test_a_ready_prebuilt_source_is_adopted_once(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            record = self.prebuilt(root)
            state = scheduler.new_state(100, 1)
            with self.git(), mock.patch.object(
                    scheduler, "prepare_source", side_effect=AssertionError("built again")):
                source = scheduler.ensure_source(root, state, root / "repo", prebuilt=True)
            self.assertEqual(source["commit"], self.COMMIT)
            pinned = state["current"]["source"]
            self.assertEqual((pinned["build"], pinned["commit"]), ("pgo", self.COMMIT))
            self.assertIn("prepared_at", pinned)
            self.assertFalse(record.exists())
            # The next batch finds nothing to adopt and builds its own.
            built = {"commit": "d" * 40, "worktree": "/w", "binary": "/w/b",
                     "binary_sha256": "e" * 64, "build": "plain"}
            following = scheduler.new_state(200, 1)
            with mock.patch.object(scheduler, "prepare_source", return_value=built) as prepare:
                scheduler.ensure_source(root, following, root / "repo", prebuilt=True)
            prepare.assert_called_once()
            self.assertEqual(following["current"]["source"], built)

    def test_a_prebuilt_source_that_fails_a_check_is_dropped_and_built_here(self):
        stale = (dt.datetime.now(dt.timezone.utc)
                 - dt.timedelta(seconds=scheduler.PREBUILT_MAX_AGE_SECONDS + 60))
        cases = {
            "too old": ({"prepared_at": scheduler.utc_timestamp(stale)}, {}),
            "binary changed": ({"binary_sha256": "0" * 64}, {}),
            "worktree moved": ({}, {"head": "f" * 40}),
            "worktree dirty": ({}, {"dirty": " M src/lib.rs"}),
            "wrong schema": ({"schema": "something/v0"}, {}),
        }
        built = {"commit": "d" * 40, "worktree": "/w", "binary": "/w/b",
                 "binary_sha256": "e" * 64, "build": "plain"}
        for name, (changes, git) in cases.items():
            with self.subTest(name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                record = self.prebuilt(root, **changes)
                state = scheduler.new_state(100, 1)
                with self.git(**git), \
                        mock.patch.object(scheduler, "prepare_source", return_value=built) as prepare:
                    scheduler.ensure_source(root, state, root / "repo", prebuilt=True)
                prepare.assert_called_once()
                self.assertEqual(state["current"]["source"]["commit"], "d" * 40)
                self.assertFalse(record.exists())

    def test_a_serial_run_never_adopts_a_prebuilt_source(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            record = self.prebuilt(root)
            built = {"commit": "d" * 40, "worktree": "/w", "binary": "/w/b",
                     "binary_sha256": "e" * 64, "build": "plain"}
            state = scheduler.new_state(100, 1)
            with mock.patch.object(scheduler, "prepare_source", return_value=built):
                scheduler.ensure_source(root, state, root / "repo")
            self.assertEqual(state["current"]["source"]["commit"], "d" * 40)
            self.assertTrue(record.exists())

    def test_the_boundary_waits_for_a_prebuild_still_running(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            held = {"polls": 0}

            def lock_is_held(_path):
                held["polls"] += 1
                if held["polls"] == 3:
                    self.prebuilt(root)
                return held["polls"] < 3

            state = scheduler.new_state(100, 1)
            with mock.patch.object(scheduler, "lock_is_held", side_effect=lock_is_held), \
                    mock.patch.object(scheduler.time, "sleep") as sleep, self.git(), \
                    mock.patch.object(scheduler, "prepare_source",
                                      side_effect=AssertionError("built beside the prebuild")):
                scheduler.ensure_source(root, state, root / "repo", prebuilt=True)
            self.assertEqual(state["current"]["source"]["commit"], self.COMMIT)
            self.assertEqual(sleep.call_count, 1)
            # One that runs past the wait is left to finish; the boundary builds its own.
            built = {"commit": "d" * 40, "worktree": "/w", "binary": "/w/b",
                     "binary_sha256": "e" * 64, "build": "plain"}
            later = scheduler.new_state(200, 1)
            with mock.patch.object(scheduler, "lock_is_held", return_value=True), \
                    mock.patch.object(scheduler, "PREBUILD_WAIT_SECONDS", 0.0), \
                    mock.patch.object(scheduler.time, "sleep"), \
                    mock.patch.object(scheduler, "prepare_source", return_value=built) as prepare:
                scheduler.ensure_source(root, later, root / "repo", prebuilt=True)
            prepare.assert_called_once()

    def test_prebuild_records_its_source_and_never_runs_twice_at_once(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            built = {"commit": self.COMMIT, "worktree": "/w", "binary": "/w/b",
                     "binary_sha256": "e" * 64, "build": "pgo"}
            import fcntl
            with (root / scheduler.PREBUILD_LOCK_NAME).open("a+") as lock:
                fcntl.flock(lock.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
                with mock.patch.object(scheduler, "prepare_source") as prepare:
                    self.assertEqual(scheduler.run_prebuild(root, root), 0)
                prepare.assert_not_called()
            with mock.patch.object(scheduler, "prepare_source", return_value=built) as prepare, \
                    mock.patch.object(scheduler, "enter_background", return_value=True), \
                    mock.patch.object(scheduler.os, "nice") as nice:
                self.assertEqual(scheduler.main(["prebuild", "--state-dir", str(root),
                                                 "--repo", str(root), "--jobs", "7"]), 0)
            self.assertEqual(prepare.call_args.kwargs["build_jobs"], 7)
            # In darwin-background it is not niced as well; its lock names it.
            nice.assert_not_called()
            self.assertEqual((root / scheduler.PREBUILD_LOCK_NAME).read_text().strip(),
                             str(os.getpid()))
            record = json.loads((root / scheduler.PREBUILT_SOURCE_NAME).read_text())
            self.assertEqual((record["schema"], record["commit"], record["build"]),
                             (scheduler.PREBUILT_SOURCE_SCHEMA, self.COMMIT, "pgo"))

    def test_a_prebuild_off_darwin_background_is_niced(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            built = {"commit": self.COMMIT, "worktree": "/w", "binary": "/w/b",
                     "binary_sha256": "e" * 64, "build": "pgo"}
            with mock.patch.object(scheduler, "prepare_source", return_value=built), \
                    mock.patch.object(scheduler, "enter_background", return_value=False), \
                    mock.patch.object(scheduler.os, "nice") as nice:
                self.assertEqual(scheduler.run_prebuild(root, root), 0)
            nice.assert_called_once_with(scheduler.PREBUILD_NICENESS)

    def test_entering_the_background_is_taskpolicy_on_this_process(self):
        done = subprocess.CompletedProcess([], 0)
        with mock.patch.object(scheduler.sys, "platform", "darwin"), \
                mock.patch.object(scheduler.subprocess, "run", return_value=done) as run:
            self.assertTrue(scheduler.enter_background())
        self.assertEqual(run.call_args.args[0],
                         ["/usr/sbin/taskpolicy", "-b", "-p", str(os.getpid())])
        with mock.patch.object(scheduler.sys, "platform", "darwin"), \
                mock.patch.object(scheduler.subprocess, "run",
                                  return_value=subprocess.CompletedProcess([], 1)):
            self.assertFalse(scheduler.enter_background())
        with mock.patch.object(scheduler.sys, "platform", "linux"), \
                mock.patch.object(scheduler.subprocess, "run") as run:
            self.assertFalse(scheduler.enter_background())
        run.assert_not_called()

    def test_the_boundary_lifts_only_a_prebuild_out_of_the_background(self):
        with tempfile.TemporaryDirectory() as temporary:
            lock = Path(temporary) / scheduler.PREBUILD_LOCK_NAME
            lock.write_text("4242\n")

            def answers(command_line):
                def run(command, **_kwargs):
                    if command[0] == "/bin/ps":
                        self.assertEqual(command[-1], "4242")
                        return subprocess.CompletedProcess(command, 0, command_line, "")
                    self.assertEqual(command, ["/usr/bin/pgrep", "-g", "4242"])
                    return subprocess.CompletedProcess(command, 0, "4242\n4250\n4251\n", "")
                return run

            prebuild = "python3 tools/continuous_batch_scheduler.py prebuild --state-dir /s\n"
            with mock.patch.object(scheduler.sys, "platform", "darwin"), \
                    mock.patch.object(scheduler.subprocess, "run", side_effect=answers(prebuild)), \
                    mock.patch.object(scheduler, "lift_from_background") as lift:
                self.assertEqual(scheduler.lift_prebuild_from_background(lock), 3)
            self.assertEqual([call.args[0] for call in lift.call_args_list], [4242, 4250, 4251])
            # A reused pid is somebody else's process; an unreadable lock names nobody.
            with mock.patch.object(scheduler.sys, "platform", "darwin"), \
                    mock.patch.object(scheduler.subprocess, "run",
                                      side_effect=answers("/usr/bin/some-editor\n")), \
                    mock.patch.object(scheduler, "lift_from_background") as lift:
                self.assertEqual(scheduler.lift_prebuild_from_background(lock), 0)
                lock.write_text("")
                self.assertEqual(scheduler.lift_prebuild_from_background(lock), 0)
            lift.assert_not_called()
            with mock.patch.object(scheduler.sys, "platform", "linux"), \
                    mock.patch.object(scheduler.subprocess, "run") as run:
                self.assertEqual(scheduler.lift_prebuild_from_background(lock), 0)
            run.assert_not_called()

    def test_a_boundary_waiting_on_the_prebuild_lifts_it_on_every_poll(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            held = {"polls": 0}

            def lock_is_held(_path):
                held["polls"] += 1
                if held["polls"] == 4:
                    self.prebuilt(root)
                return held["polls"] < 4

            state = scheduler.new_state(100, 1)
            with mock.patch.object(scheduler, "lock_is_held", side_effect=lock_is_held), \
                    mock.patch.object(scheduler, "lift_prebuild_from_background",
                                      return_value=2) as lift, \
                    mock.patch.object(scheduler.time, "sleep"), self.git(), \
                    mock.patch("builtins.print") as printed, \
                    mock.patch.object(scheduler, "prepare_source",
                                      side_effect=AssertionError("built beside the prebuild")):
                scheduler.ensure_source(root, state, root / "repo", prebuilt=True)
            self.assertEqual(state["current"]["source"]["commit"], self.COMMIT)
            self.assertEqual(lift.call_count, 2)
            lines = [" ".join(map(str, call.args)) for call in printed.call_args_list]
            self.assertEqual(sum("lifted the prebuild" in line for line in lines), 1)

    @staticmethod
    def playing(complete: int, goal: int, minutes: float) -> dict:
        state = scheduler.new_state(1_000, goal)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        started = dt.datetime.now(dt.timezone.utc) - dt.timedelta(minutes=minutes)
        reservation.update({"launch_state": "running", "pid": 1,
                            "started_at": scheduler.utc_timestamp(started),
                            "complete_games_at_start": 0})
        state["current"]["complete_games"] = complete
        return state

    def test_only_an_overlapped_tick_offers_the_prebuilt_source(self):
        for overlap in (False, True):
            with self.subTest(overlap=overlap), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state = scheduler.new_state(100, 1)
                path = root / "scheduler-state.json"
                scheduler.atomic_json(path, state)
                with mock.patch.object(scheduler, "ensure_source",
                                       side_effect=scheduler.SchedulerError("stop here")) as ensure:
                    with self.assertRaises(scheduler.SchedulerError):
                        scheduler.tick(root, path, state, repo=root, jobs=3, machine="m",
                                       agent="a", publish=True, overlap=overlap)
                self.assertEqual(ensure.call_args.kwargs,
                                 {"build_jobs": 3, "prebuilt": overlap, "speculative": False})

    def test_the_prebuild_starts_once_a_batch_when_its_boundary_is_near(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            spawned = []
            builder = scheduler.Prebuilder(repo=root, build_jobs=14,
                                           spawn=lambda command, log: spawned.append(command))
            # 100 of 1,000 games in an hour: nine hours out.
            far = self.playing(100, 1_000, 60)
            self.assertIsNone(builder.poll(root, far))
            # 950 in an hour: about three minutes out.
            near = self.playing(950, 1_000, 60)
            self.assertIsNotNone(builder.poll(root, near))
            self.assertEqual(spawned[0][2:3] + spawned[0][-2:], ["prebuild", "--jobs", "14"])
            self.assertEqual(spawned[0][:2], [sys.executable, str(Path(scheduler.__file__).resolve())])
            self.assertIsNone(builder.poll(root, near))
            self.assertEqual(len(spawned), 1)

    def test_a_prebuild_that_left_nothing_ready_is_tried_again(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            clock = {"now": 100.0}
            held = {"lock": False}
            builder = scheduler.Prebuilder(repo=root, build_jobs=None, spawn=mock.Mock())
            near = self.playing(800, 1_000, 60)
            with mock.patch.object(scheduler, "lock_is_held", side_effect=lambda _path: held["lock"]), \
                    mock.patch.object(scheduler, "lift_prebuild_from_background", return_value=0), \
                    mock.patch.object(scheduler.time, "monotonic", side_effect=lambda: clock["now"]), \
                    mock.patch("builtins.print"):
                self.assertNotIn("again", builder.poll(root, near))
                # Not at once: it may still be on its way to the lock.
                clock["now"] += scheduler.PREBUILD_RETRY_SECONDS - 1
                self.assertIsNone(builder.poll(root, near))
                # Not while it runs, either.
                clock["now"] += 1
                held["lock"] = True
                self.assertIsNone(builder.poll(root, near))
                held["lock"] = False
                self.assertIn("prebuild_started again", builder.poll(root, near))
                self.assertEqual(builder.spawn.call_count, 2)
                # A source that stands ready is the end of it.
                scheduler.atomic_json(root / scheduler.PREBUILT_SOURCE_NAME,
                                      {"prepared_at": scheduler.utc_now()})
                clock["now"] += scheduler.PREBUILD_RETRY_SECONDS
                self.assertIsNone(builder.poll(root, near))
                self.assertEqual(builder.spawn.call_count, 2)

    def test_a_prebuild_still_running_near_its_boundary_is_lifted_while_the_games_play(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            clock = {"now": 100.0}
            held = {"lock": True}
            with mock.patch.object(scheduler, "lock_is_held", side_effect=lambda _path: held["lock"]), \
                    mock.patch.object(scheduler, "lift_prebuild_from_background",
                                      return_value=3) as lift, \
                    mock.patch.object(scheduler.time, "monotonic", side_effect=lambda: clock["now"]), \
                    mock.patch("builtins.print") as printed:
                # A daemon restarted under a running prebuild lifts it as well.
                builder = scheduler.Prebuilder(repo=root, build_jobs=None, spawn=mock.Mock())
                # 600 of 1,000 games in an hour: forty minutes out.
                self.assertIsNone(builder.poll(root, self.playing(600, 1_000, 60)))
                lift.assert_not_called()
                # 800 in an hour: fifteen minutes out.
                near = self.playing(800, 1_000, 60)
                builder.poll(root, near)
                builder.poll(root, near)
                self.assertEqual(lift.call_count, 1)
                clock["now"] += scheduler.PREBUILD_LIFT_POLL_SECONDS
                builder.poll(root, near)
                self.assertEqual(lift.call_count, 2)
                # Finished: there is nothing left to lift.
                held["lock"] = False
                scheduler.atomic_json(root / scheduler.PREBUILT_SOURCE_NAME,
                                      {"prepared_at": scheduler.utc_now()})
                clock["now"] += scheduler.PREBUILD_LIFT_POLL_SECONDS
                builder.poll(root, near)
                self.assertEqual(lift.call_count, 2)
                builder.spawn.assert_not_called()
            lines = [" ".join(map(str, call.args)) for call in printed.call_args_list]
            self.assertEqual(sum("lifted the prebuild" in line for line in lines), 1)

    def test_a_boundary_that_waited_starts_the_next_prebuild_earlier(self):
        with tempfile.TemporaryDirectory() as temporary, mock.patch("builtins.print"):
            root = Path(temporary)
            learned, learn = scheduler.learned_prebuild_lead, scheduler.learn_prebuild_lead
            self.assertEqual(learned(root), 3_600.0)
            # Fourteen minutes of idle workers was forty-two in the background.
            self.assertEqual(learn(root, waited=840.0, ready_for=0.0), 6_120.0)
            self.assertEqual(learned(root), 6_120.0)
            # A boundary an hour and a half out is now inside the lead.
            spawned = []
            builder = scheduler.Prebuilder(repo=root, build_jobs=None,
                                           spawn=lambda command, log: spawned.append(command))
            self.assertIsNotNone(builder.poll(root, self.playing(400, 1_000, 60)))
            # Ready within the margin, it is right; ready long before, it gives
            # half the excess back, and never falls below the floor.
            self.assertEqual(learn(root, waited=0.0, ready_for=600.0), 6_120.0)
            self.assertEqual(learn(root, waited=0.0, ready_for=2_100.0), 5_520.0)
            self.assertEqual(learn(root, waited=0.0, ready_for=36_000.0), 3_600.0)
            self.assertEqual(learn(root, waited=3_600.0, ready_for=0.0),
                             scheduler.PREBUILD_LEAD_MAX_SECONDS)
            for unreadable in ("", "[]", '{"lead_seconds": true}', '{"lead_seconds": "9"}'):
                (root / scheduler.PREBUILD_LEAD_NAME).write_text(unreadable, encoding="utf-8")
                self.assertEqual(learned(root), 3_600.0)

    def test_the_boundary_records_the_lead_it_needed(self):
        with tempfile.TemporaryDirectory() as temporary, mock.patch("builtins.print"), self.git():
            root = Path(temporary)
            held = iter([True, True, False])
            clock = iter([0.0, 0.0, 840.0])
            self.prebuilt(root)
            with mock.patch.object(scheduler, "lock_is_held", side_effect=lambda _path: next(held)), \
                    mock.patch.object(scheduler, "lift_prebuild_from_background", return_value=0), \
                    mock.patch.object(scheduler.time, "monotonic", side_effect=lambda: next(clock)), \
                    mock.patch.object(scheduler.time, "sleep"):
                self.assertIsNotNone(scheduler.adopt_prebuilt_source(root))
            self.assertEqual(scheduler.learned_prebuild_lead(root), 6_120.0)

    def test_a_wrappers_prebuild_runs_through_the_wrapper(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            spawned = []
            builder = scheduler.Prebuilder(repo=root, build_jobs=14,
                                           spawn=lambda command, log: spawned.append(command))
            wrapper = Path("/hosts/own/floor_publish.py")
            with mock.patch.object(scheduler, "CHILD_ENTRYPOINT", wrapper):
                self.assertIsNotNone(builder.poll(root, self.playing(950, 1_000, 60)))
            self.assertEqual(spawned[0][:3], [sys.executable, str(wrapper), "prebuild"])
            # A fresh prebuilt source, or one still building, starts nothing new.
            other = self.playing(990, 1_000, 60)
            self.prebuilt(root)
            self.assertIsNone(builder.poll(root, other))
            (root / scheduler.PREBUILT_SOURCE_NAME).unlink()
            with mock.patch.object(scheduler, "lock_is_held", return_value=True):
                self.assertIsNone(builder.poll(root, other))
            self.assertIsNotNone(builder.poll(root, other))
            self.assertEqual(len(spawned), 2)

    def test_status_eta_is_the_prebuild_eta(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = self.playing(0, 1_000, 60)
            batch = state["current"]
            complete_rows(root / batch["rows"], seed_first=batch["reservations"][0]["seed_first"],
                          target_games=1_000, complete_games=500)
            report = scheduler.status_report(root, state)
            self.assertAlmostEqual(report["games_per_hour"], 500.0, delta=1.0)
            eta = scheduler.parse_utc_timestamp(report["eta_at"], name="eta")
            self.assertAlmostEqual(
                (eta - dt.datetime.now(dt.timezone.utc)).total_seconds(),
                scheduler.boundary_eta_seconds(batch, complete=500), delta=5)


class RecentPace(unittest.TestCase):
    """The daemon reports its recent pace, not only the segment's average."""

    def meter(self):
        clock = {"now": 1_000_000.0}
        meter = scheduler.PaceMeter(clock=lambda: clock["now"])
        return meter, clock

    def test_the_pace_is_the_last_half_hour_not_the_segment(self):
        meter, clock = self.meter()
        games = 0
        # Held back for an hour (no games), then 30 games a minute for 40 minutes.
        for minute in range(0, 100):
            if minute >= 60:
                games += 30
            meter.note("b", games)
            if minute == 62:
                # Not yet: three minutes of play is not a pace.
                self.assertLess(meter.games_per_hour("b") or 0, 1_000)
            clock["now"] += 60
        self.assertAlmostEqual(meter.games_per_hour("b"), 1_800.0, delta=1.0)
        self.assertIsNone(meter.games_per_hour("other batch"))
        meter.note("next", 0)
        self.assertIsNone(meter.games_per_hour("b"))
        self.assertIsNone(meter.games_per_hour("next"))
        # A new batch's pace is its own: none of its predecessor's samples count.
        clock["now"] += 600
        meter.note("next", 100)
        self.assertAlmostEqual(meter.games_per_hour("next"), 600.0, delta=1.0)

    def test_too_short_or_idle_is_no_pace(self):
        meter, clock = self.meter()
        meter.note("b", 10)
        clock["now"] += scheduler.PACE_MIN_SPAN_SECONDS - 1
        meter.note("b", 20)
        self.assertIsNone(meter.games_per_hour("b"))
        clock["now"] += 600
        meter.note("b", 10)
        self.assertIsNone(meter.games_per_hour("b"))

    def test_the_checkpoint_writes_the_recent_pace_and_status_reads_it(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = PrebuiltSource.playing(0, 3_333, 0)
            ident = state["current"]["id"]
            meter, clock = self.meter()
            reports = iter([0, 900])

            def status_report(_root, _state):
                games = next(reports)
                return {"batch": ident, "phase": "running", "complete_games": games,
                        "complete_seats": games * 6, "goal_completed_games": 3_333,
                        "remaining_games": 3_333 - games, "games_per_hour": 225.0,
                        "eta_at": "2026-12-11T16:52:18Z"}

            with mock.patch.object(scheduler, "_PACE", meter), \
                    mock.patch.object(scheduler, "status_report", side_effect=status_report):
                scheduler.checkpoint_progress(root, root / "scheduler-state.json", state)
                clock["now"] += 1_800
                scheduler.checkpoint_progress(root, root / "scheduler-state.json", state)
            written = json.loads((root / "status.json").read_text())
            self.assertEqual(written["recent_games_per_hour"], 1_800.0)
            eta = scheduler.parse_utc_timestamp(written["recent_eta_at"], name="eta")
            self.assertAlmostEqual((eta - dt.datetime.now(dt.timezone.utc)).total_seconds(),
                                   2_433 * 2.0, delta=10)
            self.assertEqual(scheduler.read_recent_pace(root, ident)["recent_games_per_hour"],
                             1_800.0)
            self.assertEqual(scheduler.read_recent_pace(root, "another batch"), {})
            written["updated_at"] = "2026-01-01T00:00:00Z"
            scheduler.atomic_json(root / "status.json", written)
            self.assertEqual(scheduler.read_recent_pace(root, ident), {})

    def test_status_prints_the_recent_pace_while_the_daemon_runs(self):
        import io
        from contextlib import redirect_stdout
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = PrebuiltSource.playing(0, 1_000, 60)
            batch = state["current"]
            complete_rows(root / batch["rows"], seed_first=batch["reservations"][0]["seed_first"],
                          target_games=1_000, complete_games=100)
            scheduler.atomic_json(root / "status.json", {
                "batch": batch["id"], "updated_at": scheduler.utc_now(),
                "recent_games_per_hour": 1_800.0, "recent_eta_at": "2026-12-11T03:30:00Z"})
            for running, expected in ((True, "1,800.0 games/hour over the last 30 min; "
                                              "boundary ETA 2026-12-11T03:30:00Z; segment average"),
                                      (False, "rate: 100.0 games/hour")):
                with self.subTest(running=running), \
                        mock.patch.object(scheduler, "scheduler_is_running", return_value=running):
                    output = io.StringIO()
                    with redirect_stdout(output):
                        scheduler.print_status(root, state)
                    self.assertIn(expected, output.getvalue())

    def test_the_prebuild_starts_on_the_recent_pace(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            # The segment's average (100 games in an hour) puts the boundary
            # nine hours out; the last half hour's 1,800 an hour, thirty minutes.
            state = PrebuiltSource.playing(100, 1_000, 60)
            spawned = []
            builder = scheduler.Prebuilder(repo=root, build_jobs=None,
                                           spawn=lambda command, log: spawned.append(command))
            self.assertIsNone(builder.poll(root, state))
            meter, clock = self.meter()
            key = scheduler.pace_key(state["current"])
            meter.note(key, 0)
            clock["now"] += 600
            meter.note(key, 300)
            with mock.patch.object(scheduler, "_PACE", meter):
                self.assertIsNotNone(builder.poll(root, state))
            self.assertEqual(len(spawned), 1)

    def checkpoint(self, root: Path, state: dict, meter, games: int) -> dict:
        report = {"batch": state["current"]["id"], "phase": "running",
                  "complete_games": games, "complete_seats": games * 6,
                  "goal_completed_games": 3_333, "remaining_games": 3_333 - games,
                  "games_per_hour": None, "eta_at": None}
        with mock.patch.object(scheduler, "_PACE", meter), \
                mock.patch.object(scheduler, "status_report", return_value=report):
            scheduler.checkpoint_progress(root, root / "scheduler-state.json", state)
        return json.loads((root / "status.json").read_text())

    def test_the_build_before_the_first_segment_is_not_pace(self):
        """Fifteen minutes of pinned build, then 2,072 games an hour: the pace is 2,072."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1_000, 3_333)
            meter, clock = self.meter()
            # The boundary: the daemon checkpoints every tick, but nothing plays.
            for _ in range(90):
                written = self.checkpoint(root, state, meter, 0)
                self.assertNotIn("recent_games_per_hour", written)
                clock["now"] += 10
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            reservation.update({"launch_state": "running", "pid": 1,
                                "started_at": scheduler.utc_now(), "complete_games_at_start": 0})
            for tick in range(0, 17 * 6 + 1):
                written = self.checkpoint(root, state, meter, int(tick * 10 * 2_072 / 3_600))
                clock["now"] += 10
            self.assertAlmostEqual(written["recent_games_per_hour"], 2_072, delta=5)

    def test_a_new_segment_in_the_same_batch_starts_its_own_window(self):
        state = PrebuiltSource.playing(0, 3_333, 0)
        batch = state["current"]
        first = scheduler.pace_key(batch)
        self.assertIsNotNone(first)
        live = batch["reservations"][0]
        live.update({"launch_state": "finished", "returncode": "unobserved_after_scheduler_restart"})
        self.assertIsNone(scheduler.pace_key(batch))
        again = scheduler.reserve_segment(state, scheduler.empty_status())
        self.assertIsNone(scheduler.pace_key(batch))  # reserved, not yet launched
        again.update({"launch_state": "running", "pid": 2, "started_at": scheduler.utc_now()})
        self.assertNotIn(scheduler.pace_key(batch), (None, first))
        batch["phase"] = "frozen"
        self.assertIsNone(scheduler.pace_key(batch))


class ValidatedRows(unittest.TestCase):
    def test_scheduler_counts_one_game_from_six_seat_rows(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(500, 1)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                          target_games=1, complete_games=1)
            status = scheduler.refresh_status(root, state)
            self.assertEqual(status["complete_games"], 1)
            self.assertEqual(status["complete_seats"], 6)
            self.assertEqual(status["records"], 7)
            self.assertEqual(batch["wins"], 1)

    def test_an_unchanged_ledger_is_parsed_once_across_progress_polls(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(600, 3)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            row_path = root / batch["rows"]
            complete_rows(row_path, seed_first=reservation["seed_first"],
                          target_games=3, complete_games=1)
            read = scheduler.IncrementalSummary.summarize
            with mock.patch.object(scheduler.IncrementalSummary, "summarize", autospec=True,
                                   side_effect=read) as reader:
                first = scheduler.refresh_status(root, state)
                first["complete_games"] = 99  # a caller's edit must not reach the cache
                self.assertEqual(scheduler.refresh_status(root, state)["complete_games"], 1)
                self.assertEqual(reader.call_count, 1)
                complete_rows(row_path, seed_first=reservation["seed_first"],
                              target_games=3, complete_games=2)
                self.assertEqual(scheduler.refresh_status(root, state)["complete_games"], 2)
                self.assertEqual(reader.call_count, 2)

    def test_a_growing_ledger_is_read_where_it_grew_and_counts_as_a_whole_read(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(650, 4)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            row_path = root / batch["rows"]
            for games in range(1, 5):
                complete_rows(row_path, seed_first=reservation["seed_first"],
                              target_games=4, complete_games=games)
                status = scheduler.refresh_status(root, state)
                self.assertEqual(status, scheduler.summarize(row_path))
                self.assertEqual(status["complete_games"], games)
            # One reader served every poll, and it stands at the end of the file.
            reader = scheduler._READERS[scheduler.rows_path(root, batch)]
            self.assertEqual(reader._offset, row_path.stat().st_size)

    def test_a_ledger_caught_mid_write_is_read_again_next_poll(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(700, 2)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            row_path = root / batch["rows"]
            complete_rows(row_path, seed_first=reservation["seed_first"],
                          target_games=2, complete_games=1)
            whole = row_path.read_text(encoding="utf-8")
            # Half of the second game's six seats: the reader refuses to count it.
            complete_rows(row_path, seed_first=reservation["seed_first"],
                          target_games=2, complete_games=2)
            seats = row_path.read_text(encoding="utf-8").splitlines(keepends=True)[-6:]
            row_path.write_text(whole + "".join(seats[:3]), encoding="utf-8")
            with self.assertRaisesRegex(scheduler.SchedulerError, "not safe to count"):
                scheduler.refresh_status(root, state)
            row_path.write_text(whole + "".join(seats), encoding="utf-8")
            self.assertEqual(scheduler.refresh_status(root, state)["complete_games"], 2)

    def test_rows_from_an_unreserved_header_fail_closed(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(900, 1)
            batch = state["current"]
            complete_rows(root / batch["rows"], seed_first=901, target_games=1, complete_games=1)
            with self.assertRaisesRegex(scheduler.SchedulerError, "outside this scheduler state"):
                scheduler.refresh_status(root, state)

    def test_non_six_player_header_cannot_enter_a_standard_rotation(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1_000, 1)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            row_path = root / batch["rows"]
            complete_rows(row_path, seed_first=reservation["seed_first"], target_games=1, complete_games=1)
            rows = [json.loads(line) for line in row_path.read_text().splitlines()]
            rows[0]["players"] = 5
            row_path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
            with self.assertRaisesRegex(scheduler.SchedulerError, "not safe to count"):
                scheduler.refresh_status(root, state)

    def test_publication_rechecks_the_frozen_analysis_before_any_pr_side_effect(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(2_000, 1)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                          target_games=1, complete_games=1)
            scheduler.refresh_status(root, state)
            batch["phase"] = "frozen"
            (root / batch["analysis"]).write_text(json.dumps({
                "kind": "gene_screen_analysis",
                "games": 2,
                "seats": 6,
                "batch": {
                    "complete_games": 1,
                    "complete_seats": 6,
                    "target_games": 1,
                    "target_seats": 6,
                },
            }), encoding="utf-8")
            with self.assertRaisesRegex(scheduler.SchedulerError, "no longer matches"):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")


class PublicationRecovery(unittest.TestCase):
    def test_sync_failure_reopens_only_the_unclaimed_report(self):
        from civvis_collab import StartSyncError

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state = scheduler.new_state(3_000, 1)
            batch = state["current"]
            batch.update(phase="frozen", complete_games=1, complete_seats=6)
            scheduler.atomic_json(path, state)
            original = path.read_bytes()

            def publish():
                scheduler.publish_batch(root, path, json.loads(path.read_text()), repo=root,
                                        machine="test-machine", agent="continuous-batch")

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis") as validate, \
                    mock.patch.object(scheduler.subprocess, "run") as launch:
                # Both errors can say "cannot lock ref". Only the launcher's
                # explicit pre-worktree refusal proves there is no claim.
                launch.side_effect = [subprocess.CompletedProcess([], code, "", "cannot lock ref")
                                      for code in (StartSyncError.exit_code, 2)]
                with self.assertRaisesRegex(scheduler.SchedulerError, "cannot lock ref"):
                    publish()
                self.assertEqual(path.read_bytes(), original)
                with self.assertRaisesRegex(scheduler.SchedulerError, "cannot lock ref"):
                    publish()
                self.assertEqual(json.loads(path.read_text())["current"]["publication"]["stage"],
                                 "claiming")
                with self.assertRaisesRegex(scheduler.SchedulerError, "duplicate PR"):
                    publish()
                self.assertEqual(validate.call_count, 3)
                self.assertEqual(launch.call_count, 2)

    def pushed_publication(self, root: Path) -> tuple[dict, dict, Path]:
        state = scheduler.new_state(2_000, 1)
        batch = state["current"]
        worktree = root / "publication-worktree"
        worktree.mkdir()
        batch.update({
            "phase": "publishing",
            "complete_games": 1,
            "complete_seats": 6,
            "wins": 1,
            "publication": {
                "stage": "pushed",
                "worktree": str(worktree),
                "pr_number": 123,
                "report": "docs/gene_screens/example.json",
            },
        })
        return state, batch, worktree

    def test_already_merged_publication_is_persisted_without_shipping_again(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = self.pushed_publication(root)

            def run(command, **_kwargs):
                self.assertEqual(command[:3], ["gh", "pr", "view"])
                return SimpleNamespace(stdout=json.dumps({
                    "state": "MERGED",
                    "mergedAt": "2026-08-25T13:35:00Z",
                    "mergeCommit": {"oid": "a" * 40},
                }))

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")

            self.assertEqual(batch["phase"], "published")
            self.assertEqual(batch["publication"]["stage"], "merged")
            self.assertEqual(batch["publication"]["merged_at"], "2026-08-25T13:35:00Z")
            self.assertEqual(batch["publication"]["merge_commit"], "a" * 40)
            persisted = json.loads((root / "scheduler-state.json").read_text(encoding="utf-8"))
            self.assertEqual(persisted["current"]["publication"]["stage"], "merged")

    def test_claimed_publication_deletes_the_waivers_its_report_proves(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = self.pushed_publication(root)
            batch["publication"]["stage"] = "claimed"
            commands = []

            def run(command, **_kwargs):
                commands.append(command)
                if command[:3] == ["gh", "pr", "view"]:
                    return SimpleNamespace(stdout=json.dumps({"state": "OPEN"}))
                if command[:2] == ["git", "status"]:
                    return SimpleNamespace(stdout="\n".join((
                        " M docs/gene_ledger.json",
                        " M tools/gene_fire_waivers.json",
                        f" M {scheduler.PUBLICATION_PLANS_FILE}",
                        "?? docs/gene_screens/example.json",
                    )))
                return SimpleNamespace(stdout="")

            reached = scheduler.SchedulerError("the guard let the waiver file through")
            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "write_reporting_artifact"), \
                    mock.patch.object(scheduler.subprocess, "run",
                                      return_value=SimpleNamespace(returncode=0)), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run), \
                    mock.patch.object(scheduler, "validate_publication", side_effect=reached):
                with self.assertRaisesRegex(scheduler.SchedulerError, "let the waiver file through"):
                    scheduler.publish_batch(
                        root, root / "scheduler-state.json", state, repo=root,
                        machine="test-machine", agent="continuous-batch")
            self.assertIn([sys.executable, "tools/gene_fires.py", "--prune-proven"], commands)
            prune = commands.index([sys.executable, "tools/gene_fires.py", "--prune-proven"])
            status = next(i for i, command in enumerate(commands) if command[:2] == ["git", "status"])
            self.assertLess(prune, status, "the guard must see the pruned file")
            # The plans are counted from this batch's own rows, and seen too.
            plans = commands.index([sys.executable, "beta/interpretability_page.py", "--self-play",
                                    str(scheduler.batch_directory(root, state["current"]).parent),
                                    scheduler.PUBLICATION_PLANS_FILE])
            self.assertLess(plans, status, "the guard must see the plans")

    def test_a_batch_s_plans_never_hold_up_its_publication(self):
        # The page the plans are for is no reason to stop a ranking: a script
        # that fails, or a count the page's tests refuse, leaves main's file.
        count = [sys.executable, "beta/interpretability_page.py", "--self-play", "batches",
                 scheduler.PUBLICATION_PLANS_FILE]
        for fails in (None, "beta/interpretability_page.py", "beta/interpretability_page_test.py"):
            with self.subTest(fails=fails), tempfile.TemporaryDirectory() as temporary:
                plans = Path(temporary) / scheduler.PUBLICATION_PLANS_FILE
                plans.parent.mkdir(parents=True)
                plans.write_text("main's\n", encoding="utf-8")
                commands = []

                def run(command, **_kwargs):
                    commands.append(command)
                    if command[1] == count[1]:
                        plans.write_text("the batch's\n", encoding="utf-8")
                    if command[1] == fails:
                        raise scheduler.SchedulerError("failed")

                said = io.StringIO()
                with mock.patch.object(scheduler, "run_checked", side_effect=run), contextlib.redirect_stdout(said):
                    scheduler.refresh_plans(Path(temporary), Path("batches"))
                self.assertEqual(commands[0], count)
                self.assertEqual(plans.read_text(encoding="utf-8"), "main's\n" if fails else "the batch's\n")
                self.assertEqual("were not refreshed: failed" in said.getvalue(), bool(fails))

    def test_claimed_publication_merged_by_an_operator_skips_regeneration(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = self.pushed_publication(root)
            batch["publication"]["stage"] = "claimed"

            def run(command, **_kwargs):
                self.assertEqual(command[:3], ["gh", "pr", "view"])
                return SimpleNamespace(stdout=json.dumps({
                    "state": "MERGED",
                    "mergedAt": "2026-08-25T13:37:00Z",
                    "mergeCommit": {"oid": "c" * 40},
                }))

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")

            self.assertEqual(batch["phase"], "published")
            self.assertEqual(batch["publication"]["stage"], "merged")
            self.assertEqual(batch["publication"]["merge_commit"], "c" * 40)

    def test_merged_publication_recovers_after_ship_removed_its_worktree(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, worktree = self.pushed_publication(root)
            batch["publication"]["stage"] = "prepared"
            worktree.rmdir()
            queried_from = []

            def run(command, **kwargs):
                self.assertEqual(command[:3], ["gh", "pr", "view"])
                queried_from.append(kwargs["cwd"])
                return SimpleNamespace(stdout=json.dumps({
                    "state": "MERGED",
                    "mergedAt": "2026-08-25T13:38:00Z",
                    "mergeCommit": {"oid": "d" * 40},
                }))

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")

            self.assertEqual(queried_from, [scheduler.ROOT])
            self.assertEqual(batch["phase"], "published")
            self.assertEqual(batch["publication"]["stage"], "merged")
            self.assertEqual(batch["publication"]["merge_commit"], "d" * 40)

    def test_merge_race_after_lookup_is_recovered_before_propagating_ship_error(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = self.pushed_publication(root)
            views = iter((
                {"state": "OPEN", "mergedAt": None, "mergeCommit": None},
                {
                    "state": "MERGED",
                    "mergedAt": "2026-08-25T13:36:00Z",
                    "mergeCommit": {"oid": "b" * 40},
                },
            ))

            def run(command, **_kwargs):
                if command[:3] == ["gh", "pr", "view"]:
                    return SimpleNamespace(stdout=json.dumps(next(views)))
                if command[:3] == ["gh", "pr", "list"]:
                    return SimpleNamespace(stdout="[]")
                self.assertEqual(command, scheduler.publication_ship_command())
                raise scheduler.SchedulerError("ship publication PR failed: PR is already merged")

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")

            self.assertEqual(batch["phase"], "published")
            self.assertEqual(batch["publication"]["stage"], "merged")
            self.assertEqual(batch["publication"]["merge_commit"], "b" * 40)


class PublicationShipTimeout(unittest.TestCase):
    """A publication's ship outlasts its cargo-test, which outlasts ship's default."""

    def test_ship_parses_the_timeout_and_it_outlasts_the_slowest_measured_gate(self):
        import civvis_collab
        command = scheduler.publication_ship_command()
        self.assertEqual(command[:3], [sys.executable, "tools/civvis_collab.py", "ship"])
        args = civvis_collab.build_parser().parse_args(command[2:])
        default = civvis_collab.build_parser().parse_args(["ship"]).timeout_seconds
        # The slowest cargo-test of the twelve publications measured: 28 min,
        # plus ship's own merge of main and type check before the push.
        self.assertGreaterEqual(args.timeout_seconds, 2 * 28 * 60)
        self.assertGreater(args.timeout_seconds, default)

    def test_publish_batch_ships_with_it(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = PublicationRecovery.pushed_publication(self, root)
            shipped = []

            def run(command, **_kwargs):
                if command[:3] == ["gh", "pr", "view"]:
                    return SimpleNamespace(stdout=json.dumps(
                        {"state": "OPEN", "mergedAt": None, "mergeCommit": None}))
                if command[:3] == ["gh", "pr", "list"]:
                    return SimpleNamespace(stdout="[]")
                shipped.append(command)
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")

            self.assertEqual(shipped, [scheduler.publication_ship_command()])
            self.assertEqual(batch["phase"], "published")


class PublicationCollisions(unittest.TestCase):
    """The policy check wants every pull request on the same lines named."""

    OPEN = [
        {"number": 8346, "files": [{"path": "src/ai.rs"}, {"path": "docs/gene_ledger.json"}]},
        {"number": 8447, "files": [{"path": "tools/gene_fire_waivers.json"}]},
        {"number": 8450, "files": [{"path": "src/ai.rs"}]},
        {"number": 8451, "files": [{"path": "docs/gene_ledger.json"}]},
    ]

    def named(self, coordinated: str, answer) -> str:
        with mock.patch.object(scheduler, "run_checked", side_effect=[answer]):
            return scheduler.with_colliding_prs(coordinated, Path("."), 8451)

    def test_every_other_pull_request_on_a_generated_file_is_named(self):
        found = SimpleNamespace(stdout=json.dumps(self.OPEN))
        self.assertEqual(self.named("#7426, #8447", found), "#7426, #8447, #8346")
        self.assertEqual(self.named("none", found), "#8346, #8447")
        self.assertEqual(self.named("none", SimpleNamespace(stdout="[]")), "none")

    def test_a_failed_lookup_keeps_the_names_it_had(self):
        self.assertEqual(self.named("#7426", scheduler.SchedulerError("offline")), "#7426")
        self.assertEqual(self.named("#7426", SimpleNamespace(stdout="not json")), "#7426")

    def test_a_retry_names_what_the_check_refused_before_it_ships_again(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = PublicationRecovery.pushed_publication(self, root)
            batch["publication"].update(computer="c", coordinated="#7426")
            did = []

            def run(command, **_kwargs):
                if command[:3] == ["gh", "pr", "view"]:
                    return SimpleNamespace(stdout=json.dumps(
                        {"state": "OPEN", "mergedAt": None, "mergeCommit": None}))
                if command[:3] == ["gh", "pr", "list"]:
                    return SimpleNamespace(stdout=json.dumps(self.OPEN[:1]))
                did.append(command)
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "check_quiet"), \
                    mock.patch.object(scheduler, "publication_body",
                                      side_effect=lambda *_a, **k: k["coordinated"]), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")
            self.assertEqual(did, [["gh", "pr", "edit", "123", "--body", "#7426, #8346"],
                                   scheduler.publication_ship_command()])

    def ship_refused_once(self, refusal: str, opened: list) -> tuple[list, dict]:
        """A publication whose first ship ends in `refusal`, with `opened`
        listed from then on. Returns the commands it ran and its batch."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = PublicationRecovery.pushed_publication(self, root)
            batch["publication"].update(computer="c", coordinated="#7426")
            did = []
            ship = scheduler.publication_ship_command()

            def run(command, **_kwargs):
                if command[:3] == ["gh", "pr", "view"]:
                    return SimpleNamespace(stdout=json.dumps(
                        {"state": "OPEN", "mergedAt": None, "mergeCommit": None}))
                if command[:3] == ["gh", "pr", "list"]:
                    return SimpleNamespace(stdout=json.dumps(opened if ship in did else []))
                did.append(command)
                if command == ship and did.count(ship) == 1:
                    raise scheduler.SchedulerError(refusal)
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "check_quiet"), \
                    mock.patch.object(scheduler, "regenerate_on_main", return_value=False), \
                    mock.patch.object(scheduler, "publication_body",
                                      side_effect=lambda *_a, **k: k["coordinated"]), \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                try:
                    scheduler.publish_batch(
                        root, root / "scheduler-state.json", state, repo=root,
                        machine="test-machine", agent="continuous-batch")
                except scheduler.SchedulerError as error:
                    did.append(str(error))
            return did, batch

    def test_pull_requests_opened_during_the_gate_run_are_named_at_once(self):
        ship = scheduler.publication_ship_command()
        policy = "stderr:\nERROR: required checks failed: collaboration-policy\n"
        did, batch = self.ship_refused_once(policy, self.OPEN[:1])
        self.assertEqual(
            did, [ship, ["gh", "pr", "edit", "123", "--body", "#7426, #8346"], ship])
        self.assertEqual(batch["phase"], "published")

    def test_a_refusal_no_new_name_answers_waits_for_the_next_attempt(self):
        ship = scheduler.publication_ship_command()
        policy = "ERROR: required checks failed: collaboration-policy"
        both = "ERROR: required checks failed: cargo-test, collaboration-policy"
        for refusal, opened in ((policy, []), (both, self.OPEN[:1])):
            did, batch = self.ship_refused_once(refusal, opened)
            self.assertEqual(did, [ship, refusal])
            self.assertNotEqual(batch["phase"], "published")


class PublicationOvertaken(unittest.TestCase):
    """Two machines publish into the same generated files."""

    LEDGER = "docs/gene_ledger.json"

    def conflicted(self, root: Path, *, also: str | None = None) -> Path:
        """A publication worktree that ``ship`` left with main half merged."""
        def git(*args: str, check: bool = True) -> None:
            subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.com", *args],
                           cwd=root, check=check, capture_output=True)

        generated = list(scheduler.PUBLICATION_WRITTEN_FILES)

        def write(text: str) -> None:
            for name in [*generated, *([also] if also else [])]:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_text(text, encoding="utf-8")

        git("init", "-q", "-b", "main")
        git("config", "user.name", "t")
        git("config", "user.email", "t@example.com")
        for branch, text in (("main", "base\n"), ("mine", "mine\n"), ("main", "theirs\n")):
            git("checkout", "-q", *(["-b"] if branch == "mine" else []), branch,
                check=text != "base\n")
            write(text)
            git("add", "-A")
            git("commit", "-q", "-m", text)
        git("checkout", "-q", "mine")
        git("merge", "main", check=False)
        return root

    def regenerate(self, root: Path) -> tuple[bool, list[str]]:
        read, checked = [], []

        def tables(worktree: Path, _report: str, _batch: dict) -> None:
            read.append((worktree / self.LEDGER).read_text(encoding="utf-8"))
            (worktree / self.LEDGER).write_text("theirs, then mine\n", encoding="utf-8")

        real = scheduler.run_checked

        def run(command, **kwargs):
            if command[0] == sys.executable:
                checked.append(command[1])
                return SimpleNamespace(stdout="")
            return real(command, **kwargs)

        with mock.patch.object(scheduler, "write_publication_tables", side_effect=tables), \
                mock.patch.object(scheduler, "run_checked", side_effect=run):
            done = scheduler.regenerate_on_main(root, "r.json", {"publication": {"computer": "c"}}, root / "batches")
        self.assertEqual(checked, ["beta/interpretability_page.py", "beta/interpretability_page_test.py",
                                   "tools/genes.py", "tools/test_genes.py"] if done else [])
        return done, read

    def test_a_publication_is_redone_on_the_main_another_one_moved(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = self.conflicted(Path(temporary))
            done, read = self.regenerate(root)
            self.assertTrue(done)
            self.assertEqual(read, ["theirs\n"], "the report is rotated into main's own tables")
            out = lambda *args: subprocess.run(  # noqa: E731
                ["git", *args], cwd=root, check=True, capture_output=True, text=True).stdout.split()
            self.assertEqual(out("status", "--porcelain"), [])
            self.assertEqual(len(out("log", "-1", "--format=%P")), 2, "a merge commit")
            self.assertEqual((root / self.LEDGER).read_text(encoding="utf-8"), "theirs, then mine\n")

    def test_tables_main_no_longer_agrees_with_are_written_again(self):
        for stale in (False, True):
            with self.subTest(stale=stale), tempfile.TemporaryDirectory() as temporary:
                root = self.conflicted(Path(temporary))

                def git(*args: str) -> str:
                    return subprocess.run(["git", *args], cwd=root, check=True, capture_output=True,
                                          text=True).stdout.strip()

                # Published on main's tables; since then main took a file that
                # merges cleanly.
                git("merge", "--abort")
                git("remote", "add", "origin", str(root))
                git("checkout", "-q", "-b", "task", "main")
                (root / self.LEDGER).write_text("this batch\n", encoding="utf-8")
                git("commit", "-q", "-am", "publish")
                git("checkout", "-q", "main")
                (root / "live_only_genes.json").write_text("[]\n", encoding="utf-8")
                git("add", "-A")
                git("commit", "-q", "-m", "a live-only gene")
                git("checkout", "-q", "task")
                real = subprocess.run

                def run(command, **kwargs):
                    if command == [sys.executable, "tools/test_genes.py"]:
                        self.assertTrue((root / "live_only_genes.json").exists(), "main is merged first")
                        return SimpleNamespace(returncode=int(stale))
                    return real(command, **kwargs)

                with mock.patch.object(scheduler.subprocess, "run", side_effect=run):
                    done, read = self.regenerate(root)
                self.assertEqual(done, stale)
                self.assertEqual(read, ["theirs\n"] if stale else [])
                self.assertEqual((root / self.LEDGER).read_text(encoding="utf-8"),
                                 "theirs, then mine\n" if stale else "this batch\n")
                self.assertEqual(git("status", "--porcelain"), "")
                self.assertEqual(git("rev-list", "--count", "HEAD..main"), "0")

    def test_a_conflict_in_a_written_file_is_left_for_a_person(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = self.conflicted(Path(temporary), also="src/ai.rs")
            self.assertEqual(self.regenerate(root), (False, []))
            self.assertTrue((root / ".git/MERGE_HEAD").exists())
            self.assertIn("<<<<<<<", (root / self.LEDGER).read_text(encoding="utf-8"))

    def test_a_publication_that_failed_its_tests_is_retried_on_the_latest_main(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = self.conflicted(Path(temporary))

            def git(*args: str) -> str:
                return subprocess.run(["git", *args], cwd=root, check=True, capture_output=True,
                                      text=True).stdout.strip()

            # The task as claimed: main's older commit, the batch's tables unsaved.
            git("merge", "--abort")
            git("remote", "add", "origin", str(root))
            git("checkout", "-q", "-b", "task", "main~1")
            for name in scheduler.PUBLICATION_WRITTEN_FILES:
                (root / name).write_text("this batch\n", encoding="utf-8")
            publication = {"computer": "c", "rust_tests_failed": True}
            scheduler.retry_on_latest_main(root, publication)
            self.assertEqual(publication, {"computer": "c"})
            self.assertEqual(git("status", "--porcelain"), "")
            self.assertEqual(git("rev-list", "--count", "HEAD..main"), "0")
            self.assertEqual((root / self.LEDGER).read_text(encoding="utf-8"), "theirs\n")

            # Main has not moved since: nothing to take, and the tables stay.
            (root / self.LEDGER).write_text("this batch\n", encoding="utf-8")
            publication["rust_tests_failed"] = True
            scheduler.retry_on_latest_main(root, publication)
            self.assertEqual((root / self.LEDGER).read_text(encoding="utf-8"), "this batch\n")

    def test_only_failed_rust_tests_send_a_retry_to_the_latest_main(self):
        for failed in (False, True):
            with self.subTest(failed=failed), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state, batch, _worktree = PublicationRecovery.pushed_publication(self, root)
                batch["publication"].update(stage="claimed", **({"rust_tests_failed": True} if failed else {}))
                reached = scheduler.SchedulerError("tables reached")
                with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                        mock.patch.object(scheduler, "validate_analysis"), \
                        mock.patch.object(scheduler, "mark_published_if_already_merged",
                                          return_value=False), \
                        mock.patch.object(scheduler, "retry_on_latest_main") as again, \
                        mock.patch.object(scheduler, "write_reporting_artifact", side_effect=reached):
                    with self.assertRaisesRegex(scheduler.SchedulerError, "tables reached"):
                        scheduler.publish_batch(root, root / "scheduler-state.json", state,
                                                repo=root, machine="m", agent="a")
                self.assertEqual(again.call_count, int(failed))

    def test_failed_rust_tests_are_remembered_for_the_retry(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            path = root / "scheduler-state.json"
            state, _batch, worktree = PublicationRecovery.pushed_publication(self, root)
            broken = scheduler.SchedulerError("a test failed")
            with mock.patch.object(scheduler, "publication_validation_fingerprint", return_value="f"), \
                    mock.patch.object(scheduler, "run_checked"), \
                    mock.patch.object(scheduler, "run_rust_tests", side_effect=broken):
                with self.assertRaisesRegex(scheduler.SchedulerError, "a test failed"):
                    scheduler.validate_publication(root, path, state, worktree, "r.json",
                                                   games_stopped=True)
            saved = json.loads(path.read_text(encoding="utf-8"))["current"]["publication"]
            self.assertTrue(saved["rust_tests_failed"])
            self.assertNotIn("rust-tests", saved["validation"])

    def test_an_overtaken_publication_says_so_pushes_and_ships_again(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, batch, _worktree = PublicationRecovery.pushed_publication(self, root)
            batch["publication"]["computer"] = "c"
            did = []

            def run(command, **_kwargs):
                if command[:3] == ["gh", "pr", "view"]:
                    return SimpleNamespace(stdout=json.dumps(
                        {"state": "OPEN", "mergedAt": None, "mergeCommit": None}))
                if command[:3] == ["gh", "pr", "list"]:
                    return SimpleNamespace(stdout="[]")
                did.append(command)
                if command == scheduler.publication_ship_command() and did.count(command) == 1:
                    raise scheduler.SchedulerError("latest main did not merge cleanly")
                return SimpleNamespace(stdout="")

            with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                    mock.patch.object(scheduler, "validate_analysis"), \
                    mock.patch.object(scheduler, "check_quiet"), \
                    mock.patch.object(scheduler, "publication_body", return_value="body"), \
                    mock.patch.object(scheduler, "regenerate_on_main", return_value=True) as again, \
                    mock.patch.object(scheduler, "run_checked", side_effect=run):
                scheduler.publish_batch(
                    root, root / "scheduler-state.json", state, repo=root,
                    machine="test-machine", agent="continuous-batch")

            self.assertEqual(again.call_count, 1)
            self.assertEqual([command[:3] for command in did], [
                scheduler.publication_ship_command()[:3], ["gh", "pr", "edit"],
                ["git", "push", "origin"], scheduler.publication_ship_command()[:3]])
            self.assertEqual(batch["publication"]["regenerations"], 1)
            self.assertEqual(batch["phase"], "published")


class PublicationMetadata(unittest.TestCase):
    def test_artifact_name_is_unique_to_the_batch_and_uses_seats(self):
        batch = scheduler.new_batch(1, 5_000, ident="rotation-a")
        batch["complete_seats"] = 30_000
        name = scheduler.reporting_filename(batch)
        self.assertIn("30000-total-seats", name)
        self.assertIn("rotation-a", name)

    def test_body_names_games_seats_and_the_pinned_binary(self):
        batch = scheduler.new_batch(1, 5_000, ident="rotation-b")
        batch.update({
            "complete_games": 5_000,
            "complete_seats": 30_000,
            "wins": 5_000,
            "source": {
                "commit": "a" * 40,
                "binary_sha256": "b" * 64,
            },
        })
        body = scheduler.publication_body(
            batch, "docs/gene_screens/example.json", machine="test-machine",
            agent="continuous-batch", coordinated="#1234", computer="Test Mac")
        self.assertIn("5,000 validated completed games / 30,000 seats / 5,000 wins", body)
        self.assertIn("changes no game mechanics", body)
        self.assertIn("reselects the default genome", body)
        self.assertIn("Computer: `Test Mac`", body)
        self.assertIn("Coordinated with: #1234", body)
        self.assertIn("publish validated 5,000-completed-game", body)
        self.assertIn("overwrite-guard: allow this report deliberately regenerates", body)

    def test_every_publication_reselects_defaults_from_its_latest_three_reports(self):
        self.assertEqual(
            scheduler.reporting_write_command("docs/gene_screens/example.json"),
            [
                sys.executable, "tools/genes.py", "write",
                "--reselect-deployment-defaults", "--evidence-floor",
                "--reporting-batch",
                "docs/gene_screens/example.json",
            ],
        )

    def test_the_publication_body_says_what_the_default_genome_changed_to(self):
        batch = {"id": "b", "complete_games": 1, "complete_seats": 6, "wins": 1,
                 "source": {"commit": "c", "binary_sha256": "s"}}
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.assertIsNone(scheduler.selection_note(root))
            (root / "docs").mkdir()
            (root / "docs/gene_ledger.json").write_text(json.dumps({"rules": {
                "deployment_genome": ["kept", "new"], "prior_deployment_genome": ["gone", "kept", "left"],
                "retained_selection_note": "Why."}}), encoding="utf-8")
            note = scheduler.selection_note(root)
        self.assertEqual(note, "**Default genome 3 -> 2** (+1/-2). Why.")
        said = {"machine": "m", "agent": "a", "coordinated": "none", "computer": "c"}
        self.assertIn(note, scheduler.publication_body(batch, "r.json", selection=note, **said).splitlines())
        self.assertNotIn("Default genome", scheduler.publication_body(batch, "r.json", **said))

    def test_the_guard_knows_every_path_genes_py_write_records(self):
        """⭐ The allowed set is DERIVED from the writers, not restated here.

        `PUBLICATION_GENERATED_FILES` is deliberately explicit — a new
        generated artifact should be reviewed into it rather than swept into a
        publication. But the list lives in this file and the writing lives in
        `tools/genes.py`, so when #2584 taught `genes.py write` to record
        `tools/genome_cost_floor.json` the two drifted, and the fail-closed
        guard refused every continuous publication on every machine until
        someone noticed. Restating the tuple in a test cannot catch that: it is
        the same hand-maintenance a second time.

        This asks the writers what they write. `genes.py write` ends by writing
        these four paths and calling `genome_cost.record`, which writes its own;
        a sixth output added as a module path constant fails here instead of in
        a stalled tournament.
        """
        import genes
        import genome_cost

        recorded = {
            genes.LEDGER_JSON,
            genes.RANKING_MD,
            genes.EVIDENCE_MD,
            genes.REGISTRY_PATH,
            genome_cost.RECORD_JSON,
        }
        relative = {
            str(path.resolve().relative_to(genes.ROOT.resolve()))
            for path in recorded
        }
        self.assertEqual(
            relative,
            set(scheduler.PUBLICATION_GENERATED_FILES),
            "every path `genes.py write` records must be allowed through the "
            "publication guard, and nothing else",
        )

    def test_publication_claim_and_guard_include_every_generated_ranking_artifact(self):
        self.assertEqual(
            scheduler.PUBLICATION_GENERATED_FILES,
            (
                "docs/gene_ledger.json",
                "GENE_HEURISTIC_RANKING.md",
                "docs/GENE_RANKING_EVIDENCE.md",
                "src/ai/advanced/genes.rs",
                "tools/genome_cost_floor.json",
            ),
        )
        batch = scheduler.new_batch(1, 1, ident="publication-artifacts")
        batch.update({
            "complete_games": 1,
            "complete_seats": 6,
            "wins": 1,
            "source": {"commit": "a" * 40, "binary_sha256": "b" * 64},
        })
        body = scheduler.publication_body(
            batch, "docs/gene_screens/example.json", machine="test-machine",
            agent="continuous-batch", coordinated="none", computer="Test Mac")
        self.assertIn("`docs/GENE_RANKING_EVIDENCE.md`", body)
        self.assertIn("`src/ai/advanced/genes.rs`", body)
        self.assertIn("`tools/gene_fire_waivers.json`", body)


class PublicationTiming(unittest.TestCase):
    def test_freeze_persists_the_completion_timestamp_before_analyzer_work(self):
        """A failed analyzer retry must not inflate the batch's reported rate."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(3_000, 1)
            batch = state["current"]
            batch["created_at"] = "2026-08-25T10:00:00Z"
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            complete_rows(root / batch["rows"], seed_first=reservation["seed_first"],
                          target_games=1, complete_games=1)
            batch["source"] = {"binary": "/not-run", "worktree": str(root)}
            state_path = root / "scheduler-state.json"

            with mock.patch.object(scheduler, "utc_now", return_value="2026-08-25T10:01:00Z"), \
                    mock.patch.object(scheduler, "run_checked",
                                      side_effect=scheduler.SchedulerError("analyzer failed")):
                with self.assertRaisesRegex(scheduler.SchedulerError, "analyzer failed"):
                    scheduler.freeze_analysis(root, state, state_pathname=state_path)

            self.assertEqual(batch["completed_at"], "2026-08-25T10:01:00Z")
            persisted = json.loads(state_path.read_text(encoding="utf-8"))
            self.assertEqual(persisted["current"]["completed_at"], "2026-08-25T10:01:00Z")

    def test_reporting_artifact_carries_exact_whole_batch_rate_inputs(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            source = root / "analysis.json"
            target = root / "report.json"
            source.write_text(json.dumps({
                "kind": "gene_screen_analysis", "games": 3_000, "seats": 18_000,
            }), encoding="utf-8")
            batch = scheduler.new_batch(1, 3_000, ident="timed")
            batch.update({
                "complete_games": 3_000,
                "created_at": "2026-08-25T10:00:00Z",
                "completed_at": "2026-08-25T10:25:00Z",
            })

            scheduler.write_reporting_artifact(source, target, batch)

            self.assertNotIn("continuous_batch_timing",
                             json.loads(source.read_text(encoding="utf-8")))
            self.assertEqual(json.loads(target.read_text(encoding="utf-8"))[
                "continuous_batch_timing"], {
                    "schema": "continuous_batch_timing/v1",
                    "started_at": "2026-08-25T10:00:00Z",
                    "completed_at": "2026-08-25T10:25:00Z",
                    "elapsed_seconds": 1_500,
                    "completed_games": 3_000,
                })

    def test_a_report_puts_one_gene_on_a_line_and_loses_nothing(self):
        report = {"kind": "gene_screen_analysis", "empty": [], "read": "a \u00b7 b",
                  "profile": {"players": 6, "mix": ["science", "religion"]},
                  "genes": [{"tag": "one", "win_z": -0.5}, {"tag": "two", "win_z": None}]}

        text = scheduler.report_text(report)

        self.assertEqual(json.loads(text), report)
        self.assertIn('\n{"tag":"one","win_z":-0.5},\n{"tag":"two","win_z":null}\n]', text)

    def test_a_published_reading_leaves_out_only_what_its_gene_already_says(self):
        reading = {"diff": 0.010630813553595075, "se": 0.016393091724329817,
                   "z": 0.010630813553595075 / 0.016393091724329817, "n_on": 15, "n_off": 45}
        gene = {"tag": "one", "n_on": 15, "n_off": 45, "win_delta_pp": 0.12345678901234,
                "science_pace": reading, "techs_end": None,
                "unit_ledger": {"cities_150": reading, "cities_lost": None,
                                "other_arms": {**reading, "n_on": 14},
                                "no_error": {**reading, "se": 0.0, "z": 0.0},
                                "own_z": {**reading, "z": 3.0}},
                "win_tranches": [{"position": "latest", "win_z": 0.123456789}]}
        report = {"kind": "gene_screen_analysis", "games": 10, "genes": [gene]}
        before = json.dumps(report)

        [said] = scheduler.said_once(report)["genes"]

        short = {"diff": 0.0106308, "se": 0.0163931}
        self.assertEqual(said["science_pace"], short)
        self.assertEqual(said["unit_ledger"], {
            "cities_150": short, "cities_lost": None,
            "other_arms": {**short, "n_on": 14},
            "no_error": {"diff": 0.0106308, "se": 0.0, "z": 0.0},
            "own_z": {**short, "z": 3.0}})
        # Every column that is not a reading is as the analyzer wrote it, and
        # the analysis handed in is not changed.
        for column in ("tag", "n_on", "n_off", "win_delta_pp", "techs_end", "win_tranches"):
            self.assertEqual(said[column], gene[column])
        self.assertEqual(json.dumps(report), before)
        self.assertEqual(scheduler.said_once({"kind": "x"}), {"kind": "x"})

    def test_the_published_copy_is_the_short_one_and_the_frozen_analysis_is_whole(self):
        reading = {"diff": 1.0, "se": 0.5, "z": 2.0, "n_on": 3, "n_off": 3}
        with tempfile.TemporaryDirectory() as temporary:
            source, target = Path(temporary) / "analysis.json", Path(temporary) / "report.json"
            source.write_text(json.dumps({
                "kind": "gene_screen_analysis", "games": 1,
                "genes": [{"tag": "one", "n_on": 3, "n_off": 3, "techs_end": reading}]}), encoding="utf-8")
            batch = scheduler.new_batch(1, 1, ident="short")
            batch.update({"complete_games": 1})

            scheduler.write_reporting_artifact(source, target, batch)

            told = [json.loads(path.read_text(encoding="utf-8"))["genes"][0]["techs_end"] for path in (source, target)]
        self.assertEqual(told, [reading, {"diff": 1.0, "se": 0.5}])


class DeadlineRotation(unittest.TestCase):
    DEADLINE = scheduler.parse_utc_timestamp("2026-08-26T12:00:00Z", name="test deadline")

    def test_new_deadline_state_persists_the_deadline_and_successor_goal(self):
        state = scheduler.new_state(10, 1_000_000, deadline_at=self.DEADLINE, next_goal_games=3_000)
        deadline = state["current"]["deadline"]
        self.assertEqual(deadline, {
            "schema": scheduler.CONTINUOUS_BATCH_DEADLINE_SCHEMA,
            "deadline_at": "2026-08-26T12:00:00Z",
            "next_goal_completed_games": 3_000,
        })
        scheduler.validate_state(state)

    def test_deadline_snapshot_discards_only_a_terminal_partial_game_group(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            raw = root / "rows-continuous.jsonl"
            target = root / "rows-deadline-cutoff.jsonl"
            complete_rows(raw, seed_first=700, target_games=100, complete_games=2)
            raw_bytes = raw.read_bytes()
            # The process can be interrupted between two rows of its final
            # six-seat write.  The raw ledger stays intact for audit.
            raw.write_bytes(raw_bytes + b'{"kind":"game","seed":702,"arm":0,"seat":0')

            status, dropped = scheduler.snapshot_complete_prefix(raw, target)

            self.assertEqual(status["complete_games"], 2)
            self.assertEqual(status["complete_seats"], 12)
            self.assertEqual(dropped, 1)
            self.assertEqual(raw.read_bytes(), raw_bytes + b'{"kind":"game","seed":702,"arm":0,"seat":0')
            self.assertEqual(scheduler.summarize(target)["complete_games"], 2)

    def test_sealed_deadline_uses_actual_games_but_keeps_raw_target_auditable(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(900, 100, deadline_at=self.DEADLINE, next_goal_games=3_000)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            raw = root / batch["rows"]
            complete_rows(raw, seed_first=reservation["seed_first"], target_games=100, complete_games=2)
            raw_bytes = raw.read_bytes()
            raw.write_bytes(raw_bytes + b'{"kind":"game","seed":902,"arm":0,"seat":0')
            state_path = root / "scheduler-state.json"

            with mock.patch.object(scheduler, "freeze_analysis") as freeze:
                scheduler.seal_deadline_cutoff(
                    root, state_path, state, stopped_at="2026-08-26T12:00:00Z")

            self.assertEqual(state["goal_completed_games"], 2)
            self.assertEqual(batch["goal_completed_games"], 2)
            self.assertEqual(batch["raw_rows"], batch["directory"] + "/rows-continuous.jsonl")
            self.assertEqual(batch["deadline"]["original_goal_completed_games"], 100)
            self.assertEqual(batch["deadline"]["actual_completed_games"], 2)
            self.assertEqual(batch["deadline"]["dropped_trailing_records"], 1)
            self.assertEqual(scheduler.refresh_status(root, state)["complete_games"], 2)
            self.assertTrue(freeze.called)

    def test_rotation_switches_to_the_deadline_successor_goal_once_published(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1_100, 100, deadline_at=self.DEADLINE, next_goal_games=3_000)
            batch = state["current"]
            state["goal_completed_games"] = 2
            batch.update({"goal_completed_games": 2, "phase": "published", "complete_games": 2,
                          "complete_seats": 12, "wins": 2, "source": {"commit": "a"},
                          "publication": {"stage": "merged"}})
            batch["deadline"].update({
                "cutoff_at": "2026-08-26T12:00:00Z",
                "original_goal_completed_games": 100,
                "actual_completed_games": 2,
                "raw_rows": batch["rows"],
                "raw_rows_sha256": "a" * 64,
                "frozen_rows": batch["rows"],
                "dropped_trailing_records": 0,
            })

            scheduler.rotate(root / "scheduler-state.json", state)

            self.assertEqual(state["goal_completed_games"], 3_000)
            self.assertEqual(state["current"]["goal_completed_games"], 3_000)
            self.assertNotIn("deadline", state["current"])
            self.assertEqual(state["history"][0]["deadline"]["actual_completed_games"], 2)

    def test_tick_seals_an_already_due_deadline_before_reading_live_rows(self):
        state = scheduler.new_state(1_200, 100, deadline_at=self.DEADLINE, next_goal_games=3_000)
        with mock.patch.object(scheduler, "seal_deadline_cutoff") as seal, \
                mock.patch.object(scheduler.dt, "datetime", wraps=scheduler.dt.datetime) as clock:
            clock.now.return_value = scheduler.parse_utc_timestamp(
                "2026-08-26T12:00:01Z", name="after deadline")
            self.assertEqual(scheduler.tick(
                Path("/state"), Path("/state/scheduler-state.json"), state,
                repo=Path("/repo"), jobs=1, machine="machine", agent="agent", publish=True),
                "frozen_deadline")
        self.assertTrue(seal.called)

    def test_restarted_scheduler_waits_for_its_persisted_live_child(self):
        state = scheduler.new_state(1_300, 10)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        reservation.update({"launch_state": "running", "pid": 4242, "process_group": 4242})
        with mock.patch.object(scheduler, "process_is_alive", return_value=True), \
                mock.patch.object(scheduler, "refresh_status") as status:
            outcome = scheduler.tick(
                Path("/state"), Path("/state/scheduler-state.json"), state,
                repo=Path("/repo"), jobs=1, machine="machine", agent="agent", publish=True)
        self.assertEqual(outcome, "active_segment")
        status.assert_not_called()

    def test_restarted_scheduler_builds_the_next_source_beside_that_child(self):
        # 2026-12-27: a daemon restarted in the middle of a batch only watched the
        # games it had inherited. An hour before their end no build had started.
        state = scheduler.new_state(1_300, 10)
        reservation = scheduler.reserve_segment(state, scheduler.empty_status())
        reservation.update({"launch_state": "running", "pid": 4242, "process_group": 4242})
        prebuilder = mock.Mock()
        with mock.patch.object(scheduler, "process_is_alive", return_value=True):
            for error in (None, scheduler.SchedulerError("no such worktree")):
                prebuilder.poll.side_effect = error
                self.assertEqual(scheduler.tick(
                    Path("/state"), Path("/state/scheduler-state.json"), state,
                    repo=Path("/repo"), jobs=1, machine="machine", agent="agent", publish=True,
                    prebuilder=prebuilder), "active_segment")
        self.assertEqual(prebuilder.poll.call_args_list,
                         [mock.call(Path("/state"), state)] * 2)


class CrashedSegment(unittest.TestCase):
    """A segment that ends early is replaced at once if it played games, after the poll if not.

    One game's panic ends the whole ``gene_screen`` process (its work pool
    cancels every worker). Live: the m4max 10k batch 20261211T091304Z-0ffc
    lost game 1,647 that way and then sat 300 s with no games at all.
    """

    def crashed_tick(self, *, before: int, after: int) -> str:
        state = scheduler.new_state(1_400, 10)
        statuses = [dict(scheduler.empty_status(), complete_games=before),
                    dict(scheduler.empty_status(), complete_games=after)]
        crashed = scheduler.SegmentResult(returncode=101, stopped_at_deadline=False)
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch.object(scheduler, "refresh_status", side_effect=statuses), \
                mock.patch.object(scheduler, "ensure_source", return_value={}), \
                mock.patch.object(scheduler, "run_segment", return_value=crashed) as run:
            root = Path(temporary)
            outcome = scheduler.tick(root, root / "scheduler-state.json", state, repo=root,
                                     jobs=1, machine="m", agent="a", publish=True)
        self.assertEqual(run.call_count, 1)
        return outcome

    def test_a_segment_that_played_games_before_it_crashed_is_partial(self):
        self.assertEqual(self.crashed_tick(before=0, after=6), "partial_segment")
        self.assertEqual(self.crashed_tick(before=4, after=5), "partial_segment")

    def test_a_segment_that_completed_no_game_failed(self):
        self.assertEqual(self.crashed_tick(before=0, after=0), "failed_segment")
        self.assertEqual(self.crashed_tick(before=4, after=4), "failed_segment")

    def test_the_daemon_waits_its_poll_only_after_a_segment_that_completed_no_game(self):
        import contextlib
        import io
        outcomes = ["partial_segment", "partial_segment", "failed_segment", "awaiting_publication"]
        with tempfile.TemporaryDirectory() as temporary, \
                contextlib.redirect_stdout(io.StringIO()), \
                mock.patch.object(scheduler, "tick", side_effect=outcomes) as tick, \
                mock.patch.object(scheduler, "checkpoint_progress"), \
                mock.patch.object(scheduler.time, "sleep") as sleep:
            root = Path(temporary)
            (root / ".git").mkdir()
            code = scheduler.main(["run", "--state-dir", str(root), "--repo", str(root),
                                   "--goal-games", "10", "--seed-floor", "1500", "--jobs", "1",
                                   "--machine", "m", "--poll-seconds", "7"])
        self.assertEqual(code, 0)
        self.assertEqual(tick.call_count, 4)
        self.assertEqual(sleep.call_args_list, [mock.call(7.0)])


class OperatorCommands(unittest.TestCase):
    """cut / status / publish never need the daemon's lock, a restart, or a hand-edited state."""

    DEADLINE = scheduler.parse_utc_timestamp("2026-08-26T12:00:00Z", name="test deadline")

    @staticmethod
    def running_state(root: Path, *, seed: int = 2_000, goal: int = 100):
        state = scheduler.new_state(seed, goal)
        scheduler.reserve_segment(state, scheduler.empty_status())
        path = root / "scheduler-state.json"
        scheduler.atomic_json(path, state)
        return state, path

    @staticmethod
    def consumed_cut_deadline(batch: dict) -> None:
        batch["deadline"] = {
            "schema": scheduler.CONTINUOUS_BATCH_DEADLINE_SCHEMA,
            "deadline_at": "2026-08-26T12:00:00Z",
            "next_goal_completed_games": 100,
            "requested_via": scheduler.DEADLINE_REQUESTED_VIA_CUT,
            "cutoff_at": "2026-08-26T12:00:03Z",
            "original_goal_completed_games": 100,
            "actual_completed_games": 2,
            "raw_rows": batch["rows"],
            "raw_rows_sha256": "a" * 64,
            "frozen_rows": batch["rows"],
            "dropped_trailing_records": 0,
        }
        batch["raw_rows"] = batch["rows"]

    def test_cut_request_becomes_the_running_batch_deadline(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root)
            request = scheduler.write_cut_request(root, deadline_at=self.DEADLINE, note="table refresh")
            with self.assertRaises(scheduler.SchedulerError):
                scheduler.write_cut_request(root, deadline_at=self.DEADLINE)

            self.assertEqual(scheduler.adopt_cut_request(root, path, state), self.DEADLINE)

            deadline = state["current"]["deadline"]
            self.assertEqual(deadline["schema"], scheduler.CONTINUOUS_BATCH_DEADLINE_SCHEMA)
            self.assertEqual(deadline["deadline_at"], "2026-08-26T12:00:00Z")
            self.assertEqual(deadline["next_goal_completed_games"], 100)
            self.assertEqual(deadline["requested_via"], scheduler.DEADLINE_REQUESTED_VIA_CUT)
            self.assertEqual(deadline["note"], "table refresh")
            scheduler.validate_state(state)
            self.assertEqual(scheduler.batch_deadline(state["current"]), self.DEADLINE)
            # Durable before the request file moves into the batch's audit directory.
            persisted = json.loads(path.read_text(encoding="utf-8"))
            self.assertEqual(persisted["current"]["deadline"]["deadline_at"], "2026-08-26T12:00:00Z")
            self.assertFalse(request.exists())
            self.assertTrue((root / state["current"]["directory"] / scheduler.CUT_REQUEST_NAME).is_file())
            self.assertIsNone(scheduler.adopt_cut_request(root, path, state))

    def test_a_pending_request_from_an_older_cut_command_still_applies(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root)
            scheduler.atomic_json(scheduler.cut_request_path(root), {
                "schema": scheduler.CUT_REQUEST_SCHEMA,
                "deadline_at": scheduler.utc_timestamp(self.DEADLINE),
                "requested_at": scheduler.utc_now(),
            })
            self.assertEqual(scheduler.adopt_cut_request(root, path, state), self.DEADLINE)
            self.assertEqual(scheduler.batch_deadline(state["current"]), self.DEADLINE)

    def test_cut_request_that_cannot_apply_is_set_aside_with_its_reason(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root)
            state["current"]["phase"] = "frozen"
            scheduler.write_cut_request(root, deadline_at=self.DEADLINE)

            self.assertIsNone(scheduler.adopt_cut_request(root, path, state))

            self.assertNotIn("deadline", state["current"])
            self.assertFalse(scheduler.cut_request_path(root).exists())
            rejected = sorted(root.glob("cut-request.rejected-*.json"))
            self.assertEqual(len(rejected), 1)
            record = json.loads(rejected[0].read_text(encoding="utf-8"))
            self.assertIn("not running", record["rejected"])
            self.assertIn(scheduler.CUT_REQUEST_SCHEMA, record["request"])

            state["current"]["phase"] = "running"
            state["current"]["deadline"] = {
                "schema": scheduler.CONTINUOUS_BATCH_DEADLINE_SCHEMA,
                "deadline_at": "2026-08-26T13:00:00Z",
                "next_goal_completed_games": 100,
            }
            scheduler.write_cut_request(root, deadline_at=self.DEADLINE)
            self.assertIsNone(scheduler.adopt_cut_request(root, path, state))
            self.assertEqual(state["current"]["deadline"]["deadline_at"], "2026-08-26T13:00:00Z")
            self.assertEqual(len(list(root.glob("cut-request.rejected-*.json"))), 2)

    def test_restart_without_deadline_flags_keeps_a_cut_deadline(self):
        state = scheduler.new_state(2_100, 100)
        state["current"]["deadline"] = {
            "schema": scheduler.CONTINUOUS_BATCH_DEADLINE_SCHEMA,
            "deadline_at": "2026-08-26T12:00:00Z",
            "next_goal_completed_games": 100,
            "requested_via": scheduler.DEADLINE_REQUESTED_VIA_CUT,
        }
        scheduler.verify_deadline_invocation(state, deadline_at=None, next_goal_games=None)
        del state["current"]["deadline"]["requested_via"]
        with self.assertRaises(scheduler.SchedulerError):
            scheduler.verify_deadline_invocation(state, deadline_at=None, next_goal_games=None)

    def test_unchanged_service_arguments_load_a_state_frozen_by_a_cut(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root, seed=2_200)
            batch = state["current"]
            self.consumed_cut_deadline(batch)
            batch.update({"phase": "frozen", "goal_completed_games": 2, "complete_games": 2,
                          "complete_seats": 12, "wins": 2, "frozen_at": "2026-08-26T12:00:03Z"})
            state["goal_completed_games"] = 2
            scheduler.validate_state(state)
            scheduler.atomic_json(path, state)

            loaded = scheduler.load_state(path, seed_floor=None, goal_games=100)

            self.assertEqual(loaded["goal_completed_games"], 2)
            with self.assertRaises(scheduler.SchedulerError):
                scheduler.load_state(path, seed_floor=None, goal_games=3_000)

    def test_status_reads_while_another_process_holds_the_lock(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.running_state(root)
            with (root / "scheduler.lock").open("a+") as lock:
                scheduler.fcntl.flock(lock.fileno(), scheduler.fcntl.LOCK_EX | scheduler.fcntl.LOCK_NB)
                import io
                from contextlib import redirect_stdout
                buffer = io.StringIO()
                with redirect_stdout(buffer):
                    code = scheduler.main(["status", "--state-dir", str(root), "--json"])
            self.assertEqual(code, 0)
            report = json.loads(buffer.getvalue())
            self.assertEqual(report["schema"], "continuous_batch_status/v1")
            self.assertEqual(report["phase"], "running")
            self.assertIn("source_build", report)
            self.assertTrue(report["scheduler_running"])
            self.assertEqual(report["remaining_games"], 100)
            self.assertIsNone(report["games_per_hour"])
            self.assertFalse(report["cut_request_pending"])

    def test_cut_command_only_targets_a_running_batch(self):
        import io
        from contextlib import redirect_stderr, redirect_stdout
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root)
            with redirect_stdout(io.StringIO()):
                self.assertEqual(scheduler.main(["cut", "--state-dir", str(root), "--in", "0"]), 0)
            request = json.loads(scheduler.cut_request_path(root).read_text(encoding="utf-8"))
            self.assertEqual(request["schema"], scheduler.CUT_REQUEST_SCHEMA)
            self.assertEqual(request["batch_id"], state["current"]["id"])
            scheduler.parse_utc_timestamp(request["deadline_at"], name="request deadline")
            scheduler.cut_request_path(root).unlink()

            state["current"]["phase"] = "frozen"
            scheduler.atomic_json(path, state)
            errors = io.StringIO()
            with redirect_stderr(errors):
                self.assertEqual(scheduler.main(["cut", "--state-dir", str(root)]), 2)
            self.assertIn("only a running batch can be cut", errors.getvalue())
            self.assertFalse(scheduler.cut_request_path(root).exists())

    def test_publish_command_refuses_a_running_batch(self):
        import io
        from contextlib import redirect_stderr
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.running_state(root)
            errors = io.StringIO()
            with redirect_stderr(errors):
                code = scheduler.main([
                    "publish", "--state-dir", str(root), "--repo", str(scheduler.ROOT),
                    "--goal-games", "100"])
            self.assertEqual(code, 2)
            self.assertIn("publish applies to a frozen batch", errors.getvalue())

    def test_run_segment_adopts_a_cut_request_and_stops_its_child(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root, seed=2_300)
            batch = state["current"]
            binary = root / "fake-gene-screen"
            binary.write_text("#!/bin/sh\nexec sleep 30\n", encoding="utf-8")
            binary.chmod(0o755)
            batch["source"] = {"binary": str(binary), "worktree": str(root), "commit": "a"}
            reservation = batch["reservations"][0]
            scheduler.write_cut_request(root, deadline_at=dt.datetime.now(dt.timezone.utc))

            result = scheduler.run_segment(root, path, state, batch, reservation, jobs=1)

            self.assertTrue(result.stopped_at_deadline)
            self.assertIsNotNone(reservation["deadline_stopped_at"])
            self.assertEqual(reservation["launch_state"], "finished")
            self.assertEqual(reservation["complete_games_at_start"], 0)
            self.assertEqual(batch["deadline"]["requested_via"], scheduler.DEADLINE_REQUESTED_VIA_CUT)
            self.assertIsNotNone(scheduler.batch_deadline(batch))
            self.assertTrue((root / batch["directory"] / scheduler.CUT_REQUEST_NAME).is_file())


    def segment_command(self, root: Path, state: dict, path: Path, **options) -> list[str]:
        """What one segment of ``state``'s batch is launched with."""
        batch = state["current"]
        binary = root / "fake-gene-screen"
        binary.write_text(f'#!/bin/sh\nprintf "%s\\n" "$@" > {root}/command\n', encoding="utf-8")
        binary.chmod(0o755)
        batch["source"] = {"binary": str(binary), "worktree": str(root), "commit": "a"}
        scheduler.run_segment(root, path, state, batch, batch["reservations"][-1], jobs=1,
                              **options)
        return (root / "command").read_text(encoding="utf-8").splitlines()

    @staticmethod
    def closed_by(command: list[str]) -> str | None:
        return command[command.index("--victory-mask") + 1] if "--victory-mask" in command else None

    def test_a_batch_plays_the_victory_cycle_unless_told_otherwise(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root, seed=2_400)
            self.assertEqual(self.closed_by(self.segment_command(root, state, path)),
                             "cycle:none,diplomatic,diplomatic+religious")
            self.assertEqual(state["current"]["victory_mask"], scheduler.VICTORY_MASK)
            self.assertEqual(scheduler.status_report(root, state)["victory_mask"],
                             scheduler.VICTORY_MASK)

    def test_every_lane_open_is_a_batchs_own_choice(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root, seed=2_500)
            command = self.segment_command(root, state, path,
                                           victory_mask=scheduler.ALL_LANES_OPEN)
            self.assertIsNone(self.closed_by(command))
            # A later segment of the same batch: one batch is one header.
            self.assertIsNone(self.closed_by(self.segment_command(root, state, path)))

    def test_a_batch_begun_before_the_mask_was_recorded_reads_it_from_its_rows(self):
        for header, closed in ((
                {"kind": "header", "victory_mask": "rotate:2"}, "rotate:2"),
                ({"kind": "header", "victory_mask": ""}, None),
                ({"kind": "header"}, None)):
            with self.subTest(header=header), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state, path = self.running_state(root, seed=2_600)
                rows = scheduler.rows_path(root, state["current"])
                rows.parent.mkdir(parents=True, exist_ok=True)
                rows.write_text(json.dumps(header) + "\n", encoding="utf-8")
                self.assertEqual(self.closed_by(self.segment_command(root, state, path)), closed)

    @staticmethod
    def dealt(command: list[str]) -> str | None:
        return command[command.index("--table-mix") + 1] if "--table-mix" in command else None

    @staticmethod
    def with_tables(root: Path) -> None:
        source = root / scheduler.TABLE_MIX_SOURCE
        source.parent.mkdir(parents=True)
        source.write_text("", encoding="utf-8")

    def test_a_batch_plays_the_table_mix_once_its_source_can(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state, path = self.running_state(root, seed=2_700)
            # A source pinned before the mix refuses the flag, so it plays on
            # as it was, and so does the rest of its batch.
            self.assertIsNone(self.dealt(self.segment_command(root, state, path)))
            self.assertEqual(state["current"]["table_mix"], scheduler.STANDARD_ONLY)
            self.with_tables(root)
            self.assertIsNone(self.dealt(self.segment_command(root, state, path)))
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.with_tables(root)
            state, path = self.running_state(root, seed=2_800)
            self.assertEqual(self.dealt(self.segment_command(root, state, path)), "cpl:70,standard:30")
            self.assertEqual(scheduler.status_report(root, state)["table_mix"], scheduler.TABLE_MIX)
            # The daemon is restarted with another mix: one batch is one header.
            again = self.segment_command(root, state, path, table_mix=scheduler.STANDARD_ONLY)
            self.assertEqual(self.dealt(again), scheduler.TABLE_MIX)

    def test_a_batch_under_way_keeps_the_tables_its_rows_say(self):
        for header, mix in (({"kind": "header"}, None),
                            ({"kind": "header", "table_mix": "cpl:1,standard:1"}, "cpl:1,standard:1")):
            with self.subTest(header=header), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                self.with_tables(root)
                state, path = self.running_state(root, seed=2_900)
                rows = scheduler.rows_path(root, state["current"])
                rows.parent.mkdir(parents=True, exist_ok=True)
                rows.write_text(json.dumps(header) + "\n", encoding="utf-8")
                self.assertEqual(self.dealt(self.segment_command(root, state, path)), mix)

    def test_the_seats_of_a_mix_are_the_ones_the_engine_deals(self):
        self.assertEqual(scheduler.expected_seats(10_000, scheduler.TABLE_MIX), 88_000)
        self.assertEqual(scheduler.expected_seats(10_000, None), 60_000)
        self.assertEqual(scheduler.expected_seats(10_000, scheduler.STANDARD_ONLY), 60_000)
        rust = (scheduler.ROOT / scheduler.TABLE_MIX_SOURCE).read_text(encoding="utf-8")
        self.assertIn(f"const CPL_MAJORS: usize = {scheduler.TABLE_SEATS['cpl']};", rust)
        for right in (scheduler.TABLE_MIX, scheduler.STANDARD_ONLY, "cpl:100", "cpl:1,standard:1", "cpl:80,standard:20"):
            self.assertEqual(scheduler.table_mix(right), right)
        for wrong in ("cpl", "cpl:x", "duel:3", "cpl:0", "", "standard:100", "cpl:2,standard:1", "cpl:0,standard:1"):
            with self.assertRaises(argparse.ArgumentTypeError):
                scheduler.table_mix(wrong)

    def mixed_rows(self, first: int) -> list[dict]:
        """One segment of a CPL game of ten seats and a standard one of six."""
        header = {"kind": "header", "all_seats": True, "design": "independent", "players": 6,
                  "table_mix": "cpl:1,standard:1",
                  "tables": {"cpl": {"players": 10, "games": 1}, "standard": {"players": 6, "games": 1}},
                  "batch": {"seed_first": first, "seed_last": first + 1, "target_games": 2,
                            "target_seats": 16}}
        seats = [{"kind": "game", "seed": first + game, "arm": 0, "game": game, "seat": seat,
                  "win": seat == 0, "winner": 0, **({"table": "cpl"} if game == 0 else {})}
                 for game, players in ((0, 10), (1, 6)) for seat in range(players)]
        return [header, *seats]

    def test_the_status_of_a_mixed_batch_is_its_own_tables(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(3_000, 2)
            batch = state["current"]
            batch["table_mix"] = "cpl:1,standard:1"
            self.assertEqual(scheduler.reserve_segment(state, scheduler.empty_status())["target_seats"], 16)
            rows = scheduler.rows_path(root, batch)
            rows.parent.mkdir(parents=True, exist_ok=True)
            rows.write_text("".join(json.dumps(row) + "\n" for row in self.mixed_rows(3_000)), encoding="utf-8")
            status = scheduler.refresh_status(root, state)
            self.assertEqual((status["complete_games"], status["complete_seats"]), (2, 16))
            batch["table_mix"] = scheduler.STANDARD_ONLY
            with self.assertRaisesRegex(scheduler.SchedulerError, "not dealt this batch's tables"):
                scheduler.refresh_status(root, state)

    def test_a_deadline_keeps_the_whole_games_of_either_table(self):
        with tempfile.TemporaryDirectory() as temporary:
            raw, target = Path(temporary) / "raw.jsonl", Path(temporary) / "frozen.jsonl"
            lines = [json.dumps(row) + "\n" for row in self.mixed_rows(3_100)]
            for kept, games in ((len(lines), 2), (len(lines) - 2, 1), (8, 0)):
                raw.write_text("".join(lines[:kept]), encoding="utf-8")
                status, dropped = scheduler.snapshot_complete_prefix(raw, target)
                self.assertEqual(status["complete_games"], games)
                self.assertEqual(status["complete_seats"], [0, 10, 16][games])
                self.assertEqual(dropped, kept - 1 - status["complete_seats"])

    def test_repeated_tick_outcomes_are_logged_once_with_their_count(self):
        log = scheduler.OutcomeLog()
        self.assertTrue(log.note("active_segment").endswith(" active_segment"))
        self.assertIsNone(log.note("active_segment"))
        self.assertIsNone(log.note("active_segment"))
        self.assertTrue(log.note("frozen_deadline").endswith(
            " frozen_deadline (previous outcome repeated 2 more times)"))
        self.assertTrue(log.note("awaiting_publication").endswith(" awaiting_publication"))


class AutomationRecovery(unittest.TestCase):
    def test_stop_after_publish_never_rotates_even_after_restart(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / ".git").mkdir()
            state = scheduler.new_state(1000, 1)
            state["current"]["phase"] = "frozen"
            path = root / "scheduler-state.json"
            scheduler.atomic_json(path, state)

            def publish(_root, state_path, current, **kwargs):
                self.assertTrue(kwargs["publish"])
                current["current"]["phase"] = "published"
                scheduler.atomic_json(state_path, current)
                return "published"

            args = ["run", "--state-dir", str(root), "--repo", str(root),
                    "--goal-games", "1", "--machine", "test", "--stop-after-publish"]
            with mock.patch.object(scheduler, "tick", side_effect=publish) as tick, \
                    mock.patch.object(scheduler, "checkpoint_progress"):
                self.assertEqual(scheduler.main(args), 0)
                self.assertEqual(tick.call_count, 1)
                tick.reset_mock()
                self.assertEqual(scheduler.main(args), 0)
                tick.assert_not_called()

    def test_running_segment_persists_progress_before_child_exits(self):
        import subprocess
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1000, 2)
            batch = state["current"]
            reservation = scheduler.reserve_segment(state, scheduler.empty_status())
            binary = root / "fake-binary"
            binary.touch()
            batch["source"] = {"binary": str(binary), "worktree": str(root), "commit": "a"}
            complete_rows(root / batch["rows"], seed_first=1000, target_games=2, complete_games=1)
            child = mock.Mock(pid=12345)
            calls = 0

            def wait(**kwargs):
                nonlocal calls
                calls += 1
                if calls == 1:
                    raise subprocess.TimeoutExpired("fake", 1)
                self.assertEqual(json.loads((root / "status.json").read_text())["complete_games"], 1)
                return 0

            child.wait.side_effect = wait
            # The checkpoint is also where a playing daemon starts the next
            # source's build and services handed-off publications.
            prebuilder = mock.Mock(spec=scheduler.Prebuilder)
            publications = mock.Mock(spec=scheduler.PublicationQueue)
            with mock.patch.object(scheduler.subprocess, "Popen", return_value=child) as popen:
                scheduler.run_segment(root, root / "state.json", state, batch, reservation, jobs=1,
                                      prebuilder=prebuilder, publications=publications)
            # The launcher's word on the commit, which an adopted build needs.
            self.assertEqual(popen.call_args.kwargs["env"]["CIVVIS_COMMIT"], "a")
            self.assertEqual(calls, 2)
            prebuilder.poll.assert_called_with(root, state)
            publications.poll.assert_called()

    def test_fingerprint_includes_untracked_report_and_source_diff(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            report = root / "report.json"
            report.write_text('{"games":1}')
            with mock.patch.object(scheduler, "git_output", side_effect=["head", "diff"]):
                first = scheduler.publication_validation_fingerprint(root, "report.json")
            report.write_text('{"games":2}')
            with mock.patch.object(scheduler, "git_output", side_effect=["head", "diff"]):
                second = scheduler.publication_validation_fingerprint(root, "report.json")
            with mock.patch.object(scheduler, "git_output", side_effect=["head", "changed"]):
                third = scheduler.publication_validation_fingerprint(root, "report.json")
            self.assertEqual(len({first, second, third}), 3)

    def test_fingerprint_survives_a_fetch_that_moves_origin_main(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "report.json").write_text('{"games":1}')
            asked: list[tuple[str, ...]] = []

            def git(_repo, *args):
                asked.append(args)
                return "value"

            with mock.patch.object(scheduler, "git_output", side_effect=git):
                scheduler.publication_validation_fingerprint(root, "report.json")
            self.assertFalse(any("origin/main" in args for args in asked), asked)

    def test_a_failure_that_passes_alone_is_reported_not_fatal(self):
        import subprocess
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "logs" / "rust-tests.log"
            full = subprocess.CompletedProcess(
                [], 101, "test server::tests::slow_page ... FAILED\ntest result: FAILED. 9 passed; 1 failed\n",
                "error: 1 target failed\n")
            alone = subprocess.CompletedProcess([], 0, "test result: ok. 1 passed; 0 failed\n", "")
            with mock.patch.object(scheduler.subprocess, "run", side_effect=[full, alone]) as run:
                retried = scheduler.run_rust_tests(root, description="tests",
                                                   log_path=log)
            self.assertEqual(retried, ["server::tests::slow_page"])
            first, second = (call.args[0] for call in run.call_args_list)
            self.assertIn("--no-fail-fast", first)
            self.assertEqual(second[-4:], ["server::tests::slow_page", "--", "--exact", "--test-threads=1"])
            self.assertIn("isolated retry: server::tests::slow_page", log.read_text())

    def test_a_failure_that_fails_alone_still_fails_the_gate(self):
        import subprocess
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            full = subprocess.CompletedProcess([], 101, "test tests::real_bug ... FAILED\n", "")
            alone = subprocess.CompletedProcess([], 101, "test tests::real_bug ... FAILED\n", "")
            filtered_out = subprocess.CompletedProcess([], 0, "test result: ok. 0 passed; 0 failed\n", "")
            for retry in (alone, filtered_out):
                with mock.patch.object(scheduler.subprocess, "run", side_effect=[full, retry]):
                    with self.assertRaisesRegex(scheduler.SchedulerError, "again on its own"):
                        scheduler.run_rust_tests(root, description="tests",
                                                 log_path=root / "rust.log")

    def test_a_broken_build_or_many_failures_is_never_retried(self):
        import subprocess
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            compile_error = subprocess.CompletedProcess([], 101, "", "error[E0425]: cannot find value\n")
            many = subprocess.CompletedProcess(
                [], 101, "".join(f"test tests::t{n} ... FAILED\n" for n in range(4)), "")
            for result in (compile_error, many):
                with mock.patch.object(scheduler.subprocess, "run", return_value=result) as run:
                    with self.assertRaisesRegex(scheduler.SchedulerError, "full log"):
                        scheduler.run_rust_tests(root, description="tests",
                                                 log_path=root / "rust.log")
                self.assertEqual(run.call_count, 1)

    def test_rewriting_identical_generated_bytes_keeps_their_mtime(self):
        import os
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "same.rs").write_text("pub const A: u8 = 1;\n")
            (root / "moved.rs").write_text("pub const B: u8 = 1;\n")
            for name in ("same.rs", "moved.rs"):
                os.utime(root / name, ns=(1_000_000_000, 1_000_000_000))
            snapshots = scheduler.file_snapshots(root, ["same.rs", "moved.rs", "absent.rs"])
            self.assertEqual(set(snapshots), {"same.rs", "moved.rs"})
            (root / "same.rs").write_text("pub const A: u8 = 1;\n")
            (root / "moved.rs").write_text("pub const B: u8 = 2;\n")
            scheduler.restore_unchanged_mtimes(root, snapshots)
            self.assertEqual((root / "same.rs").stat().st_mtime_ns, 1_000_000_000)
            self.assertNotEqual((root / "moved.rs").stat().st_mtime_ns, 1_000_000_000)

    def test_publication_body_names_a_test_that_needed_the_retry(self):
        batch = {
            "id": "b", "complete_games": 1, "complete_seats": 6, "wins": 1,
            "source": {"commit": "c", "binary_sha256": "s"},
            "publication": {"validation_retried": ["server::tests::slow_page"]},
        }
        body = scheduler.publication_body(batch, "r.json", machine="m", agent="a",
                                          coordinated="none", computer="MacBook Pro")
        self.assertIn("`cargo test --profile ci --locked` — passed only on an isolated retry "
                      "under host load: `server::tests::slow_page`", body)
        batch["publication"] = {}
        body = scheduler.publication_body(batch, "r.json", machine="m", agent="a",
                                          coordinated="none", computer="MacBook Pro")
        self.assertIn("- [x] `cargo test --profile ci --locked`\n", body)
        batch["publication"] = {"rust_tests_at_the_gate": True}
        body = scheduler.publication_body(batch, "r.json", machine="m", agent="a",
                                          coordinated="none", computer="MacBook Pro")
        self.assertIn("- [x] `cargo test --profile ci --locked` — left to the gate", body)

    def test_failure_keeps_assertion_stdout_and_stderr_and_full_log(self):
        import subprocess
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "checks" / "rust.log"
            result = subprocess.CompletedProcess([], 101, "assertion failed: expected winner\n",
                                                 "error: test failed\n")
            with mock.patch.object(scheduler.subprocess, "run", return_value=result):
                with self.assertRaises(scheduler.SchedulerError) as caught:
                    scheduler.run_checked(["cargo", "test"], cwd=root,
                                          description="tests", log_path=log)
            self.assertIn("expected winner", str(caught.exception))
            self.assertIn("error: test failed", str(caught.exception))
            self.assertIn(str(log), str(caught.exception))
            self.assertIn("assertion failed", log.read_text())

    def test_validation_retry_skips_only_unchanged_successes(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1000, 1)
            path = root / "scheduler-state.json"
            calls = []

            def check(command, **kwargs):
                calls.append(kwargs["description"])

            with mock.patch.object(scheduler, "publication_validation_fingerprint", return_value="first"), \
                    mock.patch.object(scheduler, "run_checked", side_effect=check), \
                    mock.patch.object(scheduler, "run_rust_tests",
                                      side_effect=scheduler.SchedulerError("test failure")):
                with self.assertRaises(scheduler.SchedulerError):
                    scheduler.validate_publication(root, path, state, root, "report.json",
                                                   games_stopped=True)
            persisted = json.loads(path.read_text())
            self.assertEqual(set(persisted["current"]["publication"]["validation"]),
                             {"ranking", "ranking-tests"})
            with mock.patch.object(scheduler, "publication_validation_fingerprint", return_value="first"), \
                    mock.patch.object(scheduler, "run_checked") as run, \
                    mock.patch.object(scheduler, "run_rust_tests", return_value=[]) as rust:
                scheduler.validate_publication(root, path, persisted, root, "report.json",
                                               games_stopped=True)
                self.assertEqual([call.kwargs["description"] for call in run.call_args_list],
                                 ["check publication diff"])
                self.assertEqual(rust.call_count, 1)
            with mock.patch.object(scheduler, "publication_validation_fingerprint", return_value="changed"), \
                    mock.patch.object(scheduler, "run_checked") as run, \
                    mock.patch.object(scheduler, "run_rust_tests", return_value=[]) as rust:
                scheduler.validate_publication(root, path, persisted, root, "report.json",
                                               games_stopped=True)
                self.assertEqual(run.call_count + rust.call_count, 4)

    def test_mutation_during_validation_cannot_be_reused(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1000, 1)
            with mock.patch.object(scheduler, "publication_validation_fingerprint", side_effect=["before", "after"]), \
                    mock.patch.object(scheduler, "run_checked"), \
                    mock.patch.object(scheduler, "run_rust_tests", return_value=[]):
                with self.assertRaisesRegex(scheduler.SchedulerError, "changed during validation"):
                    scheduler.validate_publication(root, root / "state.json", state, root, "report.json")
            self.assertEqual(state["current"]["publication"]["validation"], {})

    def test_live_progress_preserves_last_good_count_during_partial_write(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1000, 2)
            scheduler.reserve_segment(state, scheduler.empty_status())
            rows = root / state["current"]["rows"]
            complete_rows(rows, seed_first=1000, target_games=2, complete_games=1)
            path = root / "state.json"
            scheduler.checkpoint_progress(root, path, state)
            self.assertEqual(json.loads((root / "status.json").read_text())["complete_games"], 1)
            good = rows.read_text()
            rows.write_text(good + '{"kind":')
            scheduler.checkpoint_progress(root, path, state)
            self.assertEqual(json.loads((root / "status.json").read_text())["complete_games"], 1)
            self.assertIsNotNone(json.loads((root / "progress-error.json").read_text())["error"])
            complete_rows(rows, seed_first=1000, target_games=2, complete_games=2)
            scheduler.checkpoint_progress(root, path, state)
            self.assertEqual(json.loads((root / "status.json").read_text())["complete_games"], 2)
            self.assertIsNone(json.loads((root / "progress-error.json").read_text())["error"])


def git(directory: Path, *args: str) -> str:
    return subprocess.run(["git", "-C", str(directory), *args], check=True,
                          capture_output=True, text=True).stdout.strip()


def commit_files(repo: Path, message: str, files: dict) -> str:
    for name, text in files.items():
        path = repo / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    git(repo, "add", "-A")
    git(repo, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-q", "-m", message)
    return git(repo, "rev-parse", "HEAD")


SOURCE = {
    "Cargo.toml": "[package]\nname = \"x\"\n",
    ".gitignore": "target/\n",
    "README.md": "readme\n",
    "docs/guide.md": "guide\n",
    "docs/unused.md": "unused\n",
    "tools/vocab.json": "{}\n",
    "tools/other.py": "print()\n",
    "src/main.rs": (
        'const GUIDE: &str = include_str!("../docs/guide.md");\n'
        "const VOCAB: &str = include_str!(\n"
        '    concat!(env!("CARGO_MANIFEST_DIR"), "/tools/vocab.json"));\n'
    ),
}


class SerialSpeculativeBuild(unittest.TestCase):
    """A serial boundary builds its publication's head while that waits on CI."""

    def repo(self, root: Path) -> tuple[Path, str]:
        repo = root / "repo"
        repo.mkdir()
        git(repo, "init", "-q", "-b", "main")
        return repo, commit_files(repo, "base", SOURCE)

    def test_the_build_inputs_are_the_source_and_every_file_it_compiles_in(self):
        with tempfile.TemporaryDirectory() as temporary:
            repo, base = self.repo(Path(temporary))
            self.assertEqual(scheduler.compiled_in_files(repo, base),
                             {"docs/guide.md", "tools/vocab.json"})
            # Documents and tools nothing compiles in leave the build alone.
            quiet = commit_files(repo, "docs", {"README.md": "x\n", "docs/unused.md": "x\n",
                                                "tools/other.py": "x\n"})
            self.assertTrue(scheduler.same_build_inputs(repo, base, quiet))
            self.assertTrue(scheduler.same_build_inputs(repo, quiet, quiet))
            for name in ("docs/guide.md", "tools/vocab.json", "src/main.rs", "src/new.rs",
                         "Cargo.toml", "Cargo.lock", "build.rs", "data/rules.json",
                         "rust-toolchain.toml", ".cargo/config.toml"):
                with self.subTest(changed=name):
                    git(repo, "checkout", "-q", quiet)
                    changed = commit_files(repo, name, {name: "changed\n"})
                    self.assertFalse(scheduler.same_build_inputs(repo, quiet, changed))
            # An include this cannot resolve makes every change a different build.
            git(repo, "checkout", "-q", quiet)
            odd = commit_files(repo, "odd", {"src/odd.rs": "const X: &str = include_str!(path!());\n"})
            self.assertIsNone(scheduler.compiled_in_files(repo, odd))
            later = commit_files(repo, "readme", {"README.md": "y\n"})
            self.assertFalse(scheduler.same_build_inputs(repo, odd, later))

    def test_a_prebuild_lock_names_its_pid_and_the_commit_it_builds(self):
        with tempfile.TemporaryDirectory() as temporary:
            lock = Path(temporary) / scheduler.PREBUILD_LOCK_NAME
            lock.write_text("4242\n")
            self.assertEqual(scheduler.prebuild_lock_holder(lock), (4242, None))
            lock.write_text("4242\n" + "f" * 40 + "\n")
            self.assertEqual(scheduler.prebuild_lock_holder(lock), (4242, "f" * 40))
            for text in ("", "not-a-pid\n"):
                lock.write_text(text)
                self.assertIsNone(scheduler.prebuild_lock_holder(lock))
            self.assertIsNone(scheduler.prebuild_lock_holder(Path(temporary) / "missing"))

    def test_a_serial_prebuild_builds_the_commit_it_is_given_in_the_foreground(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            head = "f" * 40
            built = {"commit": head, "worktree": "/w", "binary": "/w/b",
                     "binary_sha256": "e" * 64, "build": "pgo"}
            with mock.patch.object(scheduler, "prepare_source", return_value=built) as prepare, \
                    mock.patch.object(scheduler, "enter_background") as background, \
                    mock.patch.object(scheduler.os, "nice") as nice:
                self.assertEqual(scheduler.main(["prebuild", "--state-dir", str(root), "--repo",
                                                 str(root), "--jobs", "5", "--commit", head,
                                                 "--foreground"]), 0)
            self.assertEqual(prepare.call_args.kwargs, {"build_jobs": 5, "commit": head})
            background.assert_not_called()
            nice.assert_not_called()
            self.assertEqual((root / scheduler.PREBUILD_LOCK_NAME).read_text().split(),
                             [str(os.getpid()), head])
            record = json.loads((root / scheduler.PREBUILT_SOURCE_NAME).read_text())
            self.assertEqual(record["commit"], head)

    def test_prepare_source_pins_a_given_commit_without_fetching(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repo, base = self.repo(root)
            with mock.patch.object(scheduler, "build_gene_screen", return_value="plain") as build, \
                    mock.patch.object(scheduler, "sha256_file", return_value="e" * 64):
                worktree = root / "state" / "sources" / base
                worktree.parent.mkdir(parents=True)
                git(repo, "worktree", "add", "-q", "--detach", str(worktree), base)
                (worktree / "target" / "release").mkdir(parents=True)
                (worktree / "target" / "release" / "gene_screen").write_bytes(b"binary")
                source = scheduler.prepare_source(root / "state", repo, commit=base[:12])
            self.assertEqual(source["commit"], base)
            self.assertEqual(Path(source["worktree"]), worktree)
            build.assert_called_once()

    def test_starting_the_speculative_build_spawns_the_publication_head(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            spawned = []
            head = "a" * 40
            with mock.patch.object(scheduler, "git_output", return_value=head):
                self.assertTrue(scheduler.start_speculative_prebuild(
                    root, root / "repo", root / "publication", build_jobs=6,
                    spawn=lambda command, log, cwd: spawned.append((command, log, cwd))))
            command, log, cwd = spawned[0]
            self.assertEqual(command[:3], [sys.executable, str(scheduler.CHILD_ENTRYPOINT), "prebuild"])
            self.assertEqual(command[3:], ["--state-dir", str(root), "--repo", str(root / "repo"),
                                           "--commit", head, "--foreground", "--jobs", "6"])
            self.assertEqual((log, cwd), (root / "logs" / "prebuild.log", root / "repo"))
            with mock.patch.object(scheduler, "lock_is_held", return_value=True):
                self.assertFalse(scheduler.start_speculative_prebuild(
                    root, root, root, spawn=lambda *a: self.fail("started a second prebuild")))

    def test_a_publication_starts_its_head_building_before_it_ships(self):
        for speculate in (False, True):
            with self.subTest(speculate=speculate), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state = scheduler.new_state(2_000, 1)
                worktree = root / "publication-worktree"
                worktree.mkdir()
                state["current"].update({
                    "phase": "publishing", "complete_games": 1, "complete_seats": 6, "wins": 1,
                    "publication": {"stage": "pushed", "worktree": str(worktree), "pr_number": 123,
                                    "report": "docs/gene_screens/example.json"}})
                order = []

                def run(command, **_kwargs):
                    if command[:3] == ["gh", "pr", "view"]:
                        return SimpleNamespace(stdout=json.dumps(
                            {"state": "OPEN", "mergedAt": None, "mergeCommit": None}))
                    if command[:3] == ["gh", "pr", "list"]:
                        return SimpleNamespace(stdout="[]")
                    order.append("ship")
                    return SimpleNamespace(stdout="")

                with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                        mock.patch.object(scheduler, "validate_analysis"), \
                        mock.patch.object(scheduler, "run_checked", side_effect=run), \
                        mock.patch.object(scheduler, "start_speculative_prebuild",
                                          side_effect=lambda *a, **k: order.append("prebuild")) as start:
                    kwargs = {"speculate": True, "build_jobs": 4} if speculate else {}
                    scheduler.publish_batch(root, root / "scheduler-state.json", state, repo=root,
                                            machine="m", agent="a", **kwargs)
                self.assertEqual(order, ["prebuild", "ship"] if speculate else ["ship"])
                if speculate:
                    self.assertEqual(start.call_args.args, (root, root, worktree))
                    self.assertEqual(start.call_args.kwargs, {"build_jobs": 4})

    def test_a_serial_tick_builds_speculatively_and_adopts_onto_main(self):
        for overlap, speculate, expected in ((False, True, True), (True, True, False),
                                             (False, False, False)):
            with self.subTest(overlap=overlap, speculate=speculate), \
                    tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state = scheduler.new_state(100, 1)
                path = root / "scheduler-state.json"
                scheduler.atomic_json(path, state)
                with mock.patch.object(scheduler, "ensure_source",
                                       side_effect=scheduler.SchedulerError("stop here")) as ensure:
                    with self.assertRaises(scheduler.SchedulerError):
                        scheduler.tick(root, path, state, repo=root, jobs=3, machine="m",
                                       agent="a", publish=True, overlap=overlap,
                                       speculate=speculate)
                self.assertEqual(ensure.call_args.kwargs["speculative"], expected)
                state["current"]["phase"] = "frozen"
                with mock.patch.object(scheduler, "refresh_status",
                                       return_value=scheduler.empty_status()), \
                        mock.patch.object(scheduler, "hand_off_publication"), \
                        mock.patch.object(scheduler, "poll_publications"), \
                        mock.patch.object(scheduler, "publish_batch") as publish:
                    scheduler.tick(root, path, state, repo=root, jobs=3, machine="m", agent="a",
                                   publish=True, overlap=overlap, speculate=speculate)
                if overlap:
                    publish.assert_not_called()
                else:
                    self.assertEqual(publish.call_args.kwargs.get("speculate", False), expected)
                    if expected:
                        self.assertEqual(publish.call_args.kwargs["build_jobs"], 3)

    def test_only_a_plain_serial_run_builds_speculatively(self):
        import contextlib
        import io
        for extra, expected in (([], True), (["--no-speculative-build"], False),
                                (["--overlap-publication"], False)):
            with self.subTest(extra=extra), tempfile.TemporaryDirectory() as temporary, \
                    contextlib.redirect_stdout(io.StringIO()), \
                    mock.patch.object(scheduler, "tick", return_value="awaiting_publication") as tick, \
                    mock.patch.object(scheduler, "checkpoint_progress"), \
                    mock.patch.object(scheduler, "PublicationQueue"), \
                    mock.patch.object(scheduler, "Prebuilder"):
                root = Path(temporary)
                (root / ".git").mkdir()
                scheduler.main(["run", "--state-dir", str(root), "--repo", str(root),
                                "--goal-games", "10", "--seed-floor", "1500", "--jobs", "1",
                                "--machine", "m", *extra])
                self.assertEqual(tick.call_args.kwargs["speculate"], expected)

    # -- adoption onto main, against a real origin ----------------------------------

    def served(self, root: Path) -> tuple[Path, str]:
        """A clone of a bare origin, its base commit pushed as main."""
        origin = root / "origin.git"
        git(root, "init", "-q", "--bare", "-b", "main", str(origin))
        repo, base = self.repo(root)
        git(repo, "remote", "add", "origin", str(origin))
        git(repo, "push", "-q", "origin", "main")
        return repo, base

    def advance_main(self, repo: Path, files: dict) -> str:
        head = commit_files(repo, "main moves", files)
        git(repo, "push", "-q", "origin", "main")
        return head

    def speculative(self, root: Path, repo: Path, commit: str) -> tuple[Path, Path]:
        """What a finished speculative prebuild of ``commit`` leaves behind."""
        state_root = root / "state"
        worktree = state_root / "sources" / commit
        git(repo, "worktree", "add", "-q", "--detach", str(worktree), commit)
        binary = worktree / "target" / "release" / "gene_screen"
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b"built from the publication head")
        scheduler.atomic_json(state_root / scheduler.PREBUILT_SOURCE_NAME, {
            "schema": scheduler.PREBUILT_SOURCE_SCHEMA, "prepared_at": scheduler.utc_now(),
            "commit": commit, "worktree": str(worktree), "binary": str(binary),
            "binary_sha256": scheduler.sha256_file(binary), "build": "pgo"})
        return state_root, worktree

    def test_a_build_of_the_publication_head_is_adopted_for_a_main_that_built_the_same(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as temporary, contextlib.redirect_stdout(io.StringIO()):
            root = Path(temporary)
            repo, base = self.served(root)
            head = commit_files(repo, "publication", {"src/genes.rs": "// genome\n"})
            git(repo, "push", "-q", "origin", "main")
            state_root, worktree = self.speculative(root, repo, head)
            # Another PR lands while the publication waits: documents only.
            main = self.advance_main(repo, {"README.md": "another PR\n"})
            source = scheduler.adopt_prebuilt_source(state_root, onto_main_of=repo)
            self.assertEqual(source["commit"], main)
            self.assertEqual(git(worktree, "rev-parse", "HEAD"), main)
            self.assertEqual(git(worktree, "status", "--porcelain"), "")
            self.assertFalse((state_root / scheduler.PREBUILT_SOURCE_NAME).exists())

    def test_a_main_that_changed_a_build_input_builds_its_own(self):
        import contextlib
        import io
        for files in ({"src/other.rs": "// another PR\n"}, {"docs/guide.md": "compiled in\n"}):
            with self.subTest(files=files), tempfile.TemporaryDirectory() as temporary, \
                    contextlib.redirect_stdout(io.StringIO()):
                root = Path(temporary)
                repo, base = self.served(root)
                state_root, worktree = self.speculative(root, repo, base)
                self.advance_main(repo, files)
                self.assertIsNone(scheduler.adopt_prebuilt_source(state_root, onto_main_of=repo))
                self.assertEqual(git(worktree, "rev-parse", "HEAD"), base)
                self.assertFalse((state_root / scheduler.PREBUILT_SOURCE_NAME).exists())
                built = {"commit": "d" * 40, "worktree": "/w", "binary": "/w/b",
                         "binary_sha256": "e" * 64, "build": "plain"}
                with mock.patch.object(scheduler, "prepare_source", return_value=built) as prepare:
                    scheduler.ensure_source(state_root, scheduler.new_state(1, 1), repo,
                                            speculative=True)
                prepare.assert_called_once()

    def test_a_running_build_for_a_changed_main_is_stopped_not_waited_for(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as temporary, contextlib.redirect_stdout(io.StringIO()):
            root = Path(temporary)
            repo, base = self.served(root)
            self.advance_main(repo, {"src/other.rs": "// another PR\n"})
            state_root = root / "state"
            state_root.mkdir()
            (state_root / scheduler.PREBUILD_LOCK_NAME).write_text(f"4242\n{base}\n")
            with mock.patch.object(scheduler, "lock_is_held", return_value=True), \
                    mock.patch.object(scheduler, "stop_prebuild", return_value=True) as stop, \
                    mock.patch.object(scheduler.time, "sleep",
                                      side_effect=AssertionError("waited on a useless build")):
                self.assertIsNone(scheduler.adopt_prebuilt_source(state_root, onto_main_of=repo))
            stop.assert_called_once()

    def test_a_running_build_for_an_unchanged_main_is_waited_for_and_adopted(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as temporary, contextlib.redirect_stdout(io.StringIO()):
            root = Path(temporary)
            repo, base = self.served(root)
            main = self.advance_main(repo, {"tools/other.py": "# another PR\n"})
            state_root = root / "state"
            state_root.mkdir()
            (state_root / scheduler.PREBUILD_LOCK_NAME).write_text(f"4242\n{base}\n")
            polls = {"n": 0}

            def held(_path):
                polls["n"] += 1
                if polls["n"] == 3:
                    self.speculative(root, repo, base)
                return polls["n"] < 3

            with mock.patch.object(scheduler, "lock_is_held", side_effect=held), \
                    mock.patch.object(scheduler, "lift_prebuild_from_background", return_value=0), \
                    mock.patch.object(scheduler, "stop_prebuild",
                                      side_effect=AssertionError("stopped a good build")), \
                    mock.patch.object(scheduler.time, "sleep"):
                source = scheduler.adopt_prebuilt_source(state_root, onto_main_of=repo)
            self.assertEqual(source["commit"], main)

    def test_stopping_a_prebuild_ends_only_a_prebuild_group(self):
        with tempfile.TemporaryDirectory() as temporary:
            lock = Path(temporary) / scheduler.PREBUILD_LOCK_NAME
            lock.write_text("4242\n" + "f" * 40 + "\n")
            for command_line, expected in (("python3 x.py prebuild --commit f\n", True),
                                           ("/usr/bin/some-editor\n", False)):
                with self.subTest(command_line=command_line), \
                        mock.patch.object(scheduler.subprocess, "run",
                                          return_value=subprocess.CompletedProcess([], 0,
                                                                                    command_line, "")), \
                        mock.patch.object(scheduler.os, "killpg") as killpg:
                    self.assertEqual(scheduler.stop_prebuild(lock), expected)
                    if expected:
                        killpg.assert_called_once_with(4242, scheduler.signal.SIGTERM)
                    else:
                        killpg.assert_not_called()



class SerialPublicationTests(unittest.TestCase):
    """A serial daemon's publication runs the Rust suite; one beside games does not."""

    def validate(self, **kwargs) -> tuple[int, dict]:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            state = scheduler.new_state(1000, 1)
            with mock.patch.object(scheduler, "publication_validation_fingerprint", return_value="f"), \
                    mock.patch.object(scheduler, "run_checked"), \
                    mock.patch.object(scheduler, "run_rust_tests", return_value=[]) as rust:
                scheduler.validate_publication(root, root / "state.json", state, root,
                                               "report.json", **kwargs)
            return rust.call_count, state["current"]["publication"]

    def test_the_gate_alone_runs_the_rust_suite_beside_running_games(self):
        for kwargs in ({}, {"games_stopped": False}):
            ran, publication = self.validate(**kwargs)
            self.assertEqual(ran, 0)
            self.assertTrue(publication["rust_tests_at_the_gate"])
            self.assertEqual(set(publication["validation"]), {"ranking", "ranking-tests", "diff"})
        ran, publication = self.validate(games_stopped=True)
        self.assertEqual(ran, 1)
        self.assertFalse(publication["rust_tests_at_the_gate"])
        self.assertIn("rust-tests", publication["validation"])

    def test_the_gate_runs_the_whole_rust_suite(self):
        workflow = (Path(scheduler.__file__).resolve().parents[1]
                    / ".github/workflows/tests.yml").read_text(encoding="utf-8")
        for share in ("1/2", "2/2"):
            self.assertIn(f"tools/harness_share.py {share} -- cargo test --profile ci --locked --lib", workflow)

    def test_a_publication_passes_on_whether_its_games_are_stopped(self):
        for kwargs, expected in (({}, False), ({"games_stopped": False}, False),
                                 ({"games_stopped": True}, True)):
            with self.subTest(kwargs=kwargs), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state, batch, _worktree = PublicationRecovery.pushed_publication(None, root)
                batch["publication"]["stage"] = "claimed"

                def run(command, **_kwargs):
                    if command[:3] == ["gh", "pr", "view"]:
                        return SimpleNamespace(stdout=json.dumps({"state": "OPEN"}))
                    if command[:2] == ["git", "status"]:
                        return SimpleNamespace(stdout=" M docs/gene_ledger.json\n"
                                                      "?? docs/gene_screens/example.json")
                    return SimpleNamespace(stdout="")

                reached = scheduler.SchedulerError("validation reached")
                with mock.patch.object(scheduler, "refresh_status", return_value={"complete_games": 1}), \
                        mock.patch.object(scheduler, "validate_analysis"), \
                        mock.patch.object(scheduler, "write_reporting_artifact"), \
                        mock.patch.object(scheduler.subprocess, "run",
                                          return_value=SimpleNamespace(returncode=0)), \
                        mock.patch.object(scheduler, "run_checked", side_effect=run), \
                        mock.patch.object(scheduler, "validate_publication",
                                          side_effect=reached) as validate:
                    with self.assertRaisesRegex(scheduler.SchedulerError, "validation reached"):
                        scheduler.publish_batch(root, root / "scheduler-state.json", state,
                                                repo=root, machine="m", agent="a", **kwargs)
                self.assertEqual(validate.call_args.kwargs.get("games_stopped"), expected)

    def test_a_serial_tick_tells_its_publication_the_games_are_stopped(self):
        for overlap, games_stopped, expected in ((False, True, True), (False, False, False),
                                                 (True, True, None)):
            with self.subTest(overlap=overlap, games_stopped=games_stopped), \
                    tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                state = scheduler.new_state(100, 1)
                path = root / "scheduler-state.json"
                state["current"]["phase"] = "frozen"
                scheduler.atomic_json(path, state)
                with mock.patch.object(scheduler, "refresh_status",
                                       return_value=scheduler.empty_status()), \
                        mock.patch.object(scheduler, "hand_off_publication"), \
                        mock.patch.object(scheduler, "poll_publications"), \
                        mock.patch.object(scheduler, "publish_batch") as publish:
                    scheduler.tick(root, path, state, repo=root, jobs=3, machine="m", agent="a",
                                   publish=True, overlap=overlap, games_stopped=games_stopped)
                if expected is None:
                    publish.assert_not_called()
                else:
                    self.assertEqual(publish.call_args.kwargs.get("games_stopped", False), expected)
                    self.assertNotIn("speculate", publish.call_args.kwargs)

    def test_only_a_daemon_publishing_its_own_stopped_batch_says_so(self):
        import contextlib
        import io
        for extra, expected in (([], True), (["--no-speculative-build"], True),
                                (["--overlap-publication"], False),
                                (["--stop-after-publish"], False)):
            with self.subTest(extra=extra), tempfile.TemporaryDirectory() as temporary, \
                    contextlib.redirect_stdout(io.StringIO()), \
                    mock.patch.object(scheduler, "tick", return_value="awaiting_publication") as tick, \
                    mock.patch.object(scheduler, "checkpoint_progress"), \
                    mock.patch.object(scheduler, "PublicationQueue"), \
                    mock.patch.object(scheduler, "Prebuilder"):
                root = Path(temporary)
                (root / ".git").mkdir()
                scheduler.main(["run", "--state-dir", str(root), "--repo", str(root),
                                "--goal-games", "10", "--seed-floor", "1500", "--jobs", "1",
                                "--machine", "m", *extra])
                self.assertEqual(tick.call_args.kwargs["games_stopped"], expected)

class DiskRetentionTests(unittest.TestCase):
    """Pinned sources and retired batches must not grow disk without bound."""

    def init_repo(self, root: Path) -> tuple[Path, str, str]:
        repo = root / "repo"
        repo.mkdir()
        git(repo, "init", "-q", "-b", "main")
        git(repo, "config", "user.name", "Test")
        git(repo, "config", "user.email", "test@example.invalid")
        (repo / ".gitignore").write_text("/target\n", encoding="utf-8")
        (repo / "Cargo.toml").write_text('[package]\nname = "demo"\n', encoding="utf-8")
        (repo / "docs").mkdir()
        (repo / "docs" / "big.json").write_bytes(b"x" * (32 * 1024))
        git(repo, "add", ".")
        git(repo, "commit", "-qm", "base")
        first = git(repo, "rev-parse", "HEAD")
        (repo / "Cargo.toml").write_text('[package]\nname = "demo"\nversion = "0.1.0"\n', encoding="utf-8")
        git(repo, "commit", "-qam", "second")
        second = git(repo, "rev-parse", "HEAD")
        return repo, first, second

    def add_source(self, repo: Path, dest: Path, commit: str, *, age_seconds: float = 0.0) -> Path:
        dest.parent.mkdir(parents=True, exist_ok=True)
        git(repo, "worktree", "add", "-q", "--detach", str(dest), commit)
        binary = dest / "target" / "release" / "gene_screen"
        binary.parent.mkdir(parents=True, exist_ok=True)
        binary.write_bytes(b"bin")
        if age_seconds > 0:
            old = scheduler.time.time() - age_seconds
            for marker in (dest, dest / ".git", dest / "target", dest / "target" / "release", binary):
                if marker.exists():
                    os.utime(marker, (old, old))
        return dest

    def test_prune_pinned_build_intermediates_keeps_binary_and_profdata(self):
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary)
            release = source / "target" / "release"
            pgo = source / "target" / "pgo"
            (release / "deps").mkdir(parents=True)
            (release / "deps" / "crate.rlib").write_bytes(b"rlib")
            (release / "incremental").mkdir()
            (release / "build").mkdir()
            (release / ".fingerprint").mkdir()
            (release / "examples").mkdir()
            (release / "gene_screen.d").write_text("deps", encoding="utf-8")
            (pgo / "raw").mkdir(parents=True)
            (pgo / "raw" / "0.profraw").write_bytes(b"raw")
            (pgo / "instrumented").mkdir()
            (pgo / "training.jsonl").write_text("{}\n", encoding="utf-8")
            (pgo / "merged.profdata").write_bytes(b"profdata")
            (source / "target" / "curated-screen-build.json").write_text("{}", encoding="utf-8")

            # Without the built binary, nothing is touched.
            self.assertEqual(scheduler.prune_pinned_build_intermediates(source), 0)
            self.assertTrue((release / "deps").is_dir())

            (release / "gene_screen").write_bytes(b"binary")
            removed = scheduler.prune_pinned_build_intermediates(source)
            self.assertGreaterEqual(removed, 8)
            self.assertTrue((release / "gene_screen").is_file())
            self.assertTrue((pgo / "merged.profdata").is_file())
            self.assertTrue((source / "target" / "curated-screen-build.json").is_file())
            for gone in (release / "deps", release / "incremental", release / "build",
                         release / ".fingerprint", release / "examples", release / "gene_screen.d",
                         pgo / "raw", pgo / "instrumented", pgo / "training.jsonl"):
                self.assertFalse(gone.exists(), f"expected {gone} to be pruned")

    def test_checkout_detached_source_populates_clean_worktree(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repo, first, second = self.init_repo(root)
            dest = root / "state" / "sources" / second
            import civvis_collab
            with mock.patch.object(civvis_collab, "populate_worktree",
                                   wraps=civvis_collab.populate_worktree) as populate:
                scheduler.checkout_detached_source(repo, dest, second)
            populate.assert_called_once_with(repo, dest)
            self.assertEqual(git(dest, "rev-parse", "HEAD"), second)
            self.assertEqual(git(dest, "status", "--porcelain"), "")
            self.assertEqual((dest / "docs" / "big.json").read_bytes(), b"x" * (32 * 1024))
            # Also works for an older commit whose tracked file differs from repo HEAD.
            older = root / "state" / "sources" / first
            scheduler.checkout_detached_source(repo, older, first)
            self.assertEqual(git(older, "rev-parse", "HEAD"), first)
            self.assertEqual(git(older, "status", "--porcelain"), "")

    def test_prune_unused_sources_reclaims_only_clean_old_unreferenced_worktrees(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repo, first, second = self.init_repo(root)
            state_root = root / "state"
            state = scheduler.new_state(100, 10)
            old_age = 10 * 3600.0

            current_src = self.add_source(repo, state_root / "sources" / "curr", second, age_seconds=old_age)
            state["current"]["source"] = {"commit": "curr", "worktree": str(current_src)}

            next_src = self.add_source(repo, state_root / "sources" / "next", second, age_seconds=old_age)
            scheduler.atomic_json(state_root / scheduler.PREBUILT_SOURCE_NAME,
                                  {"commit": "next", "worktree": str(next_src)})

            pending_src = self.add_source(repo, state_root / "sources" / "pending", first, age_seconds=old_age)
            pending_child = scheduler.new_state(10, 10)
            pending_child["current"]["id"] = "20261201T000000Z-aaaa"
            pending_child["current"]["phase"] = "publishing"
            pending_child["current"]["source"] = {"commit": "pending", "worktree": str(pending_src)}
            scheduler.atomic_json(
                state_root / "publications" / "20261201T000000Z-aaaa" / "scheduler-state.json",
                pending_child,
            )

            prewarm_src = self.add_source(repo, state_root / "sources" / "prewarm", second, age_seconds=old_age)
            scheduler.atomic_json(state_root / "prewarm" / "last-attempt.json", {"commit": "prewarm"})

            dirty_src = self.add_source(repo, state_root / "sources" / "dirty", first, age_seconds=old_age)
            (dirty_src / "Cargo.toml").write_text("modified\n", encoding="utf-8")

            fresh_src = self.add_source(repo, state_root / "sources" / "fresh", first, age_seconds=60.0)
            live_src = self.add_source(repo, state_root / "sources" / "live", first, age_seconds=old_age)
            obsolete_src = self.add_source(repo, state_root / "sources" / "obsolete", first, age_seconds=old_age)

            pub_child = scheduler.new_state(1, 10)
            pub_child["current"]["id"] = "20261101T000000Z-bbbb"
            pub_child["current"]["phase"] = "published"
            pub_child_root = state_root / "publications" / "20261101T000000Z-bbbb"
            scheduler.atomic_json(pub_child_root / "scheduler-state.json", pub_child)
            leaked_src = self.add_source(repo, pub_child_root / "sources" / "leaked", first, age_seconds=old_age)

            with mock.patch.object(scheduler, "command_lines",
                                   return_value=[f"{live_src}/target/release/gene_screen --games 10"]):
                dry = scheduler.prune_unused_sources(state_root, state, repo, dry_run=True)
                self.assertEqual(set(dry), {obsolete_src, leaked_src})
                self.assertTrue(obsolete_src.is_dir())
                removed = scheduler.prune_unused_sources(state_root, state, repo, dry_run=False)
            self.assertEqual(set(removed), {obsolete_src, leaked_src})
            self.assertFalse(obsolete_src.exists())
            self.assertFalse(leaked_src.exists())
            for kept in (current_src, next_src, pending_src, prewarm_src, dirty_src, fresh_src, live_src):
                self.assertTrue(kept.is_dir(), f"expected {kept.name} to be preserved")

    def test_prune_unused_sources_fails_closed_on_ambiguous_state(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repo, first, _ = self.init_repo(root)
            state_root = root / "state"
            state = scheduler.new_state(100, 10)
            obsolete = self.add_source(repo, state_root / "sources" / "old", first, age_seconds=10 * 3600.0)

            with mock.patch.object(scheduler, "command_lines", return_value=None):
                self.assertEqual(scheduler.prune_unused_sources(state_root, state, repo), [])
            with mock.patch.object(scheduler, "command_lines", return_value=[]), \
                    mock.patch.object(scheduler, "lock_is_held", return_value=True):
                self.assertEqual(scheduler.prune_unused_sources(state_root, state, repo), [])
            partial = state_root / "publications" / "20261202T000000Z-cccc.partial"
            partial.mkdir(parents=True)
            with mock.patch.object(scheduler, "command_lines", return_value=[]):
                self.assertEqual(scheduler.prune_unused_sources(state_root, state, repo), [])
            partial.rmdir()
            bad = state_root / "publications" / "20261202T000000Z-dddd" / "scheduler-state.json"
            bad.parent.mkdir(parents=True)
            bad.write_text("{not json", encoding="utf-8")
            with mock.patch.object(scheduler, "command_lines", return_value=[]):
                self.assertEqual(scheduler.prune_unused_sources(state_root, state, repo), [])
            self.assertTrue(obsolete.is_dir())

    def test_prune_published_batches_respects_retention_pending_and_live_processes(self):
        with tempfile.TemporaryDirectory() as temporary:
            state_root = Path(temporary) / "state"
            state = scheduler.new_state(500, 10)
            state["current"]["id"] = "20261210T000000Z-curr"

            def populate_batch(batch_dir: Path) -> None:
                (batch_dir / "parts").mkdir(parents=True, exist_ok=True)
                (batch_dir / "parts" / "part-1.jsonl").write_text("{}\n", encoding="utf-8")
                (batch_dir / "rows-continuous.jsonl").write_text("{}\n", encoding="utf-8")
                (batch_dir / "rows-deadline-cutoff.jsonl").write_text("{}\n", encoding="utf-8")
                (batch_dir / "analysis.json").write_text('{"ok": true}\n', encoding="utf-8")
                (batch_dir / "logs").mkdir(exist_ok=True)
                (batch_dir / "logs" / "check.log").write_text("ok\n", encoding="utf-8")

            # Serial merged batch (history only, oldest)
            b1 = "20261201T000000Z-0001"
            state["history"].append({"id": b1, "publication": {"stage": "merged"}})
            populate_batch(state_root / "batches" / b1)

            # Pipelined confirmed-published batches (oldest -> newest)
            b2 = "20261202T000000Z-0002"
            b3 = "20261203T000000Z-0003"
            b4 = "20261204T000000Z-0004"
            for bid in (b2, b3, b4):
                state["history"].append({"id": bid, "publication": {"stage": "handed_off"}})
                child = scheduler.new_state(1, 10)
                child["current"]["id"] = bid
                child["current"]["phase"] = "published"
                scheduler.atomic_json(state_root / "publications" / bid / "scheduler-state.json", child)
                populate_batch(state_root / "batches" / bid)
                populate_batch(state_root / "publications" / bid / "batches" / bid)

            # Pending publication (must NEVER be pruned even if older timestamp!)
            b_pending = "20261130T000000Z-pend"
            state["history"].append({"id": b_pending, "publication": {"stage": "handed_off"}})
            pending_child = scheduler.new_state(1, 10)
            pending_child["current"]["id"] = b_pending
            pending_child["current"]["phase"] = "publishing"
            scheduler.atomic_json(state_root / "publications" / b_pending / "scheduler-state.json", pending_child)
            populate_batch(state_root / "batches" / b_pending)
            populate_batch(state_root / "publications" / b_pending / "batches" / b_pending)

            # Current batch
            populate_batch(state_root / "batches" / state["current"]["id"])

            # Fail closed if command_lines() returns None
            with mock.patch.object(scheduler, "command_lines", return_value=None):
                self.assertEqual(scheduler.prune_published_batches(state_root, state, retain=2), [])
            self.assertTrue((state_root / "batches" / b1 / "rows-continuous.jsonl").is_file())

            # Live process referencing b2's publication copy protects that copy only
            b2_pub_dir = state_root / "publications" / b2 / "batches" / b2
            with mock.patch.object(scheduler, "command_lines",
                                   return_value=[f"python3 reader.py {b2_pub_dir}/rows-continuous.jsonl"]):
                removed = scheduler.prune_published_batches(state_root, state, retain=2)

            # b1 and b2/batches/b2 pruned; b2_pub_dir kept due to live process; b3, b4, b_pending, current kept
            self.assertFalse((state_root / "batches" / b1 / "rows-continuous.jsonl").exists())
            self.assertFalse((state_root / "batches" / b1 / "parts").exists())
            self.assertTrue((state_root / "batches" / b1 / "analysis.json").is_file())
            self.assertTrue((state_root / "batches" / b1 / "logs" / "check.log").is_file())
            self.assertFalse((state_root / "batches" / b2 / "rows-continuous.jsonl").exists())
            self.assertTrue((b2_pub_dir / "rows-continuous.jsonl").is_file())
            for kept_dir in (
                state_root / "batches" / b3,
                state_root / "publications" / b3 / "batches" / b3,
                state_root / "batches" / b4,
                state_root / "batches" / b_pending,
                state_root / "publications" / b_pending / "batches" / b_pending,
                state_root / "batches" / state["current"]["id"],
            ):
                self.assertTrue((kept_dir / "rows-continuous.jsonl").is_file(), str(kept_dir))
            self.assertEqual(len(removed), 6)

    def test_tick_rotate_and_cli_prune_reclaim_retired_artifacts(self):
        import contextlib
        import io
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repo, first, _ = self.init_repo(root)
            state_root = root / "state"
            state_path = state_root / "scheduler-state.json"
            state = scheduler.new_state(100, 10)
            state["current"]["phase"] = "published"
            state["current"]["publication"] = {"stage": "merged"}
            scheduler.atomic_json(state_path, state)
            with mock.patch.object(scheduler, "refresh_status", return_value=scheduler.empty_status()), \
                    mock.patch.object(scheduler, "poll_publications"), \
                    mock.patch.object(scheduler, "reclaim_retired_artifacts_best_effort") as reclaim:
                outcome = scheduler.tick(state_root, state_path, state, repo=repo, jobs=1,
                                         machine="m", agent="a", publish=True)
            self.assertEqual(outcome, "rotated")
            reclaim.assert_called_once_with(state_root, state, repo)

            obsolete = self.add_source(repo, state_root / "sources" / "old", first, age_seconds=10 * 3600.0)
            out = io.StringIO()
            with mock.patch.object(scheduler, "command_lines", return_value=[]), \
                    contextlib.redirect_stdout(out):
                rc = scheduler.main([
                    "prune", "--state-dir", str(state_root), "--repo", str(repo),
                    "--min-source-age-hours", "1", "--retain-published-rows", "1", "--dry-run",
                ])
            self.assertEqual(rc, 0)
            self.assertIn("dry-run prune: 1 unused source worktree(s)", out.getvalue())
            self.assertTrue(obsolete.is_dir())
            with mock.patch.object(scheduler, "command_lines", return_value=[]), \
                    contextlib.redirect_stdout(io.StringIO()):
                rc = scheduler.main([
                    "prune", "--state-dir", str(state_root), "--repo", str(repo),
                    "--min-source-age-hours", "1", "--retain-published-rows", "1",
                ])
            self.assertEqual(rc, 0)
            self.assertFalse(obsolete.exists())


if __name__ == "__main__":
    unittest.main()
