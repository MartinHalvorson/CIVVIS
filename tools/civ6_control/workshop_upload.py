#!/usr/bin/env python3
"""Upload a tested AI fix build to its Workshop item, through the Steam client that is signed in.

`steamcmd` wants a login of its own and does not start on this Mac (see `steam_workshop.py`).
The running client is signed in already, and the game's own Steam library can update an item
as well as fetch one. Versions 5 to 8 went up this way. Nothing here signs in, asks for a
password, makes a new item or changes who can see one.

    python3 tools/civ6_control/workshop.py vdf OUT --item 3859997201 --public-beta --note "Version 9. ..."
    python3 tools/civ6_control/workshop.py verify OUT/content --play --after THE_LIVE_BUILD/content > OUT/games.json
    python3 tools/workshop_trial.py OUT/content --map-size MAPSIZE_HUGE --turns 5 --clock 1 --live-rules --reload --check-handoffs > OUT/handoffs.json
    python3 tools/civ6_control/workshop_upload.py site OUT --build ID      # compares the site, without Steam
    python3 tools/civ6_control/workshop_upload.py check OUT --build ID     # asks Steam, changes nothing
    python3 tools/civ6_control/workshop_upload.py upload OUT --build ID    # players get it within minutes
    python3 tools/civ6_control/workshop_upload.py fetch OUT --build ID     # brings Steam's copy here and compares it
    python3 tools/civ6_control/workshop_upload.py cover                    # the page's picture, if it has none
    python3 tools/civ6_control/workshop_upload.py gallery                  # the visual explainer cards, if it has none

ID is the build that was tested: `check OUT` without it prints the ID of the files in OUT.
An upload stops before it sends anything if

* the game and strategy sources, roster, settings or deals differ from the stamped site build;
* the files are not that build, or are not a newer version than Steam's copy on this computer;
* packaged Lua fails the Single Player handoff, diplomacy, policy or camp guard checks;
* OUT/games.json does not show these files going on with saves of the version players have now;
* the item belongs to another account, is not public, or has another title;
* Civ VI is open or reserved (Steam counts this session as the game running);
* this build was sent before: `OUT/upload-ID.json` says when. If a session ends without an
  answer, look at the item with `check` first. Sending twice is a second update for every player.
"""

from __future__ import annotations

import argparse
import contextlib
import ctypes as C
import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ6_env as env  # noqa: E402
from civ6_control import gamelock, rivals, solo, steam_workshop  # noqa: E402
from civ6_embedded_orders import lua_command  # noqa: E402

SITE = "https://www.civvis.ai/civvis.wasm"
PARITY = Path(__file__).resolve().parents[1] / "workshop_parity.mjs"
APP = int(env.STEAM_APP_ID)
ITEM = int(rivals.PUBLIC_ITEM)
LOCK_TAG = "civvis-workshop-upload"
#: Steam's limits for the item page and a change note (k_cchPublishedDocumentDescriptionMax
#: and k_cchPublishedDocumentChangeDescriptionMax), less the closing zero.
TEXT_BYTES = 7999
#: The picture of the item's page and of every list it stands in, and Steam's limit for one.
COVER = rivals.SOURCE / "preview.jpg"
COVER_BYTES = 1024 * 1024
#: Visual explainer gallery cards (`tools/civ6_control/workshop_gallery.py`) attached behind the cover.
GALLERY_DIR = Path(__file__).resolve().parents[2] / "docs" / "workshop_gallery"
PREVIEW_IMAGE = 0  # EItemPreviewType::k_EItemPreviewType_Image
SUBSCRIBED = 1  # EItemState
PUBLIC = 0      # ERemoteStoragePublishedFileVisibility
OK = 1          # EResult
QUERY_DONE, UPDATE_DONE = 3401, 3404
NO_HANDLE = (0, 2 ** 64 - 1)


class Refused(RuntimeError):
    """The upload may not go ahead."""


def require(condition, message: str) -> None:
    if not condition:
        raise Refused(message)


# --- the build -------------------------------------------------------------

def contents(folder: Path) -> dict[str, str]:
    """{name: text} of every file in `folder`, as `rivals.release()` gives it."""
    require(folder.is_dir(), f"no build at {folder}")
    paths = sorted(folder.iterdir())
    require(all(path.is_file() and not path.is_symlink() for path in paths),
            f"{folder} holds something other than plain files")
    return {path.name: path.read_bytes().decode("utf-8") for path in paths}


def version(files: dict[str, str]) -> int:
    root = ET.fromstring(files[rivals.MANIFEST])
    require(root.get("id") == rivals.MOD_ID, f"mod {root.get('id')} is not {rivals.NAME}")
    return int(root.get("version"))


def candidate(stage: Path, build: str | None) -> dict:
    """What OUT would send, once it is known to be the build that was tested."""
    stage = stage.resolve()
    files = contents(stage / "content")
    require(rivals.MANIFEST in files, f"{stage / 'content'} is not a build of {rivals.NAME}")
    found = rivals.build_id(files)
    require(build in (None, found), f"these files are build {found}, not the tested {build}")
    page = env.parse_vdf((stage / "workshop_item.vdf").read_text(encoding="utf-8"))["workshopitem"]
    number = version(files)
    require(int(page["appid"]) == APP and int(page["publishedfileid"]) == ITEM,
            f"workshop_item.vdf is not for item {ITEM}")
    require(page["title"] == rivals.NAME and page["visibility"] == str(PUBLIC),
            "make workshop_item.vdf with `vdf --item ... --public-beta`")
    require(Path(page["contentfolder"]) == stage / "content", "workshop_item.vdf names another folder")
    note, text = page["changenote"], page["description"]
    require(note.startswith(f"Version {number}. "), f'the change note must begin with "Version {number}. "')
    require(f"What changed in version {number}[" in text, f"the page does not say what changed in version {number}")
    for name, words in (("change note", note), ("page", text)):
        require(len(words.encode()) <= TEXT_BYTES, f"the {name} is longer than Steam takes")
        require(str(Path.home()) not in words, f"the {name} names a folder of this computer")
    require(text == rivals.PUBLIC_DESCRIPTION, "the page differs from this release")
    require(files == rivals.release(), "the staged item differs from the current tested planner and mod")
    return {"stage": stage, "files": files, "build": found, "version": number, "note": note,
            "description": text, "bytes": sum(len(body.encode()) for body in files.values())}


def checked_site(new: dict, proof: dict | None) -> None:
    # The release verifier compares the actual players and strategies.
    # Bind that verdict to this particular payload at the handoff to Steam.
    files = new["files"]
    require(isinstance(proof, dict) and proof.get("build") == new["build"]
            and proof.get("shared_source_match") is True and proof.get("agents") and proof.get("deals")
            and re.fullmatch(r"[0-9a-f]{40}", str(proof.get("site_commit")))
            and all(re.fullmatch(r"[0-9a-f]{64}", str(proof.get(key)))
                    for key in ("wasm_sha256", "planner_sha256", "shared_sha256"))
            and proof.get("setup_sha256") == hashlib.sha256(files["CivvisSetup.sql"].encode()).hexdigest()
            and proof.get("rivals_sha256") == hashlib.sha256(files["CivvisRivals.lua"].encode()).hexdigest(),
            "missing or incomplete site comparison for this build")


def site_parity(new: dict, wasm: Path | None = None) -> dict:
    """Compare these exact files to production or the trusted site artifact of a joint release."""
    with tempfile.TemporaryDirectory() as folder:
        try:
            deployed = wasm is None
            if deployed:
                wasm = Path(folder) / "civvis.wasm"
                subprocess.run(["curl", "--disable", "--fail", "--silent", "--show-error",
                                "--max-time", "90", "--max-filesize", "134217728", "--output", wasm, SITE],
                               check=True, timeout=100)
            # The JS verifier loads the staged Lua. Only run the exact release
            # that candidate() checked, even if someone restages during a download.
            content = new["stage"] / "content"
            require(contents(content) == new["files"], "the files changed before the site comparison")
            proof = subprocess.run(["node", PARITY, "--release", wasm, content], check=True,
                                   stdout=subprocess.PIPE, timeout=180)
            data = json.loads(proof.stdout)
            require(isinstance(data, dict) and data.get("wasm_sha256") == hashlib.sha256(wasm.read_bytes()).hexdigest(),
                    "site module changed or missing from comparison")
            data.update(build=new["build"], site=SITE if deployed else "supplied artifact")
            checked_site(new, data)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            raise Refused(f"site comparison failed: {error}") from error
    return data


def check_handoffs(new: dict) -> None:
    """Exercise the scripts and agent code that the subscriber will receive."""
    root = ET.fromstring(new["files"][rivals.MANIFEST])
    registered = {node.text for node in root.findall("Files/File")}
    imports = [("ImportFiles", name) for name in solo.PANELS]
    imports.extend(("ImportFiles", f"{name}.lua") for name in (solo.ADAPTER, solo.BODY))
    for action, name in [*imports, ("AddGameplayScripts", "CivvisSolo.lua"),
                         ("AddUserInterfaces", "CivvisSoloMark.xml")]:
        actions = root.findall(f"InGameActions/{action}")
        require(name in registered and any(name in [f.text for f in a.findall("File")]
                                           for a in actions if not a.get("criteria")),
                f"missing handoff registration for {name}")
    require("CivvisSoloMark.lua" in registered, "missing handoff controller")
    content = new["stage"] / "content"
    tests = Path(__file__).resolve().parent / "mod"
    lua = lua_command()
    for label, script, args, marker in (
        ("handoff", "solo_seat_test.lua", ["--handoff"], b"solo_seat_test: packaged handoffs ok"),
        ("policy", "policy_deck_repair_test.lua", ["--staged"], b"policy_deck_repair_test: packaged policies ok"),
        ("clan", "solo_clans_test.lua", [], b"Clan defender, raid, scout, conversion, mode and seat checks passed"),
    ):
        require(contents(content) == new["files"], f"the files changed before the {label} test")
        try:
            # Lua fixtures find their siblings by splitting arg[0] on "/".
            result = subprocess.run([lua, (tests / script).as_posix(), *args, content.as_posix()], check=True,
                                    capture_output=True, timeout=30)
        except (OSError, subprocess.SubprocessError) as error:
            detail = getattr(error, "stderr", None)
            reason = detail.decode(errors="replace").strip() if detail else str(error)
            raise Refused(f"packaged {label} test failed: {reason}") from error
        # The policy fixture prints the host's decision log before its verdict.
        output = result.stdout.strip()
        if label == "policy":
            output = output.rpartition(b"\n")[2]
        require(output == marker, f"packaged {label} test did not finish")
    require(contents(content) == new["files"], "the files changed during the controller tests")


def file_hashes(new: dict) -> dict[str, str]:
    return {name: hashlib.sha256(body.encode()).hexdigest() for name, body in new["files"].items()}


def checked_saves(new: dict, live_build: str) -> str:
    """Steam changes the mod in the middle of a campaign: these exact files must have gone on with saves of the
    version that players have now, and not only with those of some earlier release."""
    try:
        body = (new["stage"] / "games.json").read_bytes()
        found = json.loads(body)
        played = found["played"]
        tested, older = found["payload_sha256"], played["older_build"]
        counts = [played[key] for key in ("games", "older_saves", "restored_strategies")]
    except (OSError, ValueError, KeyError, TypeError) as error:
        raise Refused("need games.json from workshop.py verify OUT/content --play --after THE_LIVE_BUILD/content") from error
    require(tested == file_hashes(new), "games.json is about other files than these")
    require(older == live_build, f"games.json went on with saves of build {older}, and players have {live_build}")
    require(all(type(count) is int and count > 0 for count in counts), "games.json shows no save of the live version")
    return hashlib.sha256(body).hexdigest()


def checked_trial(new: dict) -> str:
    """Bind the fresh game and reload to the exact files Steam would send."""
    payload = json.dumps(file_hashes(new), sort_keys=True, separators=(",", ":")).encode()
    digest = hashlib.sha256(payload).hexdigest()
    try:
        body = (new["stage"] / "handoffs.json").read_bytes()
        trial = json.loads(body)
    except (OSError, ValueError) as error:
        raise Refused("need handoffs.json from workshop_trial.py --reload --check-handoffs") from error
    require(isinstance(trial, dict), "invalid handoff report")
    for game, yields, trace in ((trial, True, False), (trial.get("resume"), False, False),
                                (trial.get("mixer"), True, True)):
        tested = {"package_sha256": digest}
        if trace:
            tested["mixer_trace"] = True
        require(isinstance(game, dict) and game.get("tested") == tested
                and game.get("reported_applied") and isinstance(game.get("handoffs"), dict),
                "missing handoff trial for this build")
        proof = game["handoffs"]
        seats = game.get("seats")
        require(isinstance(seats, list) and seats and seats == trial["seats"] == proof.get("seats")
                and proof.get("yields") is yields and proof.get("same_frame") is True
                and all(type(n) is int and n >= 0
                        for n in (game.get("turns"), proof.get("restored"), proof.get("without_switch")))
                and game["turns"] == proof["restored"] + proof["without_switch"] >= len(seats),
                "incomplete handoff coverage")
        if trace:
            require(game["turns"] == trial["turns"] and proof.get("normal_playback") is True
                    and type(proof.get("mixer_writes")) is int and proof["mixer_writes"] == 0
                    and type(proof.get("production_closes")) is int and proof["production_closes"] == 0
                    and type(proof.get("checked_frames")) is int and proof["checked_frames"] >= len(seats),
                    "incomplete handoff mixer coverage")
    return hashlib.sha256(body).hexdigest()


def receipt(new: dict) -> Path:
    return new["stage"] / f"upload-{new['build']}.json"


# --- Steam -----------------------------------------------------------------

class Packed(C.Structure):
    _pack_ = 4


class QueryDone(Packed):
    _fields_ = [("handle", C.c_uint64), ("result", C.c_int32), ("count", C.c_uint32),
                ("total", C.c_uint32), ("cached", C.c_bool), ("cursor", C.c_char * 256)]


class UpdateDone(Packed):
    _fields_ = [("result", C.c_int32), ("agreement", C.c_bool), ("item", C.c_uint64)]


class Details(Packed):
    """SteamUGCDetails_t of STEAMUGC_INTERFACE_VERSION015."""
    _fields_ = [("item", C.c_uint64), ("result", C.c_int32), ("kind", C.c_int32),
                ("creator_app", C.c_uint32), ("app", C.c_uint32), ("title", C.c_char * 129),
                ("description", C.c_char * 8000), ("owner", C.c_uint64), ("created", C.c_uint32),
                ("updated", C.c_uint32), ("added", C.c_uint32), ("visibility", C.c_int32),
                ("banned", C.c_bool), ("accepted", C.c_bool), ("truncated", C.c_bool),
                ("tags", C.c_char * 1025), ("file", C.c_uint64), ("preview", C.c_uint64),
                ("filename", C.c_char * 260), ("bytes", C.c_int32), ("preview_bytes", C.c_int32),
                ("url", C.c_char * 256), ("up", C.c_uint32), ("down", C.c_uint32),
                ("score", C.c_float), ("children", C.c_uint32)]


class Steam:
    """The signed-in client, spoken to as the game (macOS: interface version 015)."""

    def __init__(self, library: Path):
        require(steam_workshop.ugc_interface(library).endswith(b"015"),
                "the upload knows the Mac's Steam library only")
        self.lib = C.CDLL(str(library))
        require(self.call("SteamAPI_Init", C.c_bool), "Steam is not running, or nobody is signed in")
        try:
            self.ugc = self.call("SteamAPI_SteamUGC_v015", C.c_void_p)
            self.utils = self.call("SteamAPI_SteamUtils_v010", C.c_void_p)
            self.user = self.call("SteamAPI_SteamUser_v021", C.c_void_p)
            require(self.ugc and self.utils and self.user, "Steam lacks an interface this needs")
            online = lambda: self.call("SteamAPI_ISteamUser_BLoggedOn", C.c_bool, C.c_void_p(self.user))  # noqa: E731
            self.until(online, 60, "Steam is offline")
            self.me = self.call("SteamAPI_ISteamUser_GetSteamID", C.c_uint64, C.c_void_p(self.user))
        except BaseException:
            self.close()
            raise

    def close(self) -> None:
        self.call("SteamAPI_Shutdown", None)

    def call(self, name: str, answer, *values):
        function = getattr(self.lib, name)
        function.restype = answer
        function.argtypes = [type(value) for value in values]
        return function(*values)

    def item(self, name: str, answer, *values):
        return self.call(f"SteamAPI_ISteamUGC_{name}", answer, C.c_void_p(self.ugc), *values)

    def until(self, done, seconds: float, message: str) -> None:
        deadline = time.monotonic() + seconds
        while not done():
            require(time.monotonic() < deadline, message)
            self.call("SteamAPI_RunCallbacks", None)
            time.sleep(0.1)

    def wait(self, request: int, kind: type, number: int, seconds: float):
        """The answer to an asynchronous request, or Refused."""
        require(request, "Steam did not take the request")
        failed, answer = C.c_bool(), kind()
        utils, handle = C.c_void_p(self.utils), C.c_uint64(request)
        self.until(lambda: self.call("SteamAPI_ISteamUtils_IsAPICallCompleted", C.c_bool, utils, handle,
                                     C.pointer(failed)),
                   seconds, f"no answer from Steam in {seconds:.0f} s: use `check` before trying again")
        got = self.call("SteamAPI_ISteamUtils_GetAPICallResult", C.c_bool, utils, handle, C.pointer(answer),
                        C.c_int32(C.sizeof(answer)), C.c_int32(number), C.pointer(failed))
        require(got and not failed.value, "Steam's answer could not be read")
        require(answer.result == OK, f"Steam answered with error {answer.result}")
        return answer

    def details(self) -> Details:
        query = self.item("CreateQueryUGCDetailsRequest", C.c_uint64, C.pointer(C.c_uint64(ITEM)), C.c_uint32(1))
        require(query not in NO_HANDLE, "Steam did not take the question about the item")
        try:
            self.item("SetAllowCachedResponse", C.c_bool, C.c_uint64(query), C.c_uint32(0))
            self.item("SetReturnLongDescription", C.c_bool, C.c_uint64(query), C.c_bool(True))
            request = self.item("SendQueryUGCRequest", C.c_uint64, C.c_uint64(query))
            require(self.wait(request, QueryDone, QUERY_DONE, 40).count == 1, "Steam does not know the item")
            row = Details()
            require(self.item("GetQueryUGCResult", C.c_bool, C.c_uint64(query), C.c_uint32(0), C.pointer(row))
                    and row.result == OK, "Steam does not show the item")
            return row
        finally:
            self.item("ReleaseQueryUGCRequest", C.c_bool, C.c_uint64(query))

    def state(self) -> int:
        return self.item("GetItemState", C.c_uint32, C.c_uint64(ITEM))

    def update(self, content: Path, description: str, note: str) -> UpdateDone:
        """Send files, page text and change note. Title, cover, tags and visibility stay."""
        handle = self.item("StartItemUpdate", C.c_uint64, C.c_uint32(APP), C.c_uint64(ITEM))
        require(handle not in NO_HANDLE, "Steam did not open an update")
        update = C.c_uint64(handle)
        require(self.item("SetItemDescription", C.c_bool, update, C.c_char_p(description.encode())),
                "Steam did not take the page text")
        require(self.item("SetItemContent", C.c_bool, update, C.c_char_p(str(content).encode())),
                "Steam did not take the files")
        request = self.item("SubmitItemUpdate", C.c_uint64, update, C.c_char_p(note.encode()))
        return self.wait(request, UpdateDone, UPDATE_DONE, 300)

    def cover(self, picture: Path) -> UpdateDone:
        """Send the picture alone: no new version, so nobody downloads anything."""
        handle = self.item("StartItemUpdate", C.c_uint64, C.c_uint32(APP), C.c_uint64(ITEM))
        require(handle not in NO_HANDLE, "Steam did not open an update")
        update = C.c_uint64(handle)
        require(self.item("SetItemPreview", C.c_bool, update, C.c_char_p(str(picture).encode())),
                "Steam did not take the picture")
        request = self.item("SubmitItemUpdate", C.c_uint64, update, C.c_char_p(None))
        return self.wait(request, UpdateDone, UPDATE_DONE, 300)

    def additional_previews(self) -> int:
        """Count additional preview images or videos currently attached to the item."""
        query = self.item("CreateQueryUGCDetailsRequest", C.c_uint64, C.pointer(C.c_uint64(ITEM)), C.c_uint32(1))
        require(query not in NO_HANDLE, "Steam did not take the question about the item")
        try:
            self.item("SetAllowCachedResponse", C.c_bool, C.c_uint64(query), C.c_uint32(0))
            self.item("SetReturnAdditionalPreviews", C.c_bool, C.c_uint64(query), C.c_bool(True))
            request = self.item("SendQueryUGCRequest", C.c_uint64, C.c_uint64(query))
            require(self.wait(request, QueryDone, QUERY_DONE, 40).count == 1, "Steam does not know the item")
            return int(self.item("GetQueryUGCNumAdditionalPreviews", C.c_uint32, C.c_uint64(query), C.c_uint32(0)))
        finally:
            self.item("ReleaseQueryUGCRequest", C.c_bool, C.c_uint64(query))

    def add_gallery(self, pictures: tuple[Path, ...]) -> UpdateDone:
        """Attach additional preview images alone: no new version, so nobody downloads anything."""
        handle = self.item("StartItemUpdate", C.c_uint64, C.c_uint32(APP), C.c_uint64(ITEM))
        require(handle not in NO_HANDLE, "Steam did not open an update")
        update = C.c_uint64(handle)
        for picture in pictures:
            require(self.item("AddItemPreviewFile", C.c_bool, update,
                              C.c_char_p(str(picture).encode()), C.c_int32(PREVIEW_IMAGE)),
                    f"Steam did not take gallery image {picture.name}")
        request = self.item("SubmitItemUpdate", C.c_uint64, update, C.c_char_p(None))
        return self.wait(request, UpdateDone, UPDATE_DONE, 300)

    def download(self) -> None:
        require(self.item("DownloadItem", C.c_bool, C.c_uint64(ITEM), C.c_bool(True)),
                "Steam did not start the download")


@contextlib.contextmanager
def session(library: Path | None = None, *, steam=Steam, game_pids=env.game_pids):
    """The client, while nobody plays: Steam counts this process as Civ VI running."""
    require(not game_pids(), "Civ VI is open; the upload waits for no game")
    require(gamelock.acquire(LOCK_TAG), "Civ VI is reserved: "
            + (gamelock.verification_owner() or gamelock.describe()))
    here = os.getcwd()
    try:
        with tempfile.TemporaryDirectory(prefix="civvis-workshop-") as folder:
            Path(folder, "steam_appid.txt").write_text(f"{APP}\n")
            os.chdir(folder)
            client = None
            try:
                require(not game_pids(), "a game of Civ VI has just started")
                client = steam(library or steam_workshop.steam_library())
                yield client
            finally:
                if client is not None:
                    client.close()
                os.chdir(here)
    finally:
        gamelock.release()


# --- the commands ----------------------------------------------------------

def installed() -> Path:
    return env.macos_workshop_dir() / str(ITEM)


def tidy(text: str | bytes) -> str:
    text = text.decode("utf-8", "replace") if isinstance(text, bytes) else text
    return text.replace("\r\n", "\n").strip()


def ours(client):
    """The item as Steam has it now, once it is known to be ours and public."""
    row = client.details()
    require(row.item == ITEM and row.app == APP, "Steam answered about another item")
    require(row.owner == client.me, "the account signed in to Steam does not own the item")
    require(row.visibility == PUBLIC and not row.banned, "the item is not public")
    require(row.title.decode("utf-8", "replace") == rivals.NAME, "the item has another title")
    return row


def has_picture(row) -> bool:
    return row.preview not in NO_HANDLE or row.preview_bytes > 0


def page_review(live: str, staged: str) -> dict:
    """Separate edits to the player guide from a new version number and its one-paragraph summary."""
    def parts(text):
        guide, notes = [], []
        for block in text.split("\n\n"):
            heading, _, body = block.partition("\n")
            if re.fullmatch(r"\[h2\]What changed in version \d+\[/h2\]", heading):
                notes.append(body)
            else:
                guide.append(block)
        return guide, notes

    def words(text):
        visible = re.sub(r"\[[^\]]+\]", " ", text)
        return len(re.findall(r"\w+(?:[-’'.]\w+)*", visible))

    old_guide, old_notes = parts(live)
    guide, notes = parts(staged)
    return {"live_words": words(live), "staged_words": words(staged),
            "guide_changed": guide != old_guide, "summary_changed": notes != old_notes,
            "review": "Check setup against this build and use recent player questions to clarify the guide."}


def listing(client, new: dict) -> dict:
    row = ours(client)
    live, staged = tidy(row.description), tidy(new["description"])
    result = {"updated": row.updated, "bytes": row.bytes, "picture": has_picture(row),
              "gallery_count": client.additional_previews(),
              "text_is_new": live == staged, "size_is_new": row.bytes == new["bytes"],
              "subscribed": bool(client.state() & SUBSCRIBED)}
    if live != staged:
        result["page_review"] = page_review(live, staged)
    return result


def report(new: dict, live: dict) -> dict:
    return {"item": ITEM, "build": new["build"], "version": new["version"], "bytes": new["bytes"], "live": live}


def check(client, new: dict) -> dict:
    return report(new, listing(client, new))


def upload(client, new: dict, *, live_copy: Path | None = None) -> dict:
    """Send `new`, unless something about the item or the files is not as expected."""
    live = listing(client, new)
    copy = live_copy or installed()
    require(copy.is_dir(), "subscribe to the item on this computer first: the live version is read from Steam's copy")
    before = contents(copy)
    require(new["version"] > version(before),
            f"version {new['version']} is not newer than version {version(before)} on Steam")
    require(sum(len(body.encode()) for body in before.values()) == live["bytes"],
            "Steam's copy here is not the live one: let Steam update it first")
    require(contents(new["stage"] / "content") == new["files"], "the files changed on the way")
    proof = new.get("parity")
    checked_site(new, proof)
    check_handoffs(new)
    trial = checked_trial(new)
    saves = checked_saves(new, rivals.build_id(before))
    require(contents(new["stage"] / "content") == new["files"], "the files changed before submission")
    note = receipt(new)
    try:
        with note.open("x", encoding="utf-8") as out:
            json.dump({**report(new, live), "parity": proof, "handoffs_sha256": trial,
                       "games_sha256": saves, "replaces": rivals.build_id(before),
                       "started": int(time.time()),
                       "sha256": file_hashes(new)}, out, indent=2)
    except FileExistsError:
        raise Refused(f"{note} says this build was sent already") from None
    answer = client.update(new["stage"] / "content", new["description"], new["note"])
    require(answer.item == ITEM, f"Steam updated item {answer.item}")
    done = json.loads(note.read_text(encoding="utf-8"))
    done.update(finished=int(time.time()), agreement_needed=bool(answer.agreement))
    note.write_text(json.dumps(done, indent=2) + "\n", encoding="utf-8")
    return {"uploaded": True, "agreement_needed": bool(answer.agreement), **check(client, new)}


def fetch(client, new: dict, *, copy: Path | None = None, seconds: float = 180) -> dict:
    """Have Steam bring its copy here up to date, and compare every file with `new`.

    The proof of an upload: `check` sees the size and the page text only."""
    live = listing(client, new)
    require(live["size_is_new"] and live["text_is_new"], "Steam does not have this version yet")
    copy = copy or installed()
    same = lambda: (steam_workshop.ready(client.state()) and copy.is_dir()  # noqa: E731
                    and contents(copy) == new["files"])
    if not same():
        client.download()
        client.until(same, seconds, "Steam's copy here is still not the new build")
    return {"delivered": True, "folder": str(copy), **report(new, live)}


def cover(client, picture: Path = COVER, *, seconds: float = 60) -> dict:
    """Give the page its picture. One that is there stays, whoever chose it."""
    require(picture.is_file() and 0 < picture.stat().st_size < COVER_BYTES,
            f"{picture} is not a picture of less than 1 MiB")
    if has_picture(ours(client)):
        return {"item": ITEM, "uploaded": False, "picture": True}
    answer = client.cover(picture.resolve())
    require(answer.item == ITEM, f"Steam updated item {answer.item}")
    client.until(lambda: has_picture(ours(client)), seconds, "Steam still shows no picture")
    return {"item": ITEM, "uploaded": True, "picture": True, "agreement_needed": bool(answer.agreement)}


def default_gallery(folder: Path = GALLERY_DIR) -> tuple[Path, ...]:
    """Sorted gallery images generated by `workshop_gallery.py`."""
    require(folder.is_dir(), f"no gallery folder at {folder}")
    return tuple(sorted(
        path for path in folder.iterdir()
        if path.is_file() and not path.is_symlink() and path.suffix.lower() in (".jpg", ".jpeg", ".png")
    ))


def gallery(client, pictures=None, *, seconds: float = 60) -> dict:
    """Attach visual gallery cards behind the cover without creating a new mod version.

    Idempotent: if the item already has additional preview media on Steam, nothing is
    appended so repeated runs never duplicate carousel slides.
    """
    chosen = tuple(default_gallery() if pictures is None else pictures)
    require(bool(chosen), "no gallery images to upload")
    resolved = []
    for picture in chosen:
        path = Path(picture)
        require(path.is_file() and not path.is_symlink() and 0 < path.stat().st_size < COVER_BYTES,
                f"{path} is not a picture of less than 1 MiB")
        resolved.append(path.resolve())
    ours(client)
    existing = client.additional_previews()
    if existing > 0:
        return {"item": ITEM, "uploaded": False, "gallery_count": existing,
                "files": [p.name for p in resolved]}
    answer = client.add_gallery(tuple(resolved))
    require(answer.item == ITEM, f"Steam updated item {answer.item}")
    client.until(lambda: client.additional_previews() >= len(resolved),
                 seconds, "Steam still shows no additional gallery images")
    return {"item": ITEM, "uploaded": True, "gallery_count": client.additional_previews(),
            "files": [p.name for p in resolved], "agreement_needed": bool(answer.agreement)}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("command", choices=("site", "check", "upload", "fetch", "cover", "gallery"))
    ap.add_argument("stage", type=Path, nargs="?", metavar="OUT", help="the folder `workshop.py vdf` wrote")
    ap.add_argument("--build", help="the build that was tested (12 hex digits); an upload needs it")
    ap.add_argument("--site-wasm", type=Path, help="trusted stamped browser artifact for a joint release "
                    "(site and upload default to the public civvis.wasm)")
    args = ap.parse_args(argv)
    if args.site_wasm and args.command not in ("site", "upload"):
        ap.error("--site-wasm is for site or upload")
    if args.build and not re.fullmatch("[0-9a-f]{12}", args.build):
        ap.error("--build takes the 12 hex digits `check` prints")
    if args.command in ("cover", "gallery"):
        if args.stage or args.build:
            ap.error(f"{args.command} sends pictures alone: it takes no build")
    elif args.stage is None:
        ap.error(f"{args.command} needs OUT, the folder `workshop.py vdf` wrote")
    elif args.command not in ("site", "check") and not args.build:
        ap.error(f"{args.command} needs --build: name the build that was tested")
    try:
        new = None if args.command in ("cover", "gallery") else candidate(args.stage, args.build)
        # No game reservation or Steam connection during the browser check.
        if args.command in ("site", "upload"):
            new["parity"] = site_parity(new, args.site_wasm)
            if args.command == "site":
                print(json.dumps(new["parity"], indent=1))
                return 0
        if args.command == "upload":
            checked_trial(new)  # Refuse missing live evidence before opening Steam too.
        with session() as client:
            result = {"cover": cover, "gallery": gallery}[args.command](client) if new is None else {
                "check": check, "upload": upload, "fetch": fetch}[args.command](client, new)
    except Refused as error:
        print(f"nothing more was done: {error}", file=sys.stderr)
        return 1
    print(json.dumps(result, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
