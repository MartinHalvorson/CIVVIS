#!/usr/bin/env python3
"""A failed job's log is answered with the failure, whatever kind it is.

The logs here are cut from real ones (2026-12-13), with the lines GitHub
puts around them: a time in front of every line, colour codes in the test
runner's verdicts, a header for each step. Each kind of failure the gate has
is here once, and beside it the thing most like it that is not a failure.
"""

from __future__ import annotations

import contextlib
import io
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import ci_failure_digest as digests  # noqa: E402
from ci_failure_digest import digest  # noqa: E402

RED, GREEN, PLAIN = "\x1b[31;1m", "\x1b[32;1m", "\x1b[0m"


def step(command: str, *printed: str, failed: int = 0) -> list:
    """One step of a job as its log has it: the header, what it printed,
    and the exit code if it failed."""
    lines = [f"##[group]Run {command}", command, "shell: /usr/bin/bash -e {0}", "env:",
             "  CARGO_TERM_COLOR: always", "##[endgroup]", *printed]
    if failed:
        lines.append(f"##[error]Process completed with exit code {failed}.")
    return lines


def job(*steps: list) -> str:
    """A job's log as GitHub serves it: every line stamped."""
    lines = ["Current runner version: '2.330.0'"]
    for one in steps:
        lines.extend(one)
    lines.append("Post job cleanup.")
    return "﻿" + "".join(
        f"2026-12-13T03:{index // 60 % 60:02d}:{index % 60:02d}.{index:07d}Z {line}\n"
        for index, line in enumerate(lines)
    )


SETUP = step("actions/checkout@v4", "Syncing repository: civvis/civvis", "##[group]Fetching the repository",
             "##[endgroup]")

A_TEST = "ai::advanced::tests::settling_tests::a_site_beside_an_unresolved_border_is_doomed"
B_TEST = "game::victory_conditions::online_congress_respects_the_diplomatic_switch"


def nextest_step(*, repeat_under_summary: bool = True) -> list:
    printed = [
        f"        {GREEN}PASS{PLAIN} [   0.030s] ( 6502/11391) civvis ai::advanced::tests::a_guard_shadows_the_settler",
        f"        {RED}FAIL{PLAIN} [   0.052s] ( 6504/11391) civvis {A_TEST}",
        "  stdout ───",
        "",
        "    running 1 test",
        f"    test {A_TEST} ... FAILED",
        "",
        "  stderr ───",
        "",
        f"    thread '{A_TEST}' (17017) panicked at src/ai/advanced/tests/settling_tests.rs:1042:10:",
        "    the live seat dooms a site five tiles from an unresolved major border",
        "    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        "",
        f"        {GREEN}PASS{PLAIN} [   0.034s] ( 6505/11391) civvis ai::advanced::tests::a_stalled_escort_is_released",
        f"        {RED}FAIL{PLAIN} [   0.110s] ( 6506/11391) civvis {B_TEST}",
        "  stderr ───",
        "",
        f"    thread '{B_TEST}' (17020) panicked at src/game/victory_conditions.rs:2710:9:",
        "    assertion `left == right` failed: the agenda follows the switch",
        "      left: 3",
        "     right: 2",
        "    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        "",
        f"     {RED}SIGABRT{PLAIN} [   2.001s] ( 6507/11391) civvis::bin/civvis_orders orders::a_deep_recursion",
        "  stderr ───",
        "",
        "    thread 'orders::a_deep_recursion' has overflowed its stack",
        "    fatal runtime error: stack overflow, aborting",
        "",
        f"        {GREEN}PASS{PLAIN} [   1.029s] ( 6508/11391) civvis ai::advanced::tests::a_settler_never_takes_a_poor_site",
        "────────────",
        f"     {RED}Summary{PLAIN} [  76.397s] 11391 tests run: 11388 passed, 3 failed, 64 skipped",
    ]
    if repeat_under_summary:
        printed += [
            f"        {RED}FAIL{PLAIN} [   0.052s] ( 6504/11391) civvis {A_TEST}",
            f"        {RED}FAIL{PLAIN} [   0.110s] ( 6506/11391) civvis {B_TEST}",
            f"     {RED}SIGABRT{PLAIN} [   2.001s] ( 6507/11391) civvis::bin/civvis_orders orders::a_deep_recursion",
        ]
    printed.append("error: test run failed")
    return step("cargo nextest run --cargo-profile ci --locked --no-fail-fast", *printed, failed=100)


class RustTests(unittest.TestCase):
    def test_each_failed_test_is_said_once_with_its_place_and_its_words(self):
        self.assertEqual(digest(job(SETUP, nextest_step())), [
            f"FAIL {A_TEST}",
            "    at src/ai/advanced/tests/settling_tests.rs:1042:10",
            "    the live seat dooms a site five tiles from an unresolved major border",
            f"FAIL {B_TEST}",
            "    at src/game/victory_conditions.rs:2710:9",
            "    assertion `left == right` failed: the agenda follows the switch",
            "    left: 3",
            "    right: 2",
            "SIGABRT orders::a_deep_recursion",
            "    thread 'orders::a_deep_recursion' has overflowed its stack",
            "    fatal runtime error: stack overflow, aborting",
            "Summary: 11391 tests run: 11388 passed, 3 failed, 64 skipped",
        ])

    def test_the_list_under_the_summary_adds_nothing(self):
        self.assertEqual(digest(job(SETUP, nextest_step(repeat_under_summary=False))),
                         digest(job(SETUP, nextest_step())))

    def test_a_run_cut_short_at_the_first_failure_still_says_it(self):
        """What the gate printed before `--no-fail-fast`: the run is
        cancelled mid-way and tests still running report after the notice."""
        printed = [
            f"        {RED}FAIL{PLAIN} [   0.052s] ( 6504/11391) civvis {A_TEST}",
            "  stderr ───",
            f"    thread '{A_TEST}' (17017) panicked at src/a.rs:1:1:",
            "    it broke",
            "    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
            "",
            "  Cancelling due to test failure: 3 tests still running",
            f"        {GREEN}PASS{PLAIN} [   0.034s] ( 6505/11391) civvis ai::advanced::tests::other",
            "────────────",
            "     Summary [  76.397s] 6507/11391 tests run: 6506 passed, 1 failed, 64 skipped",
            f"        {RED}FAIL{PLAIN} [   0.052s] ( 6504/11391) civvis {A_TEST}",
            "warning: 4884/11391 tests were not run due to test failure",
            "error: test run failed",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo nextest run", *printed, failed=100))), [
            f"FAIL {A_TEST}", "    at src/a.rs:1:1", "    it broke",
            "Summary: 6507/11391 tests run: 6506 passed, 1 failed, 64 skipped",
        ])

    def test_a_test_that_died_last_is_not_given_the_summary_as_its_last_words(self):
        printed = ["     SIGABRT [   2.001s] ( 9/9) civvis tests::died", "  stderr ───", "",
                   "    fatal runtime error: stack overflow, aborting", "",
                   "────────────",
                   "     Summary [   2.1s] 9 tests run: 8 passed, 1 failed, 0 skipped",
                   "     SIGABRT [   2.001s] ( 9/9) civvis tests::died",
                   "error: test run failed"]
        self.assertEqual(digest(job(SETUP, step("cargo nextest run", *printed, failed=100))), [
            "SIGABRT tests::died", "    fatal runtime error: stack overflow, aborting",
            "Summary: 9 tests run: 8 passed, 1 failed, 0 skipped"])
        cancelled = printed[:5] + ["  Cancelling due to test failure: 3 tests still running"] + printed[5:]
        self.assertEqual(digest(job(SETUP, step("cargo nextest run", *cancelled, failed=100)))[:2],
                         ["SIGABRT tests::died", "    fatal runtime error: stack overflow, aborting"])

    def test_a_passing_test_whose_name_says_fail_is_not_a_failure(self):
        printed = [f"        {GREEN}PASS{PLAIN} [   0.030s] (    1/2) civvis tests::a_FAIL_is_reported",
                   "        PASS [   0.030s] (    2/2) civvis tests::it_says FAIL [ 0.1s ] in its name",
                   "     Summary [   0.1s] 2 tests run: 2 passed, 0 skipped", "boom"]
        said = digest(job(SETUP, step("cargo nextest run", *printed, failed=1)))
        self.assertEqual(said, ["Summary: 2 tests run: 2 passed, 0 skipped"])

    def test_many_failures_spell_out_the_first_dozen_and_name_the_rest(self):
        printed = []
        for number in range(20):
            printed += [f"        FAIL [   0.052s] ( {number}/20) civvis tests::broke_{number:02d}",
                        "  stderr ───",
                        f"    thread 'tests::broke_{number:02d}' (1) panicked at src/t.rs:{number}:5:",
                        "    said so", ""]
        said = digest(job(SETUP, step("cargo nextest run", *printed, failed=100)))
        self.assertEqual(said.count("    said so"), digests.MOST_FAILURES)
        self.assertEqual(said[3 * digests.MOST_FAILURES], "and 8 more failing tests:")
        self.assertEqual(said[-8:], [f"    tests::broke_{number:02d}" for number in range(12, 20)])

    def test_a_long_message_is_cut_and_says_so(self):
        table = [f"    row {number} of the table the test printed" for number in range(40)]
        printed = ["        FAIL [   0.052s] ( 1/1) civvis tests::paired_arms", "  stderr ───",
                   "    thread 'tests::paired_arms' (1) panicked at src/t.rs:9:5:", *table,
                   "    note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace"]
        said = digest(job(SETUP, step("cargo nextest run", *printed, failed=100)))
        self.assertEqual(said[2:2 + digests.MOST_MESSAGE_LINES],
                         [f"    row {number} of the table the test printed"
                          for number in range(digests.MOST_MESSAGE_LINES)])
        self.assertEqual(said[2 + digests.MOST_MESSAGE_LINES], "    (and 34 more lines)")
        self.assertEqual(len(said), 3 + digests.MOST_MESSAGE_LINES)

    def test_a_wide_line_is_cut_and_marked(self):
        printed = ["        FAIL [   0.052s] ( 1/1) civvis tests::wide", "  stderr ───",
                   "    thread 'tests::wide' (1) panicked at src/t.rs:9:5:", "    " + "x" * 5000, ""]
        said = digest(job(SETUP, step("cargo nextest run", *printed, failed=100)))
        self.assertEqual(len(said[2]), 4 + digests.WIDEST)
        self.assertTrue(said[2].endswith("x…"))


COMPILE = [
    "   Compiling civvis v0.1.0 (/home/runner/work/CIVVIS/CIVVIS)",
    "warning: function `revise_policy_deck` is never used",
    "   --> src/ai/policy_deck.rs:728:15",
    "    |",
    "",
    f"{RED}error[E0308]{PLAIN}: mismatched types",
    "    --> src/name.rs:369:9",
    "     |",
    " 369 |         *ONCE.get_or_init(|| $crate::name::Name::new($text))",
    "     |         ^^^^^^^^^^^^^^^^^^^^^^^^^ expected `usize`, found `Name`",
    "     |",
    "    ::: src/game/victory_conditions.rs:1329:17",
    "     |",
    "",
    "error[E0061]: this method takes 2 arguments but 1 argument was supplied",
    "    --> src/game/victory_conditions.rs:1329:10",
    "     |",
    "note: method defined here",
    "    --> /rustc/20ddd01716a87c0fcf06ae4752d85a4abc15bcdf/library/alloc/src/vec/mod.rs:2226:11",
    "",
    "warning: unused import: `Name`",
    "  --> src/w.rs:1:5",
    "",
    "error: unused variable: `seat`",
    "  --> src/ai/seat.rs:12:9",
    "",
    "error[E0308]: mismatched types",
    "    --> src/name.rs:369:9",
    "    ::: src/game/victory_conditions.rs:1329:17",
    "",
    "Some errors have detailed explanations: E0061, E0308.",
    "error: could not compile `civvis` (lib test) due to 3 previous errors; 2 warnings emitted",
    "warning: build failed, waiting for other jobs to finish...",
    "warning: field `spare` is never read",
    "  --> src/late.rs:7:5",
    "error: command `/home/runner/.cargo/bin/cargo test --no-run` exited with code 101",
]


def libtest_step(*extra_failures: str, died: bool = False) -> list:
    """The gate's unit-test step as `cargo test` prints it: every test's
    verdict as it finishes, then each failed test's output, then the count."""
    printed = [
        "    Finished `ci` profile [optimized] target(s) in 8m 17s",
        "     Running unittests src/lib.rs (target/ci/deps/civvis-8ddb11e92cf84d16)",
        "",
        "running 10968 tests",
        "test ai::advanced::tests::a_guard_shadows_the_settler ... ok",
        f"test {A_TEST} ... {RED}FAILED{PLAIN}",
        "test ai::advanced::tests::a_stalled_escort_is_released ... ok",
        "test rules::tests::a_table_nobody_reads ... ignored",
        f"test {B_TEST} ... FAILED",
        "test server::tests::a_viewer_slower_than_the_pace_still_sees_every_turn has been running for over 60 seconds",
        *(f"test {name} ... FAILED" for name in extra_failures),
        "test ai::advanced::tests::a_settler_never_takes_a_poor_site ... ok",
    ]
    if died:
        printed += [
            "",
            "thread 'orders::a_deep_recursion' has overflowed its stack",
            "fatal runtime error: stack overflow, aborting",
            "error: test failed, to rerun pass `--lib`",
            "",
            "Caused by:",
            "  process didn't exit successfully: `/home/runner/work/civvis/civvis/target/ci/deps/"
            "civvis-8ddb11e92cf84d16` (signal: 6, SIGABRT: process abort signal)",
        ]
        return step("cargo test --profile ci --locked --lib --no-fail-fast", *printed, failed=101)
    printed += [
        "",
        "failures:",
        "",
        f"---- {A_TEST} stdout ----",
        "",
        f"thread '{A_TEST}' (17017) panicked at src/ai/advanced/tests/settling_tests.rs:1042:10:",
        "the live seat dooms a site five tiles from an unresolved major border",
        "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
        "",
        f"---- {B_TEST} stdout ----",
        "what the test printed before it failed",
        "",
        f"thread '{B_TEST}' (17020) panicked at src/game/victory_conditions.rs:2710:9:",
        "assertion `left == right` failed: the agenda follows the switch",
        "  left: 3",
        " right: 2",
        "",
        "",
        "failures:",
        f"    {A_TEST}",
        f"    {B_TEST}",
        *(f"    {name}" for name in extra_failures),
        "",
        f"test result: {RED}FAILED{PLAIN}. {10966 - len(extra_failures)} passed; {2 + len(extra_failures)} failed; "
        "64 ignored; 0 measured; 0 filtered out; finished in 121.79s",
        "",
        "error: test failed, to rerun pass `--lib`",
    ]
    return step("cargo test --profile ci --locked --lib --no-fail-fast", *printed, failed=101)


class RustTestsInOneProcess(unittest.TestCase):
    """The gate's unit tests since they stopped being a process each: what
    `cargo test` prints is the harness's own account, not nextest's."""

    EXPECTED = [
        f"FAIL {A_TEST}",
        "    at src/ai/advanced/tests/settling_tests.rs:1042:10",
        "    the live seat dooms a site five tiles from an unresolved major border",
        f"FAIL {B_TEST}",
        "    at src/game/victory_conditions.rs:2710:9",
        "    assertion `left == right` failed: the agenda follows the switch",
        "    left: 3",
        "    right: 2",
    ]

    def test_each_failed_test_is_said_once_with_its_place_and_its_words(self):
        self.assertEqual(digest(job(SETUP, libtest_step())), self.EXPECTED + [
            "Summary: 10966 passed; 2 failed; 64 ignored; 0 measured; 0 filtered out; finished in 121.79s",
        ])

    def test_a_failed_test_that_printed_nothing_is_still_named(self):
        quiet = "game::tests::a_test_that_returned_an_error_and_said_nothing"
        self.assertEqual(digest(job(SETUP, libtest_step(quiet))), self.EXPECTED + [
            f"FAIL {quiet}",
            "Summary: 10965 passed; 3 failed; 64 ignored; 0 measured; 0 filtered out; finished in 121.79s",
        ])

    def test_what_a_test_printed_before_it_panicked_is_not_its_message(self):
        said = digest(job(SETUP, libtest_step()))
        self.assertNotIn("    what the test printed before it failed", said)

    def test_a_test_that_did_not_panic_gives_its_last_words(self):
        printed = [
            "running 2 tests",
            "test a::it_returns_an_error ... FAILED",
            "test a::another ... ok",
            "",
            "failures:",
            "",
            "---- a::it_returns_an_error stdout ----",
            "setting up",
            "Error: \"the ledger has no such batch\"",
            "",
            "",
            "failures:",
            "    a::it_returns_an_error",
            "",
            "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
            "",
            "error: test failed, to rerun pass `--lib`",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --lib", *printed, failed=101))), [
            "FAIL a::it_returns_an_error",
            "    setting up",
            "    Error: \"the ledger has no such batch\"",
            "Summary: 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
        ])

    def test_one_tests_output_stops_where_the_next_ones_starts(self):
        printed = [
            "failures:",
            "",
            "---- a::first stdout ----",
            "the first has no panic in it",
            "---- a::second stdout ----",
            "thread 'a::second' (2) panicked at src/a.rs:2:2:",
            "the second's words",
            "",
            "failures:",
            "    a::first",
            "    a::second",
            "",
            "test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --lib", *printed, failed=101))), [
            "FAIL a::first",
            "    the first has no panic in it",
            "FAIL a::second",
            "    at src/a.rs:2:2",
            "    the second's words",
            "Summary: 0 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s",
        ])

    def test_a_test_meant_to_panic_that_did_not_is_named(self):
        printed = [
            "test a::it_must_panic - should panic ... FAILED",
            "",
            "failures:",
            "",
            "---- a::it_must_panic stdout ----",
            "note: test did not panic as expected at src/a.rs:9:4",
            "",
            "failures:",
            "    a::it_must_panic",
            "",
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --lib", *printed, failed=101))), [
            "FAIL a::it_must_panic",
            "    note: test did not panic as expected at src/a.rs:9:4",
            "Summary: 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s",
        ])

    def test_a_step_that_ran_two_binaries_gives_both_counts(self):
        printed = [
            "---- a::one stdout ----",
            "thread 'a::one' (2) panicked at src/a.rs:1:1:",
            "one",
            "",
            "test result: FAILED. 4 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s",
            "",
            "     Running tests/later.rs (target/ci/deps/later-0123456789abcdef)",
            "test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s",
            "---- b::two stdout ----",
            "thread 'b::two' (2) panicked at src/b.rs:2:2:",
            "two",
            "",
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --no-fail-fast", *printed, failed=101)))[-1],
                         "Summary: 4 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s; "
                         "then 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s")

    def test_a_run_that_died_gives_its_last_words(self):
        """A stack overflow ends the one process and every test still to
        run with it. The harness prints no count; the thread that died names
        the test."""
        self.assertEqual(digest(job(SETUP, libtest_step(died=True))), [
            f"FAIL {A_TEST}",
            f"FAIL {B_TEST}",
            "SIGABRT ended the test process before it finished; the last it said:",
            "    thread 'orders::a_deep_recursion' has overflowed its stack",
            "    fatal runtime error: stack overflow, aborting",
        ])

    def test_a_run_that_died_with_no_test_failed_before_it_says_so_too(self):
        printed = [
            "running 3 tests",
            "test a::one ... ok",
            "test a::slow has been running for over 60 seconds",
            "",
            "thread 'a::two' has overflowed its stack",
            "fatal runtime error: stack overflow, aborting",
            "error: test failed, to rerun pass `--lib`",
            "",
            "Caused by:",
            "  process didn't exit successfully: `/w/target/ci/deps/civvis-0123` (signal: 6, SIGABRT: process abort signal)",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --lib", *printed, failed=101))), [
            "SIGABRT ended the test process before it finished; the last it said:",
            "    thread 'a::two' has overflowed its stack",
            "    fatal runtime error: stack overflow, aborting",
        ])

    def test_a_test_process_that_was_killed_is_not_a_build_out_of_memory(self):
        """The same words from cargo, after "test failed": the build had
        finished and tests were running, so "no test ran" would be wrong."""
        printed = [
            "running 3 tests",
            "test a::one ... ok",
            "error: test failed, to rerun pass `--lib`",
            "",
            "Caused by:",
            "  process didn't exit successfully: `/w/target/ci/deps/civvis-0123` (signal: 9, SIGKILL: kill)",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --lib", *printed, failed=101))), [
            "SIGKILL ended the test process before it finished, and it said nothing first",
        ])

    def test_a_nextest_run_with_a_count_and_no_verdict_line_is_still_nextests(self):
        """A log cut before the verdict lines, or a failure nextest counts
        and this cannot read: the harness's lines inside it are one test's
        own run and are not read as a second account."""
        printed = [
            "running 1 test",
            f"test {A_TEST} ... FAILED",
            f"---- {A_TEST} stdout ----",
            f"thread '{A_TEST}' (17017) panicked at src/a.rs:1:1:",
            "it broke",
            "",
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11390 filtered out; finished in 0.05s",
            "────────────",
            "     Summary [  76.397s] 11391 tests run: 11390 passed, 1 failed, 64 skipped",
            "error: test run failed",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo nextest run --lib", *printed, failed=100))),
                         ["Summary: 11391 tests run: 11390 passed, 1 failed, 64 skipped"])

    def test_a_dying_run_is_quoted_for_three_lines_and_no_more(self):
        printed = [
            "test a::one ... ok",
            "a line a test wrote long before",
            "and another",
            "thread 'a::two' (9) panicked at src/a.rs:2:2:",
            "a panic while panicking",
            "thread caused non-unwinding panic. aborting.",
            "error: test failed, to rerun pass `--lib`",
            "",
            "Caused by:",
            "  process didn't exit successfully: `/w/target/ci/deps/civvis-0123` (signal: 6, SIGABRT: process abort signal)",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo test --lib", *printed, failed=101))), [
            "SIGABRT ended the test process before it finished; the last it said:",
            "    thread 'a::two' (9) panicked at src/a.rs:2:2:",
            "    a panic while panicking",
            "    thread caused non-unwinding panic. aborting.",
        ])

    def test_under_nextest_each_failure_is_still_said_once(self):
        """nextest shows a failed test's own harness run, with the harness's
        lines in it. Reading those as well would name every failure twice."""
        inner = [
            f"        {RED}FAIL{PLAIN} [   0.052s] ( 6504/11391) civvis {A_TEST}",
            "  stdout ───",
            "",
            "running 1 test",
            f"test {A_TEST} ... FAILED",
            "",
            "failures:",
            "",
            f"---- {A_TEST} stdout ----",
            f"thread '{A_TEST}' (17017) panicked at src/a.rs:1:1:",
            "it broke",
            "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace",
            "",
            "failures:",
            f"    {A_TEST}",
            "",
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 11390 filtered out; finished in 0.05s",
            "",
            "────────────",
            "     Summary [  76.397s] 11391 tests run: 11390 passed, 1 failed, 64 skipped",
            "error: test run failed",
        ]
        self.assertEqual(digest(job(SETUP, step("cargo nextest run --lib", *inner, failed=100))), [
            f"FAIL {A_TEST}",
            "    at src/a.rs:1:1",
            "    it broke",
            "Summary: 11391 tests run: 11390 passed, 1 failed, 64 skipped",
        ])

    def test_a_python_suite_that_prints_the_harnesss_words_is_not_a_rust_failure(self):
        """The tooling tests carry logs like these as fixtures and print
        nothing of them when they pass; a step that fails for another reason
        is not explained by a line that merely looks like a count."""
        printed = ["test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.20s",
                   "the ratchet moved: 3 genes have no evidence"]
        self.assertEqual(digest(job(SETUP, step("python3 tools/gene_fires.py --max 0", *printed, failed=1))),
                         printed)


class CompilerErrors(unittest.TestCase):
    def test_each_error_is_said_once_with_where_it_points(self):
        self.assertEqual(digest(job(SETUP, step("cargo nextest run", *COMPILE, failed=101))), [
            "error[E0308]: mismatched types (src/name.rs:369:9, used at src/game/victory_conditions.rs:1329:17)",
            "error[E0061]: this method takes 2 arguments but 1 argument was supplied "
            "(src/game/victory_conditions.rs:1329:10)",
            "error: unused variable: `seat` (src/ai/seat.rs:12:9)",
        ])

    def test_a_tools_own_error_line_is_not_the_compilers(self):
        """`error:` with no place under it is some program's last word; with
        nothing better to say, the step's closing lines are shown whole."""
        printed = ["checking the ledger", "error: the ledger is stale; run `python3 tools/genes.py write`"]
        self.assertEqual(digest(job(SETUP, step("python3 tools/genes.py check", *printed, failed=1))), printed)

    def test_more_than_a_dozen_are_counted(self):
        printed = []
        for number in range(15):
            printed += [f"error[E0425]: cannot find value `v{number}` in this scope", f"  --> src/x.rs:{number}:1", ""]
        said = digest(job(SETUP, step("cargo check", *printed, failed=101)))
        self.assertEqual(len(said), digests.MOST_FAILURES + 1)
        self.assertEqual(said[-1], "and 3 more compiler errors")


RUSTC = ("/home/runner/.rustup/toolchains/1.97.0-x86_64-unknown-linux-gnu/bin/rustc --crate-name civvis "
         "--edition=2021 src/lib.rs --error-format=json --json=diagnostic-rendered-ansi,artifacts,future-incompat "
         "--crate-type lib --emit=dep-info,link -C opt-level=3 -C lto=off -C codegen-units=16 --test "
         + " ".join(f"--extern dep{n}=/home/runner/work/CIVVIS/CIVVIS/target/ci/deps/libdep{n}-0123456789abcdef.rlib"
                    for n in range(17))
         + " -C link-arg=-fuse-ld=lld")

KILLED = [
    "   Compiling civvis v0.1.0 (/home/runner/work/CIVVIS/CIVVIS)",
    f"{RED}error{PLAIN}: could not compile `civvis` (lib test)",
    "",
    "Caused by:",
    f"  process didn't exit successfully: `{RUSTC}` (signal: 9, SIGKILL: kill)",
    "error: command `/home/runner/.cargo/bin/cargo test --no-run --message-format json-render-diagnostics "
    "--lib --profile ci --locked` exited with code 101",
]


class ABuildThatRanOutOfMemory(unittest.TestCase):
    def test_the_killed_compiler_is_said_in_words_and_the_cause_with_it(self):
        self.assertGreater(len(RUSTC), 2 * digests.WIDEST, "the signal is past where a line is cut")
        self.assertEqual(digest(job(SETUP, step("cargo nextest run --lib", *KILLED, failed=101))), [
            "rustc was killed while it built `civvis` (lib test) (signal: 9, SIGKILL): "
            "the build ran out of its runner's memory",
            "    That is rarely the change's own doing, and no test ran. The build's memory "
            "follows the size of the whole crate;",
            "    the job's step \"Say how much memory the build used\" has the figure, "
            "and tools/ci_peak_memory.py what it means.",
        ])

    def test_it_is_said_once_however_many_were_killed(self):
        twice = KILLED[:5] + KILLED[1:5] + KILLED[5:]
        said = digest(job(SETUP, step("cargo nextest run --lib", *twice, failed=101)))
        self.assertEqual(len(said), 3)

    def test_what_was_being_built_is_left_out_when_cargo_did_not_say(self):
        said = digest(job(SETUP, step("cargo nextest run --lib", *KILLED[3:], failed=101)))
        self.assertEqual(said[0], "rustc was killed (signal: 9, SIGKILL): "
                                  "the build ran out of its runner's memory")

    def test_it_comes_after_the_errors_the_compiler_did_report(self):
        said = digest(job(SETUP, step("cargo nextest run", *COMPILE[:-1], *KILLED[1:], failed=101)))
        self.assertEqual([line.split(":")[0] for line in said[:3]], ["error[E0308]", "error[E0061]", "error"])
        self.assertTrue(said[3].startswith("rustc was killed while it built `civvis` (lib test)"))

    def test_a_process_that_ended_any_other_way_is_not_out_of_memory(self):
        """A compiler that crashed, a test that was killed and a command that
        merely quotes the words are answered as they always were."""
        for ending in ("(signal: 11, SIGSEGV: invalid memory reference)", "(exit status: 101)",
                       "(signal: 9, SIGKILL: kill) and then some"):
            with self.subTest(ending=ending):
                printed = KILLED[:4] + [f"  process didn't exit successfully: `rustc --crate-name civvis` {ending}"]
                said = digest(job(SETUP, step("cargo nextest run --lib", *printed, failed=101)))
                self.assertEqual(said, [line.replace(RED, "").replace(PLAIN, "") for line in printed if line])
        echoed = ["grep -c '(signal: 9, SIGKILL: kill)' build.log", "0",
                  "the last build ended: `rustc --crate-name civvis` (signal: 9, SIGKILL: kill)"]
        self.assertEqual(digest(job(SETUP, step("bash count.sh", *echoed, failed=1))), echoed)


def unittest_step(*, with_fixture_annotation: bool = False) -> list:
    printed = [
        "...F.E.",
        "======================================================================",
        "ERROR: test_the_readme_points_here_for_setup (__main__.SetupPage.test_the_readme_points_here_for_setup)",
        "----------------------------------------------------------------------",
        "Traceback (most recent call last):",
        '  File "/home/runner/work/CIVVIS/CIVVIS/beta/battle_page_test.py", line 226, in test_the_readme_points_here_for_setup',
        '    section = README[README.index("## Battle CIVVIS AI in Civ 6"):]',
        "              ~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^",
        "ValueError: substring not found",
        "",
        "======================================================================",
        "FAIL: test_the_ratchet_is_green_now (test_gene_fires.TheRatchet.test_the_ratchet_is_green_now)",
        "The guard runs in the change that adds it. See the module docstring.",
        "----------------------------------------------------------------------",
        "Traceback (most recent call last):",
        '  File "/home/runner/work/CIVVIS/CIVVIS/tools/test_gene_fires.py", line 317, in test_the_ratchet_is_green_now',
        "    self.assertEqual(gene_fires.main(), 0,",
        "    ~~~~~~~~~~~~~~~~^^^^^^^^^^^^^^^^^^^^^^",
        '  File "/usr/lib/python3.12/unittest/case.py", line 885, in assertEqual',
        "    assertion_func(first, second, msg=msg)",
        "AssertionError: 1 != 0 : the repository does not satisfy its own ratchet",
        "",
        "======================================================================",
        "FAIL: test_every_page (test_site.Pages.test_every_page) (page='beta/chess.html')",
        "----------------------------------------------------------------------",
        "Traceback (most recent call last):",
        '  File "/home/runner/work/CIVVIS/CIVVIS/tools/test_site.py", line 40, in test_every_page',
        "    self.assertIn(link, text)",
        '  File "/home/runner/work/CIVVIS/CIVVIS/tools/site_links.py", line 12, in held',
        "    raise AssertionError(f\"{link!r} not found in {text!r}\")",
        "AssertionError: 'a' not found in 'b'",
        "",
        "----------------------------------------------------------------------",
        "Ran 7 tests in 0.026s",
        "",
        "FAILED (failures=2, errors=1)",
    ]
    if with_fixture_annotation:
        printed.insert(1, "##[error]'alien' resolved to alien, which is not an ancestor of 492db32")
    return step("python3 tools/run_tool_tests.py", *printed, failed=1)


class PythonTests(unittest.TestCase):
    EXPECTED = [
        "ERROR __main__.SetupPage.test_the_readme_points_here_for_setup",
        "    at beta/battle_page_test.py:226",
        "    ValueError: substring not found",
        "FAIL test_gene_fires.TheRatchet.test_the_ratchet_is_green_now",
        "    at tools/test_gene_fires.py:317",
        "    AssertionError: 1 != 0 : the repository does not satisfy its own ratchet",
        "FAIL test_site.Pages.test_every_page (page='beta/chess.html')",
        "    at tools/site_links.py:12",
        "    AssertionError: 'a' not found in 'b'",
    ]

    def test_each_failure_is_said_with_this_repositorys_frame_and_the_exception(self):
        self.assertEqual(digest(job(SETUP, unittest_step())), self.EXPECTED)

    def test_an_error_line_a_fixture_printed_is_not_why_the_tests_failed(self):
        """The tooling's tests exercise the policy check, which prints
        `::error` lines; in a failing file's output they are beside the
        point."""
        self.assertEqual(digest(job(SETUP, unittest_step(with_fixture_annotation=True))), self.EXPECTED)

    def test_a_line_that_only_looks_like_a_verdict_is_left_alone(self):
        """A ratchet script says `FAIL: ...` too; with no rule above it, it
        is that script's finding, shown with the rest of what it printed."""
        printed = ["FAIL: 1 genes have no evidence they fire (and no waiver), which exceeds the ratchet of 0.",
                   "1257 genes in the tables, 1256 shown to fire, 0 waived, 1 with neither",
                   "FAIL: frame-steps-past-a-refusal (no screen row and no waiver)"]
        self.assertEqual(digest(job(SETUP, step("python3 tools/gene_fires.py --max 0", *printed, failed=1))),
                         printed)


class OtherSteps(unittest.TestCase):
    def test_the_policy_checks_refusals_are_said_and_the_exit_code_is_not(self):
        fixtures = step("python3 tools/run_tool_tests.py",
                        "##[error]'alien' resolved to alien, which is not an ancestor of 492db32",
                        "##[error]deletes 30 recent lines from #1109 (Add the lens panel (#1109)).", "OK")
        check = step("python3 tools/civvis_collab.py check-pr",
                     "##[notice]PR #7239 edits the same file(s) in different places, no action needed: src/game.rs",
                     "##[error]edits collide with PR #7283 on the same lines of src/rules/tests.rs",
                     "##[error]changed path is not claimed: .github/pull_request_template.md",
                     "##[error]edits collide with PR #7283 on the same lines of src/rules/tests.rs",
                     "collaboration policy: 2 violation(s)", failed=1)
        self.assertEqual(digest(job(SETUP, fixtures, check)), [
            "edits collide with PR #7283 on the same lines of src/rules/tests.rs",
            "changed path is not claimed: .github/pull_request_template.md",
        ])

    def test_only_the_first_step_that_failed_is_read(self):
        """A step that runs `if: always()` after the failure and fails too
        is a consequence."""
        first = step("python3 tools/genes.py check", "the ledger is stale", failed=1)
        later = step("python3 tools/upload.py", "nothing to upload", failed=2)
        self.assertEqual(digest(job(SETUP, first, later)), ["the ledger is stale"])

    def test_a_script_that_exits_badly_is_answered_with_its_last_lines(self):
        printed = [f"line {number}" for number in range(40)] + ["", "the finding"]
        said = digest(job(SETUP, step("python3 tools/gene_fires.py --max 0", *printed, failed=1)))
        self.assertEqual(said, [f"line {number}" for number in range(26, 40)] + ["the finding"])
        self.assertEqual(len(said), digests.TAIL_LINES)

    def test_a_step_that_failed_without_a_word_says_what_it_ran(self):
        silent = ["##[group]Run exit 1", "exit 1", "shell: /usr/bin/bash -e {0}", "env:", "  CARGO_HOME: /c",
                  "##[endgroup]", "##[error]Process completed with exit code 1."]
        self.assertEqual(digest(job(SETUP, silent)),
                         ["the step printed nothing before it failed; it ran:", "    exit 1"])

    def test_an_action_that_failed_is_read_at_its_annotation(self):
        """No exit code: an action reports its own failure."""
        cache = ["##[group]Run actions/cache@v4", "with:", "  path: target", "##[endgroup]",
                 "##[error]Cache service responded with 503"]
        self.assertEqual(digest(job(SETUP, cache)), ["Cache service responded with 503"])
        # The last one, when a step that passed wrote some of its own first.
        fixtures = step("python3 tools/run_tool_tests.py", "##[error]'alien' resolved to alien", "OK")
        self.assertEqual(digest(job(SETUP, fixtures, cache)), ["Cache service responded with 503"])

    def test_a_log_with_no_ending_is_answered_with_its_last_lines(self):
        """A cancelled job, or a log GitHub cut short."""
        said = digest(job(SETUP, step("cargo build", "   Compiling civvis v0.1.0", "   Compiling serde v1.0.0")))
        self.assertEqual(said[-3:], ["   Compiling civvis v0.1.0", "   Compiling serde v1.0.0",
                                     "Post job cleanup."])

    def test_an_empty_log_names_nothing(self):
        self.assertEqual(digest(""), [])


class TheLogAsGitHubServesIt(unittest.TestCase):
    def test_times_colours_and_the_byte_order_mark_are_taken_off(self):
        raw = ("﻿2026-12-13T03:30:00.1234567Z plain\r\n"
               "2026-12-13T03:30:01.1234567Z \x1b[31;1mFAIL\x1b[0m [ 1s] a b\n"
               "2026-12-13T03:30:02.1234567Z \n"
               "no stamp 2026-12-13T03:30:02.1234567Z kept\n")
        self.assertEqual(digests.clean(raw), ["plain", "FAIL [ 1s] a b", "",
                                              "no stamp 2026-12-13T03:30:02.1234567Z kept"])

    def test_a_coloured_verdict_is_still_a_verdict(self):
        """The reason a plain search of the log finds nothing."""
        raw = job(SETUP, nextest_step())
        self.assertNotIn("FAIL [", raw)
        self.assertIn(f"FAIL {A_TEST}", digest(raw))

    def test_a_path_on_the_runner_is_a_path_in_the_repository(self):
        self.assertEqual(digests.short_path("/home/runner/work/CIVVIS/CIVVIS/tools/test_x.py"), "tools/test_x.py")
        self.assertEqual(digests.short_path("tools/test_x.py"), "tools/test_x.py")


class FromTheCommandLine(unittest.TestCase):
    def run_main(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = digests.main(list(argv))
        return code, out.getvalue(), err.getvalue()

    def test_a_log_on_disk_is_digested(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "job.log"
            path.write_text(job(SETUP, unittest_step()), encoding="utf-8")
            code, out, _ = self.run_main(str(path))
            self.assertEqual((code, out.splitlines()), (0, PythonTests.EXPECTED))
            path.write_text("", encoding="utf-8")
            self.assertEqual(self.run_main(str(path))[:2], (0, "the log names no failure\n"))
            path.write_bytes(b"\xff\xfe a byte that is no text\n##[error]Process completed with exit code 1.\n")
            self.assertEqual(self.run_main(str(path))[0], 0)

    def test_anything_else_is_a_usage_error(self):
        code, out, err = self.run_main()
        self.assertEqual((code, out), (2, ""))
        self.assertIn("ci_failure_digest.py job.log", err)


if __name__ == "__main__":
    unittest.main()
