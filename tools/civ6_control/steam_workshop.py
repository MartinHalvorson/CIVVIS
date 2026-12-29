#!/usr/bin/env python3
"""Download a Steam Workshop item through the Steam client this Mac is signed into.

Operator 2026-12-06: "please get real strategy working correctly so we can
playtest this. and all other top mods. we want to run benchmarking on
everything." Most of the community's AI mods for Civilization VI live only on
the Steam Workshop (AI+, RomanHoliday's AI Rework, Late Game AI, Deity ++ ...),
and no route other than Steam itself serves them to this host:

- the Web API's `GetPublishedFileDetails` returns an empty `file_url` for every
  one of them (measured 2026-12-06, nine items): their files sit in Steam's
  content system, not in a public download;
- `steamcmd` needs a login of its own, and on this Mac it does not even start
  (an Intel-only binary with no Rosetta);
- CivFanatics answers a download with a bot challenge.

The game's own Steam library (`Civ6.app/Contents/MacOS/libsteam_api.dylib`,
universal) talks to the Steam client that is already running and signed in, so
it can ask for an item as the game would: `ISteamUGC::DownloadItem`. That call
fetches an item WITHOUT SUBSCRIBING to it, so the account's subscriptions are
untouched, and the game, which loads only the items Steam says are subscribed
(`civ6_env.macos_workshop_dir`), never sees it. Steam keeps the files in its
Workshop content folder for a while; `rival_mods.fetch` copies them out at once
and checks them against the digest it pinned.

While the request runs, Steam counts this process as Civilization VI running,
and `civ6_env.launch_game` starts a game through Steam (`steam://rungameid`). So
a download refuses while a game is running, and it holds the installation lock
(`gamelock`) for its whole Steam session: the game supervisor then waits for
it ("Civ VI is already reserved ... retrying in 60s") rather than launching
into it. A `civ6_play` that already passed that check waits only 30 s for the
lock (`--lock-wait 30` from the climb), so one session lasts at most
SESSION_S; an item still downloading then is asked for again next time, and
one already installed answers at once. The session runs in a child process:
SteamAPI's state, and any crash in it, stays out of the caller.

    python3 tools/civ6_control/steam_workshop.py details 878717347
    python3 tools/civ6_control/steam_workshop.py download 878717347
"""

from __future__ import annotations

import argparse
import contextlib
import ctypes
import json
import os
import re
import ssl
import struct
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ6_env as env  # noqa: E402
from civ6_control import steam_workshop_x64  # noqa: E402

#: The interface version this build's library exports (`strings` on
#: libsteam_api.dylib, 2026-12-06: STEAMUGC_INTERFACE_VERSION015).
UGC_INTERFACE = b"STEAMUGC_INTERFACE_VERSION015"
#: The Windows build is older: CivilizationVI.exe and CivilizationVI_DX12.exe
#: (1.0.12.74, 2026-12-16) both name VERSION012, and their steam_api64.dll has
#: no version of its own to read.
WINDOWS_UGC_INTERFACE = b"STEAMUGC_INTERFACE_VERSION012"
_UGC_NAME = re.compile(rb"STEAMUGC_INTERFACE_VERSION\d{3}")
DETAILS_URL = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/"

# EItemState (steam/isteamugc.h)
SUBSCRIBED = 1
INSTALLED = 4
NEEDS_UPDATE = 8
DOWNLOADING = 16
DOWNLOAD_PENDING = 32
LEGACY = 2

#: The longest one Steam session holds the installation lock (see above).
SESSION_S = 25.0
LOCK_TAG = "civvis-workshop-download"


def steam_library(install: Path | None = None) -> Path:
    """The Steam API library inside the installed game (macOS or Windows)."""
    root = install or env.install_dir()
    if env.on_windows():
        binaries = root / "Base" / "Binaries" / "Win64Steam"
        for name in ("steam_api64.dll", "steam_api.dll"):
            candidate = binaries / name
            if candidate.is_file():
                return candidate
        return binaries / "steam_api64.dll"
    return root / "Civ6.app" / "Contents" / "MacOS" / "libsteam_api.dylib"


def ugc_interface(library: Path) -> bytes:
    """The ISteamUGC version the flat calls in `library` are written for.

    A flat call (`SteamAPI_ISteamUGC_GetItemState`) indexes the vtable of its
    own SDK's interface, so handing it another version's object calls the wrong
    methods. Measured 2026-12-16 on Windows, asking for the Mac's 015: the
    item's state came back as 3378641479 and its folder as "". The game beside
    the library was linked against the same SDK and names the version, so it is
    read from there.
    """
    if library.suffix.lower() != ".dll":
        return UGC_INTERFACE
    for name in env.WINDOWS_GAME_EXES:
        try:
            found = set(_UGC_NAME.findall((library.parent / name).read_bytes()))
        except OSError:
            continue
        if len(found) == 1:
            return found.pop()
    return WINDOWS_UGC_INTERFACE


def child_command(library: Path, timeout_s: float, ids: list[str], *,
                  frozen: bool | None = None, executable: str | None = None,
                  windows: bool | None = None) -> list[str]:
    """Command to run `_child` in a clean subprocess, from a checkout or a
    frozen bundle (`civvis-hotseat steam-workshop _child ...`)."""
    is_frozen = bool(getattr(sys, "frozen", False)) if frozen is None else frozen
    is_windows = env.on_windows() if windows is None else windows
    program = sys.executable if executable is None else executable
    if is_frozen:
        if is_windows:
            console = Path(program).with_name("civvis-hotseat.exe")
            if console.is_file():
                program = str(console)
        return [program, "steam-workshop", "_child", str(library), str(timeout_s), *ids]
    return [program, "-I", str(Path(__file__).resolve()), "_child",
            str(library), str(timeout_s), *ids]


def _open_details(request, timeout):
    # The macOS Python installer can leave both of OpenSSL's default paths
    # empty. Use the OS certificate bundle only in that case. Keep any
    # operator-selected trust store and normal certificate verification.
    if sys.platform == "darwin" and "SSL_CERT_FILE" not in os.environ and "SSL_CERT_DIR" not in os.environ:
        paths = ssl.get_default_verify_paths()
        if not paths.cafile and not paths.capath and Path("/etc/ssl/cert.pem").is_file():
            context = ssl.create_default_context(cafile="/etc/ssl/cert.pem")
            return urllib.request.urlopen(request, timeout=timeout, context=context)
    return urllib.request.urlopen(request, timeout=timeout)


def details(item_ids, *, opener=_open_details) -> dict[int, dict]:
    """Public Workshop details by item id: title, time_updated, result.

    No key and no login: `GetPublishedFileDetails` is the Web API's open call.
    """
    ids = [int(item) for item in item_ids]
    form = {"itemcount": len(ids)}
    for index, item in enumerate(ids):
        form[f"publishedfileids[{index}]"] = item
    request = urllib.request.Request(
        DETAILS_URL, data=urllib.parse.urlencode(form).encode(),
        headers={"User-Agent": "civvis-rival-mods"})
    with opener(request, timeout=60) as response:
        body = json.load(response)
    out = {}
    for row in body.get("response", {}).get("publishedfiledetails", []):
        out[int(row["publishedfileid"])] = {
            "result": row.get("result"),
            "title": row.get("title"),
            "manifest": row.get("hcontent_file"),
            "file_size": row.get("file_size"),
            "time_updated": row.get("time_updated"),
            "subscriptions": row.get("lifetime_subscriptions"),
            "consumer_app_id": row.get("consumer_app_id"),
        }
    return out


def ready(state: int) -> bool:
    """Installed and with nothing still to download."""
    return bool(state & INSTALLED) and not state & (NEEDS_UPDATE | DOWNLOADING | DOWNLOAD_PENDING)


def _offline(lib) -> bool:
    # Init and GetItemState both work with a signed-out client's cached
    # subscription. Use the game's own accessor when its SDK exports it.
    user = getattr(lib, "SteamAPI_SteamUser_v021", None)
    online = getattr(lib, "SteamAPI_ISteamUser_BLoggedOn", None)
    if not user or not online:
        return False
    user.restype = ctypes.c_void_p
    online.argtypes, online.restype = [ctypes.c_void_p], ctypes.c_bool
    handle = user()
    return bool(handle) and not online(handle)


class _Callback(ctypes.Structure):
    """CallbackMsg_t from steam_api_internal.h."""
    _fields_ = [("user", ctypes.c_int32), ("kind", ctypes.c_int32),
                ("data", ctypes.c_void_p), ("size", ctypes.c_int32)]


def _download_callbacks(lib, pipe):
    """Pump this child's Steam pipe. DownloadItemResult_t is a broadcast,
    not a call result. GetItemState can still describe the previous files.
    """
    init, run, get, free = (getattr(lib, "SteamAPI_ManualDispatch_" + name, None)
                            for name in ("Init", "RunFrame", "GetNextCallback", "FreeLastCallback"))
    if not all((init, run, get, free)):  # The older Windows SDK predates manual dispatch.
        return None
    run.argtypes = free.argtypes = [ctypes.c_int32]
    init.restype = run.restype = free.restype = None
    get.argtypes, get.restype = [ctypes.c_int32, ctypes.POINTER(_Callback)], ctypes.c_bool
    # isteamugc.h: k_iSteamUGCCallbacks + 6. Steam packs callbacks to
    # four bytes on macOS/Linux and eight on Windows.
    layout = struct.Struct("<I4xQi4x" if sys.platform == "win32" else "<IQi")
    init()

    def pump():
        results = {}
        msg = _Callback()
        run(pipe)
        while get(pipe, ctypes.byref(msg)):
            try:
                if msg.kind == 3406 and msg.data and msg.size == layout.size:
                    app, item, status = layout.unpack(ctypes.string_at(msg.data, msg.size))
                    if app == int(env.STEAM_APP_ID):
                        results[item] = status
            finally:
                free(pipe)
        return results
    return pump


def _child(library: str, item_ids: list[int], timeout_s: float, *, state_only: bool = False) -> dict:
    """Run in its own process, from a folder holding `steam_appid.txt`.

    One Steam session for every item: `{"items": {id: result}}`, where a result
    is the install folder or an `error`.
    """
    interface = ugc_interface(Path(library))
    dll_dir = None
    if hasattr(os, "add_dll_directory") and Path(library).parent.is_dir():
        try:
            dll_dir = os.add_dll_directory(str(Path(library).parent))
        except OSError:
            dll_dir = None
    try:
        lib = ctypes.CDLL(library)
    except OSError as error:
        return {"error": f"could not load Steam API library {library}: {error}"}
    finally:
        if dll_dir is not None:
            dll_dir.close()
    lib.SteamAPI_Init.restype = ctypes.c_bool
    if not lib.SteamAPI_Init():
        return {"error": "SteamAPI_Init failed: is Steam running and signed in to an "
                         "account that owns Civilization VI?"}
    try:
        lib.SteamAPI_GetHSteamUser.restype = ctypes.c_int32
        lib.SteamAPI_GetHSteamPipe.restype = ctypes.c_int32
        user, pipe = lib.SteamAPI_GetHSteamUser(), lib.SteamAPI_GetHSteamPipe()
        tried = {}
        # 2026-12-06 23:41Z on this Mac: SteamAPI_Init succeeded and
        # ISteamClient::GetISteamUGC through the exported SteamClient()
        # answered NULL. The flat accessor (what steam_api_flat.h offers this
        # SDK's callers) comes first; the other two stay as fallbacks.
        ugc = None
        flat = "SteamAPI_SteamUGC_v" + interface[-3:].decode()
        accessor = getattr(lib, flat, None)
        if accessor is not None:
            accessor.restype = ctypes.c_void_p
            ugc = accessor()
            tried[flat] = bool(ugc)
        if not ugc:
            find = getattr(lib, "SteamInternal_FindOrCreateUserInterface", None)
            if find is not None:
                find.restype = ctypes.c_void_p
                find.argtypes = [ctypes.c_int32, ctypes.c_char_p]
                ugc = find(user, interface)
                tried["SteamInternal_FindOrCreateUserInterface"] = bool(ugc)
        if not ugc:
            client_fn = getattr(lib, "SteamClient", None)
            get_ugc = getattr(lib, "SteamAPI_ISteamClient_GetISteamUGC", None)
            if client_fn is not None and get_ugc is not None:
                client_fn.restype = ctypes.c_void_p
                get_ugc.restype = ctypes.c_void_p
                get_ugc.argtypes = [ctypes.c_void_p, ctypes.c_int32, ctypes.c_int32, ctypes.c_char_p]
                ugc = get_ugc(client_fn(), user, pipe, interface)
                tried["ISteamClient_GetISteamUGC"] = bool(ugc)
        if not ugc:
            return {"error": f"Steam has no {interface.decode()} interface "
                             f"(user {user}, pipe {pipe}, tried {tried})"}
        state_of = lib.SteamAPI_ISteamUGC_GetItemState
        state_of.restype = ctypes.c_uint32
        state_of.argtypes = [ctypes.c_void_p, ctypes.c_uint64]
        if state_only:
            return {"items": {str(item): {"state": state_of(ugc, item)} for item in item_ids}}
        if _offline(lib):
            return {"items": {str(item): {"error": f"Steam is offline. Go online and sign in to Steam "
                                                   f"on this computer, then retry item {item}."}
                              for item in item_ids}}
        pump = _download_callbacks(lib, pipe)
        download = lib.SteamAPI_ISteamUGC_DownloadItem
        download.restype = ctypes.c_bool
        download.argtypes = [ctypes.c_void_p, ctypes.c_uint64, ctypes.c_bool]
        install_info = lib.SteamAPI_ISteamUGC_GetItemInstallInfo
        install_info.restype = ctypes.c_bool
        install_info.argtypes = [ctypes.c_void_p, ctypes.c_uint64,
                                 ctypes.POINTER(ctypes.c_uint64), ctypes.c_char_p,
                                 ctypes.c_uint32, ctypes.POINTER(ctypes.c_uint32)]
        results: dict[str, dict] = {}
        pending = []
        for item_id in item_ids:
            if download(ugc, item_id, True):
                pending.append(item_id)
            else:
                results[str(item_id)] = {"error": f"Steam refused to download item {item_id}. "
                                                  "Check the item ID and sign in to Steam online."}
        deadline = time.monotonic() + timeout_s
        confirmations = {}
        if pending and not pump:
            # Compatibility with the game's older Steam library.
            lib.SteamAPI_RunCallbacks()
            time.sleep(0.25)
        while pending and time.monotonic() < deadline:
            if pump:
                confirmations.update(pump())
            else:
                lib.SteamAPI_RunCallbacks()
            for item_id in list(pending):
                if pump:
                    if item_id not in confirmations:
                        continue
                    status = confirmations[item_id]
                    if status != 1:  # k_EResultOK
                        results[str(item_id)] = {"error": f"Steam failed to download item {item_id} "
                                                          f"(EResult {status}). Check Steam Downloads."}
                        pending.remove(item_id)
                        continue
                state = state_of(ugc, item_id)
                if not ready(state):
                    continue
                size = ctypes.c_uint64(0)
                stamp = ctypes.c_uint32(0)
                folder = ctypes.create_string_buffer(4096)
                if install_info(ugc, item_id, ctypes.byref(size), folder, 4096,
                                ctypes.byref(stamp)) and folder.value:
                    results[str(item_id)] = {
                        "folder": folder.value.decode("utf-8", "replace"),
                        "size": size.value, "time_updated": stamp.value,
                        "state": state, "legacy": bool(state & LEGACY)}
                    pending.remove(item_id)
            if pending:
                time.sleep(0.25)
        for item_id in pending:
            reason = (f"Steam did not confirm the download of item {item_id}"
                      if pump and item_id not in confirmations else f"item {item_id} was not installed")
            results[str(item_id)] = {
                "error": f"{reason} within {timeout_s:.0f}s (state {state_of(ugc, item_id)})"}
        return {"items": results}
    finally:
        lib.SteamAPI_Shutdown()


class _GameLock:
    """The installation lock, for one Steam session (`gamelock`)."""

    def __enter__(self):
        from civ6_control import gamelock  # noqa: PLC0415 - only a real download takes it
        self.gamelock = gamelock
        if not gamelock.acquire(LOCK_TAG):
            raise RuntimeError("the installation is reserved (" + (gamelock.verification_owner()
                               or "a game, an operator halt or another harness") + ")")
        return self

    def __exit__(self, *_):
        self.gamelock.release()


def _session(item_ids, *, state_only: bool = False, timeout_s: float = SESSION_S,
             game_pids=env.game_pids, runner=subprocess.run, library: Path | None = None,
             lock=_GameLock) -> dict[int, dict]:
    """Ask the local Steam client about Workshop items in one short session.

    Returns `{item: result}` (a result holds `folder` or `error`). Raises
    RuntimeError while a game is running or the installation is reserved (see
    the module docstring), or when the session itself fails.
    """
    if game_pids():
        raise RuntimeError("a Civilization VI game is running; a Workshop download "
                           "speaks to Steam as the game, so it waits for no game")
    try:
        library = library or steam_library()
    except SystemExit as exc:
        # civ6_env.install_dir reports a missing installation as a CLI
        # error. An optional subscription check must be able to fall back.
        raise RuntimeError(str(exc)) from exc
    if not library.is_file():
        raise RuntimeError(f"no Steam API library at {library}")
    ids = list(dict.fromkeys(str(int(item)) for item in item_ids))
    with lock(), tempfile.TemporaryDirectory(prefix="civvis-workshop-") as tmp:
        if game_pids():
            raise RuntimeError("a Civilization VI game started; the download waits for no game")
        Path(tmp, "steam_appid.txt").write_text(env.STEAM_APP_ID + "\n")
        extra = {}
        if env.on_windows():
            extra["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        if steam_workshop_x64.needed():
            command = steam_workshop_x64.prepare(Path(tmp), library, ugc_interface(library),
                                                 timeout_s, ids, state_only=state_only)
        else:
            command = child_command(library, timeout_s, ["--state-only", *ids] if state_only else ids)
        done = runner(command, cwd=tmp, capture_output=True, text=True,
                      timeout=timeout_s + 20, **extra)
    lines = [line for line in (done.stdout or "").splitlines() if line.startswith("{")]
    if not lines:
        raise RuntimeError(f"the Steam helper said nothing (exit {done.returncode}): "
                           f"{(done.stderr or '').strip()[-300:]}")
    try:
        result = json.loads(lines[-1])
    except ValueError as exc:
        raise RuntimeError("the Steam helper returned invalid JSON") from exc
    if not isinstance(result, dict) or done.returncode:
        raise RuntimeError(f"the Steam helper failed (exit {done.returncode})")
    if "error" in result:
        raise RuntimeError(result["error"])
    items = result.get("items")
    if not isinstance(items, dict):
        raise RuntimeError("the Steam helper returned no item results")
    answers = {}
    for item in ids:
        answer = items.get(item)
        if not isinstance(answer, dict):
            answer = {"error": f"the Steam helper returned no result for item {item}"}
        elif not state_only and "error" not in answer and (
                not isinstance(answer.get("folder"), str) or not answer["folder"].strip()):
            answer = {"error": f"the Steam helper returned no folder for item {item}"}
        answers[int(item)] = answer
    return answers


def subscribed(item_id: int) -> bool | None:
    """Read the client's subscription flag without downloading or changing it.

    During install this process already owns the lock. Keep both checks
    for an open game even then. An uncertain answer must not cause a second
    copy of a subscribed mod to be installed.
    """
    from civ6_control import gamelock

    held = gamelock._holder()
    already_held = isinstance(held, dict) and held.get("pid") == os.getpid()
    lock = contextlib.nullcontext if already_held else _GameLock
    try:
        result = _session([item_id], state_only=True, timeout_s=5, lock=lock)
        state = result[item_id]["state"]
    except (OSError, RuntimeError, subprocess.SubprocessError, ValueError, KeyError, TypeError):
        return None
    if type(state) is int and state >= 0 and state & (SUBSCRIBED | INSTALLED):
        return bool(state & SUBSCRIBED)
    return None


def download_many(item_ids, *, timeout_s: float = SESSION_S, game_pids=env.game_pids,
                  runner=subprocess.run, library: Path | None = None,
                  lock=_GameLock) -> dict[int, dict]:
    """Download Workshop items, reporting a folder or error per item."""
    return _session(item_ids, timeout_s=timeout_s, game_pids=game_pids, runner=runner,
                    library=library, lock=lock)


def download(item_id: int, **kwargs) -> dict:
    """One item (`download_many`); raises RuntimeError when it did not arrive."""
    result = download_many([item_id], **kwargs)[int(item_id)]
    if "error" in result:
        raise RuntimeError(result["error"])
    return result


def main(argv: list[str] | None = None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    if argv[:1] == ["_child"]:
        _, library, timeout, *items = argv
        state_only = items[:1] == ["--state-only"]
        if state_only:
            items = items[1:]
        print(json.dumps(_child(library, [int(item) for item in items], float(timeout), state_only=state_only)),
              flush=True)
        return 0
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    one = sub.add_parser("details", help="public Workshop details for item ids")
    one.add_argument("items", nargs="+", type=int)
    two = sub.add_parser("download", help="have Steam download items (no subscription)")
    two.add_argument("items", nargs="+", type=int)
    args = ap.parse_args(argv)
    if args.command == "details":
        print(json.dumps(details(args.items), indent=1))
        return 0
    try:
        downloads = download_many(args.items)
    except (OSError, RuntimeError, subprocess.SubprocessError) as exc:
        print(json.dumps({"error": str(exc)}, indent=1))
        return 1
    print(json.dumps(downloads, indent=1))
    return int(any(not downloads.get(item, {}).get("folder") or "error" in downloads[item]
                   for item in args.items))


if __name__ == "__main__":
    sys.exit(main())
