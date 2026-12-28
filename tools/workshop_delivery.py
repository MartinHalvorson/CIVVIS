"""Check public companion asset digests against the archives that passed the release replay.

Only the local release reports and archives are trusted. Read metadata from
GitHub without downloading or executing any program from the public release.
"""
from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import re
import subprocess
import zipfile

from _common import repository_slug
import hotseat_release_gate as gate
import workshop_archive as archive


def verified_archives(root: Path, files: dict[str, str]) -> tuple[str, dict[str, str]]:
    """Bind one replay to the actual Workshop planner, picker, controller and app bytes."""
    reports, assets = root / "workshop-reports", root / "archives"
    reference = archive.read(reports / "reference.json")
    parity = archive.read(reports / "parity.json")
    planner = archive.read(reports / "planner.json")
    pages = {key: value for key, value in files.items() if key.startswith("CivvisPlanner") and key.endswith(".lua")}
    if ("CivvisPlanner.lua" not in pages or pages != planner["sha256"]
            or files["CivvisSetup.sql"] != parity["setup_sha256"]
            or files["CivvisRivals.lua"] != parity["rivals_sha256"]):
        raise ValueError("companion replay belongs to different Workshop files")
    archive.certify(reference, parity, planner)
    revision = reference["revision"]
    # compare checks every ZIP, deployment file, receipt and decision. Preserve
    # the caller's single JSON output and the publisher's checksum file format.
    with contextlib.redirect_stdout(io.StringIO()):
        checksum = archive.compare(assets, revision, reference)
    expected = {path.name: archive.read(path.with_suffix(".json"))["archive"]
                for path in sorted(assets.glob("*.zip"))}
    lines = "".join(f"{value}  {name}\n" for name, value in expected.items())
    if archive.digest(lines.encode()) != checksum:
        raise ValueError("companion receipts changed during verification")
    expected[gate.CHECKSUM_ASSET] = checksum
    return revision, expected


def published_digests() -> dict[str, str]:
    """Reject partial uploads and ambiguous or unavailable release metadata."""
    repo = repository_slug()
    if not repo:
        raise ValueError("cannot identify the companion repository")
    result = subprocess.run(["gh", "release", "view", gate.DEFAULT_TAG, "--repo", repo,
                             "--json", "tagName,isDraft,assets"],
                            capture_output=True, check=True, timeout=60)
    release = json.loads(result.stdout)
    if release["tagName"] != gate.DEFAULT_TAG or release["isDraft"] is not False:
        raise ValueError("missing public companion release")
    digests = {}
    for asset in release["assets"]:
        name = asset["name"]
        digest = asset.get("digest")
        if (not isinstance(name, str) or name in digests or asset.get("state") != "uploaded"
                or not isinstance(digest, str) or not re.fullmatch(r"sha256:[0-9a-f]{64}", digest)):
            raise ValueError("duplicate, incomplete or unverified companion asset")
        digests[name] = digest.removeprefix("sha256:")
    return digests


def check(root: Path, files: dict[str, str], *, public: bool) -> dict:
    """Keep local certification visible when the public assets are stale or unreachable."""
    result = {"verified": False, "matched": None}
    try:
        revision, expected = verified_archives(root, files)
        result.update(verified=True, revision=revision, archives=sorted(expected.keys() - {gate.CHECKSUM_ASSET}),
                      checksum_sha256=expected[gate.CHECKSUM_ASSET])
        if public:
            actual = published_digests()
            result.update(public=True, matched=expected == actual,
                          missing=sorted(expected.keys() - actual.keys()),
                          extra=sorted(actual.keys() - expected.keys()),
                          changed=sorted(k for k in expected.keys() & actual.keys() if actual[k] != expected[k]))
        else:
            result.update(public=False, matched=True)
    except (OSError, ValueError, TypeError, KeyError, AttributeError, zipfile.BadZipFile, subprocess.SubprocessError) as exc:
        result["error"] = str(exc) if not isinstance(exc, subprocess.SubprocessError) else "release query failed"
    return result
