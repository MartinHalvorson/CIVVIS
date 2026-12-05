#!/usr/bin/env python3
"""Qualify original-binary planning against ordered, captured native reads.

POSIX only. FIFO delivery is the default; hybrid uses a regular file only when
all recorded reads within a request are identical. Actual read traces still gate qualification.
The explicit hybrid-tail mode serves a FIFO prefix and leaves the final snapshot
as a regular file; its read count must be verified from the consumer's capture.
After two exact original controls, an optional paired comparison can change
the binary, under identical arguments and ordered bytes in each arm. These
are decisions on recorded boards, not orders sent to a game or a strength test.
"""
from __future__ import annotations

import argparse
import array
import errno
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import select
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import termios
import time

from civ6_decision_trace import read_snapshot_prefix
from civ6_decision_trace import captured_input, exact_fact, validate_input_capture
from native_city_route_replay import actionable_orders, control_payload, frame_key, request_identity_errors


def sha(data):
    return hashlib.sha256(data).hexdigest()


def _file_sha(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _clonefile(source, destination):
    import ctypes

    try:
        clone = ctypes.CDLL(None).clonefile
    except (AttributeError, OSError):
        return False
    clone.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_int)
    clone.restype = ctypes.c_int
    return clone(os.fsencode(source), os.fsencode(destination), 0) == 0


def share_verified_capture_extents(directory, sealed_directories):
    """Make equal, finished read buffers share storage without sharing an inode.

    The original bytes, regular-file behavior, and proof paths still exist.
    Run only after the decider exits and ordered input qualification passes.
    A different buffer, unsupported filesystem, or any failed clone leaves
    the proof untouched. An early FIFO is never opened by this optimizer.
    """
    if sys.platform != "darwin":
        return 0

    def regular(path):
        info = path.lstat()
        return info if stat.S_ISREG(info.st_mode) and info.st_size >= 1024 * 1024 else None

    def fingerprint(info):
        return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns

    sources = {}
    for root in sorted({Path(path) for path in sealed_directories}):
        source = root / "bytes.bin"
        try:
            info = regular(source)
        except OSError:
            continue
        if info is not None:
            sources.setdefault((info.st_dev, info.st_size), []).append(source)
    shared = 0
    for path in (directory / "events.jsonl", directory / "recaptured" / "bytes.bin"):
        try:
            info = regular(path)
            if info is None or not (matches := sources.get((info.st_dev, info.st_size))):
                continue
            original = _file_sha(path)
            source = next((p for p in matches if p != path and _file_sha(p) == original), None)
            if source is None:
                continue
            with tempfile.TemporaryDirectory(prefix=".replay-clone-", dir=path.parent) as tmp:
                replacement = Path(tmp) / path.name
                if (not _clonefile(source, replacement) or _file_sha(replacement) != original
                        or fingerprint(path.lstat()) != fingerprint(info)):
                    continue
                shutil.copystat(path, replacement)
                os.replace(replacement, path)
            shared += info.st_size
        except OSError:
            continue
    return shared


def read_sha256(reads):
    """Keep one digest per read, hashing repeated immutable objects once.

    `expanded_reads` repeats the same bytes object for a captured read count.
    The cache is local and retains only the preceding object; mutable buffers
    are always hashed again. Read order/count and the full byte comparison in
    `run_control` remain unchanged.
    """
    previous, digest = None, None
    result = []
    for data in reads:
        if not isinstance(data, bytes) or data is not previous:
            digest = sha(data)
            previous = data if isinstance(data, bytes) else None
        result.append(digest)
    return result


class FifoReads:
    """Serve one immutable byte string per consuming read, then advance the inode."""

    def __init__(self, path, reads, timeout, terminal_snapshot=None):
        if not reads or any(not data for data in reads):
            raise ValueError("FIFO delivery requires nonempty recorded reads")
        if terminal_snapshot is not None and (
                not isinstance(terminal_snapshot, bytes) or not terminal_snapshot):
            raise ValueError("terminal snapshot must be nonempty immutable bytes")
        self.terminal_snapshot = terminal_snapshot
        if terminal_snapshot is not None:
            self.mode = "fifo_prefix_regular_tail"
        self.path = Path(path)
        self.reads = reads
        self.deadline = time.monotonic() + timeout
        self.cancelled = threading.Event()
        self.done = threading.Event()
        self.error = None
        self.prefix_served = 0
        self.phase = "starting"
        self.read_number = None
        self.bytes_sent = 0
        os.mkfifo(self.path)
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    @property
    def served(self):
        # A regular tail acknowledges no reads. Only the recaptured full trace
        # can prove its byte sequence and count, including extra/missing opens.
        return self.prefix_served if self.terminal_snapshot is None else None

    def _check(self):
        if self.cancelled.is_set():
            raise RuntimeError("input delivery cancelled")
        if time.monotonic() >= self.deadline:
            raise TimeoutError("recorded input open/write deadline expired")

    def _run(self):
        try:
            for number, data in enumerate(self.reads):
                self.read_number = number
                self.phase = "opening"
                self.bytes_sent = 0
                descriptor, observer = None, None
                try:
                    while descriptor is None:
                        self._check()
                        try:
                            descriptor = os.open(self.path, os.O_WRONLY | os.O_NONBLOCK)
                        except OSError as error:
                            if error.errno != errno.ENXIO:
                                raise
                            self.cancelled.wait(0.002)
                    observer = os.open(self.path, os.O_RDONLY | os.O_NONBLOCK)
                    following = self.path.with_name(f".next-read-{number}")
                    if self.terminal_snapshot is not None and number == len(self.reads) - 1:
                        following.write_bytes(self.terminal_snapshot)
                    else:
                        os.mkfifo(following)
                    self.phase = "writing"
                    remaining = memoryview(data)
                    while remaining:
                        self._check()
                        _, ready, _ = select.select([], [descriptor], [], 0.05)
                        if ready:
                            try:
                                sent = os.write(descriptor, remaining)
                                self.bytes_sent += sent
                                remaining = remaining[sent:]
                            except BlockingIOError:
                                continue
                    self.phase = "draining"
                    queued = array.array("i", [0])
                    while True:
                        self._check()
                        fcntl.ioctl(observer, termios.FIONREAD, queued, True)
                        if queued[0] == 0:
                            break
                        self.cancelled.wait(0.001)
                    # A transient open can rendezvous with the writer and
                    # close without reading. Keep those queued bytes at the
                    # current path until a reader consumes them. Publish the
                    # next inode before closing the writer and exposing EOF.
                    os.replace(following, self.path)
                    self.prefix_served += 1
                    self.phase = "closing"
                finally:
                    if observer is not None:
                        os.close(observer)
                    if descriptor is not None:
                        os.close(descriptor)
        except Exception as error:
            self.error = f"{type(error).__name__}: {error}"
        finally:
            self.done.set()

    def finish(self):
        self.done.wait(0.2)
        complete = self.done.is_set() and self.error is None and self.prefix_served == len(self.reads)
        error = self.error or f"consumer opened {self.prefix_served}/{len(self.reads)} recorded FIFO reads"
        self.cancelled.set()
        self.thread.join(timeout=1)
        if self.thread.is_alive():
            raise RuntimeError("input delivery thread did not stop")
        if not complete:
            raise RuntimeError(error)

    def close(self):
        self.cancelled.set()
        self.thread.join(timeout=1)



class IdenticalReads:
    """Publish one regular snapshot; never infer how many opens consumed it.

    Only identical recorded byte strings may use this delivery. After the
    reply, run_control still checks the complete actual captured read trace,
    including its count, as well as frame identity and the full payload.
    """

    mode = "regular"

    def __init__(self, path, reads):
        if not reads or not reads[0] or any(data != reads[0] for data in reads):
            raise ValueError("regular delivery requires identical nonempty recorded reads")
        self.path = Path(path)
        self.reads = reads
        self.error = None
        self.served = None  # A regular file cannot acknowledge consumption.
        self.phase = "regular_snapshot_ready"
        self.read_number = None
        self.bytes_sent = self.path.write_bytes(reads[0])
        self.done = threading.Event()
        self.done.set()

    def finish(self):
        # Delivery is ready, not proven consumed. Actual captured reads below
        # are the authority; extra/fewer opens must still fail qualification.
        pass

    def close(self):
        pass


def deliver_reads(path, reads, timeout, mode):
    if mode not in {"fifo", "hybrid", "hybrid-tail"}:
        raise ValueError("delivery mode must be fifo, hybrid or hybrid-tail")
    if mode in {"hybrid", "hybrid-tail"} and reads and all(data == reads[0] for data in reads):
        return IdenticalReads(path, reads)
    if mode == "hybrid-tail" and reads:
        split = len(reads) - 1
        while split > 0 and reads[split - 1] == reads[-1]:
            split -= 1
        # Publish the stable suffix before releasing the last prefix reader.
        # finish() proves prefix delivery only; run_control still compares
        # every recaptured read, its count, identity and complete payload.
        return FifoReads(path, reads[:split], timeout, terminal_snapshot=reads[-1])
    return FifoReads(path, reads, timeout)


def expanded_reads(capture):
    validate_input_capture(capture)
    if not capture["complete"] or not capture["reads"]:
        raise ValueError("request has no complete captured read sequence")
    result = []
    for read in capture["reads"]:
        if "snapshot_id" not in read:
            raise ValueError("recorded read errors are unsupported")
        data = captured_input(capture, read["snapshot_id"])
        result.extend([data] * read["count"])
    return result


def replay_command(context, directory):
    processes = context.get("processes", [])
    if len(processes) != 1 or not processes[0].get("cwd"):
        raise ValueError("exactly one observed process and actual cwd are required")
    words = list(processes[0]["argv"])
    for flag, replacement in (("--mirror", directory), ("--capture-inputs", directory / "recaptured")):
        if words.count(flag) != 1:
            raise ValueError(f"observed command requires exactly one {flag}")
        index = words.index(flag) + 1
        if index >= len(words):
            raise ValueError(f"missing value for {flag}")
        words[index] = str(replacement.resolve())
    if "--serve" not in words:
        raise ValueError("observed process must be persistent")
    if sha(Path(words[0]).read_bytes()) != context["binary_sha256"]:
        raise ValueError("original executable no longer matches observed bytes")
    if context.get("provenance", {}).get("sha256") != context["binary_sha256"]:
        raise ValueError("frozen provenance does not match the original executable")
    return words, processes[0]["cwd"]


def select_records(path, through, context):
    result, seen, closed = [], set(), False
    original = context["processes"][0]["argv"][0]
    with path.open() as stream:
        for line in stream:
            record = json.loads(line)
            key = frame_key(record)
            if key is None:
                raise ValueError("native request lacks an explicit identity")
            if key[0] > through:
                closed = True
                break
            if key in seen or (result and key <= frame_key(result[-1])):
                raise ValueError("native requests are duplicated or out of order")
            if record.get("binary") != original or record.get("binary_on_disk_sha256") != context["binary_sha256"]:
                raise ValueError("native request uses a different executable")
            expected_sha = record.get("sha256")
            unsigned = {k: v for k, v in record.items() if k != "sha256"}
            if sha(json.dumps(unsigned, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()) != expected_sha:
                raise ValueError("native decision receipt digest differs")
            validate_input_capture(record.get("input_capture"))
            seen.add(key)
            result.append(record)
    if not result or frame_key(result[0])[0] > 5 or not closed or frame_key(result[-1])[0] != through:
        raise ValueError("complete chronological history through the fixed turn is unavailable")
    return result


def seal_captures(records, out):
    captures = {}
    for record in records:
        capture = record["input_capture"]
        validate_input_capture(capture)
        if not capture["complete"] or not capture["reads"]:
            raise ValueError("request has no complete captured read sequence")
        if any("snapshot_id" not in read for read in capture["reads"]):
            raise ValueError("recorded read errors are unsupported")
        source = capture["directory"]
        maximum = max(r["snapshot_id"] for r in capture["reads"])
        captures[source] = max(captures.get(source, -1), maximum)
    mapping, receipts = {}, []
    for number, (source, maximum) in enumerate(captures.items()):
        original = Path(source)
        destination = out / f"source-capture-{number}"
        destination.mkdir()
        lines = []
        with (original / "snapshots.jsonl").open("rb") as index:
            def remember_lines():
                for line in index:
                    lines.append(line)
                    yield line

            # Every ancestry link points backward into this checked prefix.
            # Copying all its bytes proves the spans exist without assembling
            # each read just to discard it here. Controls still compare reads.
            _, end = read_snapshot_prefix(remember_lines(), maximum)
        index_bytes = b"".join(lines)
        with (original / "bytes.bin").open("rb") as archive:
            archive_bytes = archive.read(end)
        if len(archive_bytes) != end:
            raise ValueError("required source capture bytes are truncated")
        (destination / "snapshots.jsonl").write_bytes(index_bytes)
        (destination / "bytes.bin").write_bytes(archive_bytes)
        mapping[source] = destination
        receipts.append({"source": source, "sealed_directory": str(destination),
                         "maximum_snapshot": maximum, "archive_bytes": end,
                         "archive_sha256": sha(archive_bytes), "index_sha256": sha(index_bytes)})
    return mapping, receipts


def request_reply(process, timeout):
    deadline = time.monotonic() + timeout
    data = bytearray()
    with selectors.DefaultSelector() as selector:
        selector.register(process.stdout, selectors.EVENT_READ)
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not selector.select(remaining):
                raise TimeoutError("decider reply deadline expired")
            chunk = os.read(process.stdout.fileno(), 65536)
            if not chunk:
                raise RuntimeError(f"decider exited before a complete reply ({process.poll()})")
            data.extend(chunk)
            if b"\n" in data:
                line, _, trailing = data.partition(b"\n")
                if trailing.strip():
                    raise ValueError("decider emitted more than one reply")
                return json.loads(line)


def run_control(context, records, mapping, directory, timeout, delivery="fifo", *,
                require_native_payload=True):
    directory.mkdir()
    command, cwd = replay_command(context, directory)
    process, feeder, key = None, None, None
    results = []
    with (directory / "stderr.log").open("w") as stderr, (directory / "replies.jsonl").open("w") as replies:
        try:
            process = subprocess.Popen(command, cwd=cwd, stdin=subprocess.PIPE,
                                       stdout=subprocess.PIPE, stderr=stderr, text=True, bufsize=1)
            for record in records:
                key = frame_key(record)
                capture = dict(record["input_capture"], directory=str(mapping[record["input_capture"]["directory"]]))
                expected = expanded_reads(capture)
                path = directory / "events.jsonl"
                if path.exists():
                    path.unlink()
                feeder = deliver_reads(path, expected, timeout, delivery)
                delivery_kind = getattr(feeder, "mode", "fifo")
                process.stdin.write(f"{key[0]}\n")
                process.stdin.flush()
                reply = request_reply(process, timeout)
                replies.write(json.dumps(reply, sort_keys=True) + "\n")
                replies.flush()
                feeder.finish()
                feeder = None
                actual = expanded_reads(reply["input_capture"])
                result = {"request": key, "input_delivery": delivery_kind, "identity_errors": request_identity_errors(reply, *key),
                          "native_payload_matches": exact_fact(control_payload(record), control_payload(reply)),
                          "read_sequence_matches": expected == actual, "recorded_reads": len(expected),
                          "replayed_reads": len(actual), "expected_read_sha256": read_sha256(expected),
                          "actual_read_sha256": read_sha256(actual)}
                results.append(result)
                if (result["identity_errors"] or not result["read_sequence_matches"]
                        or (require_native_payload and not result["native_payload_matches"])):
                    role = "original-binary control" if require_native_payload else "paired input proof"
                    raise ValueError(f"{role} differs at {key}")
            process.stdin.close()
            if process.wait(timeout=5) != 0:
                raise RuntimeError("original decider exited unsuccessfully")
            shared = share_verified_capture_extents(directory, mapping.values())
            return {"passed": True, "command": command, "cwd": cwd, "requests": results,
                    "shared_archive_bytes": shared}
        except Exception as error:
            return {"passed": False, "command": command, "cwd": cwd, "requests": results,
                    "failed_request": key,
                    "input_delivery": ({"mode": getattr(feeder, "mode", "fifo"), "served": feeder.served, "expected": len(feeder.reads),
                                        "prefix_served": getattr(feeder, "prefix_served", None),
                                        "done": feeder.done.is_set(), "error": feeder.error,
                                        "phase": feeder.phase, "read_number": feeder.read_number,
                                        "bytes_sent": feeder.bytes_sent}
                                       if feeder is not None else None),
                    "error": f"{type(error).__name__}: {error}"}
        finally:
            if feeder is not None:
                feeder.close()
            if process is not None and process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=3)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
            if process is not None:
                for stream in (process.stdin, process.stdout):
                    if stream is not None and not stream.closed:
                        try:
                            stream.close()
                        except OSError:
                            pass


def comparison_contexts(observed, pins, relative_to):
    """Keep the observed invocation except for pinned executable and common flag."""
    if not isinstance(pins, dict) or not {"baseline", "candidate"} <= pins.keys() or (
            pins.keys() - {"baseline", "candidate", "force_on"}):
        raise ValueError("comparison pins need baseline and candidate, and optionally force_on")
    proc, = observed["processes"]
    argv = proc["argv"]
    force = pins.get("force_on")
    if "force_on" in pins:
        if not isinstance(force, str) or not re.fullmatch(r"[a-z][a-z0-9-]*", force):
            raise ValueError("force_on must name one treatment")
        if any(token in ("--with", "--without") and arg == force
               for token, arg in zip(argv, argv[1:])):
            raise ValueError("force_on is already explicit in the observed invocation")
    configurations = {"as_recorded": []}
    if force:
        configurations["same_force_on"] = ["--with", force]
    for role in ("baseline", "candidate"):
        spec = pins[role]
        if (not isinstance(spec, dict) or spec.keys() != {"binary", "sha256"}
                or not isinstance(spec["binary"], str) or not spec["binary"]
                or not isinstance(spec["sha256"], str)
                or not re.fullmatch(r"[0-9a-f]{64}", spec["sha256"])):
            raise ValueError(f"{role} needs a binary path and a lowercase SHA-256 digest")
    groups = {}
    for label, flags in configurations.items():
        arms = {}
        for role in ("baseline", "candidate"):
            binary = (relative_to / pins[role]["binary"]).resolve()
            digest = pins[role]["sha256"]
            arms[role] = {"binary_sha256": digest, "provenance": {"sha256": digest},
                          "processes": [{**proc, "argv": [str(binary), *argv[1:], *flags]}]}
        groups[label] = arms
    return groups


def paired_differences(records, replies):
    expected = [frame_key(row) for row in records]
    for role, outputs in replies.items():
        if len(outputs) != len(expected) or any(
                request_identity_errors(row, *key) for row, key in zip(outputs, expected)):
            raise ValueError(f"{role} replies do not cover the exact paired requests")
    changes = []
    for key, old, new in zip(expected, replies["baseline"], replies["candidate"]):
        old_orders, new_orders = actionable_orders(old), actionable_orders(new)
        payload_changed = not exact_fact(control_payload(old), control_payload(new))
        orders_changed = not exact_fact(old_orders, new_orders)
        if payload_changed or orders_changed:
            change = {"request": key, "native_payload_changed": payload_changed,
                      "actionable_orders_changed": orders_changed}
            if orders_changed:
                change.update(baseline_actions=old_orders, candidate_actions=new_orders)
            changes.append(change)
    return {"requests": len(expected), "changed_native_payloads": sum(
                row["native_payload_changed"] for row in changes),
            "changed_actionable_orders": sum(row["actionable_orders_changed"] for row in changes),
            "changes": changes}


def compare_pins(groups, records, mapping, out, timeout, delivery):
    report = {"scope": "paired decisions on unchanged ordered native reads; no live rollout",
              "qualified": False, "groups": {}}
    for label, contexts in groups.items():
        group = report["groups"][label] = {"arms": {}}
        replies = {}
        for role, context in contexts.items():
            path = out / f"comparison-{label}-{role}"
            proof = run_control(context, records, mapping, path, timeout, delivery,
                                require_native_payload=False)
            group["arms"][role] = proof
            if not proof["passed"]:
                return report
            with (path / "replies.jsonl").open() as stream:
                replies[role] = [json.loads(line) for line in stream]
        group["decision_differences"] = paired_differences(records, replies)
    report["qualified"] = True
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--context", type=Path, required=True)
    parser.add_argument("--decisions", type=Path, required=True)
    parser.add_argument("--through-turn", type=int, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--request-timeout", type=float, default=30)
    parser.add_argument("--delivery", choices=("fifo", "hybrid", "hybrid-tail"), default="fifo",
                        help="hybrid uses regular files for identical reads; hybrid-tail also leaves a regular final snapshot; actual captured reads still gate qualification")
    parser.add_argument("--compare-pins", type=Path,
                        help="JSON baseline and candidate objects (binary path and sha256); optional force_on also compares both with that same treatment")
    args = parser.parse_args()
    if args.through_turn < 1 or args.request_timeout <= 0:
        parser.error("turn and timeout must be positive")
    args.out = args.out.resolve()
    args.out.mkdir(parents=True, exist_ok=False)
    report = {"scope": "original-binary ordered-input reproduction only; no treatment or native strength estimate",
              "passed": False, "through_turn": args.through_turn, "delivery": args.delivery, "controls": []}
    try:
        context = json.loads(args.context.read_text())
        replay_command(context, args.out / "preflight")
        groups = None
        if args.compare_pins:
            pins = json.loads(args.compare_pins.read_text())
            groups = comparison_contexts(context, pins, args.compare_pins.resolve().parent)
            report["scope"] = "exact original controls and pinned paired decision replays on ordered inputs"
            for arms in groups.values():
                for paired in arms.values():
                    replay_command(paired, args.out / "preflight")
        records = select_records(args.decisions, args.through_turn, context)
        (args.out / "observed-context.json").write_text(json.dumps(context, indent=2) + "\n")
        native = "".join(json.dumps(r, sort_keys=True) + "\n" for r in records)
        (args.out / "native-decisions.jsonl").write_text(native)
        report["native_decisions_sha256"] = sha(native.encode())
        mapping, report["sealed_captures"] = seal_captures(records, args.out)
        for number in range(2):
            result = run_control(context, records, mapping, args.out / f"control-{number}", args.request_timeout, args.delivery)
            report["controls"].append(result)
            if not result["passed"]:
                break
        report["passed"] = len(report["controls"]) == 2 and all(r["passed"] for r in report["controls"])
        if groups is not None:
            report["native_controls_passed"] = report["passed"]
            if report["passed"]:
                report["comparison"] = compare_pins(
                    groups, records, mapping, args.out, args.request_timeout, args.delivery)
                report["passed"] = report["comparison"]["qualified"]
    except Exception as error:
        report["passed"] = False
        report["error"] = f"{type(error).__name__}: {error}"
    (args.out / "qualification.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({"passed": report["passed"], "controls": len(report["controls"]),
                      "requests": [len(r["requests"]) for r in report["controls"]],
                      "error": report.get("error"), "out": str(args.out)}))
    return 0 if report["passed"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
