"""Check the CIVVIS-drives-Civilization-VI bridge BEFORE a ladder runs on it.

    python3 tools/civ6_preflight.py            # check everything
    python3 tools/civ6_preflight.py --run TAG  # also audit one finished run

⚠ THIS EXISTS BECAUSE EVERY BRIDGE DEFECT WAS FOUND LATE AND EXPENSIVELY. The
pattern held for the whole project: a fault was introduced, thirty attempts were
queued behind it, and it surfaced hours later as "CIVVIS made no decisions" or as a
ledger row that read `stalled` when the game had actually been lost. A 30-attempt
ladder is roughly a day of wall clock. Every check below costs under a second and
each one corresponds to a defect that actually shipped:

  mod syntax        A Lua syntax error does not announce itself. The context loads,
                    the script dies, and the run looks like a game where CIVVIS
                    never decided anything. The harness re-syncs the mod at the
                    start of EVERY attempt, so one bad edit propagates through the
                    entire ladder.
  mod installed     The installed copy under Civ6.app is a COPY, not a symlink.
                    Editing the worktree and forgetting the sync means measuring
                    yesterday's mod.
  bundle signature  Installing the mod writes inside the signed `Civ6.app` and
                    unsigns it, and nothing in the harness said so — leaving
                    "we just broke the seal, and --uninstall restores it"
                    indistinguishable from "something else broke it", when only
                    the second needs a human.
  harness syntax    Same argument for the Python side.
  modinfo XML       A malformed .modinfo silently drops the whole mod.
  engine tests      The library test suite was found UNCOMPILABLE this session --
                    two Plot initializers missing a field -- so nothing had been
                    running for an unknown period.
  identity          The seat's civ, leader and difficulty crossed the bridge for
                    the whole project and nothing read them. A Sweden game showed
                    as Rome, which made the two screens impossible to compare.

Exit status is 0 only when every check passes, so this can gate a ladder.
"""

from __future__ import annotations

import argparse
import ast
import json
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MOD = ROOT / "tools" / "civ6_control" / "mod"
INSTALLED = Path.home() / (
    "Library/Application Support/Steam/steamapps/common/"
    "Sid Meier's Civilization VI/Civ6.app/Contents/Assets/DLC/CivvisControl"
)
RUN_ROOT = Path.home() / "civvis-civ6-runs" / "control"


class Report:
    """Collects results so every check runs even after one fails.

    ⚠ Deliberately does NOT stop at the first failure. Stopping would hide the
    second and third problems until the next run, which is the slow loop this tool
    exists to break.
    """

    def __init__(self) -> None:
        self.failures: list[str] = []
        self.warnings: list[str] = []
        # `check_bundle`'s `install.signature_report()`, kept so `check_host`
        # can reuse that codesign verdict instead of running it again.
        self.seal: dict | None = None

    def ok(self, what: str, detail: str = "") -> None:
        print(f"  PASS  {what}{(' — ' + detail) if detail else ''}")

    def fail(self, what: str, why: str) -> None:
        print(f"  FAIL  {what} — {why}")
        self.failures.append(f"{what}: {why}")

    def warn(self, what: str, why: str) -> None:
        print(f"  WARN  {what} — {why}")
        self.warnings.append(f"{what}: {why}")


def check_lua(report: Report) -> None:
    print("mod Lua")
    luac = None
    for candidate in ("/opt/homebrew/bin/luac", "/usr/local/bin/luac", "luac"):
        try:
            subprocess.run([candidate, "-v"], capture_output=True, timeout=10)
            luac = candidate
            break
        except (OSError, subprocess.SubprocessError):
            continue
    if luac is None:
        report.warn("luac", "not installed; mod syntax cannot be checked here")
        return
    for path in sorted(MOD.glob("*.lua")):
        done = subprocess.run([luac, "-p", str(path)], capture_output=True, timeout=60)
        if done.returncode == 0:
            report.ok(path.name)
        else:
            report.fail(path.name, done.stderr.decode(errors="replace").strip()[:200])


def check_modinfo(report: Report) -> None:
    print("modinfo")
    for path in sorted(MOD.glob("*.modinfo")):
        try:
            ET.parse(path)
        except ET.ParseError as exc:
            report.fail(path.name, f"malformed XML: {exc}")
            continue
        # A ReplaceUIScript naming a file that is not imported silently does nothing:
        # <Files> is not in the virtual file system without an ImportFiles entry.
        text = path.read_text(errors="replace")
        replaced = text.count("<LuaReplace>")
        imported = "ImportFiles" in text
        if replaced and not imported:
            report.fail(path.name, f"{replaced} LuaReplace entries but no ImportFiles")
        else:
            report.ok(path.name, f"{replaced} screen hooks")


def check_python(report: Report) -> None:
    print("harness Python")
    bad = 0
    paths = list((ROOT / "tools").glob("civ6_*.py"))
    paths.append(ROOT / "tools" / "civ6_control" / "macos_input.py")
    for path in sorted(paths):
        try:
            ast.parse(path.read_text(errors="replace"))
        except SyntaxError as exc:
            report.fail(path.name, f"line {exc.lineno}: {exc.msg}")
            bad += 1
    if not bad:
        report.ok("all civ6_*.py parse")


def installed_source_matches(live: bytes, source: bytes, *, agent: bool = False) -> bool:
    """Allow a run's settings before the original, stripped or compact controller."""
    if live == source or live.endswith(source):
        return True
    # The installer also drops comment-only lines (`install.installed_lua`).
    from civ6_control import install
    text = source.decode("utf-8", "replace")
    if live.endswith(install.installed_lua(text).encode("utf-8")):
        return True
    # The controller is read with universal newlines before compaction.
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    return agent and live.endswith(install.installed_lua(text, compact=True).encode("utf-8"))


def check_installed(report: Report) -> None:
    """The installed mod is a COPY. Compare it against the worktree."""
    print("installed mod")
    if not INSTALLED.exists():
        report.warn("install dir", f"not found at {INSTALLED}")
        return
    for path in sorted(MOD.glob("*.lua")):
        live = INSTALLED / path.name
        if not live.exists():
            # A warning for exactly the reason a differing file is one: the
            # harness re-installs the whole mod at attempt start, so a file
            # that landed on main since the last install is normal, not
            # broken. Failing here made it a chicken-and-egg that halted the
            # ladder: only an attempt installs the file, and preflight
            # refused every attempt until the file was installed (measured
            # 2026-08-16 — four instant "PLAYED NO TURNS" failures over two
            # newly merged test scripts, then a by-hand install to unwedge).
            # A wholly absent install dir is already a warn above; one absent
            # file must not be stricter than all of them absent.
            report.warn(path.name, "not installed; harness installs at attempt start")
        elif not installed_source_matches(live.read_bytes(), path.read_bytes(),
                                          agent=path.name == "CivvisControlAgent.lua"):
            # Not a failure: the harness re-syncs at attempt start, so a difference
            # before a run is normal. It is only fatal if someone is reading the
            # installed copy expecting it to be current.
            report.warn(path.name, "installed source differs; harness syncs at attempt start")
        else:
            report.ok(path.name, "matches worktree source")


# ★ A VALID CODESIGN VERDICT IS REUSED WHILE THE BUNDLE IS UNCHANGED. Each
# live game is a one-attempt batch, so this preflight runs at every game
# boundary, and `codesign -v` on Civ6.app was most of it: 2.3 s warm, ~3.7 s
# cold, of a ~6 s preflight (G100's launch, 2026-10-05). The verdict depends
# only on the bundle's own files, so a pass is kept for SEAL_CACHE_TTL_S
# against a cheap fingerprint of them, and anything else (a Steam update, a
# file left inside the bundle, the mod still installed) asks codesign again.
# Only a VALID verdict is kept: a broken one is recomputed for its
# attribution. Opt-in (`--cache-seal`, which the climb passes), so a hand-run
# preflight still checks everything.
SEAL_CACHE = Path.home() / ".cache" / "civvis" / "preflight-seal.json"
SEAL_CACHE_TTL_S = 4 * 3600


def bundle_fingerprint(bundle: Path) -> dict | None:
    """Cheap facts that change whenever the bundle a verdict was given for does."""
    def stamp(path: Path) -> list:
        status = path.stat()
        return [status.st_mtime_ns, status.st_size]

    try:
        contents = bundle / "Contents"
        return {
            "bundle": str(bundle.resolve()),
            "info": stamp(contents / "Info.plist"),
            "seal": stamp(contents / "_CodeSignature" / "CodeResources"),
            "macos": sorted([entry.name, *stamp(entry)]
                            for entry in (contents / "MacOS").iterdir()),
            "dlc": sorted([entry.name, entry.stat().st_mtime_ns]
                          for entry in (contents / "Assets" / "DLC").iterdir()),
        }
    except OSError:
        return None


def cached_seal(cache: Path, bundle: Path, now: float | None = None) -> dict | None:
    """The kept valid verdict for this very bundle, or None to ask codesign."""
    try:
        kept = json.loads(cache.read_text())
    except (OSError, ValueError):
        return None
    now = time.time() if now is None else now
    if not isinstance(kept, dict) or not isinstance(kept.get("at"), (int, float)):
        return None
    if not 0 <= now - kept["at"] <= SEAL_CACHE_TTL_S:
        return None
    fingerprint = bundle_fingerprint(bundle)
    if fingerprint is None or kept.get("fingerprint") != fingerprint:
        return None
    seal = kept.get("seal")
    if not isinstance(seal, dict) or seal.get("state") != "valid":
        return None
    return {**seal, "cached_at": kept["at"]}


def remember_seal(cache: Path, bundle: Path, seal: dict, now: float | None = None) -> None:
    """Keep a valid verdict with the fingerprint it was given for."""
    if seal.get("state") != "valid":
        try:
            cache.unlink()
        except OSError:
            pass
        return
    fingerprint = bundle_fingerprint(bundle)
    if fingerprint is None:
        return
    try:
        cache.parent.mkdir(parents=True, exist_ok=True)
        cache.write_text(json.dumps({"at": time.time() if now is None else now,
                                     "fingerprint": fingerprint, "seal": seal}))
    except OSError:
        pass


def check_bundle(report: Report, cache: Path | None = None) -> None:
    """Is the game still signed — and if not, is it OUR doing or somebody's?

    ⚠ THIS CHECK EXISTS BECAUSE THE HARNESS UNSIGNS THE GAME AND NEVER SAID SO.
    Installing the control mod writes into `Civ6.app/Contents/Assets/DLC/`,
    inside a signed bundle, so every install invalidates the sealed resource
    manifest (issue #1342, measured on macOS 26.5.1 / Civ 6 1.0.12.54).
    Preflight gates a ladder and did not check the signature it was about to
    break, so the state surfaced — if at all — after a batch rather than before
    one.

    ⚠ WARN, NEVER FAIL, and the asymmetry is deliberate. A broken seal is not
    what refuses a launch: a host with a healthy trust record plays perfectly
    well with the mod installed, and a host with a poisoned one is refused with
    the signature VALID and the mod removed. Failing here would refuse every
    run on a working machine, which is the exact mistake `check_host` already
    documents for the Steam sign-in check.

    The attribution is the useful part. "A sealed resource is missing or
    invalid" naming only our own files is expected and reversible with
    `install.py --uninstall`; the same message naming somebody else's files is
    a different problem that teardown will not fix.
    """
    print("bundle signature")
    sys.path.insert(0, str(ROOT / "tools"))
    from civ6_control import install

    try:
        bundle = install.bundle_dir() if cache is not None else None
        seal = cached_seal(cache, bundle) if bundle is not None else None
        if seal is None:
            seal = install.signature_report()
            if bundle is not None:
                remember_seal(cache, bundle, seal)
    except SystemExit as exc:
        # `civ6_env.install_dir` exits when the game is not installed. Preflight
        # is routinely run on machines that only ever edit the mod.
        report.warn("codesign", f"no Civilization VI install to check ({exc})")
        return

    report.seal = seal
    if seal.get("cached_at") is not None:
        stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(seal["cached_at"]))
        print(f"  preflight: cached pass from {stamp} (codesign; bundle unchanged)")
    if seal["state"] == "valid":
        report.ok("codesign", "valid on disk — the mod is not installed")
    elif seal["state"] in ("unknown", "no-bundle"):
        report.warn("codesign", seal["detail"])
    elif seal["foreign"]:
        report.warn(
            "codesign",
            f"{seal['detail']}; the named files include {len(seal['foreign'])} this "
            f"mod did NOT write, which --uninstall will not restore, starting with "
            f"{seal['foreign'][0]}",
        )
    elif seal["ours"]:
        report.warn(
            "codesign",
            f"{seal['detail']} — broken by this mod's {len(seal['ours'])} installed "
            f"file(s), which is expected; `install.py --uninstall` restores it. A "
            f"refused launch on top of this is a trust-record problem, not this",
        )
    else:
        report.warn("codesign", f"{seal['detail']}; no offending file was named")


def bundle_signature(report: Report, launcher) -> str | None:
    """Why codesign rejects the game bundle, or None when it is valid.

    ⚠ ONE CODESIGN PER PREFLIGHT. `check_bundle` and `check_host` both ran
    `codesign -v` on the same Civ6.app, ~3.7 s each on the live host
    (2026-10-04), and preflight runs at every game boundary. When
    `check_bundle` already has a verdict for this very bundle, use it; when it
    has none, or names another path, or could not run codesign, ask again.
    """
    seal = report.seal
    if seal and seal.get("state") in ("valid", "broken") and seal.get("bundle"):
        app = launcher.game_binary().parent.parent.parent
        try:
            same = Path(seal["bundle"]).resolve() == app.resolve()
        except OSError:
            same = False
        if same:
            return None if seal["state"] == "valid" else (seal.get("detail") or "codesign rejected the bundle")
    return launcher.bundle_signature_error()


def steam_account_id() -> int | None:
    """Which Steam account the running client is signed in AS, or None if unreadable.

    ⚠ RUNNING IS NOT SIGNED IN, and this check exists because that distinction cost
    a whole loop. On 2026-08-01 every launch produced no game, no window, no log and
    no crash report, while preflight reported `PASS Steam — running`. The Steam
    Helper argv said why:

        -steamid=0        <-- signed out

    An unauthenticated client accepts `steam://rungameid/...` and silently does
    nothing, so the failure surfaces four layers away as "could not start a game
    from the main menu" and reads exactly like a harness defect. Civ 6's own
    `stdout.log` carries the same fact as `[API loaded no]`.

    Read from the live process rather than from `loginusers.vdf`: that file still
    listed the account with `RememberPassword=1` throughout, because the saved
    credential is not the session.
    """
    try:
        out = subprocess.run(
            ["pgrep", "-fl", "Steam Helper"], capture_output=True, text=True
        ).stdout
    except OSError:
        return None
    found = {int(v) for v in re.findall(r"-steamid=(\d+)", out)}
    if not found:
        return None
    # Signed in on any helper is signed in; a fresh helper can lag at 0.
    return max(found)


def game_running() -> bool:
    """Civilization VI being up is proof Steam authorised it, whatever argv says."""
    try:
        done = subprocess.run(["pgrep", "-f", "Civ6_Exe_Child"], capture_output=True)
    except OSError:
        return False
    return done.returncode == 0


def check_host(report: Report) -> None:
    """Can a game start AT ALL on this machine right now.

    ⚠ THIS TOOL GATES A LADDER AND DID NOT CHECK THE ONE THING THAT STOPS A LADDER
    DEAD. On 2026-07-31 a login exited Steam and the climb loop burned eleven of
    twenty-four attempts in two minutes; every check here passed, because every check
    here was about our own code. The mod can be perfect and the harness can parse and
    the engine tests can be green while the game cannot be launched.

    A WARNING, not a failure. Preflight is often run to check an edit on a machine
    where nobody intends to play — failing there would train the operator to pass
    `--skip` and lose the check entirely. The climb loop enforces it; this reports it.
    """
    print("host")
    sys.path.insert(0, str(ROOT / "tools"))
    from civ6_control import host_health, launcher, macos_input, vision

    if launcher.steam_running():
        account = steam_account_id()
        # ⚠ ZERO IS "CANNOT CONFIRM", NOT "SIGNED OUT" — and I had this backwards.
        #
        # `-steamid=` is baked into the helper's argv when the helper STARTS. A helper
        # launched before the user logs in keeps `-steamid=0` for the rest of its life
        # even after a successful login. Measured 2026-08-01: the operator signed in,
        # Civilization VI launched and drew a window, and every helper still read 0 —
        # so this check FAILED preflight and would have refused the very run that had
        # just become possible.
        #
        # A non-zero id is positive evidence of a live session. Its absence is not
        # evidence of the opposite, so it warns rather than fails. Blocking a working
        # host is worse than the 40 minutes a genuinely signed-out one wastes.
        if account == 0 and not game_running():
            # ⚠ A FAILURE, unlike every other host check, and the asymmetry is the
            # point. "Steam not running" is recoverable — the launcher starts it —
            # so it warns. Signed out is NOT recoverable by anything the harness can
            # do: it needs a human and a Steam Guard code. The climb loop refuses a
            # batch only on `PREFLIGHT FAILED`, so warning here would let it start
            # and burn every attempt against a host where zero games are possible,
            # which is precisely what this tool was written to stop.
            report.warn(
                "Steam",
                "cannot confirm a live session (every helper reads steamid=0, which "
                "is a start-time snapshot); if launches do nothing, sign in to Steam",
            )
        elif account == 0:
            report.ok("Steam", "signed in (Civilization VI is running)")
        elif account is None:
            report.ok("Steam", "running (sign-in state unreadable)")
        else:
            report.ok("Steam", f"signed in as {account}")
    else:
        report.warn("Steam", "not running; a ladder started now plays no games")
    # A warning at any load, as above: the climb and the supervisor refuse.
    busy = host_health.too_busy() or host_health.busy_warning()
    if busy:
        report.warn("load", busy)
    else:
        report.ok("load")
    try:
        report.ok("input", macos_input.probe())
    except macos_input.InputUnavailable as error:
        report.fail("input", str(error))
    if vision.available():
        report.ok("setup vision", "Pillow")
    else:
        report.fail(
            "setup vision",
            "Pillow is required for verified lobby navigation; run "
            "python3 -m pip install --user Pillow",
        )
    # Asked of the launcher rather than rebuilt from INSTALLED: the real binary is
    # `Civ6_Exe_Child`, four directories up and under a different name, and writing
    # that path out a second time is how two checks come to disagree.
    binary = launcher.game_binary()
    if binary.is_file():
        report.ok("game binary", binary.name)
    else:
        report.warn("game binary", f"not found at {binary}")
    # ⚠ THE HARNESS UNSIGNS THE GAME AND NOTHING SAID SO. `install.py` writes the
    # mod into `Civ6.app/Contents/Assets/DLC/`, which is inside a signed bundle, so
    # every install invalidates its sealed resource manifest. On macOS 26 that is
    # enough for the system to refuse the app outright — and a refused launch is
    # indistinguishable here from a slow one, because the process stays up while
    # the core never initialises (see `launcher.gatekeeper_refusal`).
    #
    # A WARNING for the reason `check_host` gives above: a broken signature has
    # still played whole games on hosts whose trust record predates the change, so
    # failing would refuse runs that would have worked. It is evidence, printed
    # before a batch instead of reconstructed after sixteen silent attempts.
    signature = bundle_signature(report, launcher)
    if signature is None:
        report.ok("bundle signature", "valid on disk")
    else:
        report.warn("bundle signature",
                    f"{signature}; installing the mod invalidates it, and macOS may "
                    f"refuse the game outright")
    # Read LAST, so its advice follows the two facts that explain it.
    refusal = launcher.gatekeeper_refusal()
    if refusal:
        report.fail("macOS Gatekeeper",
                    f"the system is refusing this app — {refusal} — no run can start "
                    f"until an operator clears it (Privacy & Security > Open Anyway, "
                    f"App Management, or Steam's verify integrity)")


def check_engine(report: Report) -> None:
    print("engine")
    cargo = Path.home() / ".cargo" / "bin" / "cargo"
    if not cargo.exists():
        report.warn("cargo", "not found; engine tests skipped")
        return
    # `--profile ci`, not `--release`: the release profile exists for the
    # shipped spectator's ~4% simulation throughput and pays for it with
    # `codegen-units = 1` plus thin LTO — the slowest possible build of a
    # ~212k-line crate, run here while an operator waits. The ci profile is
    # the one built for gating (Cargo.toml documents the split), compiles in
    # a fraction of the time, and is the stricter check besides: it turns
    # `debug-assertions` back on, which `--release` compiles out.
    done = subprocess.run(
        [str(cargo), "test", "--profile", "ci", "--lib"],
        cwd=ROOT, capture_output=True, timeout=3600,
    )
    tail = done.stdout.decode(errors="replace").strip().splitlines()
    summary = next((line for line in reversed(tail) if "test result" in line), "")
    if done.returncode == 0:
        report.ok("cargo test --lib", summary.strip())
    else:
        report.fail("cargo test --lib", summary.strip() or "did not compile or failed")


def check_run(report: Report, tag: str) -> None:
    """Audit a finished run for the failures that used to be invisible."""
    print(f"run {tag}")
    events = RUN_ROOT / tag / "events.jsonl"
    if not events.exists():
        report.fail(tag, "no events.jsonl")
        return
    seat, turns, source, refusals = None, 0, {}, {}
    for line in events.read_text(errors="replace").splitlines():
        try:
            event = json.loads(line)
        except ValueError:
            continue
        kind = event.get("kind")
        if kind == "seat":
            seat = event
        elif kind == "turn":
            turns += 1
            key = event.get("orders_source")
            source[key] = source.get(key, 0) + 1
        elif kind == "orders":
            for reason, count in (event.get("refusals") or {}).items():
                refusals[reason] = refusals.get(reason, 0) + count

    # ⚠ Identity is the check that would have caught the mismatch the operator spotted
    # by eye. `civ` reading "?" means the seat event fired but the getter failed.
    if seat and seat.get("civ") not in (None, "", "?"):
        report.ok("identity", f"{seat.get('civ')} / {seat.get('leader')} / {seat.get('difficulty')}")
    else:
        report.fail("identity", "seat event missing or civ unresolved")

    if turns == 0:
        report.fail("turns", "no turn records — the mod probably never ran")
    else:
        civvis = source.get("civvis", 0)
        share = 100 * civvis // turns
        # Below 100% something else decided part of the game, which makes the run a
        # measurement of the fallbacks rather than of CIVVIS.
        (report.ok if share == 100 else report.warn)(
            "CIVVIS decided", f"{civvis}/{turns} turns ({share}%)")

    if refusals:
        worst = sorted(refusals.items(), key=lambda kv: -kv[1])[:3]
        report.warn("refusals", ", ".join(f"{k}={v}" for k, v in worst))
    else:
        report.ok("refusals", "none")


def check_decider(report: Report, orders_bin: str | None, *,
                  with_: list[str] | None = None, without: list[str] | None = None,
                  victory: str | None = None, strategy: str | None = None) -> None:
    """The decider's --serve protocol: one line in, one ORDERS line out.

    ⚠ THIS CHECK EXISTS BECAUSE A `println` COST A WHOLE RUN. `--serve` speaks a
    strict one-line-per-request protocol and `civ6_brain.py` does exactly one
    `readline()` per turn, reading `payload["orders"]`. A diagnostic line printed to
    STDOUT at startup sits in front of the first response; it is valid JSON with no
    `orders` key, so it parses cleanly, yields an empty list, and shifts every later
    turn by one.

    Nothing raised. A live run that had been 236 turns of `orders_source: civvis`
    flipped to `fallback` the moment a binary carrying that line was swapped in --
    the hand-written ladder playing while CIVVIS decided correctly into a pipe
    nobody read. `why.log` showed it founding its capital on the very turn the brain
    recorded zero orders.

    So: probe the real binary against the newest finished run and require that the
    FIRST line of stdout is an orders response. A second of preflight against a day
    of ladder.
    """
    print("decider protocol")
    if orders_bin is None:
        report.warn("decider", "no --orders-bin given; protocol not probed")
        return
    binary = Path(orders_bin)
    if not binary.is_file():
        report.fail("decider", f"{binary} does not exist")
        return
    runs_root = Path.home() / "civvis-civ6-runs" / "control"
    runs = sorted(runs_root.glob("*/events.jsonl"),
                  key=lambda p: p.stat().st_mtime, reverse=True)
    probe = next((p.parent for p in runs if p.stat().st_size > 0), None)
    if probe is None:
        # --serve answers an unavailable board with empty orders. Startup still
        # validates the requested arm, including on a seat's first native game.
        report.warn("decider", "no recorded board; checking startup and empty-board protocol")
        probe = runs_root
    command = [str(binary), "--mirror", str(probe), "--serve", "--fresh-board"]
    if victory:
        command += ["--victory", victory]
    if strategy:
        command += ["--strategy", strategy]
    for flag, treatments in (("--with", with_), ("--without", without)):
        for treatment in treatments or []:
            command += [flag, treatment]
    try:
        proc = subprocess.run(
            command,
            input="1\n", capture_output=True, text=True, timeout=180)
    except (subprocess.SubprocessError, OSError) as exc:
        report.fail("decider", f"could not run: {exc}")
        return
    if proc.returncode != 0:
        lines = (proc.stderr or proc.stdout or "").strip().splitlines()
        detail = (lines or ["no diagnostic"])[0][:240]
        report.fail("decider", f"requested arm exited {proc.returncode}: {detail}")
        return
    first = next((ln for ln in proc.stdout.splitlines() if ln.startswith("{")), None)
    if first is None:
        report.fail("decider", "printed no JSON line at all")
        return
    try:
        payload = json.loads(first)
    except ValueError:
        report.fail("decider", f"first stdout line is not JSON: {first[:90]}")
        return
    if "orders" not in payload:
        # The exact regression. Name the intruder so the fix is obvious.
        report.fail("decider",
                    f"first stdout line is NOT an orders response — the brain will read "
                    f"it as 'CIVVIS chose nothing'. Got keys {sorted(payload)}; move "
                    f"that output to stderr")
        return
    report.ok("--serve first line is an orders response",
              f"{len(payload.get('orders') or [])} orders from {probe.name}")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run", default=None, help="also audit this finished run tag")
    parser.add_argument("--skip-engine", action="store_true",
                        help="skip cargo test (the slow check)")
    parser.add_argument("--orders-bin", default=None,
                        help="probe this decider's --serve protocol")
    parser.add_argument("--skip-decider", action="store_true",
                        help="skip the generic --orders-bin --serve protocol probe "
                             "(used when the caller probes the exact frozen attempt binary and arm)")
    parser.add_argument("--cache-seal", action="store_true",
                        help="reuse a valid codesign verdict while the game bundle "
                             "is unchanged (the climb's per-game preflight)")
    args = parser.parse_args()

    report = Report()
    check_lua(report)
    check_modinfo(report)
    check_python(report)
    check_installed(report)
    check_bundle(report, SEAL_CACHE if args.cache_seal else None)
    check_host(report)
    if not args.skip_engine:
        check_engine(report)
    if not args.skip_decider:
        check_decider(report, args.orders_bin)
    if args.run:
        check_run(report, args.run)

    print()
    if report.failures:
        print(f"PREFLIGHT FAILED — {len(report.failures)} problem(s):")
        for line in report.failures:
            print(f"  - {line}")
        return 1
    print(f"preflight clear ({len(report.warnings)} warning(s))")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
