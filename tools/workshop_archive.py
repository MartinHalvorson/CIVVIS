"""Bind each downloadable companion to the same decisions as the certified worker.

The platform job runs its own unpacked executable. The read-only comparison
job checks the executable, controller and deployment files in each ZIP. The
publisher receives a digest of the archives that matched the release replay.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import tempfile
import zipfile

from _common import sha256_file
import civ6_brain
from civ6_control import install, solo, workshop
import civ6_embedded_orders as worker
import civ6_hotseat as hotseat
from civ6_solo import told
import civvis_hotseat_app as app
import hotseat_release_gate as gate
import package_hotseat as pack
import workshop_planner as planner


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def read(path: Path) -> dict:
    return json.loads(path.read_bytes())


def replay(binary: Path, events: Path, name: str, victory: str,
           live: list[str] | None = None, table: str | None = None) -> tuple[dict, dict, str]:
    """Ask the app's persistent decider, exposing each frame only when it arrives."""
    with tempfile.TemporaryDirectory() as tmp:
        run = Path(tmp)
        plan = "workshop:" + name if live is None else victory
        # Quiet mode retains the startup genome only for named plans.
        # Keep stderr for experimental plans too, in this private replay.
        decider = civ6_brain.Decider(binary, run, plan, with_=live or [], explain=live is not None,
                                     table=table or worker.replay_table(events, plan))
        replies = []
        decider.start()
        server = decider.proc
        try:
            with (run / "events.jsonl").open("wb") as log:
                for stamp, prefix in worker.frames(events, 0):
                    log.write(prefix)
                    log.flush()
                    orders, note = decider.ask(stamp["turn"], frame=stamp["frame"])
                    if decider.proc is not server or server.poll() is not None:
                        raise ValueError(f"{name} failed on {events.name} {stamp}: {note}")
                    replies.append((stamp, orders))
        finally:
            decider.stop()
            server.stdout.close()
        if server.returncode != 0 or not any(rows for _, rows in replies):
            raise ValueError(f"{name} did not finish {events.name}")
        # Reuse the frozen app's exact receipt format, including the settings and
        # SQLite order hashes. Also compare the rest of the native genome.
        line = app._check_planner(run, name, victory, replies[-1][1]) if live is None else ""
        receipt = run / ("planner.log" if live is None else "why.log")
        with receipt.open("rb") as log:
            genome = json.loads(log.readline())
        genome.pop("revision", None)
        stats = dict(frames=len(replies), replans=sum(s["frame"] > 0 for s, _ in replies),
                     orders=sum(len(rows) for _, rows in replies),
                     by_kind=dict(Counter(row[0] for _, rows in replies for row in rows)),
                     sha256=digest(b"".join(worker.reply_line(s, rows) for s, rows in replies)))
        return stats, genome, line


def recorded_profile(binary: Path, name: str, victory: str, genome: dict | None = None,
                     live: list[str] | None = None) -> dict:
    rows = {}
    for event in planner.EVENTS:
        stats, observed, _ = replay(binary, event, name, victory, live)
        if genome is None:
            genome = observed
        if observed != genome or not stats["replans"] or not planner.has_actions(stats):
            raise ValueError(f"{name} changed settings or omitted actions or replans on {event.name}")
        rows[event.name] = stats
    return dict(genome=digest(json.dumps(genome, sort_keys=True).encode()), replay=rows)


def capture(binary: Path, selfcheck: Path | None = None) -> dict:
    """Include the app's SQLite smoke board and every certified replan."""
    targets = app._workshop_targets()
    lanes = solo.planner_lanes()
    if not targets or set(targets) != set(lanes):
        raise ValueError("app and Workshop controller rosters differ")
    binary = binary.resolve(strict=True)
    agents = {}
    lines = []
    # The app's self-check deals all of them into one game (`app._load_workshop`).
    deal = dict(zip(solo.SEATS, targets))
    seats = {name: seat for seat, name in deal.items()}
    for name, victory in sorted(targets.items()):
        _, genome, line = replay(binary, app.FIXTURE, name, victory, table=told(deal, seats[name]))
        lines.append(line)
        tags = sorted(genome["production_on"] + genome["treatments"])
        agents[name] = dict(settings=len(tags), sha256=digest(("\n".join(tags) + "\n").encode()),
                            selfcheck=line, **recorded_profile(binary, name, victory, genome))
    if selfcheck is not None:
        frozen = selfcheck.read_bytes().decode("utf-8", errors="replace").splitlines()
        if sorted(line for line in frozen if line.startswith("Workshop ")) != sorted(lines):
            raise ValueError("frozen app's settings or ordered SQLite decisions differ from its worker")
    # The published SQLite smoke check is for the ranked menu. Exercise
    # each experimental configuration on the actual packaged worker too.
    with tempfile.TemporaryDirectory() as tmp:
        run = Path(tmp) / "probe"
        run.mkdir()
        profiles = worker.live_profiles(binary, run, list(lanes.values()))
    if set(profiles) != set(lanes.values()):
        raise ValueError("missing experimental companion profiles")
    experimental = {lane: recorded_profile(binary, lane, lane, live=tags) for lane, tags in profiles.items()}
    return dict(revision=os.environ["GITHUB_SHA"], worker=sha256_file(binary), agents=agents,
                experimental=experimental)


def check_source(revision: str, parity: dict) -> None:
    """CI must run and pass the source comparison on the browser from this checkout."""
    if (not isinstance(revision, str) or not re.fullmatch(r"[0-9a-f]{40}", revision)
            or parity.get("site_commit") != revision or parity.get("shared_source_match") is not True):
        raise ValueError(f"unverified browser source for {revision}")


def certify(reference: dict, parity: dict, certificate: dict) -> None:
    """Tie the reference to both reports from workshop-worker-ci.sh."""
    check_source(reference["revision"], parity)
    agents = reference["agents"]
    if (reference["worker"] != parity["orders_sha256"]
            or certificate["shared_sha256"] != parity["shared_sha256"]
            or set(agents) != set(certificate["roster"])):
        raise ValueError("wrong reference worker, shared sources or roster")
    expected = [dict(name=name, settings=row["settings"], sha256=row["sha256"])
                for name, row in sorted(agents.items())]
    if sorted(parity["agents"], key=lambda row: row["name"]) != expected:
        raise ValueError("reference settings differ from browser parity report")
    planner.validate_replay(certificate, ["workshop:" + name for name in agents])
    experimental = reference.get("experimental", {})
    if set(experimental) != set(solo.planner_lanes().values()):
        raise ValueError("missing experimental companion profiles")
    for section, roster, prefix in (("replay", agents, "workshop:"), ("live_replay", experimental, "")):
        for name, row in roster.items():
            for event in planner.EVENTS:
                planned = certificate[section][event.name][prefix + name]
                observed = row["replay"][event.name]
                if (observed["sha256"] != planned["orders_sha256"] or row["genome"] != planned["genome_sha256"]
                        or any(observed[key] != planned[key] for key in ("frames", "replans", "orders", "by_kind"))):
                    raise ValueError(f"reference settings or decisions differ for {prefix}{name} on {event.name}")


def members(asset: str) -> tuple[str, str]:
    if asset == gate.MACOS_ASSET:
        return ("CIVVIS.app/Contents/Frameworks/civvis_orders", "CIVVIS.app/Contents/Resources/bundle.json")
    return ("civvis-hotseat/_internal/civvis_orders.exe", "civvis-hotseat/_internal/bundle.json")


def deployment_inputs() -> dict[str, bytes]:
    """Read the replay controller's inputs independently of the packager's file list."""
    lanes = hotseat.lane_force.lane_files(hotseat.LANE_FORCE_DIR)
    if not lanes:
        raise ValueError("missing checkout deployment lanes")
    files = [hotseat.LIVE_FORCE_FILE, hotseat.HOTSEAT_FORCE_FILE, hotseat.LARGE_TABLE_OFF_FILE,
             hotseat.LARGE_TABLE_FORCE_FILE, hotseat.MOD_ARMS_FILE, *lanes.values()]
    return {p.relative_to(hotseat.DEPLOY_DIR).as_posix(): p.read_bytes().replace(b"\r\n", b"\n") for p in files}


def controller_inputs() -> dict[str, bytes]:
    """The app installs these scripts from its own copy, including the seat adapter and settings loader."""
    root = install.MOD_SOURCE.parent
    files = [p for p in install.MOD_SOURCE.iterdir() if p.is_file() and not p.name.endswith("_test.lua")]
    if not files:
        raise ValueError("missing checkout control mod")
    files.extend([workshop.LOADER, pack.RIVALS_WORKSHOP])
    files.extend(pack.RIVALS_WORKSHOP.with_name(name) for name in pack.RIVALS_BONUSES)
    return {p.relative_to(root).as_posix(): p.read_bytes().replace(b"\r\n", b"\n") for p in files}


def checked_hashes(archive: zipfile.ZipFile, asset: str, folder: str, expected: dict[str, bytes]) -> dict[str, str]:
    """Check a complete data directory as read through _MEIPASS, a link into Resources on macOS."""
    worker_path, manifest_path = members(asset)
    root = manifest_path.removesuffix("bundle.json") + folder + "/"
    names = archive.namelist()
    if asset == gate.MACOS_ASSET:
        link = worker_path.removesuffix("civvis_orders") + folder
        paths = [n for n in names if n.casefold() == link.casefold() or n.casefold().startswith(link.casefold() + "/")]
        if (paths != [link] or not stat.S_ISLNK(archive.getinfo(link).external_attr >> 16)
                or archive.read(link) != f"../Resources/{folder}".encode()):
            raise ValueError(f"{asset} has missing or redirected {folder} link")
    actual = [n for n in names if not n.endswith("/")
              and n.replace("\\", "/").casefold().startswith(root.casefold())]
    if sorted(actual) != sorted(root + name for name in expected):
        raise ValueError(f"{asset} has missing, extra or duplicate {folder} inputs")
    hashes = {}
    for name, source in expected.items():
        member = archive.getinfo(root + name)
        # Git checks out CRLF on the Windows builders. The manifest records
        # the raw bytes on that platform, not the normalized checkout text.
        checkout = source if asset == gate.MACOS_ASSET else source.replace(b"\n", b"\r\n")
        if stat.S_ISLNK(member.external_attr >> 16) or member.file_size not in (len(source), len(checkout)):
            raise ValueError(f"{asset} has invalid {folder} input {name}")
        body = archive.read(member)
        if body not in (source, checkout):
            raise ValueError(f"{asset} has stale {folder} input {name}")
        hashes[name] = digest(body)
    return hashes


def check_deployment(archive: zipfile.ZipFile, asset: str, manifest: dict, expected: dict[str, bytes],
                     scripts: dict[str, bytes]) -> None:
    deploy = checked_hashes(archive, asset, "deploy", expected)
    controller = checked_hashes(archive, asset, "civ6_control", scripts)
    hashes = {
        "deploy": {k: v for k, v in deploy.items() if "/" not in k},
        "lanes": {Path(k).name: v for k, v in deploy.items() if k.startswith("lane-force-on/")},
        "mod": {Path(k).name: v for k, v in controller.items() if k.startswith("mod/")},
    }
    for group, values in hashes.items():
        if manifest.get(group) != values:
            raise ValueError(f"{asset} {group} manifest differs from archived inputs")


def check_worker(path: Path, receipt: dict, revision: str, *, deployment: dict[str, bytes] | None = None,
                 scripts: dict[str, bytes] | None = None) -> None:
    """Standalone worker identity checks can also inspect downloads from older revisions."""
    worker_path, manifest_path = members(path.name)
    platform = path.stem.removeprefix("civvis-hotseat-")
    with zipfile.ZipFile(path) as archive:
        for member in (worker_path, manifest_path):
            if archive.namelist().count(member) != 1:
                raise ValueError(f"{path.name} needs one {member}")
        manifest = json.loads(archive.read(manifest_path))
        if (manifest["platform"] != platform or manifest["revision"] != revision
                or receipt["revision"] != revision):
            raise ValueError(f"{path.name} has wrong platform or revision")
        with archive.open(worker_path) as binary:
            actual = hashlib.file_digest(binary, "sha256").hexdigest()
        if actual != receipt["worker"] or actual != manifest["civvis_orders"]["packaged_sha256"]:
            raise ValueError(f"{path.name} does not contain the replayed worker")
        if deployment is not None:
            check_deployment(archive, path.name, manifest, deployment,
                             controller_inputs() if scripts is None else scripts)


def compare(folder: Path, revision: str, reference: dict | None) -> str:
    """Cross-check app builds on PRs. Only a certified comparison can authorize release."""
    assets = {p.name for p in folder.glob("*.zip")}
    if not set(gate.REQUIRED_ARCHIVE_ASSETS) <= assets <= set(gate.KNOWN_ARCHIVE_ASSETS):
        raise ValueError(f"missing or unexpected companion archive: {sorted(assets)}")
    if reference is not None and (reference["revision"] != revision or not reference["agents"]):
        raise ValueError("stale reference revision or missing roster")
    expected = None if reference is None else reference["agents"]
    live = None if reference is None else reference.get("experimental", {})
    # Compare every platform with one checkout. A new comparison reads it again.
    deployment = deployment_inputs()
    scripts = controller_inputs()
    checksums = []
    for asset in sorted(assets):
        path = folder / asset
        receipt = read(path.with_suffix(".json"))
        check_worker(path, receipt, revision, deployment=deployment, scripts=scripts)
        checksum = sha256_file(path)
        if checksum != receipt["archive"]:
            raise ValueError(f"{asset} changed after its selfcheck")
        checksums.append(f"{checksum}  {asset}\n")
        agents = receipt["agents"]
        if expected is None:
            expected = agents
        if not agents or agents != expected:
            different = sorted(k for k in agents.keys() | expected.keys() if agents.get(k) != expected.get(k))
            raise ValueError(f"{asset} differs in roster, settings or decisions: {different}")
        observed = receipt.get("experimental", {})
        if live is None:
            live = observed
        if not observed or observed != live:
            raise ValueError(f"{asset} differs in experimental settings or decisions")
        print(f"{asset}: {len(agents)} ranked and {len(live)} experimental planners matched")
    return digest("".join(checksums).encode()) if reference is not None else ""


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(required=True, dest="mode")
    bundle = modes.add_parser("capture")
    bundle.add_argument("platform")
    bundle.add_argument("player", type=Path)
    bundle.add_argument("selfcheck", type=Path)
    source = modes.add_parser("check-source")
    source.add_argument("revision")
    source.add_argument("parity", type=Path)
    modes.add_parser("reference")
    check = modes.add_parser("compare")
    check.add_argument("release", choices=("draft", "publish", "none"))
    args = parser.parse_args()
    if args.mode == "check-source":
        check_source(args.revision, read(args.parity))
        return
    reports = Path("workshop-reports")
    if args.mode == "capture":
        archive = pack.DEFAULT_WORK / f"civvis-hotseat-{args.platform}.zip"
        output = archive.with_suffix(".json")
        data = capture(args.player / members(archive.name)[0], args.selfcheck)
        data["archive"] = sha256_file(archive)
    elif args.mode == "reference":
        output = reports / "reference.json"
        data = capture(worker.NATIVE)
        certify(data, read(reports / "parity.json"), read(reports / "planner.json"))
    else:
        reference = None
        if args.release != "none":
            reference = read(reports / "reference.json")
            certify(reference, read(reports / "parity.json"), read(reports / "planner.json"))
        checksum = compare(Path("archives"), os.environ["GITHUB_SHA"], reference)
        if checksum:
            with Path(os.environ["GITHUB_OUTPUT"]).open("a") as out:
                print("verified=" + checksum, file=out)
        return
    output.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
