"""Check a Steam download and a later website deployment without starting Steam or Civ VI.

Pass a trusted release folder (or its content directory) or a completed upload
receipt. Only the trusted stage can supply executable Lua. A receipt alone is
enough to verify bytes, including those of a pre-planner release.
"""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

import civ6_env
from civ6_control import rivals, steam_workshop, workshop_upload as upload
import workshop_sources

PLANNER = "CivvisPlanner.lua"
CHECKS = ("picker_match", "settings_match", "deals_match", "shared_source_match")


def digests(folder: Path) -> dict[str, str]:
    """Hash bytes, including line endings and the script's own build stamp."""
    if folder.is_symlink() or not folder.is_dir():
        raise ValueError("expected a plain directory")
    result = {}
    for path in sorted(folder.iterdir()):
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"expected ordinary files only, found {path.name}")
        with path.open("rb") as source:
            result[path.name] = hashlib.file_digest(source, "sha256").hexdigest()
    return result


def installed_version(folder: Path, files: dict[str, str]) -> int | None:
    """Report the manifest version even when a different release was expected."""
    path = folder / rivals.MANIFEST
    if rivals.MANIFEST not in files or path.is_symlink():
        return None
    try:
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() == files[rivals.MANIFEST]:
            return upload.version({rivals.MANIFEST: data.decode()})
    except (OSError, ValueError, TypeError, ET.ParseError, upload.Refused):
        pass
    return None


def reference(approved: Path, installed: Path, snapshot: Path) -> tuple[dict, dict]:
    """Freeze the trusted copy before handing it to the existing release verifier."""
    if approved.is_symlink():
        raise ValueError("the approved reference is a symlink")
    if approved.is_file():
        record = json.loads(approved.read_bytes())
        if not (isinstance(record, dict) and record.get("item") == upload.ITEM
                and isinstance(record.get("finished"), int) and record["finished"] > 0
                and isinstance(record.get("version"), int) and record["version"] > 0
                and re.fullmatch("[0-9a-f]{12}", str(record.get("build")))
                and isinstance(record.get("sha256"), dict)
                and {rivals.MANIFEST, "CivvisRivals.lua"} <= record["sha256"].keys()
                and all(re.fullmatch("[0-9a-f]{64}", str(value)) for value in record["sha256"].values())):
            raise ValueError(f"expected a completed upload receipt for item {upload.ITEM}")
        # A stage beside an old receipt may already be a different release.
        # Never substitute it or execute files from the subscription.
        return {"build": record["build"], "version": record["version"], "reference": "receipt"}, record["sha256"]
    folder = approved if (approved / rivals.MANIFEST).is_file() else approved / "content"
    if (folder.is_symlink() or folder.resolve() == installed.resolve()
            or folder.resolve().is_relative_to(upload.installed().parent.resolve())):
        raise ValueError("supply a separate trusted release, never the Steam download as its own reference")
    files = upload.contents(folder)
    if not {rivals.MANIFEST, "CivvisRivals.lua"} <= files.keys():
        raise ValueError("missing Workshop manifest or rivals script")
    version = upload.version(files)
    manifest = ET.fromstring(files[rivals.MANIFEST])
    if version < 1 or {node.text for node in manifest.iter("File")} != files.keys() - {rivals.MANIFEST}:
        raise ValueError("approved files and manifest disagree")
    build = rivals.build_id(files)
    if version >= 13 and not files["CivvisRivals.lua"].startswith(f'local build = "{build}"\n'):
        raise ValueError("approved package does not match its build stamp")
    snapshot.mkdir()
    for name, text in files.items():
        (snapshot / name).write_bytes(text.encode())
    return {"build": build, "version": version, "reference": "package"}, digests(snapshot)


def download(folder: Path) -> Path:
    wasm = folder / "civvis.wasm"
    subprocess.run(["curl", "--disable", "--fail", "--silent", "--show-error", "--max-time", "90",
                    "--max-filesize", "134217728", "--output", wasm, upload.SITE], check=True, timeout=100)
    return wasm


def website(wasm: Path, package: Path | None) -> dict:
    command = ["node", upload.PARITY, "--status", wasm]
    if package:
        command.append(package)
    result = subprocess.run(command, stdout=subprocess.PIPE, check=True, timeout=180)
    proof = json.loads(result.stdout)
    if proof.get("wasm_sha256") != hashlib.sha256(wasm.read_bytes()).hexdigest():
        raise ValueError("browser file changed during verification")
    proof["shared_source_match"] = None
    try:
        site = workshop_sources.revision(proof.get("site_commit"))
    except (ValueError, TypeError, subprocess.CalledProcessError):
        proof["source_error"] = "Browser revision or its source files unavailable in this clone"
    else:
        proof["site_shared_sha256"] = site
        if proof.get("shared_sha256"):
            proof["shared_source_match"] = proof["shared_sha256"] == site
    return proof


def steam_delivery(installed: Path) -> dict:
    """Check Steam's installed entry, even when the metadata cache has already advanced."""
    app, item = str(upload.APP), str(upload.ITEM)
    if installed.parts[-3:] != ("content", app, item):
        raise ValueError(f"expected a Steam library path ending in content/{app}/{item}")
    path = installed.parents[2] / f"appworkshop_{app}.acf"
    library = civ6_env.parse_vdf(path.read_text(encoding="utf-8-sig"))["AppWorkshop"]
    if library["appid"] != app:
        raise ValueError("wrong game in Steam library")
    local = library["WorkshopItemsInstalled"][item]
    published = steam_workshop.details([upload.ITEM]).get(upload.ITEM)
    if not published or published["result"] != 1 or published["consumer_app_id"] != upload.APP:
        raise ValueError("Steam did not confirm this Workshop item for Civilization VI")
    here, live = local["manifest"], str(published["manifest"])
    if not all(re.fullmatch(r"[1-9][0-9]*", key) for key in (here, live)):
        raise ValueError("missing or invalid Steam manifest")
    # A description edit can change time_updated without replacing any files.
    size = sum(file.stat().st_size for file in installed.iterdir())
    local_size, live_size = int(local["size"]), int(published["file_size"])
    return {"installed_manifest": here, "published_manifest": live,
            "bytes_on_disk": size, "installed_bytes": local_size, "published_bytes": live_size,
            "matched": here == live and size == local_size == live_size}


def status(approved: Path, installed: Path, site_wasm: Path | None = None, *, public_steam: bool = False,
           companion: Path | None = None, public_companion: bool = False) -> dict:
    if public_companion and companion is None:
        raise ValueError("a public companion check needs a trusted companion release")
    with tempfile.TemporaryDirectory(prefix="workshop-status-") as tmp:
        root = Path(tmp)
        snapshot = root / "content"
        release, wanted = reference(approved, installed, snapshot)
        release.update(files=len(wanted), planner_present=PLANNER in wanted)
        report = {"item": upload.ITEM, "approved": release, "gameplay": "not_checked",
                  "site": upload.SITE if site_wasm is None else "supplied artifact"}
        try:
            actual = digests(installed)
        except (OSError, ValueError) as exc:
            report["installed"] = {"exact": None, "error": str(exc)}
        else:
            report["installed"] = {
                "version": installed_version(installed, actual), "files": len(actual),
                "exact": actual == wanted, "planner_present": PLANNER in actual,
                "missing": sorted(wanted.keys() - actual), "extra": sorted(actual.keys() - wanted),
                "changed": sorted(k for k in actual.keys() & wanted if actual[k] != wanted[k]),
            }
        probe = snapshot if release["version"] >= 13 and PLANNER in wanted and snapshot.is_dir() else None
        comparison = dict.fromkeys(CHECKS)
        report["approved_vs_site"] = comparison
        if not probe:
            comparison["unavailable"] = ("No built-in planner in this release" if PLANNER not in wanted
                                         else "A receipt proves bytes only. Supply the approved content folder.")
        try:
            comparison.update(website(site_wasm or download(root), probe))
        except (OSError, ValueError, subprocess.SubprocessError) as exc:
            comparison["error"] = str(exc)
        report["matched"] = report["installed"]["exact"] is True and probe is not None and (
            all(comparison.get(key) is True for key in CHECKS) and not comparison.get("error"))
        if public_steam:
            try:
                if report["installed"]["exact"] is None:
                    raise ValueError("installed files unavailable")
                report["steam"] = steam_delivery(installed)
            except (OSError, ValueError, KeyError, TypeError, AttributeError) as exc:
                report["steam"] = {"matched": None, "error": str(exc)}
            report["matched"] = report["matched"] and report["steam"]["matched"] is True
        if companion is not None:
            import workshop_delivery
            report["companion"] = workshop_delivery.check(companion, wanted, public=public_companion)
            report["matched"] = report["matched"] and report["companion"]["matched"] is True
        return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("approved", type=Path, help="trusted stage, content directory or upload-BUILD.json")
    parser.add_argument("--installed", type=Path, default=upload.installed(), help="Steam item folder (default macOS)")
    parser.add_argument("--site-wasm", type=Path, help="trusted local copy instead of the public civvis.wasm")
    parser.add_argument("--public-steam", action="store_true",
                        help="also require the installed manifest and size to match the public Steam item")
    parser.add_argument("--companion", type=Path, help="trusted release directory containing archives and workshop-reports")
    parser.add_argument("--public-companion", action="store_true",
                        help="require the public downloads to match the verified companion archives")
    args = parser.parse_args(argv)
    try:
        result = status(args.approved, args.installed, args.site_wasm, public_steam=args.public_steam,
                        companion=args.companion, public_companion=args.public_companion)
    except (OSError, ValueError, ET.ParseError, TypeError, upload.Refused) as exc:
        print(f"Cannot verify approved release. {exc}", file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2))
    return 0 if result["matched"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
