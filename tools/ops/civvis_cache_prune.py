#!/usr/bin/env python3
"""Scheduled disk retention for CIVVIS build caches and scratch exports.

Reclaims rebuildable build artifacts and duplicated static docs that otherwise
accumulate across worktrees, study scratch directories, and agent scratch space:

  * ~/civvis-pins/<hex|native-*> — idle clean pin worktrees whose HEAD is first
    preserved as refs/civvis/pins/<name> in the owning clone.
  * ~/civvis-*/target, ~/civvis-pins/*/target, bare --target-dir directories
    under ~/civvis-pins, ~/civvis-agent-caches, ~/civvis-runs, and
    ~/civvis-civ6-runs/analysis/<study>.
  * Nested Cargo build caches (signed CACHEDIR.TAG or Cargo profile dirs
    containing .fingerprint / deps/*.rlib) under ~/civvis-tactics-results,
    ~/civvis-civ6-runs/analysis, ~/civvis-score-tools, ~/civvis-runs (never
    descending into scheduler-owned sources/ checkouts), agent scratch trees
    (~/.gemini/antigravity-cli/brain/*/scratch), and /private/tmp/civvis-*.
  * Pristine docs/eval and docs/gene_screens copies inside non-git repo exports
    (has Cargo.toml, no .git, nothing in docs/ written >10 min after Cargo.toml).
  * Spectator *.save.json files older than the save retention window.

A file named KEEP protects its folder and everything below it. A Python environment
is not a cache, though `uv` signs one with the same tag.

"In use" means the live play pin (~/.civvis-play-pin), any path referenced by
lsof (cwd/txt), any running process command line, or any LaunchAgent plist. If
lsof or ps cannot answer, pruning aborts without deleting anything.

Usage:
  civvis_cache_prune.py [--dry-run] [--age-hours N]
"""
from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path
from typing import Iterable, List, Optional, Sequence, Set, Tuple

CARGO_TAG = "Signature: 8a477f597d28d172789f06886806bc55"
EXPORT_DOC_DIRS = ("docs/eval", "docs/gene_screens")
CARGO_PROFILES = ("debug", "release", "ci")
HEX_PIN = re.compile(r"[0-9a-f]{7,40}")
NATIVE_PIN = re.compile(r"native-[A-Za-z0-9._-]+")
TMP_ROOT = "/private/tmp"
TMP_PREFIX = "civvis-"
KEEP = "KEEP"

# Disk-pressure age tiers (decimal GB, matching macOS Finder / statvfs display).
RECORDING_ROOM_GB = 471.0
LOW_SPACE_GB = 200.0
LOW_SPACE_AGE_HOURS = 24.0
CRITICAL_SPACE_GB = 60.0
CRITICAL_AGE_HOURS = 2.0
EMERGENCY_SPACE_GB = 30.0
EMERGENCY_AGE_HOURS = 0.75
SEVERE_SPACE_GB = 20.0
SEVERE_AGE_HOURS = 0.33
LAST_RESORT_SPACE_GB = 8.0
LAST_RESORT_AGE_HOURS = 0.17


def stamp() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def log_line(msg: str, *, dry: bool, log_path: Optional[Path]) -> None:
    line = f"{stamp()} {'DRY RUN: ' if dry else ''}{msg}"
    print(line, flush=True)
    if not dry and log_path is not None:
        try:
            log_path.parent.mkdir(parents=True, exist_ok=True)
            with log_path.open("a", encoding="utf-8") as handle:
                handle.write(line + "\n")
        except OSError:
            pass


def free_gb(path: Path) -> float:
    st = os.statvfs(str(path))
    return st.f_bavail * st.f_frsize / 1e9


def effective_age_hours(free: Optional[float], requested_age_hours: float) -> Tuple[float, float, Optional[str]]:
    """Compute (cache_age_hours, save_age_hours, pressure_note) from free space."""
    cache_age = requested_age_hours
    save_age = requested_age_hours
    if free is None:
        return cache_age, save_age, None
    tiers = (
        ("LAST-RESORT space", LAST_RESORT_SPACE_GB, LAST_RESORT_AGE_HOURS, False),
        ("SEVERE space", SEVERE_SPACE_GB, SEVERE_AGE_HOURS, False),
        ("EMERGENCY space", EMERGENCY_SPACE_GB, EMERGENCY_AGE_HOURS, False),
        ("critical space", CRITICAL_SPACE_GB, CRITICAL_AGE_HOURS, False),
    )
    for label, threshold, tier_age, tighten_saves in tiers:
        if free < threshold and requested_age_hours > tier_age:
            save_age = min(save_age, LOW_SPACE_AGE_HOURS)
            note = (
                f"{label}: {free:.0f} GB free < {threshold:.0f} GB, pruning build caches "
                f"idle > {tier_age:g} h; spectator saves keep {save_age:g} h"
            )
            return tier_age, save_age, note
    if free < LOW_SPACE_GB and requested_age_hours > LOW_SPACE_AGE_HOURS:
        note = (
            f"low space: {free:.0f} GB free < {LOW_SPACE_GB:.0f} GB, pruning caches idle "
            f"> {LOW_SPACE_AGE_HOURS:g} h instead of {requested_age_hours:g} h"
        )
        return LOW_SPACE_AGE_HOURS, LOW_SPACE_AGE_HOURS, note
    if free < RECORDING_ROOM_GB and requested_age_hours > LOW_SPACE_AGE_HOURS:
        note = (
            f"recording room: {free:.0f} GB free < {RECORDING_ROOM_GB:.0f} GB (~24 h of screen "
            f"recording), pruning build caches idle > {LOW_SPACE_AGE_HOURS:g} h; spectator saves "
            f"keep {save_age:g} h"
        )
        return LOW_SPACE_AGE_HOURS, save_age, note
    return cache_age, save_age, None


def run_cmd(cmd: Sequence[str], timeout: int = 120) -> Tuple[int, str]:
    result = subprocess.run(list(cmd), capture_output=True, text=True, timeout=timeout)
    return result.returncode, result.stdout


def extract_paths(text: str, home_str: str) -> Set[str]:
    """Extract absolute paths under HOME or /private/tmp/civvis-* from ps/plist text."""
    found: Set[str] = set()
    home_pat = re.compile(re.escape(home_str) + r"/[^\s'\"<>;),:=]+")
    tmp_pat = re.compile(r"/(?:private/)?tmp/civvis-[^\s'\"<>;),:=]+")
    found.update(home_pat.findall(text))
    found.update(tmp_pat.findall(text))
    return found


def in_use_paths(home: Path) -> Set[str]:
    """Absolute paths currently in use by a live process or LaunchAgent. Raises on failure."""
    paths: Set[str] = set()
    home_str = str(home)
    lsof_bin = "/usr/sbin/lsof" if os.path.exists("/usr/sbin/lsof") else (shutil.which("lsof") or "lsof")
    rc, out = run_cmd([lsof_bin, "-n", "-P", "-d", "cwd,txt", "-Fn"])
    if not out:
        raise RuntimeError(f"lsof -d cwd,txt returned nothing (rc {rc})")
    paths.update(line[1:] for line in out.splitlines() if line.startswith("n/"))
    ps_bin = "/bin/ps" if os.path.exists("/bin/ps") else (shutil.which("ps") or "ps")
    rc, out = run_cmd([ps_bin, "-axo", "command="])
    if rc != 0 or not out:
        raise RuntimeError(f"ps failed (rc {rc})")
    paths.update(extract_paths(out, home_str))
    launch_agents = home / "Library" / "LaunchAgents"
    if launch_agents.is_dir():
        try:
            for entry in launch_agents.iterdir():
                if entry.name.endswith(".plist") and entry.is_file():
                    try:
                        paths.update(extract_paths(entry.read_text(errors="replace"), home_str))
                    except OSError:
                        pass
        except OSError:
            pass
    return {os.path.realpath(p) for p in paths}


def tree_in_use(tree: Path, used: Set[str]) -> bool:
    resolved = os.path.realpath(str(tree))
    return any(p == resolved or p.startswith(resolved + "/") for p in used)


def top_newer(tree: Path, cutoff: float) -> bool:
    """True if the dir or anything in its top two levels is newer than cutoff."""
    try:
        if os.lstat(tree).st_mtime > cutoff:
            return True
        for entry in os.scandir(tree):
            if entry.stat(follow_symlinks=False).st_mtime > cutoff:
                return True
            if entry.is_dir(follow_symlinks=False):
                for sub in os.scandir(entry.path):
                    if sub.stat(follow_symlinks=False).st_mtime > cutoff:
                        return True
    except OSError:
        return True
    return False


def recently_modified(tree: Path, cutoff: float) -> bool:
    """True if anything outside target/ or in target/'s top two levels is newer."""
    tree_str = str(tree)
    for dp, dns, fns in os.walk(tree_str):
        if dp == tree_str:
            dns[:] = [d for d in dns if d not in ("target", ".git", "node_modules")]
        else:
            dns[:] = [d for d in dns if d not in (".git", "node_modules")]
        for name in fns + dns:
            try:
                if os.lstat(os.path.join(dp, name)).st_mtime > cutoff:
                    return True
            except OSError:
                pass
    tgt = tree / "target"
    if tgt.is_dir() and not tgt.is_symlink():
        if top_newer(tgt, cutoff):
            return True
    return False


def must_stay(path: Path) -> bool:
    """A folder somebody marked with KEEP, or a Python environment.

    The tag's signature is every tool's, not Cargo's alone. On 2026-12-31 a dry run
    offered to delete two environments that `uv` had made."""
    return os.path.lexists(path / KEEP) or os.path.lexists(path / "pyvenv.cfg")


def has_signed_cargo_tag(path: Path) -> bool:
    tag = path / "CACHEDIR.TAG"
    if must_stay(path):
        return False
    try:
        if tag.is_file() and not tag.is_symlink():
            with tag.open("r", encoding="utf-8", errors="replace") as handle:
                return CARGO_TAG in handle.read(200)
    except OSError:
        pass
    return False


def looks_like_cargo_target_dir(path: Path) -> bool:
    """True for a Cargo target directory (signed tag, or profile .fingerprint / deps/*.rlib)."""
    if must_stay(path):
        return False
    if has_signed_cargo_tag(path):
        return True
    for profile in CARGO_PROFILES:
        prof = path / profile
        if not prof.is_dir() or prof.is_symlink():
            continue
        if (prof / ".fingerprint").is_dir():
            return True
        deps = prof / "deps"
        if deps.is_dir() and not deps.is_symlink():
            try:
                with os.scandir(deps) as entries:
                    if any(e.name.endswith((".rlib", ".rmeta")) for e in entries):
                        return True
            except OSError:
                pass
    return False


def extra_caches(tree: Path) -> List[Path]:
    """Cargo target dirs under another name inside a repo/study tree (target-*, etc.)."""
    found: List[Path] = []
    has_manifest = (tree / "Cargo.toml").exists()
    try:
        for entry in os.scandir(tree):
            if not entry.is_dir(follow_symlinks=False):
                continue
            name = entry.name
            is_named_target = (
                name.startswith("target-")
                or name.endswith("-target")
                or (name == "target" and not has_manifest)
            )
            if is_named_target and looks_like_cargo_target_dir(Path(entry.path)):
                found.append(Path(entry.path))
    except OSError:
        pass
    return sorted(found)


def strip_export_docs(tree: Path, *, dry: bool, log_path: Optional[Path]) -> int:
    """Remove EXPORT_DOC_DIRS from a non-git export while docs/ is pristine."""
    if (tree / ".git").exists():
        return 0
    try:
        born = (tree / "Cargo.toml").stat().st_mtime + 600
    except OSError:
        return 0
    present = [tree / rel for rel in EXPORT_DOC_DIRS if (tree / rel).is_dir() and not (tree / rel).is_symlink()]
    if not present:
        return 0
    docs_root = tree / "docs"
    for root, _dirs, files in os.walk(docs_root):
        for fn in files:
            try:
                if os.lstat(os.path.join(root, fn)).st_mtime > born:
                    return 0
            except OSError:
                return 0
    for target in present:
        if not dry:
            shutil.rmtree(target, ignore_errors=True)
        log_line(f"{'would strip' if dry else 'stripped'} export docs {target}", dry=dry, log_path=log_path)
    return len(present)


def deep_caches(root: Path, *, skip_dir_names: Sequence[str] = ()) -> List[Path]:
    """Cargo cache dirs anywhere under root, outermost only."""
    found: List[Path] = []
    skip = {".git", "node_modules", *skip_dir_names}
    root_str = str(root)
    for dp, dns, fns in os.walk(root_str):
        if KEEP in fns or "pyvenv.cfg" in fns:
            dns[:] = []
            continue
        if dp != root_str:
            cur = Path(dp)
            name = cur.name
            if "CACHEDIR.TAG" in fns and has_signed_cargo_tag(cur):
                found.append(cur)
                dns[:] = []
                continue
            if (name == "target" or name.startswith("target-") or name.endswith("-target")) and looks_like_cargo_target_dir(cur):
                found.append(cur)
                dns[:] = []
                continue
        dns[:] = [d for d in dns if d not in skip and not os.path.islink(os.path.join(dp, d))]
    return sorted(found)


def find_export_trees(root: Path, *, max_depth: int = 4, skip_dir_names: Sequence[str] = ()) -> List[Path]:
    """Non-git repo export directories (has Cargo.toml + docs/{eval,gene_screens}, no .git)."""
    found: List[Path] = []
    skip = {".git", "target", "node_modules", *skip_dir_names}
    root_str = str(root)
    base_depth = root_str.rstrip(os.sep).count(os.sep)
    for dp, dns, fns in os.walk(root_str):
        depth = dp.rstrip(os.sep).count(os.sep) - base_depth
        if KEEP in fns:
            dns[:] = []
            continue
        if dp != root_str and "Cargo.toml" in fns and not os.path.exists(os.path.join(dp, ".git")):
            cur = Path(dp)
            if any((cur / rel).is_dir() for rel in EXPORT_DOC_DIRS):
                found.append(cur)
            dns[:] = []
            continue
        if depth >= max_depth:
            dns[:] = []
            continue
        dns[:] = [d for d in dns if d not in skip and not os.path.islink(os.path.join(dp, d))]
    return sorted(found)


def tmp_caches(tmp_root: Path = Path(TMP_ROOT)) -> List[Path]:
    found: List[Path] = []
    if not tmp_root.is_dir():
        return found
    try:
        entries = sorted(tmp_root.iterdir())
    except OSError:
        return found
    for entry in entries:
        if not entry.name.startswith(TMP_PREFIX) or entry.is_symlink() or not entry.is_dir():
            continue
        if has_signed_cargo_tag(entry):
            found.append(entry)
        else:
            found.extend(deep_caches(entry))
    return found


def agent_scratch_roots(home: Path) -> List[Path]:
    """Agent scratch directories that hold throwaway Cargo targets and exports."""
    roots: List[Path] = []
    for rel in (".gemini/antigravity-cli/brain", ".gemini/antigravity/brain"):
        brain = home / rel
        if not brain.is_dir() or brain.is_symlink():
            continue
        try:
            for convo in sorted(brain.iterdir()):
                scratch = convo / "scratch"
                if scratch.is_dir() and not scratch.is_symlink():
                    roots.append(scratch)
        except OSError:
            continue
    return roots


def git_cmd(tree: Path, *args: str) -> Tuple[int, str]:
    git_bin = "/usr/bin/git" if os.path.exists("/usr/bin/git") else (shutil.which("git") or "git")
    return run_cmd([git_bin, "-C", str(tree), "-c", "gc.auto=0", *args], timeout=300)


def remove_pin(tree: Path, name: str, *, dry: bool) -> Optional[str]:
    rc, out = git_cmd(tree, "status", "--porcelain", "--untracked-files=no")
    if rc != 0:
        return f"skip pin {name}: git status failed"
    if out.strip():
        return None  # tracked changes: fall back to target/-only prune
    rc, head = git_cmd(tree, "rev-parse", "HEAD")
    rc2, common = git_cmd(tree, "rev-parse", "--path-format=absolute", "--git-common-dir")
    if rc or rc2 or not head.strip() or not common.strip():
        return f"skip pin {name}: cannot resolve HEAD/repo"
    repo = Path(common.strip()).parent
    if dry:
        return f"would remove pin {name} (HEAD {head.strip()[:9]} kept as refs/civvis/pins/{name})"
    rc, _ = git_cmd(repo, "update-ref", f"refs/civvis/pins/{name}", head.strip())
    if rc != 0:
        return f"skip pin {name}: update-ref failed"
    shutil.rmtree(tree / "target", ignore_errors=True)
    rc, _ = git_cmd(repo, "worktree", "remove", "--force", "--force", str(tree))
    if rc != 0 and tree.is_dir():
        return f"pin {name}: target/ removed, worktree remove failed"
    return f"removed pin {name} (HEAD {head.strip()[:9]} kept as refs/civvis/pins/{name})"


def prune(
    *,
    home: Optional[Path] = None,
    age_hours: float = 48.0,
    dry: bool = False,
    tmp_root: Path = Path(TMP_ROOT),
    log_path: Optional[Path] = None,
    used_paths: Optional[Set[str]] = None,
    free_gb_override: Optional[float] = None,
    now: Optional[float] = None,
) -> int:
    home_dir = (home if home is not None else Path.home()).resolve()
    if log_path is None and home is None:
        log_path = home_dir / "Library" / "Logs" / "civvis-cache-prune.log"

    pins = home_dir / "civvis-pins"
    live_pin_file = home_dir / ".civvis-play-pin"
    agent_caches = home_dir / "civvis-agent-caches"
    runs = home_dir / "civvis-runs"
    analysis = home_dir / "civvis-civ6-runs" / "analysis"
    tactics_results = home_dir / "civvis-tactics-results"
    score_tools = home_dir / "civvis-score-tools"
    spectator_results = home_dir / "CIVVIS" / "target" / "spectator" / "results"
    never = {
        os.path.realpath(str(home_dir / "CIVVIS")),
        os.path.realpath(str(home_dir / "civvis-main-managed")),
        os.path.realpath(str(home_dir / "civvis-spectator-src")),
    }
    bare_parents = {pins, agent_caches, runs}

    before = free_gb_override if free_gb_override is not None else free_gb(home_dir)
    cache_age, save_age, pressure_note = effective_age_hours(before, age_hours)
    if pressure_note:
        log_line(pressure_note, dry=dry, log_path=log_path)

    clock = time.time() if now is None else now
    cutoff = clock - cache_age * 3600.0
    save_cutoff = clock - save_age * 3600.0

    if used_paths is None:
        try:
            used = in_use_paths(home_dir)
        except Exception as exc:  # never prune blind
            log_line(f"ABORT: cannot tell what is in use ({exc})", dry=dry, log_path=log_path)
            return 1
    else:
        used = {os.path.realpath(p) for p in used_paths}

    live = ""
    try:
        live = os.path.realpath(live_pin_file.read_text(encoding="utf-8").strip())
    except OSError:
        pass

    trees: List[Path] = []
    if pins.is_dir():
        trees.extend(sorted(pins.iterdir()))
    try:
        trees.extend(sorted(p for p in home_dir.iterdir() if p.name.startswith("civvis-")))
    except OSError:
        pass
    for parent in (agent_caches, runs):
        if parent.is_dir():
            trees.extend(sorted(parent.iterdir()))
    if analysis.is_dir():
        for study in sorted(analysis.iterdir()):
            if study.is_dir() and not study.is_symlink():
                for child in sorted(study.iterdir()):
                    if (child / "Cargo.toml").is_file() or (child / "CACHEDIR.TAG").is_file():
                        trees.append(child)

    pins_removed = targets_removed = docs_stripped = 0
    seen_caches: Set[str] = set()
    for tree in trees:
        if not tree.is_dir() or tree.is_symlink():
            continue
        if os.path.realpath(str(tree)) in never or must_stay(tree):
            continue
        name = tree.name
        is_pin = tree.parent == pins and bool(HEX_PIN.fullmatch(name) or NATIVE_PIN.fullmatch(name)) and (tree / ".git").exists()
        is_bare_parent = tree.parent in bare_parents or tree.parent.parent == analysis
        bare = is_bare_parent and not (tree / "Cargo.toml").exists()
        if bare and (looks_like_cargo_target_dir(tree) or name.endswith("-target")):
            resolved_tree = os.path.realpath(str(tree))
            if resolved_tree in seen_caches:
                continue
            if (live and resolved_tree == live) or tree_in_use(tree, used) or top_newer(tree, cutoff):
                continue
            seen_caches.add(resolved_tree)
            if not dry:
                shutil.rmtree(tree, ignore_errors=True)
            log_line(f"{'would delete' if dry else 'deleted'} bare target dir {tree}", dry=dry, log_path=log_path)
            targets_removed += 1
            continue

        has_target = ((tree / "target").is_dir() and not (tree / "target").is_symlink()
                      and (tree / "Cargo.toml").is_file() and not must_stay(tree / "target"))
        extras = extra_caches(tree)
        export = tree.parent.parent == analysis and (tree / "Cargo.toml").is_file()
        if not is_pin and not has_target and not extras and not export:
            continue
        if live and os.path.realpath(str(tree)) == live:
            continue
        if tree_in_use(tree, used) or recently_modified(tree, cutoff):
            continue
        if export:
            docs_stripped += strip_export_docs(tree, dry=dry, log_path=log_path)
        if is_pin:
            msg = remove_pin(tree, name, dry=dry)
            if msg:
                log_line(msg, dry=dry, log_path=log_path)
                if msg.startswith(("removed", "would remove")):
                    pins_removed += 1
                    continue
        if has_target and (tree / "target").is_dir():
            resolved_target = os.path.realpath(str(tree / "target"))
            if resolved_target not in seen_caches:
                seen_caches.add(resolved_target)
                if not dry:
                    shutil.rmtree(tree / "target", ignore_errors=True)
                log_line(f"{'would delete' if dry else 'deleted'} {tree}/target", dry=dry, log_path=log_path)
                targets_removed += 1
        for extra in extras:
            resolved_extra = os.path.realpath(str(extra))
            if resolved_extra in seen_caches:
                continue
            seen_caches.add(resolved_extra)
            if not dry:
                shutil.rmtree(extra, ignore_errors=True)
            log_line(f"{'would delete' if dry else 'deleted'} {extra}", dry=dry, log_path=log_path)
            targets_removed += 1

    # Nested Cargo caches across study trees, runs (excluding scheduler-owned sources/),
    # agent scratch directories, and /private/tmp/civvis-*.
    scratch_roots = agent_scratch_roots(home_dir)
    deep_specs: List[Tuple[Path, Sequence[str]]] = [
        (tactics_results, ()),
        (analysis, ()),
        (score_tools, ()),
        (runs, ("sources",)),
        *((sr, ()) for sr in scratch_roots),
    ]
    for root, skip_names in deep_specs:
        if not root.is_dir() or root.is_symlink():
            continue
        for cache in deep_caches(root, skip_dir_names=skip_names):
            resolved = os.path.realpath(str(cache))
            if resolved in seen_caches or resolved in never:
                continue
            seen_caches.add(resolved)
            if not cache.is_dir() or cache.is_symlink():
                continue
            if (live and resolved == live) or tree_in_use(cache, used) or top_newer(cache, cutoff):
                continue
            if not dry:
                shutil.rmtree(cache, ignore_errors=True)
            log_line(f"{'would delete' if dry else 'deleted'} nested cargo cache {cache}", dry=dry, log_path=log_path)
            targets_removed += 1

    for cache in tmp_caches(tmp_root):
        resolved = os.path.realpath(str(cache))
        if resolved in seen_caches:
            continue
        seen_caches.add(resolved)
        if not cache.is_dir() or cache.is_symlink():
            continue
        if (live and resolved == live) or tree_in_use(cache, used) or top_newer(cache, cutoff):
            continue
        if not dry:
            shutil.rmtree(cache, ignore_errors=True)
        log_line(f"{'would delete' if dry else 'deleted'} tmp cargo cache {cache}", dry=dry, log_path=log_path)
        targets_removed += 1

    # Pristine non-git repo export docs across study and agent scratch roots.
    export_specs: List[Tuple[Path, int, Sequence[str]]] = [
        (tactics_results, 4, ()),
        (score_tools, 3, ()),
        *((sr, 2, ()) for sr in scratch_roots),
    ]
    for root, depth, skip_names in export_specs:
        if not root.is_dir() or root.is_symlink():
            continue
        for export_tree in find_export_trees(root, max_depth=depth, skip_dir_names=skip_names):
            if os.path.realpath(str(export_tree)) in never:
                continue
            if tree_in_use(export_tree, used) or recently_modified(export_tree, cutoff):
                continue
            docs_stripped += strip_export_docs(export_tree, dry=dry, log_path=log_path)

    saves = 0
    if spectator_results.is_dir():
        for entry in os.scandir(spectator_results):
            if entry.name.endswith(".save.json"):
                try:
                    if entry.stat().st_mtime < save_cutoff:
                        if not dry:
                            os.unlink(entry.path)
                        saves += 1
                except OSError:
                    pass

    after = free_gb_override if free_gb_override is not None else free_gb(home_dir)
    log_line(
        f"summary: {pins_removed} pin(s) removed, {targets_removed} target/ cache(s) deleted, "
        f"{docs_stripped} export doc dir(s) stripped, {saves} spectator save(s) deleted "
        f"(age > {save_age:g} h; caches idle > {cache_age:g} h); "
        f"freed {after - before:.1f} GB; free now {after:.1f} GB",
        dry=dry,
        log_path=log_path,
    )
    return 0


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description="Prune idle CIVVIS build caches and scratch export docs.")
    parser.add_argument("--dry-run", action="store_true", help="report what would be removed without deleting")
    parser.add_argument("--age-hours", type=float, default=48.0, help="default idle threshold in hours")
    args = parser.parse_args(argv)
    return prune(age_hours=args.age_hours, dry=args.dry_run)


if __name__ == "__main__":
    sys.exit(main())
