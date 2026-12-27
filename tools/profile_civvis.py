#!/usr/bin/env python3
"""Sample the simulator, and attribute the third of it that has no symbol.

⚠⚠ **THIRTY-ONE PERCENT OF THE RUNNING PROFILE HAS NO NAME, AND NO BUILD FLAG
TRIED WOULD GIVE IT ONE.** `sample` reports those samples as
`<deduplicated_symbol>`: identical machine code folded to one address, with one
name kept. It is the largest single entry in every profile this repository has
taken, larger than any named leaf, and every ranked hotspot list in
`docs/SIMULATOR_PERFORMANCE.md` was drawn from the remaining two thirds.

The obvious fix does not work, and the measurement is here so nobody repeats
it. Five builds, one game each, seed 7311001 at the screen's shape, folded
share of running samples:

    baseline (the `ci` profile as it ships)                    32.54%
    -C link-arg=-Wl,-no_deduplicate                            31.10%
    -C link-arg=-Wl,-no_deduplicate  -C strip=none             32.59%
    CARGO_PROFILE_CI_STRIP=none                                31.59%
    CARGO_PROFILE_CI_DEBUG=1  CARGO_PROFILE_CI_STRIP=none      30.35%

`-no_deduplicate` is a real option — `ld: unknown options:` proves it, because
a deliberately invented flag fails the link and this one does not — and it
changes nothing here. Neither does keeping debug info, which quadruples the
symbol table (35,810 to 114,047 entries) and still leaves 30%. Whatever merges
these bodies is upstream of the link, and `-Z merge-functions=disabled` is
nightly-only while this fleet is on stable.

**So the answer is not a name, it is a caller.** A folded leaf still sits in the
call graph with its parents intact, and the parent is named. Attributed that
way, the missing third resolves immediately (seed 7311001, share of the busiest
thread):

    2.67%  tile_has_visibility_line  <- visible_tiles_from
    2.17%  in_enemy_zoc_for          <- formation_enters_enemy_zoc
    1.21%  can_enter_past            <- flow_past
    1.20%  Vec::clone                <- Game::clone
    0.63%  Vec::clone                <- speculative_clone

That is sight, the movement flood, and whole-`Game` cloning — three of the four
subsystems this file's ranked list already names, and the fourth line is the
clone cost that had never appeared in a profile at all. **This tool prints that
section on every run.** A profile that silently drops a third of itself is the
instrument failure `docs/SIMULATOR_PERFORMANCE.md` keeps warning about, applied
to the instrument.

## What this does that an ad-hoc `sample` invocation does not

1. **Attributes the folded third.** Every `<deduplicated_symbol>` sample is
   credited to its nearest *named* ancestor and printed as its own section, so
   a profile accounts for all of itself rather than for the two thirds that
   happen to carry names.
2. **Samples the right process.** `/usr/bin/time ./civvis …` makes `time` the
   parent and `civvis` the child, and sampling the parent yields 20,000
   samples of `__sigsuspend`. This launches the binary directly and samples its
   own pid, and it *refuses a profile whose busiest thread never enters the
   crate* rather than printing a confident table of nothing.
3. **Reads the shape from the screen.** Players, map, size and city-state
   count come out of `src/bin/gene_screen.rs`'s `SCREEN_*` constants, so the
   profile is taken where the compute is actually spent. The clock defaults to
   the screen's 250 turns, not the CI gate's 120: the gate's own ledger entry
   says it is blind after turn 120, and the late game is where a per-unit pass
   hurts most.
4. **Demangles.** Rust v0 symbols arrive as `_RNvMsU_NtCs…4Game9flow_past`.
   `rustfilt` is used when installed; otherwise the length-prefixed components
   are recovered directly, which is enough to read a path.
5. **Attributes.** `--parents <regex>` prints the callers of a symbol summed
   over every stack it appears in — the question a flat profile cannot answer
   and the one that located the minor-seat evacuation cost.
6. **Rolls up the allocator.** `memmove`/`memcmp`/`free`/`malloc`/`bzero` are
   individually small and collectively 17.5%. A per-symbol table hides that;
   this prints it as one line.

## Usage

    tools/profile_civvis.py                      # build, run, sample, report
    tools/profile_civvis.py --seed 7311002 --turns 250
    tools/profile_civvis.py --attach 12345       # a running gene_screen batch
    tools/profile_civvis.py --read out.sample    # re-report a saved sample
    tools/profile_civvis.py --parents 'healing_step'

⚠ **Sampling a peer's already-running batch costs the host nothing and is the
workload that burns the core-hours.** `--attach` exists for that. A purpose-built
`simulate` run and a live `gene_screen` profile *differently* — varied genomes
drive far more speculative tactical applies — so profile the workload you are
actually paying for, and say which one a number came from.

⚠ This needs `/usr/bin/sample`, which is macOS-only, so it is listed in
`tools/test_ci_wiring.py`'s `CANNOT_RUN_IN_CI`. The parser is not: it is pure
text and `tools/test_profile_civvis.py` exercises it against a checked-in
fixture on every pull request, because the parsing is where this file can be
silently wrong.
"""

from __future__ import annotations

import argparse
import collections
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Sequence, Tuple

REPO = Path(__file__).resolve().parent.parent

#: ⚠ MEASURED INEFFECTIVE, AND KEPT SO THAT THE NEXT READER DOES NOT RE-TRY IT.
#: The table at the top of this file is five builds; this flag moved the folded
#: share from 32.54% to 31.10%, which is noise. It is applied anyway because it
#: costs nothing and the linker accepts it, but the tool's answer to folding is
#: `folded_by_caller`, not this.
NO_FOLD_RUSTFLAGS = "-C link-arg=-Wl,-no_deduplicate"

#: A separate target directory, so a profiling build never becomes the binary
#: someone then times. `speed_ab.py` compares two binaries and would happily
#: compare a folded one against an unfolded one; keeping them apart on disk is
#: what stops that.
PROFILE_TARGET = "target/profile"

#: `sample`'s call graph is drawn with box characters, not indentation, so the
#: depth of a row is the column its count starts in. Splitting on whitespace
#: instead silently flattens the tree.
CALL_LINE = re.compile(r"^([ +!:|]*)(\d+) (.*)$")

#: The leaf table at the end of the report, which is where self time is exact.
TOP_OF_STACK = re.compile(r"^\s+(?P<symbol>.*?)\s{2,}(?P<count>\d+)$")

#: Allocator and libc memory primitives. Individually small, collectively the
#: largest single block in the profile; the roll-up is the reading.
ALLOCATOR = re.compile(
    r"memmove|memcpy|memcmp|memset|bzero|malloc|free|realloc|"
    r"xzm_|nanov2|szone|_platform_")

#: Parked worker threads. `sample` counts a blocked thread at full rate, so a
#: pool with one busy worker and one waiting one reports the wait as the
#: largest leaf in the program — `semaphore_wait_trap` at 100% of the busy
#: thread was the first line of the first report this tool ever printed.
IDLE = re.compile(
    r"semaphore_wait_trap|__psynch_cvwait|__sigsuspend|mach_msg2?_trap|"
    r"__workq_kernreturn|kevent|poll|read$|_pthread_cond_wait")

#: Runtime scaffolding every stack begins with, in demangled form — `NOISE`
#: has already removed the `std::`/`core::` roots by the time a name is
#: matched here, so patterns written against the mangled spelling silently
#: match nothing.
SCAFFOLD = re.compile(
    r"^(start$|main$|rt::lang_start|sys::backtrace|ops::function::FnOnce|"
    r"_?_rust_begin_short_backtrace|\?\?\?|dyld)")

#: A frame on essentially every stack is the program, not a hotspot. The game
#: loop — `run_structured_jobs`, `run_game`, `Ai::take_turn` — sits at 99.9%
#: by construction and pushes the first real row off the top of the table.
#: A share rather than a name list, so a renamed entry point cannot reinstate
#: the noise (`AGENTS.md`: discover, never list).
WHOLE_PROGRAM = 99.0

#: What a profile must contain to be a profile of this program. A run that
#: samples the wrong pid produces a perfectly well-formed call graph of
#: `__sigsuspend`, and that is the failure this catches.
EXPECTED_CRATE = "civvis"


# --------------------------------------------------------------------------
# Symbol names
# --------------------------------------------------------------------------

#: Components of a Rust v0 symbol are length-prefixed: `4Game9flow_past`. The
#: encoding has more in it than this — generics, backrefs, disambiguators — but
#: the *path* is what a profile reader needs and the path is recoverable
#: without implementing the grammar.
IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*$")

#: Crate disambiguator hashes (`Cs7URXWk9eTIJ_`) and the `$LT$`-style legacy
#: escapes carry no information for a reader.
NOISE = {"core", "alloc", "std", "civvis"}

#: ⚠ The crate root is `C` followed by a disambiguator, `s<base-62>_`, and a
#: base-62 digit can be a decimal digit — so `Cs7URXWk9eTIJ_6civvis` reads as
#: "a 7-character component named `URXWk9e`" to anything scanning for lengths.
#: That produced `URXWk9e::game::Game::flow_past` on every civvis symbol until
#: a test said so. Stripped before scanning rather than filtered afterwards,
#: because the false component also consumes the characters that follow it.
#:
#: ⚠⚠ Anchored on the `C`, and the first attempt was not. `(?<=[A-Za-z])s[0-9]
#: [0-9A-Za-z]*_` also matches inside `…6civvis4gameNtB5_`, because `civvis`
#: ends in `s` and `4gameNtB5` is a legal base-62 run — it ate the real path
#: and returned `civvi4::flow_past`. The other disambiguator positions
#: (`Msd_`, `Xs0_`) are harmless: a length that resolves to a component
#: starting with a digit is rejected by `IDENT` and the scan resumes.
CRATE_HASH = re.compile(r"Cs[0-9A-Za-z]*_")


def v0_components(symbol: str) -> List[str]:
    """The length-prefixed identifiers in a Rust v0 mangled symbol, in order.

    Deliberately tolerant: anything that does not parse is skipped rather than
    raising, because a profile contains C symbols, stubs, and truncated names
    alongside Rust ones and a demangler that throws on the first oddity is a
    demangler nobody runs.
    """
    symbol = CRATE_HASH.sub("", symbol)
    out: List[str] = []
    index = 0
    end = len(symbol)
    while index < end:
        if not symbol[index].isdigit():
            index += 1
            continue
        digits = index
        while digits < end and symbol[digits].isdigit():
            digits += 1
        length = int(symbol[index:digits])
        start = digits
        # A `_` directly after the length marks a punycode/escaped identifier.
        if start < end and symbol[start] == "_":
            start += 1
        component = symbol[start:start + length]
        if len(component) == length and IDENT.match(component):
            out.append(component)
            index = start + length
        else:
            index = digits
    return out


def demangle(symbol: str, rustfilt: Optional[str] = None) -> str:
    """A readable path for a mangled symbol, or the symbol unchanged.

    `rustfilt` is exact and is used when present. The fallback keeps the
    length-prefixed components, which is what makes
    `_RNvMsU_NtCs7URXWk9eTIJ_6civvis4gameNtB5_4Game9flow_past` legible as
    `game::Game::flow_past` on a machine that has no cargo tooling installed.
    """
    if not symbol.startswith("_R"):
        return symbol
    if rustfilt:
        try:
            done = subprocess.run([rustfilt], input=symbol, capture_output=True,
                                  text=True, timeout=10)
            if done.returncode == 0 and done.stdout.strip():
                return done.stdout.strip()
        except (OSError, subprocess.SubprocessError):
            pass
    parts = [part for part in v0_components(symbol) if part not in NOISE]
    return "::".join(parts) if parts else symbol


#: The source spot `sample` appends to a row when the binary carries line
#: tables: a file name and a line, after the bracketed address.
ROW_SPOT = re.compile(r"(?<=\])\s+(\S+:\d+)\s*$")


def clean(raw: str) -> str:
    """Strip `sample`'s per-row decoration down to a symbol name.

    The address list and `+ 2436,2456,…` offset run identify *which instruction*
    a sample landed on, which matters when reading one leaf and is pure noise
    when aggregating a table.
    """
    # ⚠ A build with line tables gets one more column: `sample` appends the
    # source spot, `… + 241652  [0x1035c439c]  advanced.rs:26690`. Left on, it
    # makes every call site of a function a different "symbol", and the
    # inclusive table reports `take_turn_inner` at the share of its largest
    # single site — 29% for a function that was 89% of the thread.
    text = ROW_SPOT.sub("", raw)
    text = re.sub(r"\s+\(in [^)]*\)", "", text)
    text = re.sub(r"\s*\[[0-9a-fx,.]+\]", "", text)
    text = re.sub(r"\s*\+\s*[\d,.]+(?=\s|$)", "", text)
    text = re.sub(r"\s+load address.*$", "", text)
    return text.strip()


def shorten(name: str, width: int = 74) -> str:
    """A long generic path, kept readable at both ends.

    Truncating from the right throws away the function and keeps `alloc::vec`,
    which is the half a reader does not need.
    """
    if len(name) <= width:
        return name
    parts = name.split("::")
    for keep_head in (2, 1):
        if len(parts) > keep_head + 2:
            squeezed = "::".join(parts[:keep_head] + ["…"] + parts[-2:])
            if len(squeezed) <= width:
                return squeezed
    tail = parts[-1]
    if len(tail) + 1 <= width:
        return "…" + tail[-(width - 1):]
    return "…" + tail[-(width - 1):]


# --------------------------------------------------------------------------
# Parsing
# --------------------------------------------------------------------------

#: The return address `sample` prints at the end of a row: `+ 256684
#: [0x1016e76d8]`, or a comma-separated run of them on a leaf row.
ROW_ADDRESS = re.compile(r"\[(0x[0-9a-f]+)[0-9a-fx,.]*\](?:\s+\S+:\d+)?\s*$")

#: Where the sampled binary was mapped, which `atos` needs to undo the slide.
LOAD_ADDRESS = re.compile(r"^Load Address:\s+(0x[0-9a-f]+)", re.MULTILINE)

#: The `(file.rs:123)` at the end of an `atos` line.
SOURCE_SPOT = re.compile(r"\(([^()]+:\d+)\)\s*$")

#: What makes `--lines` readable: line tables, and nothing heavier. They are
#: an environment override so the `ci` profile in `Cargo.toml` — the one the
#: merge gate builds — is not touched; `packed` leaves a `.dSYM` beside the
#: binary, which is where `atos` looks.
LINE_TABLE_ENV = {"CARGO_PROFILE_CI_DEBUG": "line-tables-only",
                  "CARGO_PROFILE_CI_SPLIT_DEBUGINFO": "packed"}


def call_sites(text: str, pattern: str,
               rustfilt: Optional[str] = None,
               spots: Optional[Dict[str, str]] = None) -> List[Tuple[str, int, str]]:
    """Where inside the symbols matching `pattern` the samples are.

    ⚠ A SYMBOL TABLE STOPS AT THE FUNCTION, AND THE FUNCTION THAT MATTERS IS
    ONE FUNCTION. `AdvancedAi::take_turn_inner` is the largest body in the
    crate and nearly nine tenths of a site game inclusive; most of the passes
    it runs are inlined into it, so the call graph shows `take_turn_inner`
    calling `city_yields` and cannot say which of its passes asked.
    `--parents` has the same blind spot: an inlined caller has no frame.

    `sample` does record it, one level down. Every row carries the address the
    frame will return to, so a function with forty call sites appears as forty
    rows, each with its own count. This sums rows by address and returns
    `(address, samples, callee)` in descending order; `atos`, given line
    tables, turns each address into the source line and the chain of inlined
    functions it came through. The callee is the row directly beneath, which
    is what that site called.

    A build with line tables has `sample` print the source spot on the row
    itself; `spots`, when given, is filled with those by address, so the
    report needs `atos` only for the inlined chain.
    """
    wanted = re.compile(pattern)
    lines = text.splitlines()
    try:
        start = lines.index("Call graph:") + 1
    except ValueError:
        return []
    rows = []
    for line in lines[start:]:
        if line.startswith("Total number in stack"):
            break
        found = CALL_LINE.match(line)
        if found:
            rows.append((len(found.group(1)), int(found.group(2)), found.group(3)))
    counts: collections.Counter = collections.Counter()
    callees: Dict[str, collections.Counter] = {}
    names: Dict[str, str] = {}
    for at, (depth, count, raw) in enumerate(rows):
        symbol = clean(raw)
        if symbol not in names:
            names[symbol] = demangle(symbol, rustfilt)
        address = ROW_ADDRESS.search(raw)
        if not address or not wanted.search(names[symbol]):
            continue
        counts[address.group(1)] += count
        spot = ROW_SPOT.search(raw)
        if spot and spots is not None:
            spots[address.group(1)] = spot.group(1)
        if at + 1 < len(rows) and rows[at + 1][0] > depth:
            below = clean(rows[at + 1][2])
            callees.setdefault(address.group(1),
                               collections.Counter())[below] += rows[at + 1][1]
    out = []
    for address, count in counts.most_common():
        below = callees.get(address)
        callee = demangle(below.most_common(1)[0][0], rustfilt) if below else ""
        out.append((address, count, callee))
    return out


def source_lines(binary: Path, load_address: str, address: str) -> List[str]:
    """`atos -i` for one address: the innermost inlined frame first.

    One address per call, deliberately. With `-i` a single address answers
    with several lines, and nothing in the output says where one address's
    frames stop and the next one's begin.
    """
    done = subprocess.run(
        ["/usr/bin/atos", "-o", str(binary), "-l", load_address, "-i", address],
        capture_output=True, text=True)
    return [line.strip() for line in done.stdout.splitlines() if line.strip()]


def report_lines(text: str, pattern: str, binary: Optional[Path], total: int,
                 top: int, rustfilt: Optional[str] = None,
                 out=sys.stdout, resolve=source_lines) -> None:
    printed: Dict[str, str] = {}
    sites = call_sites(text, pattern, rustfilt, printed)
    print("\n== LINES INSIDE /%s/  (share of the busiest thread; an address is "
          "a call site, and the arrow is what it called)" % pattern, file=out)
    if not sites:
        print("        (no row matched)", file=out)
        return
    load = LOAD_ADDRESS.search(text)
    can_resolve = binary is not None and binary.exists() and load is not None
    if not can_resolve and not printed:
        print("        (addresses only: name the sampled binary with --binary, "
              "built with --line-tables, to read them as source lines)", file=out)
    for address, count, callee in sites[:top]:
        share = 100.0 * count / total if total else 0.0
        arrow = "  -> %s" % shorten(callee, 60) if callee else ""
        frames = resolve(binary, load.group(1), address) if can_resolve else []
        found = [SOURCE_SPOT.search(frame) for frame in frames]
        spots = [spot.group(1) for spot in found if spot]
        if spots:
            # `atos` answers innermost first. A reader wants the line in the
            # matched function, which is the outermost, and the chain after.
            outer = spots[-1]
            if outer.endswith(":0") and address in printed:
                # `atos` gives line 0 for code the compiler attributes to no
                # line; the row's own spot is the better reading of the two.
                outer = printed[address]
            print("%7.2f%%  %s%s" % (share, outer, arrow), file=out)
            if len(spots) > 1:
                print("             inlined: %s" % " < ".join(spots[:-1]), file=out)
        elif address in printed:
            # What `sample` printed on the row: the innermost frame's line,
            # which for an inlined pass is a line of the pass, not of the
            # function that swallowed it. `--binary` adds the rest.
            print("%7.2f%%  %s%s" % (share, printed[address], arrow), file=out)
        else:
            print("%7.2f%%  %s%s" % (share, address, arrow), file=out)


class Profile:
    """One `sample` report, parsed into per-thread call trees.

    `nodes` is the busiest thread's rows as `(depth, count, symbol)` in file
    order, which is a pre-order walk of the tree; every share below is derived
    from it rather than from a second pass over the text.
    """

    def __init__(self, text: str, rustfilt: Optional[str] = None) -> None:
        self.text = text
        self.rustfilt = rustfilt
        self._names: Dict[str, str] = {}
        self.threads = self._threads()
        if not self.threads:
            raise SystemExit(
                "no call graph in this sample. `sample` writes one under a "
                "'Call graph:' line; a report without one is usually a process "
                "that exited before sampling began.")
        # sample counts parked threads at full rate. A pool coordinator can
        # therefore tie (or exceed) every actual game worker. Select among
        # crate-bearing threads by non-waiting samples, not wall-clock samples.
        candidates = [one for one in self.threads
                      if any(EXPECTED_CRATE in symbol
                             for _, _, symbol in one["nodes"])]
        self.thread = max(candidates or self.threads,
                          key=self.thread_working_samples)
        #: Inclusive shares are per-thread: a call tree belongs to one thread.
        self.total = self.thread["count"]
        #: ⚠ Self shares are NOT. `sample` prints one "Sort by top of stack"
        #: table for the whole process, so dividing it by the busiest thread's
        #: count reports a parked sibling thread at 100% and inflates every
        #: other leaf by the same factor. The two denominators are different
        #: numbers and the report labels which is which.
        self.process_total = sum(one["count"] for one in self.threads)
        self.nodes = self.thread["nodes"]

    def name(self, symbol: str) -> str:
        if symbol not in self._names:
            self._names[symbol] = demangle(symbol, self.rustfilt)
        return self._names[symbol]

    def _threads(self) -> List[dict]:
        lines = self.text.splitlines()
        try:
            start = lines.index("Call graph:") + 1
        except ValueError:
            return []
        stop = next((i for i in range(start, len(lines))
                     if lines[i].startswith("Total number in stack")), len(lines))
        threads: List[dict] = []
        current: Optional[dict] = None
        root_depth: Optional[int] = None
        for line in lines[start:stop]:
            found = CALL_LINE.match(line)
            if not found:
                continue
            depth = len(found.group(1))
            count = int(found.group(2))
            symbol = clean(found.group(3))
            if root_depth is None:
                root_depth = depth
            if depth == root_depth:
                current = {"name": symbol, "count": count, "nodes": []}
                threads.append(current)
            elif current is not None:
                current["nodes"].append((depth, count, symbol))
        return threads

    def check_is_this_program(self) -> None:
        """Refuse a profile of the wrong process.

        This is not defensive padding. Sampling `/usr/bin/time` instead of its
        child produced a complete, plausible, entirely `__sigsuspend` call
        graph, and the only thing that gave it away was reading it.
        """
        blob = "\n".join(symbol for _, _, symbol in self.nodes)
        if EXPECTED_CRATE not in blob:
            raise SystemExit(
                "this sample's busiest thread never enters `%s`. The usual "
                "cause is sampling a wrapper process — `/usr/bin/time ./civvis` "
                "makes `time` the parent, and its stack is one `__sigsuspend`. "
                "Sample the binary's own pid.\n  busiest thread: %s (%d samples)"
                % (EXPECTED_CRATE, self.thread["name"][:60], self.total))

    @staticmethod
    def thread_working_samples(thread: dict) -> int:
        """Subtract each outermost wait subtree once, even with nested waits."""
        idle = 0
        idle_depth = None
        for depth, count, symbol in thread["nodes"]:
            if idle_depth is not None and depth <= idle_depth:
                idle_depth = None
            if idle_depth is None and IDLE.search(symbol):
                idle += count
                idle_depth = depth
        return max(0, thread["count"] - idle)

    def inclusive(self) -> collections.Counter:
        """Samples with each symbol anywhere on the stack, recursion counted once.

        A symbol that calls itself would otherwise be credited once per frame
        and can exceed the thread total, which reads as a share above 100%.
        """
        totals: collections.Counter = collections.Counter()
        stack: List[Tuple[int, str]] = []
        for depth, count, symbol in self.nodes:
            while stack and stack[-1][0] >= depth:
                stack.pop()
            if symbol not in {name for _, name in stack}:
                totals[symbol] += count
            stack.append((depth, symbol))
        return totals

    def self_time(self) -> collections.Counter:
        """Samples whose innermost frame is each symbol.

        Read from `sample`'s own "Sort by top of stack" table, which is exact,
        rather than derived from the tree by subtracting children — that
        derivation has to guess which rows are children of which and gets it
        wrong on the recursive frames.
        """
        totals: collections.Counter = collections.Counter()
        lines = self.text.splitlines()
        try:
            start = next(i for i, line in enumerate(lines)
                         if line.startswith("Sort by top of stack"))
        except StopIteration:
            return totals
        for line in lines[start + 1:]:
            if line.startswith("Binary Images"):
                break
            found = TOP_OF_STACK.match(line)
            if found:
                totals[clean(found.group("symbol"))] += int(found.group("count"))
        return totals

    def parents(self, pattern: str, depth: int = 3,
                floor: int = 0) -> collections.Counter:
        """Callers of every symbol matching `pattern`, summed over the profile.

        The flat tables say a symbol is expensive; this says *who made it
        expensive*, which is the question that decides whether a cost belongs
        to the major seats an evaluation reads or to the city-states and
        barbarians no evaluation varies.
        """
        wanted = re.compile(pattern)
        found: collections.Counter = collections.Counter()
        stack: List[Tuple[int, str]] = []
        for node_depth, count, symbol in self.nodes:
            while stack and stack[-1][0] >= node_depth:
                stack.pop()
            if count >= floor and wanted.search(self.name(symbol)):
                chain = [shorten(self.name(one), 44) for _, one in stack[-depth:]]
                found[" ← ".join(reversed(chain))] += count
            stack.append((node_depth, symbol))
        return found

    def working_self_time(self) -> collections.Counter:
        """Self time with parked threads removed, so the shares are of work."""
        return collections.Counter(
            {symbol: count for symbol, count in self.self_time().items()
             if not IDLE.search(symbol)})

    def working_total(self) -> int:
        """Samples the process spent running rather than waiting."""
        return sum(self.working_self_time().values()) or self.process_total

    def folded_by_caller(self, depth: int = 2) -> collections.Counter:
        """Folded samples, credited to their nearest named ancestors.

        ★ THIS IS THE TOOL'S ANSWER TO FOLDING. A `<deduplicated_symbol>` leaf
        has lost its own name and kept every one of its parents, so the samples
        are not unattributable — they are merely unlabelled, and the label the
        caller supplies is the one a reader wants anyway (*which subsystem is
        this?*, not *which monomorphization?*). Nested placeholders are skipped
        when walking up, so a folded body called by a folded body is credited
        to the nearest real name rather than to another placeholder.
        """
        found: collections.Counter = collections.Counter()
        stack: List[Tuple[int, str]] = []
        for node_depth, count, symbol in self.nodes:
            while stack and stack[-1][0] >= node_depth:
                stack.pop()
            if "deduplicated_symbol" in symbol:
                named = [self.name(one) for _, one in stack
                         if "deduplicated_symbol" not in one]
                chain = [shorten(one, 40) for one in named[-depth:]]
                found[" \u2190 ".join(reversed(chain)) or "(no named caller)"] += count
            stack.append((node_depth, symbol))
        return found

    def folded(self) -> int:
        """Self samples the linker could not attribute to a name."""
        return sum(count for symbol, count in self.self_time().items()
                   if "deduplicated_symbol" in symbol)

    def allocator(self) -> int:
        return sum(count for symbol, count in self.self_time().items()
                   if ALLOCATOR.search(symbol))


# --------------------------------------------------------------------------
# Report
# --------------------------------------------------------------------------

def report(profile: Profile, top: int = 40, parents: Optional[str] = None,
           out=sys.stdout) -> None:
    total = profile.total
    working = profile.working_total()
    share = lambda count: 100.0 * count / total if total else 0.0
    work_share = lambda count: 100.0 * count / working if working else 0.0

    print("thread %s\n  %d samples on the busiest of %d thread(s); %d running "
          "process-wide (the rest are parked)"
          % (profile.thread["name"][:52], total, len(profile.threads), working),
          file=out)

    folded = profile.folded()
    if folded:
        print("\n\u26a0 %.2f%% of running self time is `<deduplicated_symbol>` \u2014 "
              "identical bodies folded to one address. No build flag tried "
              "removes it (see the table at the top of this file), so it is "
              "attributed by caller below instead of dropped."
              % work_share(folded), file=out)
    else:
        print("\nno folded symbols: every leaf in this profile has a name.",
              file=out)

    print("\n== INCLUSIVE  (share of the busiest thread; never counted inside itself)",
          file=out)
    shown = 0
    for symbol, count in profile.inclusive().most_common():
        name = profile.name(symbol)
        if (SCAFFOLD.match(name) or "deduplicated_symbol" in name
                or share(count) >= WHOLE_PROGRAM):
            continue
        print("%7.2f%%  %s" % (share(count), shorten(name)), file=out)
        shown += 1
        if shown >= top:
            break

    print("\n== SELF  (share of RUNNING samples process-wide; sample's leaf table is "
          "not per-thread)", file=out)
    for symbol, count in profile.working_self_time().most_common(min(top, 25)):
        print("%7.2f%%  %s" % (work_share(count), shorten(profile.name(symbol))),
              file=out)

    by_caller = profile.folded_by_caller()
    if by_caller:
        print("\n== UNNAMED, BY CALLER  (share of the busiest thread; this is the "
              "third of the profile a flat table drops)", file=out)
        for chain, count in by_caller.most_common(min(top, 15)):
            print("%7.2f%%  %s" % (share(count), chain), file=out)
        print("%7.2f%%  \u2014 total attributed" % share(sum(by_caller.values())),
              file=out)

    print("\n== ROLL-UPS  (share of running samples)", file=out)
    print("%7.2f%%  allocator and libc memory primitives (malloc/free/memmove/"
          "memcmp/memset)" % work_share(profile.allocator()), file=out)
    print("%7.2f%%  unnamed, folded by the linker" % work_share(folded), file=out)

    if parents:
        print("\n== CALLERS OF /%s/  (nearest three frames, summed, share of thread)"
              % parents, file=out)
        found = profile.parents(parents, floor=max(1, total // 400))
        if not found:
            print("        (no stack matched)", file=out)
        for chain, count in found.most_common(12):
            print("%7.2f%%  %s" % (share(count), chain), file=out)


# --------------------------------------------------------------------------
# Running the thing
# --------------------------------------------------------------------------

#: Where `gene_screen` sets the `GameOptions` of the world a batch plays.
SCREEN_WORLD = Path("src", "bin", "gene_screen", "one_game.rs")


def screen_topology(repo: Path = REPO) -> str:
    """The map TOPOLOGY `gene_screen` plays: `flat` or `planet`.

    ⚠⚠⚠ AND IT IS NOT THE ONE `simulate` PLAYS BY DEFAULT. This is the sixth
    leg of the shape and the only one that was never read. `gene_screen` builds
    its world through `GameOptions`, which sets no topology, so it gets
    `MapTopology::default()` — `Flat` (`src/setup.rs`, the `#[default]`
    variant). `civvis simulate` defaults the other way, to
    `MapTopology::Planet` (`src/main.rs`, `map_topology`). So every profile this
    tool ever took was of a GLOBE while the batch it claims to represent played
    a flat map, and the docstring one field above narrates exactly this failure
    for `tennis_ball` against Continents.

    It is not a small difference. `Sphere::distance` and `arc_is_clear` exist
    only on the globe: measured over a six-game 250-turn screen,
    `tile_has_visibility_line` was 6.8% inclusive on the globe and 0.9% flat,
    and `Sphere::distance` 2.85% against 0.00%. A profiler pointed at the wrong
    topology cannot see the batch's hot code and spends its readings on code the
    batch never runs.

    Derived, not pinned: the screen's topology is whatever `gene_screen` asks
    for, and when it asks for nothing that is the enum's own `#[default]`. If
    the screen ever starts naming one, this reads that instead.
    """
    screen = (repo / SCREEN_WORLD).read_text(encoding="utf-8")
    named = re.search(r"map_topology:\s*MapTopology::(\w+)", screen)
    if named:
        return named.group(1).lower()
    setup = (repo / "crates" / "civvis-rules" / "src" / "setup.rs").read_text(encoding="utf-8")
    body = re.search(r"pub enum MapTopology\s*\{(.*?)\n\}", setup, re.S)
    if not body:
        raise SystemExit(
            "crates/civvis-rules/src/setup.rs no longer declares `pub enum MapTopology`. This tool "
            "derives the screen's topology from that enum's #[default] on "
            "purpose; update the pattern rather than pinning a copy here.")
    default = re.search(r"#\[default\]\s*\n\s*(\w+)", body.group(1))
    if not default:
        raise SystemExit(
            "`pub enum MapTopology` no longer marks a #[default] variant, so "
            "the topology `gene_screen` gets by not asking cannot be derived. "
            "Read gene_screen's own `map_topology:` instead.")
    return default.group(1).lower()


def screen_shape(repo: Path = REPO) -> Dict[str, str]:
    """The map row `gene_screen` actually plays, read from its source.

    ⚠ Hard-coding this is how `speed_ab.py` spent every reading it ever took on
    `tennis_ball` while the screen played Continents — and a sibling then
    measured one hotspot at 1.42% on the first map and 13.19% on the second.
    The map does not change how much code runs, it changes *which code is hot*,
    so a profiler that guesses the shape is measuring a different program.

    ⚠⚠ Five of the six legs were read here and the sixth was not: see
    `screen_topology`. The topology is the one field where `simulate`'s default
    disagrees with the screen, so omitting it profiled a globe on every run.
    """
    source = (repo / "src" / "bin" / "gene_screen.rs").read_text(encoding="utf-8")
    found = dict(re.findall(
        r"const SCREEN_(\w+):\s*\w+\s*=\s*([A-Za-z:]+|\d+)\s*;", source))
    missing = {"PLAYERS", "WIDTH", "HEIGHT", "CITY_STATES", "MAP"} - set(found)
    if missing:
        raise SystemExit(
            "src/bin/gene_screen.rs no longer defines %s. This tool reads the "
            "screen's shape from there on purpose; update the pattern rather "
            "than pinning a copy here." % ", ".join(sorted(missing)))
    return {
        "players": found["PLAYERS"],
        "width": found["WIDTH"],
        "height": found["HEIGHT"],
        "city-states": found["CITY_STATES"],
        "map": found["MAP"].rsplit("::", 1)[-1].lower(),
        "shape": screen_topology(repo),
    }


def build(repo: Path, quiet: bool = False, line_tables: bool = False) -> Path:
    """Build `civvis` into the profiling target directory, folding disabled.

    `line_tables` adds what `--lines` reads. It changes no generated code, and
    it is a different build fingerprint, so the first one recompiles the crate.
    """
    env = dict(os.environ)
    if line_tables:
        env.update(LINE_TABLE_ENV)
    existing = env.get("RUSTFLAGS", "").strip()
    env["RUSTFLAGS"] = (existing + " " + NO_FOLD_RUSTFLAGS).strip()
    command = ["cargo", "build", "--profile", "ci", "--bin", "civvis",
               "--target-dir", PROFILE_TARGET]
    if not quiet:
        print("$ RUSTFLAGS='%s' %s" % (env["RUSTFLAGS"], " ".join(command)),
              file=sys.stderr)
    done = subprocess.run(command, cwd=str(repo), env=env,
                          capture_output=quiet, text=True)
    if done.returncode != 0:
        if quiet and done.stderr:
            sys.stderr.write(done.stderr)
        raise SystemExit("the profiling build failed")
    binary = repo / PROFILE_TARGET / "ci" / "civvis"
    if not binary.exists():
        raise SystemExit("built, but %s is missing" % binary)
    return binary


def simulate_command(binary: Path, seed: int, turns: int,
                     shape: Dict[str, str]) -> List[str]:
    command = [str(binary), "simulate", "--seed", str(seed), "--jobs", "1",
               "--turns", str(turns), "--speed", "online", "--genome", "stock"]
    for flag, value in shape.items():
        command += ["--" + flag, str(value)]
    return command


def site_command(binary: Path, seed: int, turns: int) -> List[str]:
    """`--site`: the world civvis.ai plays, a page frame at a time.

    ⚠ The screen's shape is where the fleet's compute goes and it is not what
    a browser runs. `simulate` seats the stock agent at every chair and writes
    no state document; the site seats the deployment genome at the majors,
    `BasicAi` at the city-states, and builds the page's document after every
    round. On 2026-11-11 the two profiles disagreed about the largest entry:
    `city_yields` was 38% inclusive on the site's world, and the document a
    fifth of a whole game, neither of which a `simulate` profile shows at that
    size. `civvis site-bench` is that frame loop on a native build.
    """
    return [str(binary), "site-bench", "--seed", str(seed),
            "--turns", str(turns)]


def sample_process(pid: int, seconds: int, out_file: Path) -> None:
    done = subprocess.run(
        ["/usr/bin/sample", str(pid), str(seconds), "1", "-mayDie",
         "-f", str(out_file)],
        capture_output=True, text=True)
    if done.returncode != 0 and not out_file.exists():
        raise SystemExit("sample failed: %s" % (done.stderr.strip() or done.stdout))


def load_average() -> float:
    try:
        return os.getloadavg()[0]
    except OSError:
        return float("nan")


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description=__doc__.splitlines()[0],
        formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--seed", type=int, default=7311001)
    parser.add_argument("--turns", type=int, default=250,
                        help="the screen's clock, not the CI gate's 120; the "
                             "gate is documented blind after turn 120")
    parser.add_argument("--seconds", type=int, default=300,
                        help="sampling duration ceiling; sampling stops when "
                             "the process exits")
    parser.add_argument("--top", type=int, default=40)
    parser.add_argument("--parents", metavar="REGEX",
                        help="also print the callers of symbols matching REGEX")
    parser.add_argument("--attach", type=int, metavar="PID",
                        help="sample a process that is already running (a live "
                             "gene_screen batch is the workload that costs)")
    parser.add_argument("--read", metavar="FILE", type=Path,
                        help="re-report a saved sample instead of taking one")
    parser.add_argument("--out", type=Path, default=None,
                        help="where to write the raw sample (default: a "
                             "temporary file beside the report)")
    parser.add_argument("--lines", metavar="REGEX",
                        help="also print the hottest addresses inside symbols "
                             "matching REGEX as source lines: which call site "
                             "of a function that is mostly inlined passes "
                             "(`take_turn_inner`) spent the time")
    parser.add_argument("--line-tables", action="store_true",
                        help="build with line tables so --lines can name "
                             "source lines (a separate build fingerprint: the "
                             "first one recompiles the crate)")
    parser.add_argument("--binary", type=Path, default=None,
                        help="the binary a --read or --attach sample came "
                             "from, for --lines")
    parser.add_argument("--site", action="store_true",
                        help="profile the world civvis.ai plays (`civvis "
                             "site-bench`: deployment genome, city-states on "
                             "BasicAi, a state document every frame) instead "
                             "of the gene screen's")
    parser.add_argument("--no-build", action="store_true",
                        help="use the existing %s binary" % PROFILE_TARGET)
    parser.add_argument("--quiet-build", action="store_true")
    args = parser.parse_args(argv)

    rustfilt = shutil.which("rustfilt")

    if args.read:
        text = args.read.read_text(errors="replace")
        profile = Profile(text, rustfilt)
        profile.check_is_this_program()
        report(profile, args.top, args.parents)
        if args.lines:
            report_lines(text, args.lines, args.binary, profile.total,
                         args.top, rustfilt)
        return 0

    out_file = args.out or Path(
        os.environ.get("TMPDIR", "/tmp")) / ("civvis-%d.sample" % os.getpid())

    if args.attach:
        print("sampling pid %d for up to %ds (load %.2f)"
              % (args.attach, args.seconds, load_average()), file=sys.stderr)
        sample_process(args.attach, args.seconds, out_file)
    else:
        binary = (REPO / PROFILE_TARGET / "ci" / "civvis") if args.no_build \
            else build(REPO, args.quiet_build, args.line_tables)
        if not binary.exists():
            raise SystemExit("%s does not exist; drop --no-build" % binary)
        command = (site_command(binary, args.seed, args.turns) if args.site
                   else simulate_command(binary, args.seed, args.turns,
                                         screen_shape()))
        print("$ %s\n  load %.2f at start" % (" ".join(command), load_average()),
              file=sys.stderr)
        started = time.time()
        running = subprocess.Popen(command, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL)
        # `sample` needs the process to be up; it attaches by pid and a race
        # here costs the first samples, not the run.
        time.sleep(1)
        sample_process(running.pid, args.seconds, out_file)
        running.wait()
        print("  ran %.1fs, exit %d, load %.2f at end"
              % (time.time() - started, running.returncode, load_average()),
              file=sys.stderr)

    text = out_file.read_text(errors="replace")
    profile = Profile(text, rustfilt)
    profile.check_is_this_program()
    report(profile, args.top, args.parents)
    if args.lines:
        report_lines(text, args.lines,
                     args.binary or (None if args.attach else binary),
                     profile.total, args.top, rustfilt)
    print("\nraw sample: %s" % out_file, file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
