#!/usr/bin/env python3
"""Build the hotseat companion: what a player downloads and double-clicks.

    python3 tools/package_hotseat.py --orders-bin target/release/civvis_orders
    python3 tools/package_hotseat.py --build-orders              # cargo build it first
    python3 tools/package_hotseat.py --orders-bin PATH --archive  # and zip it

What comes out, under target/hotseat-bundle/dist/ (`player_path` and
`program_path` say where, for the workflow and the tests):

* macOS: `CIVVIS.app`. Double-clicked it is the window with one Play button
  (`tools/civvis_play_app.py`); the same program takes every command from a
  terminal, `CIVVIS.app/Contents/MacOS/civvis-hotseat doctor`. An application
  bundle rather than a folder because Gatekeeper judges a downloaded bundle
  once, as a whole, where a bare folder's every library is quarantined
  separately, and because macOS's App Management permission (the mod goes
  inside Civ6.app) is then asked for CIVVIS by name, not for a terminal.
* Windows: the folder `civvis-hotseat/` with two programs over one runtime
  (`_internal/`): `CIVVIS.exe`, windowed, which is the window, and
  `civvis-hotseat.exe`, a console program, which is every command and is what
  the window starts the harness with (a windowed program has no standard
  output for the harness and its decision workers).
* Elsewhere (a Linux build is not a download): the folder with one program.

`--archive` also writes target/hotseat-bundle/civvis-hotseat-<os>-<arch>.zip.
The workflow `.github/workflows/hotseat-bundle.yml` builds it on macOS and
Windows and runs it.

What goes in, each found rather than listed:

* The Python: `tools/civvis_hotseat_app.py` and everything it imports, found by
  PyInstaller's analysis over `tools/` and `tools/civ6_control/` (the harness,
  `civ6_brain.py`, the window and their whole closure). Nothing outside the
  standard library, whose Tk the window uses: Pillow, which only the
  screen-reading setup uses, is not installed in the build environment and so
  is not collected.
* The control mod: every file in `tools/civ6_control/mod/` except `*_test.lua`
  (those run under lua5.1 in the test workflow, never in the game). The build
  stops if the scripts `install.py` writes are not among them.
* `civvis_orders`: the binary given. It reads nothing at run time but the seat's
  run directory: the rules, the leader roster and the champion genome are
  compiled in (`include_str!`), and its one working-directory read (`evolved/`,
  then `data/evolved/`) falls back to the compiled-in champion. Measured
  2026-11-27 on the recorded board: byte-identical orders from an empty working
  directory and from a checkout. The harness starts workers with
  `--github-refresh-seconds 0`, so `civ6_brain.py`'s GitHub refresh never runs
  and the bundle needs no network.
* The live ladder's two lists, `deploy/live-force-on.txt` (the genes every seat's
  decider is armed with, `--genome live`) and `deploy/live-mod-arms.txt` (the mod's
  arms), and the hotseat-only genes on top, `deploy/hotseat-force-on.txt`, under
  `deploy/`, from this checkout: the revision the decider is built from with
  `--build-orders`. Without them a bundle played the bare genome with no mod arms.
  Every lane list (`deploy/lane-force-on/*.txt`, a seat of that lane plays it on
  top) under `deploy/lane-force-on/`. `selfcheck` proves the bundled decider takes
  every tag listed.
* The self-check's recorded board, `tools/fixtures/hotseat_selfcheck_events.jsonl`.
* `bundle.json`: revision, platform, tool versions and every input's sha256.

* The published Elo of the roster's agents, `data/strategy_elo.json` and the
  named setup fits beside it. `--agents strongest` reads the matching setup
  fit when it can, and the general fit otherwise.
* The leader picker's roster, `data/civ6_leader_picker_labels.json`, shipped as
  `data/civ6_leader_picker_labels.json` so the window's leader picker lists
  every Gathering Storm leader.
* `civ6_control/workshop_loader.lua`, beside where the frozen
  `civ6_control/workshop.py` looks for it: the head of every script of a Steam
  Workshop copy of the mod.

Signing (operator, 2026-12-01, on seeing macOS's "Apple could not verify CIVVIS
is free of malware": "we should make sure civvis clears the 'free of malware'
check on macs and windows too"). Neither system's check is passed by anything
this repository can make by itself: each wants the publisher's own
certificate. So the build signs when it is given one and is ad hoc when not.

* macOS, `--sign-identity "Developer ID Application: NAME (TEAM)"` (or
  `CIVVIS_SIGN_IDENTITY`): every Mach-O file in the bundle is signed with that
  identity, the hardened runtime and a secure timestamp, then the bundle over
  them, as Apple's notary service requires. With notary credentials in the
  environment (`CIVVIS_NOTARY_KEY`, `CIVVIS_NOTARY_KEY_ID`,
  `CIVVIS_NOTARY_ISSUER`: an App Store Connect API key; or
  `CIVVIS_NOTARY_PROFILE`, a `notarytool store-credentials` profile) and
  `--archive`, the archive is sent to the notary service, the ticket is stapled
  to the application and the archive is made again. Gatekeeper then opens a
  browser download with its ordinary "downloaded from the internet" question.
  `--sign-identity -` signs ad hoc with the hardened runtime, which is how the
  signing is tried on a computer with no certificate.
* Windows, `--sign-command 'signtool sign ... {file}'` (or
  `CIVVIS_SIGN_COMMAND`): run once for each of the three programs before the
  archive is made. The command is the publisher's: it names their certificate
  or their signing service.

PyInstaller is pinned below and installed into a private virtual environment
under the work directory, so it never becomes a requirement of the repository.
The program runs in Python's UTF-8 mode (`X utf8`): the mod's sources are UTF-8,
and under the Windows code page (cp1252) CivvisControlAgent.lua does not even
decode (byte 0x90), so `install.py` would fail on its first read.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import shlex
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

from hotseat_rating_profiles import named_profiles  # noqa: E402

PYINSTALLER = "6.22.3"  # 2026-09-12
REPO = TOOLS.parent
MOD = TOOLS / "civ6_control" / "mod"
APP = TOOLS / "civvis_hotseat_app.py"
FIXTURE = TOOLS / "fixtures" / "hotseat_selfcheck_events.jsonl"
GUIDE = REPO / "docs" / "CIV6_HOTSEAT_RELEASE.md"
#: The live lists the harness reads (`civ6_hotseat.DEPLOY_DIR`), shipped as `deploy/<name>`.
DEPLOY = (REPO / "deploy" / "live-force-on.txt", REPO / "deploy" / "live-mod-arms.txt",
          REPO / "deploy" / "hotseat-force-on.txt")
#: The lane gene lists (`civ6_hotseat.LANE_FORCE_DIR`), every one, shipped as
#: `deploy/lane-force-on/<name>`.
LANES = REPO / "deploy" / "lane-force-on"
NAME = "civvis-hotseat"
#: The window's name: the macOS application bundle and the Windows windowed program.
WINDOW_NAME = "CIVVIS"
BUNDLE_ID = "ai.civvis.hotseat"
#: The window's icon (tools/hotseat_app/civvis.svg, rendered once): .icns for
#: the macOS bundle, .ico for the Windows programs.
ICONS = TOOLS / "hotseat_app"
DEFAULT_WORK = REPO / "target" / "hotseat-bundle"
#: The roster's published Elo (`civ6_hotseat.PUBLISHED_ELO`), shipped as
#: `data/strategy_elo.json`.
ELO = REPO / "data" / "strategy_elo.json"
#: The Gathering Storm leader roster (`civvis_play_app.LEADERS_DATA`), shipped
#: as `data/civ6_leader_picker_labels.json`.
LEADERS = REPO / "data" / "civ6_leader_picker_labels.json"
#: What every script of a Workshop copy of the mod starts with
#: (`civ6_control/workshop.py` `LOADER`, read beside that module), shipped as
#: `civ6_control/workshop_loader.lua`. Only building or side-loading such a
#: copy reads it; a bundle without it played, and could do neither.
WORKSHOP_LOADER = TOOLS / "civ6_control" / "workshop_loader.lua"
#: What the hardened runtime is asked to allow, beyond its defaults: nothing.
#: The program is CPython, its extension modules, Tk and one Rust binary, all
#: signed by the one identity, so library validation passes, and none of them
#: writes code into memory. Measured 2026-12-03 with `--sign-identity -`: the
#: frozen program passed its whole self-check under the hardened runtime with
#: only the allowance an ad hoc signature needs (`--entitlement`, below).
ENTITLEMENTS: tuple[str, ...] = ()
#: The first four bytes of a Mach-O file, thin or universal, either byte order.
MACHO_MAGIC = frozenset(bytes.fromhex(magic) for magic in (
    "feedface", "feedfacf", "cefaedfe", "cffaedfe", "cafebabe", "bebafeca", "cafebabf",
    "bfbafeca"))
ORDERS_NAME = "civvis_orders.exe" if os.name == "nt" else "civvis_orders"


def mod_files() -> list[Path]:
    """The mod as the game sees it: everything but the Lua test files."""
    sys.path.insert(0, str(TOOLS))
    from civ6_control import install  # noqa: PLC0415

    files = sorted(path for path in MOD.iterdir()
                   if path.is_file() and not path.name.endswith("_test.lua"))
    names = {path.name for path in files}
    missing = [name for name in (*install.SCRIPTS, "CivvisControl.modinfo") if name not in names]
    if missing:
        raise SystemExit(f"{MOD} lacks {missing}; the bundle would install a broken mod")
    return files


def deploy_files() -> list[Path]:
    """Every live list, or the build stops: a bundle without them plays the bare
    genome while its log says it plays the ladder's."""
    missing = [str(path.relative_to(REPO)) for path in DEPLOY if not path.is_file()]
    if missing:
        raise SystemExit(f"{', '.join(missing)} missing; the bundle would arm nothing")
    return list(DEPLOY)


def lane_files() -> list[Path]:
    """Every lane list (`tools/lane_force.py`): a seat of that lane plays its
    genes on top of the live lists. Globbed, so a new lane ships unlisted."""
    return sorted(LANES.glob("*.txt"))


def platform_tag() -> str:
    system = {"darwin": "macos", "win32": "windows"}.get(sys.platform, sys.platform)
    machine = platform.machine().lower()
    machine = {"amd64": "x86_64", "aarch64": "arm64"}.get(machine, machine)
    return f"{system}-{machine}"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def git_revision() -> str:
    try:
        head = subprocess.run(["git", "-C", str(REPO), "rev-parse", "HEAD"], capture_output=True,
                              text=True, timeout=30).stdout.strip()
        dirty = subprocess.run(["git", "-C", str(REPO), "status", "--porcelain", "--",
                                "tools", "src", "deploy", "data", "docs/CIV6_HOTSEAT_RELEASE.md"],
                               capture_output=True, text=True, timeout=30).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return "unknown"
    return (head or "unknown") + ("-dirty" if dirty else "")


def build_orders() -> Path:
    """`cargo build --release --locked --bin civvis_orders` in this checkout."""
    subprocess.run(["cargo", "build", "--release", "--locked", "--bin", "civvis_orders"],
                   cwd=REPO, check=True)
    return REPO / "target" / "release" / ORDERS_NAME


def pyinstaller_python(work: Path) -> Path:
    """A private virtual environment holding exactly the pinned PyInstaller."""
    venv = work / "venv"
    python = venv / ("Scripts/python.exe" if os.name == "nt" else "bin/python")
    if not python.is_file():
        subprocess.run([sys.executable, "-m", "venv", str(venv)], check=True)
    shown = subprocess.run([str(python), "-m", "pip", "show", "pyinstaller"],
                           capture_output=True, text=True).stdout
    if f"Version: {PYINSTALLER}" not in shown:
        subprocess.run([str(python), "-m", "pip", "install", "--disable-pip-version-check",
                        "--quiet", f"pyinstaller=={PYINSTALLER}"], check=True)
    return python


def folder_bytes(folder: Path) -> int:
    return sum(path.stat().st_size for path in folder.rglob("*")
               if path.is_file() and not path.is_symlink())


def player_path(dist: Path, system: str = sys.platform) -> Path:
    """What the player gets, under `dist`: the macOS application bundle, or the
    folder."""
    return dist / (f"{WINDOW_NAME}.app" if system == "darwin" else NAME)


def program_path(dist: Path, system: str = sys.platform) -> Path:
    """The program that takes every command (`doctor`, `selfcheck`,
    `--manual-lobby`, the decision workers), under `dist`."""
    if system == "darwin":
        return player_path(dist, system) / "Contents" / "MacOS" / NAME
    return player_path(dist, system) / (NAME + (".exe" if system == "win32" else ""))


def window_path(dist: Path, system: str = sys.platform) -> Path:
    """What a player double-clicks, under `dist`."""
    if system == "win32":
        return player_path(dist, system) / f"{WINDOW_NAME}.exe"
    return player_path(dist, system) if system == "darwin" else program_path(dist, system)


def spec_text(*, pinned: Path, manifest_file: Path, mod: list[Path], deploy: list[Path],
              lanes: list[Path], version: str, system: str = sys.platform) -> str:
    """The PyInstaller spec: one analysis, and per system the programs over it."""
    datas = [(str(manifest_file), "."), (str(FIXTURE), "fixtures"), (str(ELO), "data"),
             (str(LEADERS), "data"), (str(WORKSHOP_LOADER), "civ6_control")]
    datas += [(str(path), "data") for path, _ in named_profiles(ELO.parent)]
    datas += [(str(path), "civ6_control/mod") for path in mod]
    datas += [(str(path), "deploy") for path in deploy]
    datas += [(str(path), "deploy/lane-force-on") for path in lanes]
    lines = [
        "# Written by tools/package_hotseat.py; not kept.",
        f"a = Analysis([{str(APP)!r}],",
        f"             pathex=[{str(TOOLS)!r}, {str(TOOLS / 'civ6_control')!r}],",
        f"             binaries=[({str(pinned)!r}, '.')],",
        f"             datas={datas!r},",
        "             hiddenimports=['civ6_brain', 'civvis_play_app', 'civ6_control.player_mods', "
        "'civ6_control.steam_workshop', 'tkinter'])",
        "pyz = PYZ(a.pure)",
        # Python's UTF-8 mode, as `--python-option 'X utf8'` writes it.
        "options = [('X utf8', None, 'OPTION')]",
    ]

    def program(variable: str, name: str, console: bool, icon: Path | None) -> None:
        lines.append(f"{variable} = EXE(pyz, a.scripts, options, exclude_binaries=True, "
                     f"name={name!r}, console={console!r}, "
                     f"icon={str(icon) if icon else None!r})")

    if system == "darwin":
        # Windowed only so that BUNDLE makes a foreground application (a console
        # program in a bundle is marked background-only); from a terminal the
        # same program prints as any other.
        program("exe", NAME, False, None)
        lines.append(f"coll = COLLECT(exe, a.binaries, a.datas, name={NAME!r})")
        plist = {"CFBundleDisplayName": WINDOW_NAME, "CFBundleName": WINDOW_NAME,
                 "CFBundleShortVersionString": version, "CFBundleVersion": version,
                 "LSMinimumSystemVersion": "12.0", "NSHighResolutionCapable": True,
                 "LSApplicationCategoryType": "public.app-category.strategy-games"}
        lines.append(f"app = BUNDLE(coll, name={WINDOW_NAME + '.app'!r}, "
                     f"icon={str(ICONS / 'civvis.icns')!r}, bundle_identifier={BUNDLE_ID!r}, "
                     f"info_plist={plist!r})")
    elif system == "win32":
        icon = ICONS / "civvis.ico"
        program("exe", NAME, True, icon)
        program("window", WINDOW_NAME, False, icon)
        lines.append(f"coll = COLLECT(exe, window, a.binaries, a.datas, name={NAME!r})")
    else:
        program("exe", NAME, True, None)
        lines.append(f"coll = COLLECT(exe, a.binaries, a.datas, name={NAME!r})")
    return "\n".join(lines) + "\n"


def is_macho(path: Path) -> bool:
    """A file the system loads as code: an executable, a library, an extension."""
    try:
        with path.open("rb") as handle:
            return handle.read(4) in MACHO_MAGIC
    except OSError:
        return False


def macho_files(player: Path) -> list[Path]:
    """Every Mach-O file in the bundle, deepest first, links not followed: the
    order they are signed in, each before whatever holds it."""
    found = [path for path in player.rglob("*")
             if path.is_file() and not path.is_symlink() and is_macho(path)]
    return sorted(found, key=lambda path: (-len(path.parts), str(path)))


def entitlements_plist(keys: tuple[str, ...] | list[str]) -> str:
    rows = "".join(f"    <key>{key}</key><true/>\n" for key in keys)
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'
            '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" '
            '"http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n'
            f'<plist version="1.0">\n<dict>\n{rows}</dict>\n</plist>\n')


def codesign_command(identity: str, target: Path, entitlements: Path | None = None,
                     deep: bool = False) -> list[str]:
    """One `codesign` call. A real identity gets Apple's secure timestamp, which
    the notary service requires; ad hoc ("-") has no certificate to stamp."""
    command = ["codesign", "--force", "--options", "runtime",
               "--timestamp=none" if identity == "-" else "--timestamp"]
    if deep:
        command.append("--deep")
    if entitlements is not None:
        command += ["--entitlements", str(entitlements)]
    return command + ["--sign", identity, str(target)]


def nested_bundles(player: Path) -> list[Path]:
    """Nested `.framework`, `.app`, `.xpc`, or `.plugin` bundles inside `player`,
    deepest first, to be signed after their Mach-O files and before `player`."""
    suffixes = {".framework", ".app", ".xpc", ".plugin"}
    found = [path for path in player.rglob("*")
             if path.is_dir() and not path.is_symlink() and path.suffix in suffixes]
    return sorted(found, key=lambda path: (-len(path.parts), str(path)))


def sign_macos(player: Path, identity: str, entitlements: Path, run=subprocess.run) -> int:
    """Sign the application inside-out (Apple TN3127, no deprecated `--deep` signing):
    every Mach-O file deepest-first, then any nested bundles, then the outer `.app`
    with its entitlements, then verify the whole with `codesign --verify --deep --strict`.
    Returns how many Mach-O files were signed."""
    files = macho_files(player)
    for path in files:
        run(codesign_command(identity, path), check=True)
    for bundle in nested_bundles(player):
        run(codesign_command(identity, bundle), check=True)
    run(codesign_command(identity, player, entitlements, deep=False), check=True)
    run(["codesign", "--verify", "--deep", "--strict", str(player)], check=True)
    return len(files)


def sign_macos_adhoc(player: Path, run=subprocess.run) -> int:
    """Re-seal an unsigned macOS `.app` inside-out after adding resources (e.g. README.md),
    avoiding deprecated `codesign --deep` signing."""
    files = macho_files(player)
    for path in files:
        run(["codesign", "--force", "--sign", "-", str(path)], check=True)
    for bundle in nested_bundles(player):
        run(["codesign", "--force", "--sign", "-", str(bundle)], check=True)
    run(["codesign", "--force", "--sign", "-", str(player)], check=True)
    run(["codesign", "--verify", "--deep", "--strict", str(player)], check=True)
    return len(files)


def notary_credentials(environ=None) -> list[str] | None:
    """`notarytool`'s credential arguments from the environment, or None when
    there are none. Half a key is a mistake, not an absence."""
    environ = os.environ if environ is None else environ
    profile = environ.get("CIVVIS_NOTARY_PROFILE", "").strip()
    if profile:
        return ["--keychain-profile", profile]
    names = ("CIVVIS_NOTARY_KEY", "CIVVIS_NOTARY_KEY_ID", "CIVVIS_NOTARY_ISSUER")
    values = [environ.get(name, "").strip() for name in names]
    if not any(values):
        return None
    if not all(values):
        missing = ", ".join(name for name, value in zip(names, values) if not value)
        raise SystemExit(f"notary credentials are incomplete: {missing} is not set")
    return ["--key", values[0], "--key-id", values[1], "--issuer", values[2]]


def notary_verdict(output: str) -> tuple[str, str]:
    """(status, submission id) from `notarytool submit --output-format json`.
    The tool exits 0 for a submission the service refused, so the status is
    read, not the exit code."""
    try:
        said = json.loads(output)
    except ValueError:
        return "unreadable", ""
    if not isinstance(said, dict):
        return "unreadable", ""
    return str(said.get("status", "unreadable")), str(said.get("id", ""))


def notarize(archive: Path, player: Path, credentials: list[str], run=subprocess.run) -> str:
    """Send the archive to Apple's notary service and staple the ticket to the
    application, so Gatekeeper passes it with no network. Returns the id."""
    sent = run(["xcrun", "notarytool", "submit", str(archive), *credentials, "--wait",
                "--output-format", "json"], capture_output=True, text=True)
    status, submission = notary_verdict(sent.stdout)
    if sent.returncode or status != "Accepted":
        raise SystemExit(f"the notary service did not accept {archive.name}: {status}"
                         f" (xcrun notarytool log {submission or '<id>'} ... says why)\n"
                         f"{sent.stdout}{sent.stderr}")
    run(["xcrun", "stapler", "staple", str(player)], check=True)
    return submission


def sign_command_for(template: str, target: Path, *, windows: bool | None = None) -> str:
    """The publisher's signing command for one file: `{file}` is the path,
    quoted for the shell the command runs in."""
    if "{file}" not in template:
        raise SystemExit("--sign-command must name the file to sign as {file}")
    on_win = (os.name == "nt") if windows is None else windows
    raw = str(target)
    if on_win:
        if '"' in raw:
            raise SystemExit(f"Windows signing path must not contain quotes: {raw!r}")
        quoted = f'"{raw}"'
    else:
        quoted = shlex.quote(raw)
    return template.replace("{file}", quoted)


def windows_programs(player: Path) -> list[Path]:
    """The three programs of the Windows folder: what SmartScreen and an
    antivirus look at."""
    return [player / f"{WINDOW_NAME}.exe", player / f"{NAME}.exe",
            player / "_internal" / "civvis_orders.exe"]


def build(orders: Path, work: Path, archive: bool, *, identity: str | None = None,
          entitlements: tuple[str, ...] | list[str] = ENTITLEMENTS,
          sign_command: str | None = None) -> Path:
    if not orders.is_file():
        raise SystemExit(f"no civvis_orders at {orders}")
    mod = mod_files()
    deploy = deploy_files()
    lanes = lane_files()
    if not LEADERS.is_file():
        raise SystemExit(f"{LEADERS.relative_to(REPO)} missing; the leader picker would be empty")
    icons = [ICONS / "civvis.icns", ICONS / "civvis.ico"]
    missing = [str(path.relative_to(REPO)) for path in icons if not path.is_file()]
    if missing:
        raise SystemExit(f"{', '.join(missing)} missing; the window would have no icon")
    work.mkdir(parents=True, exist_ok=True)
    stage, dist, scratch = work / "stage", work / "dist", work / "pyinstaller"
    shutil.rmtree(stage, ignore_errors=True)
    for stale in (dist / NAME, dist / f"{WINDOW_NAME}.app"):
        shutil.rmtree(stale, ignore_errors=True)
    stage.mkdir()
    pinned = stage / ORDERS_NAME
    shutil.copy2(orders, pinned)
    python = pyinstaller_python(work)
    built = datetime.now(timezone.utc)
    manifest = {
        "name": NAME,
        "revision": git_revision(),
        "built_utc": built.strftime("%Y-%m-%dT%H:%M:%SZ"),
        "platform": platform_tag(),
        "python": platform.python_version(),
        "pyinstaller": PYINSTALLER,
        "civvis_orders": {"name": ORDERS_NAME, "bytes": pinned.stat().st_size,
                          "sha256": sha256(pinned), "built_from": str(orders)},
        "mod": {path.name: sha256(path) for path in mod},
        "deploy": {path.name: sha256(path) for path in deploy},
        "lanes": {path.name: sha256(path) for path in lanes},
        "fixture": sha256(FIXTURE),
        "elo": sha256(ELO),
        "elo_profiles": {path.name: sha256(path) for path, _ in named_profiles(ELO.parent)},
        "leaders": sha256(LEADERS),
    }
    (stage / "bundle.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n",
                                       encoding="utf-8")
    spec = stage / f"{NAME}.spec"
    spec.write_text(spec_text(pinned=pinned, manifest_file=stage / "bundle.json", mod=mod,
                              deploy=deploy, lanes=lanes, version=built.strftime("%Y.%m.%d")),
                    encoding="utf-8")
    subprocess.run([str(python), "-m", "PyInstaller", "--noconfirm", "--clean",
                    "--distpath", str(dist), "--workpath", str(scratch), str(spec)],
                   check=True, cwd=work)
    player, program = player_path(dist), program_path(dist)
    if not program.is_file():
        raise SystemExit(f"PyInstaller finished without {program}")
    if sys.platform == "darwin":
        # The bundle is the download; the folder PyInstaller collects beside it
        # holds the same files again.
        shutil.rmtree(dist / NAME, ignore_errors=True)
        shutil.copy2(GUIDE, player / "Contents" / "Resources" / "README.md")
        if identity:
            plist = stage / "entitlements.plist"
            plist.write_text(entitlements_plist(entitlements), encoding="utf-8")
            signed = sign_macos(player, identity, plist)
            print(f"signed: {signed} Mach-O files and the bundle as {identity!r}, hardened "
                  f"runtime, entitlements {list(entitlements) or 'none'}", flush=True)
        else:
            # The guide was added after PyInstaller sealed the bundle: seal it
            # again inside-out (ad hoc, no deprecated --deep signing).
            sign_macos_adhoc(player)
    else:
        shutil.copy2(GUIDE, player / "README.md")
        if sign_command and sys.platform == "win32":
            for target in windows_programs(player):
                subprocess.run(sign_command_for(sign_command, target), shell=True, check=True)
            print(f"signed: {', '.join(path.name for path in windows_programs(player))} "
                  "with the publisher's command", flush=True)
    print(f"bundle: {player} ({folder_bytes(player) / 1e6:.1f} MB; program {program.name}, "
          f"civvis_orders {manifest['civvis_orders']['bytes'] / 1e6:.1f} MB, "
          f"{len(mod)} mod files, {len(deploy)} live lists)", flush=True)
    if archive:
        made = make_archive(player, work / f"{NAME}-{platform_tag()}.zip")
        credentials = notary_credentials() if sys.platform == "darwin" else None
        if credentials and identity and identity != "-":
            submission = notarize(made, player, credentials)
            # The ticket is stapled into the application: the archive that was
            # sent does not hold it, so it is made again.
            made = make_archive(player, made)
            subprocess.run(["spctl", "--assess", "--type", "execute", "-vv", str(player)],
                           check=True)
            print(f"notarized: submission {submission}, ticket stapled", flush=True)
        elif credentials:
            raise SystemExit("notary credentials are set but the application is not signed "
                             "with a Developer ID (--sign-identity): the service would refuse it")
        print(f"archive: {made} ({made.stat().st_size / 1e6:.1f} MB)", flush=True)
    return player


def make_archive(folder: Path, target: Path) -> Path:
    """Zip what the player gets. On macOS with `ditto`, as Finder would: the
    application bundle is held together by symlinks, which `shutil`'s zip turns
    into empty directories and duplicated files."""
    target.unlink(missing_ok=True)
    if sys.platform == "darwin":
        subprocess.run(["ditto", "-c", "-k", "--keepParent", str(folder), str(target)],
                       check=True)
        return target
    return Path(shutil.make_archive(str(target.with_suffix("")), "zip",
                                    root_dir=folder.parent, base_dir=folder.name))


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    source = ap.add_mutually_exclusive_group(required=True)
    source.add_argument("--orders-bin", type=Path, help="the civvis_orders binary to ship")
    source.add_argument("--build-orders", action="store_true",
                        help="cargo build --release --locked --bin civvis_orders first")
    ap.add_argument("--work", type=Path, default=DEFAULT_WORK,
                    help="build directory (default %(default)s)")
    ap.add_argument("--archive", action="store_true", help="also zip it")
    ap.add_argument("--sign-identity", default=os.environ.get("CIVVIS_SIGN_IDENTITY") or None,
                    help="macOS: the Developer ID Application identity to sign with, hardened "
                         "runtime and timestamp (\"-\" = ad hoc with the hardened runtime, to "
                         "try the signing with no certificate); default $CIVVIS_SIGN_IDENTITY, "
                         "and ad hoc without the hardened runtime when unset")
    ap.add_argument("--entitlement", action="append", default=[], metavar="KEY",
                    help="macOS: one more hardened-runtime allowance (repeatable). An ad hoc "
                         "try needs com.apple.security.cs.disable-library-validation; a "
                         "Developer ID build needs none")
    ap.add_argument("--sign-command", default=os.environ.get("CIVVIS_SIGN_COMMAND") or None,
                    help="Windows: the publisher's signing command, run for each program with "
                         "{file} as its path; default $CIVVIS_SIGN_COMMAND")
    args = ap.parse_args(argv)
    orders = build_orders() if args.build_orders else args.orders_bin.expanduser()
    build(orders.resolve(), args.work.resolve(), args.archive, identity=args.sign_identity,
          entitlements=tuple(ENTITLEMENTS) + tuple(args.entitlement),
          sign_command=args.sign_command)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
