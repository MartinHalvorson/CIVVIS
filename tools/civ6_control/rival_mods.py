#!/usr/bin/env python3
"""AI mods the rival civilizations can play with (`civ6_play --rival-mods`).

Operator 2026-12-06 (/goal, verbatim): "we should test our top strategies
against the existing mods too. real strategy or whatever else is best."

Every live game so far was CIVVIS against Firaxis' own AI. The community's AI
mods change how those rivals think (their AI lists, strategies and operations),
not the rules: a game with one on is the same Gathering Storm game against a
different opponent. Real Strategy (AI) by Infixo is the most used of them and
its last release, v2.3.1 (2023-08-05), is the one the Steam Workshop serves
(item 1617282434). What it changes, read from its files: `AiFavoredItems`,
`AiLists`, `AiListTypes`, `PseudoYields`, strategies and AI operations, a few
internal-only AI traits on leaders, one `Units.PseudoYieldType` (an AI
valuation), its own `GlobalParameters`, and a gameplay script that sets AI
strategy priorities each turn. Nothing a seat plays by.

How a run gets one, measured on this build (`install.py` docstring): the
install's DLC tree is scanned at launch and a mod there with `EnabledByDefault`
is in every game that launch hosts, exactly how CIVVIS Control itself is
switched on. So a run that names a rival mod gets a copy of it beside CIVVIS
Control with that flag set, and a run that names none gets every copy taken
away again; the installer drops `Mods.sqlite` after either, so the next launch
scans what is there now. The game says which were active (`seat` event,
`rival_mods`), and `civ6_play` refuses a game whose answer differs from the
request.

The mods themselves are not in this repository: they are their authors' work
and carry no licence that lets us redistribute them. `fetch` downloads the
pinned release into `~/civvis-civ6-rival-mods/<name>` (or
`$CIVVIS_RIVAL_MODS_DIR/<name>`) and checks it against the digest recorded
here, so every host plays the same files: from the author's own GitHub
repository when there is one (Real Strategy), otherwise from the Steam
Workshop through this host's own signed-in Steam client
(`steam_workshop.download`, which does not subscribe the account).

Operator 2026-12-06: "please get real strategy working correctly so we can
playtest this. and all other top mods. we want to run benchmarking on
everything." The others are the Workshop's most-subscribed AI and difficulty
mods for this game (see REGISTRY). A Workshop item has no older versions to
ask for, so a pin is its content digest plus the `time_updated` it had: when an
author updates one, `fetch` refuses the new files until someone pins them
(`inspect` prints the new stanza), and the benchmark keeps meaning one thing.

    python3 tools/civ6_control/rival_mods.py fetch real-strategy
    python3 tools/civ6_control/rival_mods.py fetch --all
    python3 tools/civ6_control/rival_mods.py status
    python3 tools/civ6_control/rival_mods.py inspect 878717347
"""

from __future__ import annotations

import argparse
import io
import os
import re
import shutil
import sys
import tarfile
import tempfile
import urllib.request
from dataclasses import dataclass
from pathlib import Path

# Run as a script (`python3 tools/civ6_control/rival_mods.py fetch rhai`), the
# Workshop download's `from civ6_control import steam_workshop` needs tools/
# on the path, as in the sibling scripts (gamelock.py, launcher.py).
sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from civ6_control.mod_folders import content_digest, enabled_by_default  # noqa: E402

#: The environment variable naming where fetched mods are kept.
HOME_ENV = "CIVVIS_RIVAL_MODS_DIR"
#: The folder name prefix of an installed copy, beside CIVVIS Control. Only
#: folders with this prefix are ever written or removed.
INSTALLED_PREFIX = "CivvisRival_"


@dataclass(frozen=True)
class RivalMod:
    name: str
    title: str
    mod_id: str
    #: The modinfo's path inside the fetched files.
    modinfo: str
    #: sha256 over the sorted `relative path NUL file sha256` lines of the
    #: release's files (`content_digest`): stable whatever the archive's
    #: compression, and it changes if any file does.
    digest: str
    release: str = ""
    #: GitHub source: `owner/repo` at `commit`.
    repository: str = ""
    commit: str = ""
    #: Steam Workshop source: the item, and its `time_updated` when pinned.
    workshop_id: int = 0
    workshop_updated: int = 0
    #: What kind of mod: "ai" changes how the rivals think, "difficulty" what
    #: the difficulty level hands them.
    kind: str = "ai"
    #: The name every page and record gives this opponent, with the version
    #: these files are (operator 2026-12-08: "lets make sure to label rhai and
    #: any other mods with the correct version we are testing"): the author's
    #: own number when the release has one, else the date of the Workshop
    #: update the pin holds. A new release is a new opponent: pin it under a
    #: new name (`rhai-5`) and keep this stanza, so the games already played
    #: keep the version they were played against.
    label: str = ""
    #: The pinned mod this one is made from, in place of a download: the same
    #: release without the bonuses it hands only computer players
    #: (`rival_fair`). `digest` pins what is built.
    base: str = ""

    @property
    def archive_url(self) -> str:
        return f"https://codeload.github.com/{self.repository}/tar.gz/{self.commit}"

    @property
    def source(self) -> str:
        if self.base:
            return f"made from {self.base}, its AI-only bonuses taken out"
        if self.workshop_id:
            return f"Steam Workshop item {self.workshop_id}"
        return f"github.com/{self.repository} {self.commit[:10]}"


REAL_STRATEGY = RivalMod(
    name="real-strategy",
    title="Real Strategy (AI)",
    mod_id="99D9DDFE-85FB-2D92-1893-92A015B5899A",
    modinfo="RealStrategy.modinfo",
    repository="Infixo/Civ6-Real-Strategy",
    release="v2.3.1",
    commit="b5cb3e6587e32fae035620de92c403d591dbb561",
    digest="0a5d09a0e174087d04651a4e74897e8259a5067be8da8b444dd930501013e11a",
    label="Real Strategy v2.3.1",
)

#: Versions, read 2026-12-08 from each item's Workshop change notes, whose
#: entry ids are its `time_updated`: RHAI's pinned update (1710250960) is the
#: author's "v3.2.8 - Early Game Priorities and AA Defence Update", the release
#: its page calls current (a "v5.2 Beta" is a separate Workshop item,
#: 3840533557, pinned below as `rhai-5`). AI+ and the rest number no releases
#: in their notes, so their label carries the pinned update's date. Read again
#: 2026-12-10: every pin here is still its item's latest update; the newer
#: releases are separate Workshop items (RHAI V5, and dootoon's AI 2025 and
#: 2026, 3613815414 and 3787275240, not pinned).
#: The other top AI mods, pinned from the Steam Workshop 2026-12-06 (operator:
#: "and all other top mods. we want to run benchmarking on everything"). Each was
#: downloaded through Steam (`steam_workshop`), read (`inspect`), and pinned by
#: its content digest and the item's time_updated. `kind` "ai" changes how the
#: AI plays; "difficulty" changes what the AI gets at a difficulty level.
#: Considered and left out: [GS] Mental AI Boost (1993159964) acts only under
#: its own game mode, which a benchmark game does not turn on; Dynamic Diplomacy
#: (870914411) and Real Balanced Pantheons (1714560048) change agendas and
#: pantheons for every player, not the AI.
WORKSHOP_MODS: tuple[RivalMod, ...] = (
    RivalMod(name="ai-plus", title="AI+", kind="ai",
             mod_id="70c9b163-18cb-46bf-a326-e8369666d722", modinfo="AI+.modinfo",
             digest="ce1bd74e9e3d5e463e491a39b0562176ecb387ea772850970b5a2b93475970fa",
             release="Workshop 2019-03-15", workshop_id=878717347, workshop_updated=1552646154,
             label="AI+ (2019-03-15)"),
    RivalMod(name="rhai", title="RomanHoliday's AI Rework (RHAI)", kind="ai",
             mod_id="2501be3e-9780-4e9f-9506-4ff71cf076cb", modinfo="RH_AI.modinfo",
             digest="17915325f94f42030903816765149cc84be59cef5a4353c9ea3c85b12ab29e15",
             release="v3.2.8 (Workshop 2024-03-12)", workshop_id=3019772473, workshop_updated=1710250960,
             label="RHAI v3.2.8"),
    # RHAI V5, the author's newest (operator 2026-12-10: "please make sure the most
    # recent versions of each mod are the ones being tested. rhai i know has one from
    # the last few weeks"). It is a separate Workshop item, beside V3 on its own page,
    # and the author asks for one RHAI at a time. The pinned update (1795991417,
    # 2026-11-29) is the change note "5.222", and the modinfo names it "v5.222 (Beta)".
    # Unlike V3, which is one database mod and a single script, V5 plays through 80
    # gameplay scripts. Among them, RH_m023.lua buys units with the AI's own gold, and it
    # prices a Settler at 65% of the game's gold cost, and the first two at 50%
    # (RH_SETTLER_GOLD_DISCOUNT_PCT and _EARLY). Its "Multiplayer Compatibility"
    # option, left at its default, keeps that buying on in a hot seat game
    # ("Balanced", step 3: the AutoPurchase gate needs 3).
    RivalMod(name="rhai-5", title="RomanHoliday's AI Rework v5.2 Beta (RHAI)", kind="ai",
             mod_id="7c2356d0-dec0-476d-9e7b-02d697dde6b2", modinfo="RHAI_V5_Beta.modinfo",
             digest="de3ec512ecd24e5b33ca1ff770a0c09178dfc43f5d8db7ebb86e6a56812a2e3e",
             release="v5.222 Beta (Workshop 2026-11-29)", workshop_id=3840533557, workshop_updated=1795991417,
             label="RHAI v5.222 Beta"),
    # The Workshop serves one version of an item. By 2026-12-29 it held this one, so
    # a host without a copy of v5.222 can only play this. It has the same mod ID:
    # `names_for_ids` needs to be told which of the two a game asked for.
    RivalMod(name="rhai-5-227", title="RomanHoliday's AI Rework v5.227 (RHAI)", kind="ai",
             mod_id="7c2356d0-dec0-476d-9e7b-02d697dde6b2", modinfo="RHAI_V5_Beta.modinfo",
             digest="2ba2c011271a677b7fa69ce0c7cb6f967b2b6171b066caa762a5f1b5da93cebc",
             release="v5.227 Beta (Workshop 2026-12-30)", workshop_id=3840533557, workshop_updated=1798591712,
             label="RHAI v5.227 Beta"),
    RivalMod(name="dootoon-ai-2024", title="Dootoon's AI 2024", kind="ai",
             mod_id="5d668ab2-38fd-400a-8784-7f1e3072c06f", modinfo="dootoon_AI_2024.modinfo",
             digest="7d48539c3fcabf393e935db382a804a3237dba762364a392beb7c04d47ae65ca",
             release="Workshop 2024-05-19", workshop_id=3247180142, workshop_updated=1716133301,
             label="Dootoon's AI 2024 (2024-05-19)"),
    RivalMod(name="ai-booster", title="AI Booster", kind="ai",
             mod_id="48cb516a-7d18-473a-b6ab-9a3ed075a8ef", modinfo="AIBooster.modinfo",
             digest="fb268d85c840eab2bd21891b248ac0694fa176b6f34f27378591608147661ad8",
             release="Workshop 2022-05-15", workshop_id=2382497774, workshop_updated=1652648201,
             label="AI Booster (2022-05-15)"),
    RivalMod(name="late-game-ai", title="Late Game AI", kind="difficulty",
             mod_id="f9102cb6-564f-4812-b31e-2a67830fe382", modinfo="Late Game AI.modinfo",
             digest="5cb16aec854075ea4717cbeda02d85d3d02663531a8398ba499cfc469cbbd42d",
             release="Workshop 2026-10-22", workshop_id=2939752243, workshop_updated=1792684957,
             label="Late Game AI (2026-10-22)"),
    RivalMod(name="deity-plus-plus", title="Deity ++", kind="difficulty",
             mod_id="8a6be682-92e6-4a00-8ab8-e5df53b670e8", modinfo="DeityPlusPlusAgain.modinfo",
             digest="22185c3288febe86dc22663badccab8a16dc948de9b8957e3c90157c5bd80325",
             release="Workshop 2026-08-30", workshop_id=2868168019, workshop_updated=1788065766,
             label="Deity ++ (2026-08-30)"),
    RivalMod(name="another-smooth-difficulty", title="Another Smooth Difficulty Mod", kind="difficulty",
             mod_id="2db2701a-4a43-4cae-ad2e-6b47f66debaa", modinfo="My own Smooth Difficulty Mod.modinfo",
             digest="c71a0a0fa78bc4761556e61a8a4a54840b8d45908a4ccafe5d26e56cbc7ed579",
             release="Workshop 2021-12-28", workshop_id=2203758374, workshop_updated=1640735691,
             label="Another Smooth Difficulty Mod (2021-12-28)"),
    RivalMod(name="smoother-difficulty", title="Smoother Difficulty 2.0", kind="difficulty",
             mod_id="294387ac-3590-4fa6-9678-22452d6666f8", modinfo="SmootherDifficulty.modinfo",
             digest="0bf933b755dc7b3052871fa52956ebce9d870b39ed833294f94abbeadf9adddb",
             release="Workshop 2019-03-07", workshop_id=1673479392, workshop_updated=1551983583,
             label="Smoother Difficulty 2.0 (2019-03-07)"),
)

#: Our own Workshop mod, CIVVIS AI fix (`civ6_control/rivals`). It is built from
#: this checkout, never fetched, so it carries no pin and is not in REGISTRY.
#: Its id IS among the ids every game reports: a Mac that subscribes to it has
#: it switched on in every game it hosts, and a game filed as the stock AI must
#: not have been played against it. `civ6_play --ai-fix-seats` asks for it.
OWN_NAME = "civvis-ai-fix"
OWN_MOD_ID = "68ba6efa-9e24-4568-8a44-08180ed9d7e2"
OWN_WORKSHOP_ITEM = 3859997201
#: This checkout's build of it under its own ID (`rivals.trial_files`), which
#: plays beside the published copy Steam keeps: `civ6_play --ai-fix-trial`.
TRIAL_NAME = "civvis-ai-fix-trial"
TRIAL_MOD_ID = "c1a5f0d2-7b3e-4e7a-9c64-2f1d8a90be57"

#: RHAI playing by a person's rules (operator 2026-12-24: "yes non cheating RHAI
#: should be on the table"): each release above without what it hands only its
#: AI players (`rival_fair` says what goes). They have mod IDs of their own, so a
#: game says which it played, and they stand at the difficulty's own cheat level.
#: "Fair" in the name is that: the Elo table has no room for a longer word.
FAIR_MODS: tuple[RivalMod, ...] = (
    RivalMod(name="rhai-fair", title="RHAI v3.2.8, no AI bonuses (CIVVIS build)", kind="ai", base="rhai",
             mod_id="abe0fa29-ddca-4dc3-81b9-032843ad1aab", modinfo="RH_AI.modinfo",
             digest="3ee8793c2c034c92b929e330e0220d1121f670a5ee309a23163e84725c0138ba", release="v3.2.8 (Workshop 2024-03-12), bonuses out",
             label="RHAI v3.2.8 Fair"),
    RivalMod(name="rhai-5-fair", title="RHAI v5.222 Beta, no AI bonuses (CIVVIS build)", kind="ai", base="rhai-5",
             mod_id="fcb99437-a1b3-4f9a-9681-832cf5d66e5e", modinfo="RHAI_V5_Beta.modinfo",
             digest="8bc35f1ac720602028b581b12ebe23bf5d7c6d9eabc42748e6d70f1822e6d098", release="v5.222 Beta (Workshop 2026-11-29), bonuses out",
             label="RHAI v5.222 Fair"),
)

REGISTRY: dict[str, RivalMod] = {mod.name: mod for mod in (REAL_STRATEGY, *WORKSHOP_MODS, *FAIR_MODS)}


def parse_names(raw: "str | list[str] | tuple[str, ...] | None") -> list[str]:
    """Names from `a,b` (or a list), checked against REGISTRY, de-duplicated, sorted.

    Raises ValueError naming the unknown ones: a typo must not quietly play a
    game against the stock AI and file it under the mod.
    """
    if raw is None:
        return []
    parts = raw.split(",") if isinstance(raw, str) else list(raw)
    names = sorted({str(part).strip() for part in parts if str(part).strip()})
    unknown = [name for name in names if name not in REGISTRY]
    if unknown:
        raise ValueError(f"unknown rival AI mod {', '.join(unknown)}; "
                         f"known: {', '.join(sorted(REGISTRY))}")
    return names


def parse_opponents(raw: "str | list[str] | tuple[str, ...] | None") -> list[str]:
    """`parse_names`, which also takes our own mod: `civvis-ai-fix`, or
    `civvis-ai-fix-trial` for this checkout's build before it is published.

    Operator 2026-12-22, verbatim: "Let's run single player games using the new
    mod. As in - use our typical computer control process to play as the "Human"
    player. We can go up against 5 CIVVIS AIs (but really it will be 6 CIVVIS
    AIs playing)." It plays alone: another AI mod beside it would leave no
    telling which of the two steers a computer player.
    """
    if raw is None:
        return []
    parts = raw.split(",") if isinstance(raw, str) else list(raw)
    names = {str(part).strip() for part in parts if str(part).strip()}
    ours = sorted(names & {OWN_NAME, TRIAL_NAME})
    others = parse_names(sorted(names.difference(ours)))
    if not ours:
        return others
    if len(ours) + len(others) > 1:
        raise ValueError(f"{ours[0]} plays alone, not beside {', '.join(ours[1:] + others)}")
    return ours


def home() -> Path:
    named = os.environ.get(HOME_ENV)
    return Path(named).expanduser() if named else Path.home() / "civvis-civ6-rival-mods"


def source_dir(name: str) -> Path:
    return home() / name


def problem(name: str) -> str | None:
    """Why `name` cannot be installed from this host, or None when it can."""
    if name in (OWN_NAME, TRIAL_NAME):
        return None  # Steam's copy, or this checkout's build (`sync`).
    mod = REGISTRY[name]
    root = source_dir(name)
    if not (root / mod.modinfo).is_file():
        return (f"{mod.title} is not fetched on this host ({root}); run "
                f"`python3 tools/civ6_control/rival_mods.py fetch {name}`")
    have = content_digest(root)
    if have != mod.digest:
        return (f"{root} does not hold {mod.title} {mod.release} (content digest {have}, "
                f"expected {mod.digest}); fetch it again")
    return None


def _install_verified(name: str, unpacked: Path, where: str) -> Path:
    """Move `unpacked` to `source_dir(name)` when it is the pinned content."""
    mod = REGISTRY[name]
    have = content_digest(unpacked)
    if have != mod.digest:
        raise ValueError(f"{where} gave content digest {have}, expected {mod.digest}"
                         + (" (the Workshop item has changed since it was pinned: "
                            "`inspect` it and pin the new files)" if mod.workshop_id else ""))
    target = source_dir(name)
    if target.exists():
        shutil.rmtree(target)
    target.parent.mkdir(parents=True, exist_ok=True)
    shutil.move(str(unpacked), str(target))
    return target


def workshop_copy(item_id: int, into: Path, *, downloader=None) -> dict:
    """Have Steam download a Workshop item and copy its files into `into`."""
    from civ6_control import steam_workshop

    got = (downloader or steam_workshop.download)(item_id)
    folder = Path(got["folder"])
    if folder.is_file():
        # A legacy item is one file; Civilization VI items are zip archives.
        import zipfile
        with zipfile.ZipFile(folder) as archive:
            for member in archive.namelist():
                parts = Path(member).parts
                if any(part in ("..", "") or part.startswith("/") for part in parts):
                    raise ValueError(f"unsafe path in the item: {member}")
            archive.extractall(into)
    elif folder.is_dir():
        shutil.copytree(folder, into, dirs_exist_ok=True)
    else:
        raise RuntimeError(f"Steam reported item {item_id} at {folder}, which is not there")
    return got


def fetch(name: str, *, opener=urllib.request.urlopen, downloader=None) -> Path:
    """Download the pinned release into `source_dir(name)` and verify it.

    A mod made from another (`RivalMod.base`) is built here from that one's
    pinned files, which are fetched first when this host lacks them.
    """
    mod = REGISTRY[name]
    if mod.base:
        from civ6_control import rival_fair

        if problem(mod.base):
            fetch(mod.base, opener=opener, downloader=downloader)
        staging = Path(tempfile.mkdtemp(prefix=f"civvis-rival-{name}-"))
        try:
            built = rival_fair.build(mod, REGISTRY[mod.base], source_dir(mod.base), staging / "built")
            return _install_verified(name, built, mod.source)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    if mod.workshop_id:
        staging = Path(tempfile.mkdtemp(prefix=f"civvis-rival-{name}-"))
        try:
            unpacked = staging / "unpacked"
            unpacked.mkdir()
            workshop_copy(mod.workshop_id, unpacked, downloader=downloader)
            return _install_verified(name, unpacked, mod.source)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    with opener(mod.archive_url, timeout=120) as response:
        data = response.read()
    staging = Path(tempfile.mkdtemp(prefix=f"civvis-rival-{name}-"))
    try:
        unpacked = staging / "unpacked"
        unpacked.mkdir()
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            for member in archive.getmembers():
                # GitHub archives hold one top folder; anything else (a link,
                # a path leaving the folder) is not a release this fetch reads.
                parts = Path(member.name).parts[1:]
                if not parts or not (member.isfile() or member.isdir()):
                    continue
                if any(part in ("..", "") or part.startswith("/") for part in parts):
                    raise ValueError(f"unsafe path in the archive: {member.name}")
                dest = unpacked.joinpath(*parts)
                if member.isdir():
                    dest.mkdir(parents=True, exist_ok=True)
                    continue
                dest.parent.mkdir(parents=True, exist_ok=True)
                source = archive.extractfile(member)
                dest.write_bytes(source.read() if source else b"")
        return _install_verified(name, unpacked, mod.archive_url)
    finally:
        shutil.rmtree(staging, ignore_errors=True)


_MOD_ID = re.compile(r"<Mod\s+[^>]*\bid=\"([^\"]+)\"", re.I)
_NAME = re.compile(r"<Name>([^<]*)</Name>", re.I)
_AFFECTS = re.compile(r"<AffectsSavedGames>([^<]*)</AffectsSavedGames>", re.I)
_ACTION = re.compile(r"<(UpdateDatabase|AddGameplayScripts|AddUserInterfaces|ReplaceUIScript|"
                     r"UpdateText|ImportFiles|UpdateArt|UpdateIcons|UpdateColors|"
                     r"UpdateAudio|AddWorldBuilderTool)\b", re.I)


def describe(root: Path) -> list[dict]:
    """Each modinfo under `root`: its path, id, name, AffectsSavedGames and actions."""
    out = []
    for modinfo in sorted(root.rglob("*.modinfo")):
        text = modinfo.read_text(encoding="utf-8-sig", errors="replace")
        actions: dict[str, int] = {}
        for match in _ACTION.finditer(text):
            actions[match.group(1)] = actions.get(match.group(1), 0) + 1
        out.append({
            "modinfo": modinfo.relative_to(root).as_posix(),
            "mod_id": (_MOD_ID.search(text) or [None, None])[1],
            "name": ((_NAME.search(text) or [None, ""])[1] or "").strip(),
            "affects_saved_games": ((_AFFECTS.search(text) or [None, None])[1]),
            "actions": actions,
        })
    return out


def inspect(item_id: int, *, downloader=None, details=None) -> dict:
    """Download a Workshop item into `home()/_inspect/<item>` and describe it.

    How a new pin is made: read what it changes, then copy the printed values
    into WORKSHOP_MODS.
    """
    from civ6_control import steam_workshop

    target = home() / "_inspect" / str(item_id)
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)
    got = workshop_copy(item_id, target, downloader=downloader)
    info = (details or steam_workshop.details)([item_id]).get(int(item_id), {})
    return {"item": int(item_id), "title": info.get("title"),
            "time_updated": info.get("time_updated") or got.get("time_updated"),
            "subscriptions": info.get("subscriptions"), "folder": str(target),
            "digest": content_digest(target), "modinfos": describe(target)}


def installed_folder(name: str) -> str:
    return INSTALLED_PREFIX + re.sub(r"[^A-Za-z0-9]", "", name.title())


def own_subscribed(workshop_dirs: "list[Path] | None" = None) -> Path | None:
    """Steam can cache a download even when it won't give it to the game."""
    if workshop_dirs is None:
        from civ6_control import player_mods

        workshop_dirs = player_mods.workshop_content_dirs()
    for base in workshop_dirs:
        folder = Path(base) / str(OWN_WORKSHOP_ITEM)
        if (folder / "CivvisRivals.modinfo").is_file():
            from civ6_control import steam_workshop

            # Only a definite cached-only answer permits a second copy.
            if steam_workshop.subscribed(OWN_WORKSHOP_ITEM) is False:
                return None
            return folder
    return None


def _replace(source: Path, target: Path) -> None:
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(source, target)


def sync(parent: Path, names: list[str], own: bool = False,
         trial: "bool | str" = False, *, remove_dir=shutil.rmtree, replace_dir=_replace) -> bool:
    """Make `parent` hold exactly the named rival mods; True when anything changed.

    Each named mod is copied from its fetched source into
    `parent/CivvisRival_<Name>` with `EnabledByDefault` set; every other
    `CivvisRival_*` folder there is removed. Nothing else in `parent` is read
    or written.

    `own` adds CIVVIS AI fix, built from this checkout. When Steam already
    keeps a copy on this host the game loads that one, and a second would be
    the same mod twice, so nothing is added: the game reports the build it
    played (`ai_fix_build`), which says whose files those were. `trial` adds
    this checkout's build under its own ID, whatever Steam keeps; `"levers"`
    puts the lever screen (`rivals/levers.py`) there instead.

    `remove_dir` and `replace_dir` are the installer's (`install.py`), which
    can write where macOS refuses a Terminal.
    """
    names = parse_names(names)
    for name in names:
        why = problem(name)
        if why:
            raise SystemExit(why)
    changed = False
    wanted = {installed_folder(name): name for name in names}
    if own and own_subscribed() is None:
        wanted[installed_folder(OWN_NAME)] = OWN_NAME
    if trial:
        wanted[installed_folder(TRIAL_NAME)] = TRIAL_NAME
    if parent.is_dir():
        for folder in sorted(parent.iterdir()):
            if folder.name.startswith(INSTALLED_PREFIX) and folder.name not in wanted:
                remove_dir(folder)
                changed = True
    for folder, name in wanted.items():
        if name in (OWN_NAME, TRIAL_NAME):
            from civ6_control import rivals

            if name == TRIAL_NAME and trial == "levers":
                payload = rivals.levers.files(TRIAL_MOD_ID)
            else:
                payload = rivals.files() if name == OWN_NAME else rivals.trial_files()
            built = {rel: text.encode("utf-8") for rel, text in payload.items()}
            target = parent / folder
            if target.is_dir() and {path.name: path.read_bytes()
                                    for path in target.iterdir() if path.is_file()} == built:
                continue
            with tempfile.TemporaryDirectory(prefix="civvis-rival-built-") as staging_dir:
                copy = Path(staging_dir) / folder
                copy.mkdir()
                for rel, data in built.items():
                    (copy / rel).write_bytes(data)
                replace_dir(copy, target)
            changed = True
            continue
        mod = REGISTRY[name]
        target = parent / folder
        staging = Path(tempfile.mkdtemp(prefix="civvis-rival-copy-"))
        try:
            copy = staging / folder
            shutil.copytree(source_dir(name), copy)
            modinfo = copy / mod.modinfo
            modinfo.write_text(enabled_by_default(modinfo.read_text(encoding="utf-8-sig")),
                               encoding="utf-8")
            if target.is_dir() and content_digest(target) == content_digest(copy):
                continue
            replace_dir(copy, target)
            changed = True
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    return changed


def installed_names(parent: Path) -> list[str]:
    """The rival mods with a copy in `parent`, by name."""
    by_folder = {installed_folder(name): name for name in REGISTRY}
    if not parent.is_dir():
        return []
    return sorted(by_folder[folder.name] for folder in parent.iterdir()
                  if folder.name in by_folder)


def label_for_ids(ids, asked=()) -> str | None:
    """What a page calls the AI of a game that reported these mod ids: the
    mods' labels, or None for Firaxis' own AI. A trial build is our mod too.
    `asked` settles a release, as in `names_for_ids`."""
    labels = {name: mod.label for name, mod in REGISTRY.items()}
    labels[OWN_NAME] = labels[TRIAL_NAME] = "CIVVIS AI fix"
    return " + ".join(sorted({labels[name] for name in names_for_ids(ids, asked)})) or None


def names_for_ids(ids, asked=()) -> list[str]:
    """Registry names for the mod ids a game reported active (case-insensitive).

    Two releases of one mod share its id. The one in `asked` (what the game was
    started with) is the answer; without it, the release pinned first."""
    by_id: dict[str, str] = {}
    for mod in REGISTRY.values():
        by_id.setdefault(mod.mod_id.upper(), mod.name)
    for name in asked or ():
        if name in REGISTRY:
            by_id[REGISTRY[name].mod_id.upper()] = name
    by_id[OWN_MOD_ID.upper()] = OWN_NAME
    by_id[TRIAL_MOD_ID.upper()] = TRIAL_NAME
    return sorted({by_id[str(mod_id).upper()] for mod_id in ids or []
                   if str(mod_id).upper() in by_id})


def known_ids() -> list[str]:
    return sorted({OWN_MOD_ID, TRIAL_MOD_ID, *(mod.mod_id for mod in REGISTRY.values())})


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    one = sub.add_parser("fetch", help="download and verify a pinned rival AI mod")
    one.add_argument("name", nargs="?", choices=sorted(REGISTRY))
    one.add_argument("--all", action="store_true", help="every registered mod not yet fetched")
    sub.add_parser("status", help="which rival AI mods this host has fetched")
    three = sub.add_parser("inspect", help="download a Workshop item and print what to pin")
    three.add_argument("item", type=int)
    args = ap.parse_args(argv)
    if args.command == "fetch":
        names = ([name for name in sorted(REGISTRY) if problem(name)] if args.all
                 else [args.name] if args.name else [])
        if not names and not args.all:
            ap.error("name a mod or pass --all")
        failed = 0
        for name in names:
            mod = REGISTRY[name]
            try:
                target = fetch(name)
            except (OSError, RuntimeError, ValueError) as error:
                failed += 1
                print(f"{name}: NOT fetched: {error}", file=sys.stderr)
                continue
            print(f"{mod.title} {mod.release} ({mod.source}) -> {target}")
        return 1 if failed else 0
    if args.command == "inspect":
        import json
        print(json.dumps(inspect(args.item), indent=1))
        return 0
    for name, mod in sorted(REGISTRY.items()):
        why = problem(name)
        print(f"{name}: {mod.title} {mod.release} [{mod.kind}; {mod.source}] -- "
              f"{why or 'fetched, digest verified'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
