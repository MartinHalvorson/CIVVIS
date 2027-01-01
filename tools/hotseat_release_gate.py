#!/usr/bin/env python3
"""Pre-release and post-release verification gate for the desktop Hot Seat release.

    python3 tools/hotseat_release_gate.py check-secrets [--json] [--local-preflight]
    python3 tools/hotseat_release_gate.py check-drift [--json] [--head REF] [--published-sha SHA]
    python3 tools/hotseat_release_gate.py check-workflow [--json]
    python3 tools/hotseat_release_gate.py audit-release [--json] [--verify-macos-signature]
    python3 tools/hotseat_release_gate.py audit-release --from-dir PATH [--json]
    python3 tools/hotseat_release_gate.py windows-checklist [--format markdown|json|receipt]
    python3 tools/hotseat_release_gate.py windows-checklist --validate-receipt PATH [--json]
    python3 tools/hotseat_release_gate.py gate [--json] [--local-preflight] [--verify-macos-signature]

Exit codes across all commands:
    0  Public-release ready (or drift up-to-date; workflow parity OK; checklist generated; receipt 8/8 PASS)
    1  External prerequisites missing, release drift, workflow mismatch, unsigned archive, or incomplete receipt
    2  Invocation, fixture, environment, or GitHub/git command error

This tool is strictly read-only against GitHub Releases, GitHub Actions secrets,
and git repositories. It never mutates releases, never prints secret values, and
never embeds personal information (repository coordinates come from
`_common.repository_slug()` and displayed links use `_common.source_link()`).
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Mapping, Sequence

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import _common  # noqa: E402
import package_hotseat as pack  # noqa: E402

EXIT_READY = 0
EXIT_NOT_READY = 1
EXIT_ERROR = 2

DEFAULT_TAG = "hotseat"
WORKFLOW_REL_PATH = Path(".github/workflows/hotseat-bundle.yml")
CHECKSUM_ASSET = "SHA256SUMS.txt"
MACOS_ASSET = "civvis-hotseat-macos-arm64.zip"
WINDOWS_X64_ASSET = "civvis-hotseat-windows-x86_64.zip"
WINDOWS_ARM64_ASSET = "civvis-hotseat-windows-arm64.zip"

REQUIRED_ARCHIVE_ASSETS: tuple[str, ...] = (MACOS_ASSET, WINDOWS_X64_ASSET)
OPTIONAL_ARCHIVE_ASSETS: tuple[str, ...] = (WINDOWS_ARM64_ASSET,)
KNOWN_ARCHIVE_ASSETS: tuple[str, ...] = REQUIRED_ARCHIVE_ASSETS + OPTIONAL_ARCHIVE_ASSETS

#: Paths whose commits after the published revision represent desktop Hot Seat /
#: Single Player companion packaging, harness, or control-mod drift.
HOTSEAT_RELEVANT_PATHS: tuple[str, ...] = (
    "tools/package_hotseat.py",
    "tools/workshop_archive.py",
    "tools/civvis_hotseat_app.py",
    "tools/civvis_play_app.py",
    "tools/hotseat_app",
    "tools/civ6_hotseat.py",
    "tools/hotseat_options.py",
    "tools/strategy_roster.py",
    "tools/civ6_env.py",
    "tools/civ6_brain.py",
    "tools/civ6_solo.py",
    "tools/start_with_civ.py",
    "tools/engine_item.py",
    "tools/engine_item",
    "tools/fixtures/hotseat_selfcheck_events.jsonl",
    "tools/civ6_control",
    ".github/workflows/hotseat-bundle.yml",
    # The frozen harness carries these lists and the native civvis_orders
    # executable. A tactics-only change need not change the picker or genome.
    *(path.relative_to(pack.REPO).as_posix() for path in pack.DEPLOY),
    ":(glob)deploy/lane-force-on/*.txt",
    "Cargo.toml", "Cargo.lock", "build.rs",
    "src/strategies.rs",
    *(path for module in (
        "ai", "trade_decider", "mirror", "bin/civvis_orders",
        "game/combat", "game/combat_forecast", "game/movement", "game/pathfinding",
        "game/strength_reach", "game/leader_combat", "game/leader_reach",
    ) for path in (f"src/{module}.rs", f":(glob)src/{module}/**/*.rs")),
    # Keep test fixtures, simulated rivals, unrelated programs and the
    # WebAssembly-only worker out of the desktop release count.
    ":(exclude,glob)src/**/tests/**", ":(exclude,glob)src/**/tests.rs",
    ":(exclude,glob)src/**/*_tests.rs", ":(exclude,glob)src/**/test_*.rs",
    ":(exclude)src/bin/civvis_orders/embedded.rs",
    ":(exclude)src/mirror/embedded_history.rs", ":(exclude)src/mirror/embedded_history",
    ":(exclude)src/mirror/embedded_search.rs",
)

_SHA256_HEX_RE = re.compile(r"^[0-9a-fA-F]{64}$")
_SHA256_LINE_RE = re.compile(r"^([0-9a-fA-F]{64})[ \t]+\*?(.+?)\s*$")
_FULL_SHA_RE = re.compile(r"^[0-9a-fA-F]{40}$")
_HEX_SHA_RE = re.compile(r"^[0-9a-fA-F]{7,40}$")
_BUILT_FROM_RE = re.compile(r"Built from ([0-9a-fA-F]{7,40})(?: by run (\d+))?")
_PR_REF_RE = re.compile(r"^#?(\d+)$")
_SUBJECT_PR_RE = re.compile(r"\(#(\d+)\)\s*$")
_WORKFLOW_SECRET_RE = re.compile(r"\bsecrets\.([A-Z0-9_]+)\b")
_WORKFLOW_ARCHIVE_RE = re.compile(r"\bcivvis-hotseat-[a-z0-9_-]+\.zip\b")

_REPO_EXPR = '$(gh repo view --json nameWithOwner -q .nameWithOwner)'


@dataclass(frozen=True)
class SecretSpec:
    name: str
    platform: str
    group: str
    purpose: str
    setup_command: str


REQUIRED_SECRETS: tuple[SecretSpec, ...] = (
    SecretSpec(
        name="APPLE_DEVELOPER_ID_P12",
        platform="macos",
        group="macos_signing",
        purpose="Base64-encoded .p12 containing the Developer ID Application certificate and private key",
        setup_command=(
            "base64 -i /path/to/developer-id.p12 | tr -d '\\n' | "
            f'gh secret set APPLE_DEVELOPER_ID_P12 -R "{_REPO_EXPR}"'
        ),
    ),
    SecretSpec(
        name="APPLE_DEVELOPER_ID_P12_PASSWORD",
        platform="macos",
        group="macos_signing",
        purpose="Password protecting the exported .p12 certificate bundle",
        setup_command=f'gh secret set APPLE_DEVELOPER_ID_P12_PASSWORD -R "{_REPO_EXPR}"',
    ),
    SecretSpec(
        name="APPLE_NOTARY_KEY_P8",
        platform="macos",
        group="macos_notarization",
        purpose="App Store Connect API .p8 private key text for xcrun notarytool",
        setup_command=(
            f'gh secret set APPLE_NOTARY_KEY_P8 -R "{_REPO_EXPR}" '
            "< /path/to/AuthKey_XXXXXXXXXX.p8"
        ),
    ),
    SecretSpec(
        name="APPLE_NOTARY_KEY_ID",
        platform="macos",
        group="macos_notarization",
        purpose="Key ID for the App Store Connect API key",
        setup_command=f'gh secret set APPLE_NOTARY_KEY_ID -R "{_REPO_EXPR}"',
    ),
    SecretSpec(
        name="APPLE_NOTARY_ISSUER_ID",
        platform="macos",
        group="macos_notarization",
        purpose="Issuer UUID for the App Store Connect API key",
        setup_command=f'gh secret set APPLE_NOTARY_ISSUER_ID -R "{_REPO_EXPR}"',
    ),
    SecretSpec(
        name="WINDOWS_SIGN_COMMAND",
        platform="windows",
        group="windows_signing",
        purpose=(
            "Publisher signing command template with {file} placeholder (run for CIVVIS.exe, "
            "civvis-hotseat.exe, and _internal\\civvis_orders.exe)"
        ),
        setup_command=(
            f'gh secret set WINDOWS_SIGN_COMMAND -R "{_REPO_EXPR}" '
            "# value e.g.: signtool sign /fd SHA256 /tr http://timestamp.digicert.com "
            "/td SHA256 ... {file}"
        ),
    ),
)


@dataclass(frozen=True)
class CriticalFix:
    pr: int
    sha: str
    summary: str


CRITICAL_HOTSEAT_FIXES: tuple[CriticalFix, ...] = (
    CriticalFix(
        pr=9048,
        sha="fc00837bd65fa510f78fe61e9c2295c1925bca5b",
        summary=(
            "Frozen Workshop.txt startup crash fix, macOS/Windows signature verification, "
            "and Windows CRLF/non-admin Mods parity"
        ),
    ),
    CriticalFix(
        pr=9307,
        sha="b95a78e583a435a59e3125aaa707b4c1844b76f6",
        summary="Hot Seat seat-watch crash fix (CivvisControlHeartbeat.lua)",
    ),
    CriticalFix(
        pr=9331,
        sha="95429751ef2b76c3b890bcaa6d8fe486458a5406",
        summary="Hot Seat notification-list memory corruption crash fix (NotificationPanel_Civvis.lua)",
    ),
)


@dataclass(frozen=True)
class WindowsCheckItem:
    index: int
    id: str
    title: str
    commands: tuple[str, ...]
    pass_criteria: str
    evidence_fields: tuple[str, ...]


WINDOWS_RECEIPT_SCHEMA = "civvis.hotseat.windows-verification-receipt.v1"
VALID_RECEIPT_STATUSES = frozenset({"pass", "fail", "pending", "blocked"})
REQUIRED_RECEIPT_ENV_FIELDS: tuple[str, ...] = (
    "windows_version",
    "arch",
    "bundle_sha256",
    "bundle_revision",
    "civ6_version",
    "directx_tested",
    "recorded_at_utc",
)

WINDOWS_CHECKLIST_ITEMS: tuple[WindowsCheckItem, ...] = (
    WindowsCheckItem(
        index=1,
        id="doctor_paths",
        title="Where things are (doctor & Steam/user-folder resolution)",
        commands=(
            r".\civvis-hotseat\civvis-hotseat.exe doctor",
            r".\civvis-hotseat\civvis-hotseat.exe doctor --json > doctor-dx11.json",
        ),
        pass_criteria=(
            "Resolves Steam install (including any secondary Steam library), confirms UTF-8 mode is on, "
            "reports AppOptions.txt and Logs under %LOCALAPPDATA%\\Firaxis Games\\Sid Meier's Civilization VI "
            "and Mods/Mods.sqlite under Documents\\My Games\\Sid Meier's Civilization VI (or OneDrive copy), "
            "and reports signing status cleanly."
        ),
        evidence_fields=("install_dir", "user_dir", "log_file", "mods_dir", "signing_state"),
    ),
    WindowsCheckItem(
        index=2,
        id="non_admin_mod_install",
        title="Non-admin mod install (DLC vs user Mods fallback)",
        commands=(
            r".\civvis-hotseat\civvis-hotseat.exe --manual-lobby",
        ),
        pass_criteria=(
            "Run from a standard (non-admin) Windows account with Steam under Program Files (x86) and Civ VI closed: "
            "either writes <install>\\DLC\\CivvisControl cleanly or falls back automatically to "
            "Documents\\My Games\\Sid Meier's Civilization VI\\Mods\\CivvisControl with zero UAC prompt, "
            "zero osascript/Finder calls, and no duplicate CivvisControl copy across DLC and Mods."
        ),
        evidence_fields=("dlc_writable", "chosen_mod_dir", "admin_prompt_shown"),
    ),
    WindowsCheckItem(
        index=3,
        id="automation_log_crlf",
        title="Mod discovery & Automation.log CRLF/LF relay",
        commands=(
            r'''findstr CIVVISJSON "%LOCALAPPDATA%\Firaxis Games\Sid Meier's Civilization VI\Logs\Automation.log"''',
            (
                r'''powershell -NoProfile -Command "$p = Join-Path $env:LOCALAPPDATA '''
                r'''\"Firaxis Games\Sid Meier's Civilization VI\Logs\Automation.log\"; '''
                r'''$s = [IO.File]::ReadAllText($p); '''
                r'''if ($s.Contains(\"`r`n\")) { 'CRLF' } else { 'LF' }"'''
            ),
        ),
        pass_criteria=(
            "Launch Civ VI into a Hot Seat game with at least one Human seat after seat 0; "
            'Automation.log contains a CIVVISJSON "kind":"loaded" record (proving Civ VI scanned the installed folder), '
            "line ending style (CRLF vs LF) is recorded, and seat events.jsonl has no duplicated or offset-drifted lines."
        ),
        evidence_fields=("mod_location_loaded", "line_endings", "loaded_event_seen"),
    ),
    WindowsCheckItem(
        index=4,
        id="sqlite_attach_orders",
        title="SQLite ATTACH live orders channel (default runs folder)",
        commands=(
            r'findstr /C:"orders_channel" /C:"orders_source" "%USERPROFILE%\civvis-civ6-runs\hotseat\<tag>\<tag>-p1\events.jsonl"',
            r"python tools\civ6_control\probe_channel.py --report <seat-run-dir>  # optional from checkout",
        ),
        pass_criteria=(
            'In seat 1 events.jsonl, orders_channel records "attached": true with a forward-slash SQLite path '
            'and turn events record "orders_source": "civvis" (never "fallback").'
        ),
        evidence_fields=("run_tag", "orders_channel_attached", "orders_source"),
    ),
    WindowsCheckItem(
        index=5,
        id="sqlite_attach_spaces",
        title="SQLite ATTACH path quoting with spaces (C:\\Temp\\civvis runs)",
        commands=(
            r'set "CIVVIS_HOTSEAT_RUNS=C:\Temp\civvis runs" && .\civvis-hotseat\civvis-hotseat.exe doctor',
            r'set "CIVVIS_HOTSEAT_RUNS=C:\Temp\civvis runs" && .\civvis-hotseat\civvis-hotseat.exe --manual-lobby',
            r'findstr /C:"orders_channel" /C:"orders_source" "C:\Temp\civvis runs\hotseat\<tag>\<tag>-p1\events.jsonl"',
        ),
        pass_criteria=(
            'With CIVVIS_HOTSEAT_RUNS set to C:\\Temp\\civvis runs, doctor reports orders_db_path_ok=true '
            'and a live Hot Seat turn records "attached": true and "orders_source": "civvis".'
        ),
        evidence_fields=("runs_root", "orders_channel_attached", "orders_source"),
    ),
    WindowsCheckItem(
        index=6,
        id="dx11_dx12_detection",
        title="DirectX 11 and DirectX 12 process detection",
        commands=(
            r".\civvis-hotseat\civvis-hotseat.exe doctor --json  # while Civ VI DX11 is at main menu",
            r".\civvis-hotseat\civvis-hotseat.exe doctor --json  # while Civ VI DX12 is at main menu",
        ),
        pass_criteria=(
            "Under DX11, doctor reports game_running=true with CivilizationVI.exe in game_processes. "
            "Under DX12, doctor reports game_running=true with CivilizationVI_DX12.exe in game_processes."
        ),
        evidence_fields=("dx11_detected_exe", "dx12_detected_exe"),
    ),
    WindowsCheckItem(
        index=7,
        id="hotseat_turns_and_cover",
        title="Live Hot Seat menus, cover, hand-over, and turns past Turn 11",
        commands=(
            r".\civvis-hotseat\CIVVIS.exe  # or .\civvis-hotseat\civvis-hotseat.exe --manual-lobby --front-lobby",
            r'findstr /C:"hotseat_seat" "%USERPROFILE%\civvis-civ6-runs\hotseat\<tag>\hotseat.log"',
        ),
        pass_criteria=(
            "Native x86-64 Windows Hot Seat game plays past Turn 11 (verifying beyond the prior 10-11 turn ARM64 run): "
            "staging-room instructions match, hand-over presses automatically, cover hides CIVVIS turns cleanly, "
            'CIVVIS seats end their own turns without crashing, and hotseat_seat events record "applied": true.'
        ),
        evidence_fields=("max_turn_reached", "seats_applied", "crashes_observed"),
    ),
    WindowsCheckItem(
        index=8,
        id="stop_and_ctrl_c",
        title="Clean shutdown via --stop and Ctrl-C with game-lock recovery",
        commands=(
            r".\civvis-hotseat\civvis-hotseat.exe --stop",
            r".\civvis-hotseat\civvis-hotseat.exe --status",
            r".\civvis-hotseat\civvis-hotseat.exe --manual-lobby  # confirm clean restart with no stale lock",
        ),
        pass_criteria=(
            "Both --stop from a second terminal and Ctrl-C in the harness terminal exit cleanly while Civ VI remains open: "
            "all civ6_brain.py workers terminate, --status reports not running, and a fresh --manual-lobby starts "
            "without a stale game-lock error."
        ),
        evidence_fields=("stop_command_clean", "ctrl_c_clean", "civ6_stayed_open", "restart_clean"),
    ),
)


class GateError(RuntimeError):
    """Raised on operational, CLI, or fixture errors (mapped to exit code 2)."""


def _resolve_repo(repo: str | None, repo_root: Path) -> str:
    if repo:
        return repo.strip()
    slug = _common.repository_slug(repo_root)
    if not slug:
        raise GateError(
            "could not determine GitHub repository slug (pass --repo OWNER/REPO "
            "or run inside a clone with a GitHub origin remote)"
        )
    return slug


def _require_tool(name: str, which: Callable[[str], str | None]) -> str:
    found = which(name)
    if not found:
        raise GateError(f"required tool not found on PATH: {name}")
    return found


def _run_checked(
    cmd: Sequence[str],
    *,
    run: Callable[..., Any],
    cwd: Path | None = None,
    timeout: int = 60,
    context: str,
) -> str:
    try:
        proc = run(list(cmd), capture_output=True, text=True, cwd=cwd, timeout=timeout)
    except (OSError, subprocess.SubprocessError) as err:
        raise GateError(f"{context}: {err}") from err
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or "").strip() or f"exit {proc.returncode}"
        raise GateError(f"{context} failed: {detail}")
    return proc.stdout or ""


def _safe_url(url: str | None, repo_root: Path, repo: str | None = None) -> str | None:
    if not url:
        return url
    linked = _common.source_link(url, root=repo_root)
    if linked != url:
        return linked
    if repo:
        prefix = f"https://github.com/{repo}"
        if url.lower().startswith(prefix.lower()):
            return _common.SOURCE_URL + url[len(prefix):]
    return url


# ------------------------------------------------------------------ check-secrets


def fetch_github_secrets(
    repo: str,
    *,
    run: Callable[..., Any] = subprocess.run,
    which: Callable[[str], str | None] = shutil.which,
) -> list[dict[str, Any]]:
    """Query GitHub Actions repository secret metadata (names & updated timestamps only)."""
    _require_tool("gh", which)
    raw = _run_checked(
        ["gh", "secret", "list", "-R", repo, "--json", "name,updatedAt"],
        run=run,
        context=f"gh secret list -R {repo}",
    )
    try:
        parsed = json.loads(raw)
    except ValueError as err:
        raise GateError(f"gh secret list returned invalid JSON: {err}") from err
    if not isinstance(parsed, list):
        raise GateError("gh secret list returned unexpected non-list JSON")
    return [entry for entry in parsed if isinstance(entry, dict) and entry.get("name")]


def check_secrets(
    *,
    repo: str | None = None,
    repo_root: Path | None = None,
    secrets_list: Sequence[Mapping[str, Any]] | None = None,
    secrets_json_path: Path | None = None,
    include_local_preflight: bool = False,
    run: Callable[..., Any] = subprocess.run,
    which: Callable[[str], str | None] = shutil.which,
    environ: Mapping[str, str] | None = None,
    system: str | None = None,
) -> dict[str, Any]:
    """Audit which of the 6 publisher signing secrets are configured vs missing."""
    root = repo_root or _common.repo_root()
    source: str
    entries: list[dict[str, Any]]
    if secrets_list is not None:
        source = "injected"
        entries = [dict(item) for item in secrets_list]
    elif secrets_json_path is not None:
        source = str(secrets_json_path)
        try:
            parsed = json.loads(secrets_json_path.read_text(encoding="utf-8"))
        except (OSError, ValueError) as err:
            raise GateError(f"failed to read secrets JSON {secrets_json_path}: {err}") from err
        if not isinstance(parsed, list):
            raise GateError(f"secrets JSON {secrets_json_path} must be a JSON array")
        entries = [dict(item) for item in parsed if isinstance(item, dict)]
    else:
        slug = _resolve_repo(repo, root)
        source = "github_actions"
        entries = fetch_github_secrets(slug, run=run, which=which)

    present_by_name: dict[str, str | None] = {}
    for entry in entries:
        name = str(entry.get("name") or "").strip()
        if name:
            updated = entry.get("updatedAt") or entry.get("updated_at")
            present_by_name[name] = str(updated) if updated else None

    required_names = {spec.name for spec in REQUIRED_SECRETS}
    configured: list[dict[str, Any]] = []
    missing: list[dict[str, Any]] = []
    groups: dict[str, list[bool]] = {
        "macos_signing": [],
        "macos_notarization": [],
        "windows_signing": [],
    }

    for spec in REQUIRED_SECRETS:
        is_present = spec.name in present_by_name
        groups[spec.group].append(is_present)
        row = {
            "name": spec.name,
            "platform": spec.platform,
            "group": spec.group,
            "purpose": spec.purpose,
            "configured": is_present,
            "updated_at": present_by_name.get(spec.name),
        }
        if is_present:
            configured.append(row)
        else:
            row["setup_command"] = spec.setup_command
            missing.append(row)

    macos_signing_ready = all(groups["macos_signing"])
    macos_notarization_ready = macos_signing_ready and all(groups["macos_notarization"])
    windows_signing_ready = all(groups["windows_signing"])
    ready = len(missing) == 0

    setup_commands = [item["setup_command"] for item in missing]
    next_workflow_commands = [
        f'gh workflow run hotseat-bundle.yml -R "{_REPO_EXPR}" -f release=draft',
        f'gh workflow run hotseat-bundle.yml -R "{_REPO_EXPR}" -f release=publish',
    ]

    blockers: list[str] = []
    if missing:
        names_csv = ", ".join(item["name"] for item in missing)
        blockers.append(
            f"{len(missing)} of {len(REQUIRED_SECRETS)} publisher signing secrets missing: {names_csv}"
        )

    report: dict[str, Any] = {
        "check": "check-secrets",
        "source": source,
        "ok": ready,
        "public_release_ready": ready,
        "required_total": len(REQUIRED_SECRETS),
        "configured_count": len(configured),
        "missing_count": len(missing),
        "other_repository_secrets_count": len(
            [name for name in present_by_name if name not in required_names]
        ),
        "macos_signing_ready": macos_signing_ready,
        "macos_notarization_ready": macos_notarization_ready,
        "windows_signing_ready": windows_signing_ready,
        "configured": configured,
        "missing": missing,
        "setup_commands": setup_commands,
        "next_workflow_commands": next_workflow_commands,
        "blockers": blockers,
    }
    if include_local_preflight:
        report["local_preflight"] = pack.signing_preflight(
            environ=environ,
            system=sys.platform if system is None else system,
            which=which,
            run=run,
        )
    return report


# ------------------------------------------------------------------ audit-release


def parse_sha256sums(text: str) -> tuple[dict[str, str], list[str]]:
    """Parse a `SHA256SUMS.txt` file into `{filename: lowercase_sha256}` and errors."""
    entries: dict[str, str] = {}
    errors: list[str] = []
    for lineno, raw in enumerate(text.splitlines(), start=1):
        line = raw.strip()
        if not line:
            continue
        match = _SHA256_LINE_RE.match(line)
        if not match:
            errors.append(f"SHA256SUMS.txt:{lineno}: malformed checksum line")
            continue
        digest = match.group(1).lower()
        name = match.group(2).strip()
        if name.startswith("./"):
            name = name[2:]
        if name in entries:
            errors.append(f"SHA256SUMS.txt:{lineno}: duplicate entry for {name}")
            continue
        entries[name] = digest
    if not entries and not errors:
        errors.append("SHA256SUMS.txt is empty")
    return entries, errors


def parse_release_notes(body: str) -> dict[str, Any]:
    """Extract workflow-written revision and signing claims from release notes."""
    text = body or ""
    match = _BUILT_FROM_RE.search(text)
    built_sha = match.group(1).lower() if match else None
    run_id = match.group(2) if match else None

    lower = text.lower()
    macos_signed_claimed: bool | None = None
    if "macos: signed with a developer id and notarized by apple" in lower:
        macos_signed_claimed = True
    elif "macos: not signed with a developer id" in lower:
        macos_signed_claimed = False

    windows_signed_claimed: bool | None = None
    if "windows: signed." in lower:
        windows_signed_claimed = True
    elif "windows: not signed" in lower:
        windows_signed_claimed = False

    windows_arm64_noted = "civvis-hotseat-windows-arm64.zip" in text
    return {
        "built_from_sha": built_sha,
        "workflow_run_id": run_id,
        "macos_notarized_claimed": macos_signed_claimed,
        "windows_signed_claimed": windows_signed_claimed,
        "windows_arm64_noted": windows_arm64_noted,
    }


def _normalize_release_payload(raw: Mapping[str, Any], repo_root: Path, repo: str | None) -> dict[str, Any]:
    """Normalize either GitHub REST API JSON or `gh release view --json` output."""
    tag = str(raw.get("tag_name") or raw.get("tagName") or "")
    name = str(raw.get("name") or "")
    is_draft = bool(raw.get("draft") if "draft" in raw else raw.get("isDraft", False))
    is_prerelease = bool(
        raw.get("prerelease") if "prerelease" in raw else raw.get("isPrerelease", False)
    )
    target_commitish = str(raw.get("target_commitish") or raw.get("targetCommitish") or "").strip()
    published_at = raw.get("published_at") or raw.get("publishedAt")
    created_at = raw.get("created_at") or raw.get("createdAt")
    body = str(raw.get("body") or "")
    raw_url = raw.get("html_url") or raw.get("url")
    safe_url = _safe_url(str(raw_url) if raw_url else None, repo_root, repo=repo)

    assets: dict[str, dict[str, Any]] = {}
    for item in raw.get("assets") or ():
        if not isinstance(item, Mapping):
            continue
        asset_name = str(item.get("name") or "").strip()
        if not asset_name:
            continue
        digest_raw = item.get("digest")
        sha256_hex: str | None = None
        if isinstance(digest_raw, str):
            trimmed = digest_raw.strip()
            if trimmed.lower().startswith("sha256:"):
                candidate = trimmed.split(":", 1)[1].strip()
                if _SHA256_HEX_RE.match(candidate):
                    sha256_hex = candidate.lower()
            elif _SHA256_HEX_RE.match(trimmed):
                sha256_hex = trimmed.lower()
        assets[asset_name] = {
            "name": asset_name,
            "size": int(item.get("size") or 0),
            "updated_at": item.get("updated_at") or item.get("updatedAt"),
            "sha256": sha256_hex,
        }

    return {
        "tag": tag,
        "name": name,
        "is_draft": is_draft,
        "is_prerelease": is_prerelease,
        "target_commitish": target_commitish,
        "published_at": published_at,
        "created_at": created_at,
        "url": safe_url,
        "body": body,
        "assets": assets,
    }


def _git_output(
    args: Sequence[str],
    *,
    cwd: Path,
    run: Callable[..., Any],
) -> subprocess.CompletedProcess[str]:
    try:
        return run(["git", "-C", str(cwd), *args], capture_output=True, encoding="utf-8", timeout=30)
    except (OSError, subprocess.SubprocessError) as err:
        raise GateError(f"git {' '.join(args)} failed: {err}") from err


def _resolve_custom_fix(
    spec: str,
    *,
    head_sha: str,
    cwd: Path,
    run: Callable[..., Any],
) -> CriticalFix:
    trimmed = spec.strip()
    pr_match = _PR_REF_RE.match(trimmed)
    if pr_match:
        pr_num = int(pr_match.group(1))
        res = _git_output(
            ["log", "-n", "1", "--format=%H%x09%s", f"--grep=(#{pr_num})", head_sha],
            cwd=cwd,
            run=run,
        )
        line = (res.stdout or "").strip()
        if res.returncode == 0 and "\t" in line:
            sha, subject = line.split("\t", 1)
            return CriticalFix(pr=pr_num, sha=sha.strip(), summary=_common.public_text(subject.strip()))
        return CriticalFix(pr=pr_num, sha="", summary=f"PR #{pr_num} (not found in {head_sha[:10]})")
    if _HEX_SHA_RE.match(trimmed):
        res = _git_output(["rev-parse", f"{trimmed}^{{commit}}"], cwd=cwd, run=run)
        full = (res.stdout or "").strip() if res.returncode == 0 else trimmed
        subj = _git_output(["show", "-s", "--format=%s", full], cwd=cwd, run=run)
        summary = _common.public_text((subj.stdout or "").strip()) or f"commit {trimmed}"
        return CriticalFix(pr=0, sha=full, summary=summary)
    raise GateError(f"invalid --require-fix specifier (expected PR number or commit SHA): {spec!r}")


def _latest_asset_updated_at(assets: Mapping[str, Mapping[str, Any]]) -> str | None:
    stamps = [
        str(info["updated_at"]).strip()
        for info in assets.values()
        if isinstance(info, Mapping) and info.get("updated_at")
    ]
    return max(stamps) if stamps else None


def _path_covered_by_hotseat_scope(path: str, scope: Sequence[str] = HOTSEAT_RELEVANT_PATHS) -> bool:
    norm = path.strip().lstrip("./")
    if norm.endswith("/**"):
        norm = norm[:-3]
    norm = norm.rstrip("/")
    for entry in scope:
        base = entry.strip().lstrip("./").rstrip("/")
        if norm == base or norm.startswith(base + "/"):
            return True
    return False


def _extract_workflow_pr_paths(workflow_text: str) -> list[str]:
    """Extract path filters listed under `on.pull_request.paths`."""
    lines = workflow_text.splitlines()
    in_pr = False
    in_paths = False
    pr_indent = 0
    paths_indent = 0
    found: list[str] = []
    for raw in lines:
        stripped = raw.strip()
        if not stripped or stripped.startswith("#"):
            continue
        indent = len(raw) - len(raw.lstrip(" "))
        if not in_pr:
            if stripped == "pull_request:":
                in_pr = True
                pr_indent = indent
            continue
        if indent <= pr_indent:
            break
        if not in_paths:
            if stripped == "paths:":
                in_paths = True
                paths_indent = indent
            continue
        if indent <= paths_indent:
            break
        if stripped.startswith("- "):
            item = stripped[2:].strip().strip("'\"")
            if item:
                found.append(item)
    return found


def check_workflow_parity(
    *,
    workflow_path: Path | None = None,
    repo_root: Path | None = None,
) -> dict[str, Any]:
    """Verify `.github/workflows/hotseat-bundle.yml` matches this release gate 1-to-1."""
    root = repo_root or _common.repo_root()
    wf_path = workflow_path or (root / WORKFLOW_REL_PATH)
    if not wf_path.is_file():
        raise GateError(f"Hot Seat release workflow not found: {wf_path}")
    text = wf_path.read_text(encoding="utf-8")

    # 1. Secret names 1-to-1 parity.
    workflow_secrets = sorted(set(_WORKFLOW_SECRET_RE.findall(text)))
    gate_secrets = sorted(spec.name for spec in REQUIRED_SECRETS)
    secrets_missing_from_workflow = sorted(set(gate_secrets) - set(workflow_secrets))
    secrets_missing_from_gate = sorted(set(workflow_secrets) - set(gate_secrets))
    secret_errors: list[str] = []
    if secrets_missing_from_workflow:
        secret_errors.append(
            "workflow is missing gate secret(s): " + ", ".join(secrets_missing_from_workflow)
        )
    if secrets_missing_from_gate:
        secret_errors.append(
            "release gate is missing workflow secret(s): " + ", ".join(secrets_missing_from_gate)
        )

    # 2. Archive and checksum asset 1-to-1 parity.
    workflow_archives = sorted(set(_WORKFLOW_ARCHIVE_RE.findall(text)))
    gate_archives = sorted(KNOWN_ARCHIVE_ASSETS)
    archives_missing_from_workflow = sorted(set(gate_archives) - set(workflow_archives))
    archives_missing_from_gate = sorted(set(workflow_archives) - set(gate_archives))
    checksum_referenced = CHECKSUM_ASSET in text and f"sha256sum -c {CHECKSUM_ASSET}" in text
    tag_matches = bool(re.search(rf"(?m)^\s*TAG:\s*{re.escape(DEFAULT_TAG)}\s*$", text))
    asset_errors: list[str] = []
    if archives_missing_from_workflow:
        asset_errors.append(
            "workflow is missing gate archive asset(s): " + ", ".join(archives_missing_from_workflow)
        )
    if archives_missing_from_gate:
        asset_errors.append(
            "release gate is missing workflow archive asset(s): "
            + ", ".join(archives_missing_from_gate)
        )
    if not checksum_referenced:
        asset_errors.append(
            f"workflow does not generate and verify {CHECKSUM_ASSET} with sha256sum -c"
        )
    if not tag_matches:
        asset_errors.append(f"workflow TAG does not match gate DEFAULT_TAG ({DEFAULT_TAG!r})")

    # 3. Permissions & prerelease/not-latest release guards.
    top_section, _, jobs_section = text.partition("\njobs:")
    top_perm_match = re.search(
        r"(?ms)^permissions:\s*\n((?:[ \t]+[^\n]*\n?)+)", top_section
    )
    top_perm_block = top_perm_match.group(1) if top_perm_match else ""
    top_contents_read_only = (
        bool(re.search(r"(?m)^\s*contents:\s*read\s*$", top_perm_block))
        and not bool(re.search(r"(?m)^\s*contents:\s*write\s*$", top_perm_block))
    )

    _, rel_sep, release_job_section = jobs_section.partition("\n  hotseat-release:")
    has_release_job = bool(rel_sep)
    release_job_writes_contents = bool(
        re.search(r"(?ms)^\s+permissions:\s*\n(?:\s+[^\n]*\n)*?\s+contents:\s*write\b", release_job_section)
    )
    release_job_dispatch_only = (
        "github.event_name == 'workflow_dispatch'" in release_job_section
        and "inputs.release != 'none'" in release_job_section
    )
    release_edit_guarded = bool(
        re.search(r"gh release edit\b[^\n]*--prerelease[^\n]*--latest=false", release_job_section)
    )
    release_create_guarded = bool(
        re.search(
            r"gh release create\b[^\n]*\\\n\s*[^\n]*--prerelease[^\n]*--latest=false"
            r"|gh release create\b[^\n]*--prerelease[^\n]*--latest=false",
            release_job_section,
        )
    )
    signature_verify_wired = (
        "--verify-signature CIVVIS.app" in jobs_section
        and "--verify-signature civvis-hotseat" in jobs_section
        and "Get-AuthenticodeSignature" in jobs_section
    )

    guard_errors: list[str] = []
    if not top_contents_read_only:
        guard_errors.append("workflow top-level permissions must be strictly `contents: read`")
    if not has_release_job:
        guard_errors.append("workflow is missing `hotseat-release` job")
    else:
        if not release_job_writes_contents:
            guard_errors.append("`hotseat-release` job must declare `permissions: contents: write`")
        if not release_job_dispatch_only:
            guard_errors.append(
                "`hotseat-release` job must gate on `workflow_dispatch` and `inputs.release != 'none'`"
            )
        if not (release_edit_guarded and release_create_guarded):
            guard_errors.append(
                "`hotseat-release` must pass `--prerelease --latest=false` on both `gh release create` and `gh release edit`"
            )
    before_upload = release_job_section.partition("gh release upload")[0]
    if not ("tools/workshop_archive.py capture" in jobs_section
            and "tools/workshop_archive.py reference" in jobs_section
            and "tools/workshop_archive.py compare" in jobs_section
            and "needs: archive-parity" in release_job_section
            and "needs.archive-parity.outputs.verified" in before_upload
            and '"$VERIFIED  archives/SHA256SUMS.txt" | sha256sum -c -' in before_upload):
        guard_errors.append("release must verify the exact archives against the certified planner")
    if not signature_verify_wired:
        guard_errors.append(
            "workflow must invoke `package_hotseat.py --verify-signature` (macOS & Windows) and `Get-AuthenticodeSignature`"
        )

    # 4. PR runtime trigger path parity with HOTSEAT_RELEVANT_PATHS.
    workflow_pr_paths = _extract_workflow_pr_paths(top_section)
    runtime_pr_paths = [
        p for p in workflow_pr_paths if not Path(p.rstrip("/*")).name.startswith("test_")
    ]
    uncovered_runtime_paths = [
        p for p in runtime_pr_paths if not _path_covered_by_hotseat_scope(p)
    ]
    pr_path_errors: list[str] = []
    if not workflow_pr_paths:
        pr_path_errors.append("workflow `on.pull_request.paths` list could not be parsed or is empty")
    if uncovered_runtime_paths:
        pr_path_errors.append(
            "HOTSEAT_RELEVANT_PATHS is missing workflow PR runtime path(s): "
            + ", ".join(uncovered_runtime_paths)
        )

    blockers = secret_errors + asset_errors + guard_errors + pr_path_errors
    ok = not blockers
    rel_label = str(WORKFLOW_REL_PATH)
    try:
        rel_label = str(wf_path.resolve().relative_to(root.resolve()))
    except ValueError:
        rel_label = wf_path.name

    return {
        "check": "check-workflow",
        "workflow": rel_label,
        "ok": ok,
        "secrets": {
            "ok": not secret_errors,
            "workflow_secrets": workflow_secrets,
            "gate_secrets": gate_secrets,
            "missing_from_workflow": secrets_missing_from_workflow,
            "missing_from_gate": secrets_missing_from_gate,
            "errors": secret_errors,
        },
        "assets": {
            "ok": not asset_errors,
            "workflow_archives": workflow_archives,
            "gate_archives": gate_archives,
            "missing_from_workflow": archives_missing_from_workflow,
            "missing_from_gate": archives_missing_from_gate,
            "checksum_verified": checksum_referenced,
            "tag_matches": tag_matches,
            "errors": asset_errors,
        },
        "permissions_and_guards": {
            "ok": not guard_errors,
            "top_level_contents_read_only": top_contents_read_only,
            "release_job_present": has_release_job,
            "release_job_contents_write": release_job_writes_contents,
            "release_job_dispatch_only": release_job_dispatch_only,
            "release_edit_prerelease_not_latest": release_edit_guarded,
            "release_create_prerelease_not_latest": release_create_guarded,
            "signature_verification_wired": signature_verify_wired,
            "errors": guard_errors,
        },
        "pr_paths": {
            "ok": not pr_path_errors,
            "workflow_pr_paths": workflow_pr_paths,
            "runtime_pr_paths": runtime_pr_paths,
            "uncovered_runtime_paths": uncovered_runtime_paths,
            "errors": pr_path_errors,
        },
        "blockers": blockers,
    }


def _drift_paths(published: str, head: str, repo_root: Path, run: Callable) -> tuple[str, ...]:
    """Ignore report-only screen rotations in an otherwise identical Rust registry."""
    registry = "src/ai/advanced/genes.rs"
    # The registry and DEPLOYMENT_GENOME, including all operator settings,
    # are compiled into the worker. Only the two measurement arrays are
    # reporting data. Unknown formats and file additions/deletions count.
    bodies = []
    for revision in (published, head):
        result = _git_output(["show", f"{revision}:{registry}"], cwd=repo_root, run=run)
        if result.returncode:
            return HOTSEAT_RELEVANT_PATHS
        body, count = re.subn(
            r"(?ms)^(pub\(super\) const (?:BATCH_COLUMNS|VERDICTS): [^\n]+ = &\[\n).*?^\];$",
            r"\1];", result.stdout,
        )
        if count != 2:
            return HOTSEAT_RELEVANT_PATHS
        bodies.append(body)
    if bodies[0] == bodies[1]:
        return (*HOTSEAT_RELEVANT_PATHS, f":(exclude){registry}")
    return HOTSEAT_RELEVANT_PATHS


def audit_revision_freshness(
    published_sha: str | None,
    *,
    head_ref: str = "main",
    repo_root: Path,
    critical_fixes: Sequence[CriticalFix] = CRITICAL_HOTSEAT_FIXES,
    extra_fixes: Sequence[str] = (),
    max_commits: int = 25,
    run: Callable[..., Any] = subprocess.run,
) -> dict[str, Any]:
    """Compare the published release revision against `head_ref` and critical Hot Seat fixes."""
    errors: list[str] = []
    if not published_sha:
        return {
            "ok": False,
            "drift_status": "unknown",
            "published_sha": None,
            "head_ref": head_ref,
            "head_sha": None,
            "merge_base_sha": None,
            "published_commit_known": False,
            "published_is_ancestor_of_head": False,
            "commits_behind": None,
            "commits_ahead": None,
            "hotseat_commits_behind": None,
            "unshipped_hotseat_commits": [],
            "unshipped_hotseat_commits_truncated": 0,
            "recent_hotseat_commits": [],
            "critical_fixes": [],
            "missing_critical_fixes": [],
            "errors": ["published release does not declare a commit revision"],
        }

    head_res = _git_output(["rev-parse", f"{head_ref}^{{commit}}"], cwd=repo_root, run=run)
    resolved_ref = head_ref
    if head_res.returncode != 0 and head_ref == "main":
        head_res = _git_output(["rev-parse", "HEAD^{commit}"], cwd=repo_root, run=run)
        resolved_ref = "HEAD"
    if head_res.returncode != 0:
        raise GateError(f"could not resolve git ref {head_ref!r} in {repo_root}")
    head_sha = (head_res.stdout or "").strip()

    pub_res = _git_output(["rev-parse", f"{published_sha}^{{commit}}"], cwd=repo_root, run=run)
    published_known = pub_res.returncode == 0
    full_published = (pub_res.stdout or "").strip() if published_known else published_sha

    if not published_known:
        errors.append(
            f"published revision {published_sha} is not present in local git history (fetch origin/main?)"
        )
        return {
            "ok": False,
            "drift_status": "unknown",
            "published_sha": published_sha,
            "head_ref": resolved_ref,
            "head_sha": head_sha,
            "merge_base_sha": None,
            "published_commit_known": False,
            "published_is_ancestor_of_head": False,
            "commits_behind": None,
            "commits_ahead": None,
            "hotseat_commits_behind": None,
            "unshipped_hotseat_commits": [],
            "unshipped_hotseat_commits_truncated": 0,
            "recent_hotseat_commits": [],
            "critical_fixes": [],
            "missing_critical_fixes": [],
            "errors": errors,
        }

    pub_date_res = _git_output(
        ["show", "-s", "--format=%cI", full_published], cwd=repo_root, run=run
    )
    published_commit_date = (pub_date_res.stdout or "").strip() or None

    anc_res = _git_output(
        ["merge-base", "--is-ancestor", full_published, head_sha], cwd=repo_root, run=run
    )
    is_ancestor = anc_res.returncode == 0

    mb_res = _git_output(["merge-base", full_published, head_sha], cwd=repo_root, run=run)
    merge_base_sha = (mb_res.stdout or "").strip() if mb_res.returncode == 0 else None

    commits_behind: int | None = None
    commits_ahead: int | None = None
    hotseat_behind: int | None = None
    unshipped_hotseat: list[dict[str, Any]] = []
    recent_hotseat: list[str] = []

    cnt_res = _git_output(
        ["rev-list", "--count", f"{full_published}..{head_sha}"], cwd=repo_root, run=run
    )
    if cnt_res.returncode == 0 and (cnt_res.stdout or "").strip().isdigit():
        commits_behind = int(cnt_res.stdout.strip())

    ahead_res = _git_output(
        ["rev-list", "--count", f"{head_sha}..{full_published}"], cwd=repo_root, run=run
    )
    if ahead_res.returncode == 0 and (ahead_res.stdout or "").strip().isdigit():
        commits_ahead = int(ahead_res.stdout.strip())

    paths = _drift_paths(full_published, head_sha, repo_root, run)
    hs_res = _git_output(
        ["rev-list", "--count", f"{full_published}..{head_sha}", "--", *paths],
        cwd=repo_root,
        run=run,
    )
    if hs_res.returncode != 0 or not (hs_res.stdout or "").strip().isdigit():
        raise GateError("could not count unshipped companion changes")
    hotseat_behind = int(hs_res.stdout.strip())

    limit = max(1, int(max_commits))
    log_res = _git_output(
        [
            "log",
            "-n",
            str(limit),
            "--format=%H%x1f%cI%x1f%s",
            f"{full_published}..{head_sha}",
            "--",
            *paths,
        ],
        cwd=repo_root,
        run=run,
    )
    if log_res.returncode == 0:
        for line in (log_res.stdout or "").splitlines():
            parts = line.split("\x1f", 2)
            if len(parts) != 3:
                continue
            c_sha, c_date, c_subj = parts[0].strip(), parts[1].strip(), _common.public_text(parts[2].strip())
            pr_match = _SUBJECT_PR_RE.search(c_subj)
            unshipped_hotseat.append(
                {
                    "sha": c_sha,
                    "short_sha": c_sha[:10],
                    "pr": int(pr_match.group(1)) if pr_match else None,
                    "committed_at": c_date or None,
                    "subject": c_subj,
                }
            )
        recent_hotseat = [f"{item['short_sha']} {item['subject']}" for item in unshipped_hotseat[:10]]

    if not is_ancestor:
        extra = ""
        if commits_ahead is not None and merge_base_sha:
            extra = f" ({commits_ahead} commit(s) ahead of merge-base {merge_base_sha[:10]})"
        errors.append(
            f"published revision {full_published[:10]} is not an ancestor of {resolved_ref} "
            f"({head_sha[:10]}){extra}"
        )

    all_fixes: list[CriticalFix] = list(critical_fixes)
    for spec in extra_fixes:
        all_fixes.append(_resolve_custom_fix(spec, head_sha=head_sha, cwd=repo_root, run=run))

    fix_reports: list[dict[str, Any]] = []
    missing_fixes: list[dict[str, Any]] = []
    for fix in all_fixes:
        fix_sha = fix.sha
        fix_in_head = False
        fix_in_published = False
        if fix_sha:
            in_head_res = _git_output(
                ["merge-base", "--is-ancestor", fix_sha, head_sha], cwd=repo_root, run=run
            )
            fix_in_head = in_head_res.returncode == 0
            in_pub_res = _git_output(
                ["merge-base", "--is-ancestor", fix_sha, full_published], cwd=repo_root, run=run
            )
            fix_in_published = in_pub_res.returncode == 0
        elif fix.pr:
            # Fallback by PR tag in commit log when synthetic test repo has different SHAs.
            in_head_res = _git_output(
                ["log", "-n", "1", "--format=%H", f"--grep=(#{fix.pr})", head_sha],
                cwd=repo_root,
                run=run,
            )
            found_head = (in_head_res.stdout or "").strip()
            fix_in_head = bool(in_head_res.returncode == 0 and found_head)
            if fix_in_head:
                fix_sha = found_head
                in_pub_res = _git_output(
                    ["merge-base", "--is-ancestor", fix_sha, full_published],
                    cwd=repo_root,
                    run=run,
                )
                fix_in_published = in_pub_res.returncode == 0

        entry = {
            "pr": fix.pr or None,
            "sha": fix_sha or None,
            "summary": fix.summary,
            "in_head": fix_in_head,
            "in_published_release": fix_in_published,
        }
        fix_reports.append(entry)
        if fix_in_head and not fix_in_published:
            missing_fixes.append(entry)

    if missing_fixes:
        labels = ", ".join(
            f"#{f['pr']}" if f["pr"] else str(f["sha"])[:10] for f in missing_fixes
        )
        errors.append(
            f"published release {full_published[:10]} is missing {len(missing_fixes)} critical "
            f"Hot Seat fix(es) already on {resolved_ref}: {labels}"
        )
    if hotseat_behind and hotseat_behind > 0:
        errors.append(
            f"published release {full_published[:10]} lags {resolved_ref} ({head_sha[:10]}) by "
            f"{commits_behind} total commits ({hotseat_behind} touching Hot Seat planner, bundle, harness or mod paths)"
        )

    if not is_ancestor:
        drift_status = "diverged"
    elif (hotseat_behind and hotseat_behind > 0) or missing_fixes:
        drift_status = "stale"
    else:
        drift_status = "up_to_date"

    truncated = max(0, (hotseat_behind or 0) - len(unshipped_hotseat))
    return {
        "ok": not errors,
        "drift_status": drift_status,
        "published_sha": full_published,
        "published_commit_date": published_commit_date,
        "head_ref": resolved_ref,
        "head_sha": head_sha,
        "merge_base_sha": merge_base_sha,
        "published_commit_known": True,
        "published_is_ancestor_of_head": is_ancestor,
        "commits_behind": commits_behind,
        "commits_ahead": commits_ahead,
        "hotseat_commits_behind": hotseat_behind,
        "unshipped_hotseat_commits": unshipped_hotseat,
        "unshipped_hotseat_commits_truncated": truncated,
        "recent_hotseat_commits": recent_hotseat,
        "critical_fixes": fix_reports,
        "missing_critical_fixes": missing_fixes,
        "errors": errors,
    }


def check_release_drift(
    *,
    tag: str = DEFAULT_TAG,
    repo: str | None = None,
    repo_root: Path | None = None,
    head_ref: str = "main",
    published_sha: str | None = None,
    release_json_path: Path | None = None,
    release_payload: Mapping[str, Any] | None = None,
    critical_fixes: Sequence[CriticalFix] = CRITICAL_HOTSEAT_FIXES,
    extra_fixes: Sequence[str] = (),
    max_commits: int = 25,
    run: Callable[..., Any] = subprocess.run,
    which: Callable[[str], str | None] = shutil.which,
) -> dict[str, Any]:
    """Check whether the published `hotseat` release lags `head_ref` on Hot Seat paths."""
    root = repo_root or _common.repo_root()
    resolved_repo: str | None = None
    source = "github_release"
    release: dict[str, Any] | None = None
    notes: dict[str, Any] = {}
    notes_sha: str | None = None
    target_sha: str | None = None

    if published_sha is not None:
        source = "explicit_sha"
        target_sha = published_sha.strip() or None
    else:
        if release_payload is not None:
            source = "injected"
        elif release_json_path is not None:
            source = str(release_json_path)
            try:
                release_payload = json.loads(release_json_path.read_text(encoding="utf-8"))
            except (OSError, ValueError) as err:
                raise GateError(f"failed to read {release_json_path}: {err}") from err
        else:
            resolved_repo = _resolve_repo(repo, root)
            _require_tool("gh", which)
            rel_raw = _run_checked(
                ["gh", "api", f"repos/{resolved_repo}/releases/tags/{tag}"],
                run=run,
                context=f"gh api repos/{resolved_repo}/releases/tags/{tag}",
            )
            try:
                release_payload = json.loads(rel_raw)
            except ValueError as err:
                raise GateError(f"GitHub release API returned invalid JSON: {err}") from err

        assert release_payload is not None
        release = _normalize_release_payload(release_payload, root, resolved_repo or repo)
        notes = parse_release_notes(release["body"])
        target_sha = (
            release["target_commitish"] if _HEX_SHA_RE.match(release["target_commitish"]) else None
        )
        notes_sha = notes["built_from_sha"]

    effective_sha = target_sha or notes_sha
    consistency_errors: list[str] = []
    if target_sha and notes_sha and not (
        target_sha.lower().startswith(notes_sha.lower())
        or notes_sha.lower().startswith(target_sha.lower())
    ):
        consistency_errors.append(
            f"release targetCommitish ({target_sha[:10]}) disagrees with release notes "
            f"Built from ({notes_sha[:10]})"
        )

    freshness = audit_revision_freshness(
        effective_sha,
        head_ref=head_ref,
        repo_root=root,
        critical_fixes=critical_fixes,
        extra_fixes=extra_fixes,
        max_commits=max_commits,
        run=run,
    )
    blockers = consistency_errors + list(freshness["errors"])
    ok = not blockers
    latest_asset_updated_at = (
        _latest_asset_updated_at(release["assets"]) if release is not None else None
    )
    return {
        "check": "check-drift",
        "source": source,
        "tag": (release or {}).get("tag") or tag,
        "url": (release or {}).get("url"),
        "release_published_at": (release or {}).get("published_at"),
        "latest_asset_updated_at": latest_asset_updated_at,
        "notes_built_from_sha": notes_sha,
        "workflow_run_id": notes.get("workflow_run_id"),
        "ok": ok,
        "drift_status": freshness["drift_status"],
        "published_sha": freshness["published_sha"],
        "published_commit_date": freshness.get("published_commit_date"),
        "head_ref": freshness["head_ref"],
        "head_sha": freshness["head_sha"],
        "merge_base_sha": freshness["merge_base_sha"],
        "published_commit_known": freshness["published_commit_known"],
        "published_is_ancestor_of_head": freshness["published_is_ancestor_of_head"],
        "commits_behind": freshness["commits_behind"],
        "commits_ahead": freshness["commits_ahead"],
        "hotseat_commits_behind": freshness["hotseat_commits_behind"],
        "unshipped_hotseat_commits": freshness["unshipped_hotseat_commits"],
        "unshipped_hotseat_commits_truncated": freshness["unshipped_hotseat_commits_truncated"],
        "recent_hotseat_commits": freshness["recent_hotseat_commits"],
        "critical_fixes": freshness["critical_fixes"],
        "missing_critical_fixes": freshness["missing_critical_fixes"],
        "hotseat_paths": list(HOTSEAT_RELEVANT_PATHS),
        "blockers": blockers,
    }


def _find_bundle_manifest(app_path: Path) -> tuple[Path | None, dict[str, Any] | None]:
    candidates = [
        app_path / "Contents" / "Frameworks" / "bundle.json",
        app_path / "Contents" / "Resources" / "bundle.json",
    ]
    for path in candidates:
        if path.is_file():
            try:
                return path, json.loads(path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                return path, None
    for path in sorted(app_path.rglob("bundle.json")):
        if path.is_file():
            try:
                return path, json.loads(path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                return path, None
    return None, None


def verify_macos_archive(
    archive_path: Path,
    *,
    expected_sha256: str | None = None,
    require_developer_id: bool = True,
    require_hardened: bool = True,
    check_notarization: bool = True,
    run: Callable[..., Any] = subprocess.run,
    which: Callable[[str], str | None] = shutil.which,
    system: str = sys.platform,
) -> dict[str, Any]:
    """Hash, unpack with `ditto`, inspect manifest/Workshop.txt, and verify macOS signatures."""
    if not archive_path.is_file():
        raise GateError(f"macOS archive not found: {archive_path}")
    actual_sha = _common.sha256_file(archive_path)
    sha_matches = True if expected_sha256 is None else (actual_sha.lower() == expected_sha256.lower())
    errors: list[str] = []
    if not sha_matches:
        errors.append(
            f"{archive_path.name}: SHA-256 mismatch (expected {expected_sha256}, got {actual_sha})"
        )

    if system != "darwin" and run is subprocess.run:
        raise GateError("--verify-macos-signature requires macOS (ditto, codesign, xcrun, spctl)")
    if run is subprocess.run:
        _require_tool("ditto", which)
        _require_tool("codesign", which)

    with tempfile.TemporaryDirectory(prefix="civvis-hotseat-audit-") as scratch:
        unpack_dir = Path(scratch) / "unpacked"
        unpack_dir.mkdir(parents=True, exist_ok=True)
        _run_checked(
            ["ditto", "-x", "-k", str(archive_path), str(unpack_dir)],
            run=run,
            timeout=120,
            context=f"ditto unpack {archive_path.name}",
        )
        app = unpack_dir / "CIVVIS.app"
        manifest_path, manifest = _find_bundle_manifest(app) if app.is_dir() else (None, None)
        workshop_present = bool(
            app.is_dir() and any(p.name == "Workshop.txt" for p in app.rglob("Workshop.txt"))
        )
        sig_report = pack.verify_macos_signature(
            app,
            require_developer_id=require_developer_id,
            require_hardened=require_hardened,
            check_notarization=check_notarization,
            run=run,
        )
        if not sig_report["ok"]:
            errors.extend(sig_report["errors"])
        if app.is_dir() and not workshop_present:
            errors.append(
                "unpacked CIVVIS.app lacks civ6_control/rivals/Workshop.txt "
                "(required by current main; fixed in #9048)"
            )
        return {
            "archive": archive_path.name,
            "sha256": actual_sha,
            "sha256_matches": sha_matches,
            "bundle_manifest_found": manifest is not None,
            "bundle_manifest_path": (
                str(manifest_path.relative_to(unpack_dir)) if manifest_path else None
            ),
            "bundle_revision": (manifest or {}).get("revision"),
            "bundle_signing_mode": (manifest or {}).get("signing"),
            "bundle_built_utc": (manifest or {}).get("built_utc"),
            "rivals_workshop_txt_present": workshop_present,
            "signature": {k: v for k, v in sig_report.items() if k != "bundle"},
            "ok": not errors,
            "errors": errors,
        }


def audit_release(
    *,
    tag: str = DEFAULT_TAG,
    repo: str | None = None,
    repo_root: Path | None = None,
    head_ref: str = "main",
    from_dir: Path | None = None,
    release_json_path: Path | None = None,
    latest_json_path: Path | None = None,
    sha256sums_path: Path | None = None,
    release_payload: Mapping[str, Any] | None = None,
    latest_payload: Mapping[str, Any] | None = None,
    sha256sums_text: str | None = None,
    allow_draft: bool = False,
    allow_unsigned: bool = False,
    skip_git_freshness: bool = False,
    verify_macos_signature: bool = False,
    extra_fixes: Sequence[str] = (),
    critical_fixes: Sequence[CriticalFix] = CRITICAL_HOTSEAT_FIXES,
    run: Callable[..., Any] = subprocess.run,
    which: Callable[[str], str | None] = shutil.which,
    system: str = sys.platform,
) -> dict[str, Any]:
    """Audit the `hotseat` GitHub Release (or local fixture/directory) read-only."""
    root = repo_root or _common.repo_root()
    resolved_repo: str | None = None
    source = "github_release"

    # 1. Load release metadata, latest release metadata, and SHA256SUMS.txt.
    local_dir_files: dict[str, Path] = {}
    if from_dir is not None:
        source = f"local_dir:{from_dir}"
        if not from_dir.is_dir():
            raise GateError(f"--from-dir does not exist or is not a directory: {from_dir}")
        for path in sorted(from_dir.iterdir()):
            if path.is_file():
                local_dir_files[path.name] = path
        if release_payload is None:
            candidate_json = release_json_path or (from_dir / "release.json")
            if candidate_json.is_file():
                try:
                    release_payload = json.loads(candidate_json.read_text(encoding="utf-8"))
                except (OSError, ValueError) as err:
                    raise GateError(f"failed to read {candidate_json}: {err}") from err
            else:
                # Synthesize minimal local directory release metadata from present files.
                release_payload = {
                    "tag_name": tag,
                    "name": f"local archive directory ({from_dir.name})",
                    "draft": False,
                    "prerelease": True,
                    "target_commitish": "",
                    "body": "",
                    "assets": [
                        {
                            "name": name,
                            "size": path.stat().st_size,
                            "digest": f"sha256:{_common.sha256_file(path)}",
                        }
                        for name, path in local_dir_files.items()
                    ],
                }
        if sha256sums_text is None:
            sums_file = sha256sums_path or (from_dir / CHECKSUM_ASSET)
            if sums_file.is_file():
                sha256sums_text = sums_file.read_text(encoding="utf-8")
        if latest_payload is None and latest_json_path is not None:
            try:
                latest_payload = json.loads(latest_json_path.read_text(encoding="utf-8"))
            except (OSError, ValueError) as err:
                raise GateError(f"failed to read {latest_json_path}: {err}") from err
    elif release_payload is not None or release_json_path is not None:
        source = str(release_json_path) if release_json_path else "injected"
        if release_payload is None and release_json_path is not None:
            try:
                release_payload = json.loads(release_json_path.read_text(encoding="utf-8"))
            except (OSError, ValueError) as err:
                raise GateError(f"failed to read {release_json_path}: {err}") from err
        if latest_payload is None and latest_json_path is not None:
            try:
                latest_payload = json.loads(latest_json_path.read_text(encoding="utf-8"))
            except (OSError, ValueError) as err:
                raise GateError(f"failed to read {latest_json_path}: {err}") from err
        if sha256sums_text is None and sha256sums_path is not None:
            try:
                sha256sums_text = sha256sums_path.read_text(encoding="utf-8")
            except OSError as err:
                raise GateError(f"failed to read {sha256sums_path}: {err}") from err
    else:
        resolved_repo = _resolve_repo(repo, root)
        _require_tool("gh", which)
        rel_raw = _run_checked(
            ["gh", "api", f"repos/{resolved_repo}/releases/tags/{tag}"],
            run=run,
            context=f"gh api repos/{resolved_repo}/releases/tags/{tag}",
        )
        try:
            release_payload = json.loads(rel_raw)
        except ValueError as err:
            raise GateError(f"GitHub release API returned invalid JSON: {err}") from err

        try:
            latest_raw = _run_checked(
                ["gh", "api", f"repos/{resolved_repo}/releases/latest"],
                run=run,
                context=f"gh api repos/{resolved_repo}/releases/latest",
            )
            latest_payload = json.loads(latest_raw)
        except (GateError, ValueError):
            latest_payload = None

        if CHECKSUM_ASSET in {a.get("name") for a in (release_payload.get("assets") or ()) if isinstance(a, Mapping)}:
            sha256sums_text = _run_checked(
                [
                    "gh",
                    "release",
                    "download",
                    tag,
                    "-R",
                    resolved_repo,
                    "--pattern",
                    CHECKSUM_ASSET,
                    "--output",
                    "-",
                ],
                run=run,
                context=f"gh release download {tag} {CHECKSUM_ASSET}",
            )

    assert release_payload is not None
    release = _normalize_release_payload(release_payload, root, resolved_repo or repo)
    notes = parse_release_notes(release["body"])

    # 2. Prerelease & not-latest guard.
    latest_tag: str | None = None
    if isinstance(latest_payload, Mapping):
        latest_tag = str(latest_payload.get("tag_name") or latest_payload.get("tagName") or "") or None
    prerelease_errors: list[str] = []
    if not release["is_prerelease"]:
        prerelease_errors.append(
            f"release {tag!r} has isPrerelease=false (must be a prerelease so it never hijacks releases/latest)"
        )
    if release["is_draft"] and not allow_draft:
        prerelease_errors.append(f"release {tag!r} is still a draft (not published)")
    not_latest = True if latest_tag is None else (latest_tag != tag)
    if not not_latest:
        prerelease_errors.append(
            f"release {tag!r} is currently marked as GitHub 'latest' — this breaks civvis.ai/download engine links!"
        )
    prerelease_guard = {
        "ok": not prerelease_errors,
        "is_prerelease": release["is_prerelease"],
        "is_draft": release["is_draft"],
        "latest_release_tag": latest_tag,
        "is_not_latest": not_latest,
        "errors": prerelease_errors,
    }

    # 3. Asset coverage & SHA256SUMS.txt integrity.
    assets = release["assets"]
    asset_names = sorted(assets)
    zip_assets = sorted(name for name in assets if name.endswith(".zip"))
    missing_required_assets = [name for name in REQUIRED_ARCHIVE_ASSETS if name not in assets]
    windows_arm64_present = WINDOWS_ARM64_ASSET in assets

    sha_errors: list[str] = []
    sha_entries: dict[str, str] = {}
    if CHECKSUM_ASSET not in assets and sha256sums_text is None:
        sha_errors.append(f"{CHECKSUM_ASSET} asset is missing from release {tag!r}")
    elif sha256sums_text is None:
        sha_errors.append(f"{CHECKSUM_ASSET} content could not be read")
    else:
        sha_entries, parse_errs = parse_sha256sums(sha256sums_text)
        sha_errors.extend(parse_errs)

    for req in missing_required_assets:
        sha_errors.append(f"required release archive missing: {req}")

    expected_in_sums = sorted(set(REQUIRED_ARCHIVE_ASSETS) | set(zip_assets))
    uncovered_archives = [name for name in expected_in_sums if name not in sha_entries]
    extra_sum_entries = [name for name in sorted(sha_entries) if name not in assets]
    if uncovered_archives:
        sha_errors.append(
            f"{CHECKSUM_ASSET} is missing checksum(s) for: {', '.join(uncovered_archives)}"
        )
    if extra_sum_entries:
        sha_errors.append(
            f"{CHECKSUM_ASSET} lists archive(s) absent from release assets: {', '.join(extra_sum_entries)}"
        )

    digest_checks: dict[str, dict[str, Any]] = {}
    for name in sorted(sha_entries):
        expected_hex = sha_entries[name]
        asset_info = assets.get(name) or {}
        observed_hex = asset_info.get("sha256")
        if name in local_dir_files:
            observed_hex = _common.sha256_file(local_dir_files[name])
        matched: bool | None = None
        if observed_hex is not None:
            matched = observed_hex.lower() == expected_hex.lower()
            if not matched:
                sha_errors.append(
                    f"{name}: SHA256SUMS.txt digest {expected_hex[:12]}... does not match "
                    f"asset digest {observed_hex[:12]}..."
                )
        digest_checks[name] = {
            "expected_sha256": expected_hex,
            "observed_sha256": observed_hex,
            "matches": matched,
        }

    sha256sums_integrity = {
        "ok": not sha_errors,
        "assets_present": asset_names,
        "zip_assets_present": zip_assets,
        "missing_required_assets": missing_required_assets,
        "windows_arm64_present": windows_arm64_present,
        "checksum_asset_present": CHECKSUM_ASSET in assets or sha256sums_text is not None,
        "checksum_entries": sha_entries,
        "uncovered_archives": uncovered_archives,
        "extra_checksum_entries": extra_sum_entries,
        "digest_checks": digest_checks,
        "errors": sha_errors,
    }

    # 4. Revision consistency & git freshness against `main` + critical Hot Seat fixes.
    target_sha = release["target_commitish"] if _HEX_SHA_RE.match(release["target_commitish"]) else None
    notes_sha = notes["built_from_sha"]
    published_sha = target_sha or notes_sha
    revision_consistency_errors: list[str] = []
    if target_sha and notes_sha and not (
        target_sha.lower().startswith(notes_sha.lower())
        or notes_sha.lower().startswith(target_sha.lower())
    ):
        revision_consistency_errors.append(
            f"release targetCommitish ({target_sha[:10]}) disagrees with release notes Built from ({notes_sha[:10]})"
        )

    if skip_git_freshness or (from_dir is not None and not published_sha):
        freshness: dict[str, Any] = {
            "ok": not revision_consistency_errors,
            "skipped": True,
            "published_sha": published_sha,
            "errors": list(revision_consistency_errors),
        }
    else:
        freshness = audit_revision_freshness(
            published_sha,
            head_ref=head_ref,
            repo_root=root,
            critical_fixes=critical_fixes,
            extra_fixes=extra_fixes,
            run=run,
        )
        if revision_consistency_errors:
            freshness["errors"] = revision_consistency_errors + list(freshness["errors"])
            freshness["ok"] = False

    # 5. Release signing status from notes.
    signing_errors: list[str] = []
    if not allow_unsigned:
        if notes["macos_notarized_claimed"] is not True:
            signing_errors.append(
                "published release notes report macOS archive is NOT Developer ID signed and notarized"
            )
        if notes["windows_signed_claimed"] is not True:
            signing_errors.append(
                "published release notes report Windows archive is NOT Authenticode signed"
            )
    signing_claims = {
        "ok": not signing_errors,
        "macos_notarized_claimed": notes["macos_notarized_claimed"],
        "windows_signed_claimed": notes["windows_signed_claimed"],
        "workflow_run_id": notes["workflow_run_id"],
        "errors": signing_errors,
    }

    # 6. Optional macOS archive download + `verify_macos_signature`.
    macos_sig_report: dict[str, Any] | None = None
    if verify_macos_signature:
        expected_mac_sha = sha_entries.get(MACOS_ASSET)
        if from_dir is not None and MACOS_ASSET in local_dir_files:
            macos_sig_report = verify_macos_archive(
                local_dir_files[MACOS_ASSET],
                expected_sha256=expected_mac_sha,
                require_developer_id=not allow_unsigned,
                require_hardened=not allow_unsigned,
                check_notarization=not allow_unsigned,
                run=run,
                which=which,
                system=system,
            )
        else:
            slug = resolved_repo or _resolve_repo(repo, root)
            _require_tool("gh", which)
            with tempfile.TemporaryDirectory(prefix="civvis-hotseat-dl-") as dl_tmp:
                dl_dir = Path(dl_tmp)
                _run_checked(
                    [
                        "gh",
                        "release",
                        "download",
                        tag,
                        "-R",
                        slug,
                        "--pattern",
                        MACOS_ASSET,
                        "--dir",
                        str(dl_dir),
                    ],
                    run=run,
                    timeout=300,
                    context=f"gh release download {tag} {MACOS_ASSET}",
                )
                macos_sig_report = verify_macos_archive(
                    dl_dir / MACOS_ASSET,
                    expected_sha256=expected_mac_sha,
                    require_developer_id=not allow_unsigned,
                    require_hardened=not allow_unsigned,
                    check_notarization=not allow_unsigned,
                    run=run,
                    which=which,
                    system=system,
                )

    blockers: list[str] = []
    for section in (prerelease_guard, sha256sums_integrity, freshness, signing_claims):
        blockers.extend(section.get("errors") or ())
    if macos_sig_report is not None:
        blockers.extend(macos_sig_report.get("errors") or ())

    ready = (
        prerelease_guard["ok"]
        and sha256sums_integrity["ok"]
        and freshness["ok"]
        and signing_claims["ok"]
        and (macos_sig_report["ok"] if macos_sig_report is not None else True)
    )

    return {
        "check": "audit-release",
        "source": source,
        "tag": release["tag"] or tag,
        "url": release["url"],
        "published_at": release["published_at"],
        "latest_asset_updated_at": _latest_asset_updated_at(assets),
        "ok": ready,
        "public_release_ready": ready,
        "prerelease_guard": prerelease_guard,
        "sha256sums_integrity": sha256sums_integrity,
        "revision_freshness": freshness,
        "signing_claims": signing_claims,
        "macos_archive_verification": macos_sig_report,
        "blockers": blockers,
    }


# ------------------------------------------------------------------ windows-checklist


def build_windows_receipt_template() -> dict[str, Any]:
    """Machine-readable receipt template for a single Windows x86-64 Civ VI PC run."""
    return {
        "schema_version": WINDOWS_RECEIPT_SCHEMA,
        "environment": {
            "windows_version": "",
            "arch": "x86_64",
            "bundle_archive": WINDOWS_X64_ASSET,
            "bundle_sha256": "",
            "bundle_revision": "",
            "civ6_version": "",
            "directx_tested": [],
            "steam_library_path_kind": "default_program_files_or_secondary",
            "recorded_at_utc": "",
        },
        "items": {
            item.id: {
                "index": item.index,
                "title": item.title,
                "status": "pending",
                "evidence": {field: "" for field in item.evidence_fields},
                "notes": "",
            }
            for item in WINDOWS_CHECKLIST_ITEMS
        },
    }


def build_windows_checklist() -> dict[str, Any]:
    """Full 8-item Windows x86-64 Civ VI PC verification checklist and receipt template."""
    return {
        "check": "windows-checklist",
        "schema_version": WINDOWS_RECEIPT_SCHEMA,
        "target_platform": "windows-x86_64",
        "item_count": len(WINDOWS_CHECKLIST_ITEMS),
        "items": [
            {
                "index": item.index,
                "id": item.id,
                "title": item.title,
                "commands": list(item.commands),
                "pass_criteria": item.pass_criteria,
                "evidence_fields": list(item.evidence_fields),
            }
            for item in WINDOWS_CHECKLIST_ITEMS
        ],
        "receipt_template": build_windows_receipt_template(),
    }


def render_windows_checklist_markdown(checklist: Mapping[str, Any] | None = None) -> str:
    """Render the 8-item Windows x86-64 Civ VI verification runbook as Markdown."""
    data = checklist if checklist is not None else build_windows_checklist()
    lines = [
        "# Windows x86-64 Civilization VI Hot Seat Verification Checklist",
        "",
        "Run these 8 checks on a real Windows x86-64 PC with Steam Civilization VI (Gathering Storm)",
        "using the unpacked `civvis-hotseat-windows-x86_64.zip` archive. Record all 8 proofs in one",
        "receipt JSON file (`--format receipt --out windows-receipt.json`) and validate it with:",
        "",
        "```sh",
        "python3 tools/hotseat_release_gate.py windows-checklist --validate-receipt windows-receipt.json",
        "```",
        "",
    ]
    for item in data["items"]:
        lines.append(f"## {item['index']}. {item['title']} (`{item['id']}`)")
        lines.append("")
        lines.append("**Commands (Command Prompt / PowerShell):**")
        lines.append("```bat")
        for cmd in item["commands"]:
            lines.append(cmd)
        lines.append("```")
        lines.append(f"**Pass criteria:** {item['pass_criteria']}")
        lines.append(
            "**Record in receipt (`evidence`):** "
            + ", ".join(f"`{f}`" for f in item["evidence_fields"])
        )
        lines.append("")
    lines.append("## Machine-readable receipt template")
    lines.append("")
    lines.append("```json")
    lines.append(json.dumps(data["receipt_template"], indent=2))
    lines.append("```")
    lines.append("")
    return "\n".join(lines)


def _evidence_filled(value: Any) -> bool:
    if isinstance(value, str):
        return bool(value.strip())
    if isinstance(value, Mapping):
        if not value:
            return False
        return all(_evidence_filled(v) for v in value.values())
    if isinstance(value, list):
        return bool(value) and all(_evidence_filled(v) for v in value)
    if isinstance(value, (bool, int, float)):
        return True
    return False


def validate_windows_receipt(receipt_path: Path) -> dict[str, Any]:
    """Validate a completed Windows x86-64 Civ VI verification receipt JSON file."""
    try:
        raw = json.loads(receipt_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as err:
        raise GateError(f"failed to read Windows verification receipt {receipt_path}: {err}") from err
    if not isinstance(raw, Mapping):
        raise GateError(f"Windows verification receipt {receipt_path} must be a JSON object")
    if raw.get("schema_version") != WINDOWS_RECEIPT_SCHEMA:
        raise GateError(
            f"unexpected receipt schema_version {raw.get('schema_version')!r} "
            f"(expected {WINDOWS_RECEIPT_SCHEMA!r})"
        )

    env = raw.get("environment")
    env_errors: list[str] = []
    if not isinstance(env, Mapping):
        env_errors.append("receipt is missing 'environment' object")
        env = {}
    else:
        for field in REQUIRED_RECEIPT_ENV_FIELDS:
            if not _evidence_filled(env.get(field)):
                env_errors.append(f"environment.{field} is missing or empty")
        sha = str(env.get("bundle_sha256") or "").strip()
        if sha and not _SHA256_HEX_RE.match(sha):
            env_errors.append("environment.bundle_sha256 must be a 64-character hex SHA-256")
        dx = env.get("directx_tested")
        if isinstance(dx, list):
            dx_upper = {str(v).strip().upper() for v in dx}
            if not {"DX11", "DX12"}.issubset(dx_upper):
                env_errors.append("environment.directx_tested must include both 'DX11' and 'DX12'")

    items_map = raw.get("items")
    if not isinstance(items_map, Mapping):
        raise GateError(f"Windows verification receipt {receipt_path} is missing 'items' mapping")

    passed: list[str] = []
    failed: list[str] = []
    pending: list[str] = []
    blocked: list[str] = []
    item_errors: list[str] = []

    for spec in WINDOWS_CHECKLIST_ITEMS:
        entry = items_map.get(spec.id)
        if not isinstance(entry, Mapping):
            pending.append(spec.id)
            item_errors.append(f"{spec.id}: missing from receipt items")
            continue
        status = str(entry.get("status") or "").strip().lower()
        if status not in VALID_RECEIPT_STATUSES:
            failed.append(spec.id)
            item_errors.append(f"{spec.id}: invalid status {status!r}")
            continue
        if status == "pass":
            ev = entry.get("evidence")
            if isinstance(ev, Mapping):
                missing_fields = [f for f in spec.evidence_fields if not _evidence_filled(ev.get(f))]
                if missing_fields:
                    failed.append(spec.id)
                    item_errors.append(
                        f"{spec.id}: status is 'pass' but evidence field(s) empty: {', '.join(missing_fields)}"
                    )
                    continue
            elif not _evidence_filled(ev):
                failed.append(spec.id)
                item_errors.append(f"{spec.id}: status is 'pass' but evidence is empty")
                continue
            passed.append(spec.id)
        elif status == "fail":
            failed.append(spec.id)
            item_errors.append(f"{spec.id}: failed ({entry.get('notes') or 'no notes'})")
        elif status == "blocked":
            blocked.append(spec.id)
            item_errors.append(f"{spec.id}: blocked ({entry.get('notes') or 'no notes'})")
        else:
            pending.append(spec.id)
            item_errors.append(f"{spec.id}: still pending")

    blockers = env_errors + item_errors
    ok = not blockers and len(passed) == len(WINDOWS_CHECKLIST_ITEMS)
    return {
        "check": "windows-receipt",
        "receipt": str(receipt_path),
        "schema_version": WINDOWS_RECEIPT_SCHEMA,
        "ok": ok,
        "public_release_ready": ok,
        "total_items": len(WINDOWS_CHECKLIST_ITEMS),
        "passed_count": len(passed),
        "failed_count": len(failed),
        "pending_count": len(pending),
        "blocked_count": len(blocked),
        "passed": passed,
        "failed": failed,
        "pending": pending,
        "blocked": blocked,
        "blockers": blockers,
    }


# ------------------------------------------------------------------ combined gate


def run_full_gate(
    *,
    tag: str = DEFAULT_TAG,
    repo: str | None = None,
    repo_root: Path | None = None,
    head_ref: str = "main",
    include_local_preflight: bool = False,
    verify_macos_signature: bool = False,
    windows_receipt: Path | None = None,
    workflow_path: Path | None = None,
    secrets_list: Sequence[Mapping[str, Any]] | None = None,
    release_payload: Mapping[str, Any] | None = None,
    latest_payload: Mapping[str, Any] | None = None,
    sha256sums_text: str | None = None,
    run: Callable[..., Any] = subprocess.run,
    which: Callable[[str], str | None] = shutil.which,
    environ: Mapping[str, str] | None = None,
    system: str | None = None,
) -> dict[str, Any]:
    """Run workflow-parity + check-secrets + audit-release + Windows receipt validation together."""
    root = repo_root or _common.repo_root()
    effective_wf = workflow_path
    if effective_wf is None:
        candidate = root / WORKFLOW_REL_PATH
        effective_wf = candidate if candidate.is_file() else (_common.repo_root() / WORKFLOW_REL_PATH)
    workflow_report = check_workflow_parity(workflow_path=effective_wf, repo_root=root)

    secrets_report = check_secrets(
        repo=repo,
        repo_root=repo_root,
        secrets_list=secrets_list,
        include_local_preflight=include_local_preflight,
        run=run,
        which=which,
        environ=environ,
        system=system,
    )
    release_report = audit_release(
        tag=tag,
        repo=repo,
        repo_root=repo_root,
        head_ref=head_ref,
        release_payload=release_payload,
        latest_payload=latest_payload,
        sha256sums_text=sha256sums_text,
        verify_macos_signature=verify_macos_signature,
        run=run,
        which=which,
        system=sys.platform if system is None else system,
    )
    if windows_receipt is not None:
        win_report = validate_windows_receipt(windows_receipt)
    else:
        win_report = {
            "check": "windows-receipt",
            "ok": False,
            "public_release_ready": False,
            "total_items": len(WINDOWS_CHECKLIST_ITEMS),
            "passed_count": 0,
            "pending_count": len(WINDOWS_CHECKLIST_ITEMS),
            "blockers": [
                "no Windows x86-64 Civ VI verification receipt provided "
                "(generate one via `windows-checklist --format receipt` and pass `--windows-receipt`)"
            ],
        }

    local_tools_ready: bool | None = None
    if include_local_preflight and "local_preflight" in secrets_report:
        lp = secrets_report["local_preflight"]
        if lp.get("platform") == "macos":
            local_tools_ready = bool(lp.get("ready_for_adhoc_hardened"))
        elif lp.get("platform") == "windows":
            local_tools_ready = bool((lp.get("tools") or {}).get("powershell"))
        else:
            # Desktop Hot Seat bundles are packaged on macOS and Windows only; running
            # `gate --local-preflight` on Linux is informational, not a code/workflow failure.
            local_tools_ready = None

    local_code_and_workflow_ready = bool(workflow_report["ok"] and local_tools_ready is not False)

    rf = release_report["revision_freshness"]
    sc = release_report["signing_claims"]
    missing_secret_names = [row["name"] for row in secrets_report["missing"]]
    external_action_items: list[str] = []
    if not secrets_report["ok"]:
        external_action_items.append(
            f"Configure {secrets_report['missing_count']}/{secrets_report['required_total']} "
            f"missing GitHub Actions signing secrets: {', '.join(missing_secret_names)}"
        )
    if not release_report["ok"]:
        parts: list[str] = []
        drift_status = rf.get("drift_status")
        if drift_status and drift_status != "up_to_date":
            behind_hs = rf.get("hotseat_commits_behind")
            behind_label = (
                f"{behind_hs} unshipped Hot Seat commit(s)"
                if behind_hs is not None
                else "revision drift"
            )
            parts.append(f"{drift_status}: {behind_label}")
        if not sc["ok"]:
            parts.append("unsigned archives")
        if not release_report["prerelease_guard"]["ok"]:
            parts.append("prerelease/latest guard failed")
        if not release_report["sha256sums_integrity"]["ok"]:
            parts.append("SHA256SUMS/assets mismatch")
        external_action_items.append(
            f"Cut & publish a signed `hotseat` release from current `main` "
            f"({'; '.join(parts) if parts else 'release audit failed'})"
        )
    if not win_report["ok"]:
        external_action_items.append(
            f"Complete Windows x86-64 Civ VI live-game receipt "
            f"({win_report['passed_count']}/{win_report['total_items']} proofs passed)"
        )

    readiness_summary = {
        "local_code_and_workflow_ready": local_code_and_workflow_ready,
        "workflow_parity_ok": workflow_report["ok"],
        "local_packaging_tools_ready": local_tools_ready,
        "external_operator_prerequisites": {
            "ready": bool(secrets_report["ok"] and release_report["ok"] and win_report["ok"]),
            "signing_secrets": {
                "ready": secrets_report["ok"],
                "configured_count": secrets_report["configured_count"],
                "required_total": secrets_report["required_total"],
                "missing_names": missing_secret_names,
            },
            "published_release": {
                "ready": release_report["ok"],
                "drift_status": rf.get("drift_status"),
                "published_sha": rf.get("published_sha"),
                "latest_asset_updated_at": release_report.get("latest_asset_updated_at"),
                "published_is_ancestor_of_head": rf.get("published_is_ancestor_of_head"),
                "commits_behind": rf.get("commits_behind"),
                "commits_ahead": rf.get("commits_ahead"),
                "hotseat_commits_behind": rf.get("hotseat_commits_behind"),
                "macos_notarized_claimed": sc.get("macos_notarized_claimed"),
                "windows_signed_claimed": sc.get("windows_signed_claimed"),
            },
            "windows_x86_64_playtest": {
                "ready": win_report["ok"],
                "passed_count": win_report["passed_count"],
                "total_items": win_report["total_items"],
            },
            "action_items": external_action_items,
            "publish_commands": list(secrets_report["next_workflow_commands"]),
        },
    }

    blockers = (
        list(workflow_report["blockers"])
        + list(secrets_report["blockers"])
        + list(release_report["blockers"])
        + list(win_report["blockers"])
    )
    ready = (
        workflow_report["ok"]
        and secrets_report["ok"]
        and release_report["ok"]
        and win_report["ok"]
    )
    return {
        "check": "gate",
        "checked_at_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "ok": ready,
        "public_release_ready": ready,
        "readiness_summary": readiness_summary,
        "workflow_parity": workflow_report,
        "secrets": secrets_report,
        "release": release_report,
        "windows_verification": win_report,
        "blockers": blockers,
    }


# ------------------------------------------------------------------ human rendering


def _print_workflow_report(report: Mapping[str, Any]) -> None:
    status = "PASS" if report["ok"] else "DRIFT FOUND"
    print(f"Hot Seat Workflow Parity [{status}]: {report['workflow']}")
    sec = report["secrets"]
    print(
        f"  secrets parity:    {'PASS' if sec['ok'] else 'FAIL'} "
        f"({len(sec['workflow_secrets'])}/{len(sec['gate_secrets'])} matched 1-to-1)"
    )
    ast = report["assets"]
    print(
        f"  assets parity:     {'PASS' if ast['ok'] else 'FAIL'} "
        f"({len(ast['workflow_archives'])}/{len(ast['gate_archives'])} zip names, "
        f"SHA256SUMS={'yes' if ast['checksum_verified'] else 'no'}, "
        f"tag={'yes' if ast['tag_matches'] else 'no'})"
    )
    pg = report["permissions_and_guards"]
    print(
        f"  permissions/guard: {'PASS' if pg['ok'] else 'FAIL'} "
        f"(top_read_only={pg['top_level_contents_read_only']}, "
        f"release_write={pg['release_job_contents_write']}, "
        f"prerelease_not_latest={pg['release_edit_prerelease_not_latest'] and pg['release_create_prerelease_not_latest']}, "
        f"sig_verify={pg['signature_verification_wired']})"
    )
    pp = report["pr_paths"]
    print(
        f"  PR path coverage:  {'PASS' if pp['ok'] else 'FAIL'} "
        f"({len(pp['runtime_pr_paths']) - len(pp['uncovered_runtime_paths'])}/{len(pp['runtime_pr_paths'])} runtime paths covered)"
    )
    if report["blockers"]:
        print("\nWorkflow parity blockers:")
        for blocker in report["blockers"]:
            print(f"  - {blocker}")


def _print_drift_report(report: Mapping[str, Any]) -> None:
    status = "UP TO DATE" if report["ok"] else str(report.get("drift_status") or "STALE").upper()
    print(f"Hot Seat Release Drift [{status}]: tag={report['tag']}")
    if report.get("url"):
        print(f"  url:               {report['url']}")
    if report.get("release_published_at") or report.get("latest_asset_updated_at"):
        print(
            f"  timestamps:        release_published={report.get('release_published_at') or 'unknown'}, "
            f"latest_asset_updated={report.get('latest_asset_updated_at') or 'unknown'}"
        )
    pub = (report.get("published_sha") or "unknown")[:10]
    head = (report.get("head_sha") or "unknown")[:10]
    mb = (report.get("merge_base_sha") or "unknown")[:10]
    ahead = report.get("commits_ahead")
    ahead_note = f", ahead={ahead} (merge_base={mb})" if ahead else ""
    print(
        f"  revision lag:      published={pub} vs {report.get('head_ref')}={head} "
        f"(behind={report.get('commits_behind')} total / {report.get('hotseat_commits_behind')} hotseat{ahead_note})"
    )
    for fix in report.get("critical_fixes") or ():
        label = f"#{fix['pr']}" if fix.get("pr") else str(fix.get("sha") or "")[:10]
        mark = "OK" if fix["in_published_release"] else ("MISSING" if fix["in_head"] else "N/A")
        print(f"    [{mark:<7}] {label}: {fix['summary']}")
    unshipped = report.get("unshipped_hotseat_commits") or ()
    if unshipped:
        print(f"\nUnshipped Hot Seat commits ({report.get('hotseat_commits_behind')} total, showing {len(unshipped)}):")
        for item in unshipped:
            print(f"  - {item['short_sha']} {item['subject']}")
        trunc = int(report.get("unshipped_hotseat_commits_truncated") or 0)
        if trunc > 0:
            print(f"  - ... and {trunc} more (pass --max-commits or --json)")
    if report["blockers"]:
        print("\nDrift blockers:")
        for blocker in report["blockers"]:
            print(f"  - {blocker}")


def _print_secrets_report(report: Mapping[str, Any]) -> None:
    status = "READY" if report["ok"] else "MISSING PREREQUISITES"
    print(f"Hot Seat Signing Secrets [{status}]: "
          f"{report['configured_count']}/{report['required_total']} configured")
    print(f"  macOS Developer ID signing: {'yes' if report['macos_signing_ready'] else 'no'}")
    print(f"  macOS notarization:         {'yes' if report['macos_notarization_ready'] else 'no'}")
    print(f"  Windows Authenticode:       {'yes' if report['windows_signing_ready'] else 'no'}")
    for row in report["configured"]:
        updated = f" (updated {row['updated_at']})" if row.get("updated_at") else ""
        print(f"  [OK]      {row['name']}{updated}")
    for row in report["missing"]:
        print(f"  [MISSING] {row['name']} ({row['platform']}): {row['purpose']}")
    if report["setup_commands"]:
        print("\nNon-sensitive setup commands (values entered interactively or piped from local files):")
        for cmd in report["setup_commands"]:
            print(f"  {cmd}")
        print("\nAfter setting all 6 secrets, trigger a signed release:")
        for cmd in report["next_workflow_commands"]:
            print(f"  {cmd}")
    if "local_preflight" in report:
        lp = report["local_preflight"]
        print(f"\nLocal host signing preflight ({lp['platform']}):")
        for key in (
            "ready_for_adhoc_hardened",
            "ready_for_developer_id",
            "ready_for_notarization",
            "ready_for_windows_signing",
        ):
            if key in lp:
                print(f"  {key:<28} {'yes' if lp[key] else 'no'}")
        for item in lp.get("missing") or ():
            print(f"  missing                      {item}")


def _print_audit_report(report: Mapping[str, Any]) -> None:
    status = "PUBLIC-RELEASE READY" if report["ok"] else "NOT READY / DRIFT FOUND"
    print(f"Hot Seat Release Audit [{status}]: tag={report['tag']}")
    if report.get("url"):
        print(f"  url:               {report['url']}")
    if report.get("published_at") or report.get("latest_asset_updated_at"):
        print(
            f"  timestamps:        published={report.get('published_at') or 'unknown'}, "
            f"latest_asset_updated={report.get('latest_asset_updated_at') or 'unknown'}"
        )
    pg = report["prerelease_guard"]
    print(
        f"  prerelease guard:  {'PASS' if pg['ok'] else 'FAIL'} "
        f"(isPrerelease={pg['is_prerelease']}, isDraft={pg['is_draft']}, "
        f"latest={pg['latest_release_tag'] or 'unknown'})"
    )
    si = report["sha256sums_integrity"]
    print(
        f"  SHA256SUMS.txt:    {'PASS' if si['ok'] else 'FAIL'} "
        f"({len(si['zip_assets_present'])} zip assets, "
        f"windows-arm64={'present' if si['windows_arm64_present'] else 'absent'})"
    )
    rf = report["revision_freshness"]
    if rf.get("skipped"):
        print(f"  revision freshness: SKIPPED (published={rf.get('published_sha') or 'unknown'})")
    else:
        pub = (rf.get("published_sha") or "unknown")[:10]
        head = (rf.get("head_sha") or "unknown")[:10]
        drift_label = rf.get("drift_status") or ("up_to_date" if rf["ok"] else "stale")
        ahead = rf.get("commits_ahead")
        ahead_note = f", ahead={ahead}" if ahead else ""
        print(
            f"  revision freshness: {'PASS' if rf['ok'] else 'FAIL'} [{drift_label}] "
            f"(published={pub}, {rf.get('head_ref')}={head}, "
            f"behind={rf.get('commits_behind')} total / {rf.get('hotseat_commits_behind')} hotseat{ahead_note})"
        )
        for fix in rf.get("critical_fixes") or ():
            label = f"#{fix['pr']}" if fix.get("pr") else str(fix.get("sha") or "")[:10]
            mark = "OK" if fix["in_published_release"] else ("MISSING" if fix["in_head"] else "N/A")
            print(f"    [{mark:<7}] {label}: {fix['summary']}")
        unshipped = rf.get("unshipped_hotseat_commits") or ()
        if unshipped:
            preview = unshipped[:8]
            print(
                f"    unshipped Hot Seat commits ({rf.get('hotseat_commits_behind')} total, "
                f"newest {len(preview)}):"
            )
            for item in preview:
                print(f"      - {item['short_sha']} {item['subject']}")
            remaining = (rf.get("hotseat_commits_behind") or len(unshipped)) - len(preview)
            if remaining > 0:
                print(f"      - ... and {remaining} more (run `check-drift` for the full list)")
    sc = report["signing_claims"]
    print(
        f"  release notes:     {'PASS' if sc['ok'] else 'FAIL'} "
        f"(macOS notarized={sc['macos_notarized_claimed']}, "
        f"Windows signed={sc['windows_signed_claimed']})"
    )
    ms = report.get("macos_archive_verification")
    if ms is not None:
        sig = ms["signature"]
        print(
            f"  macOS archive:     {'PASS' if ms['ok'] else 'FAIL'} "
            f"(macho={sig['macho_signed']}/{sig['macho_count']} signed, "
            f"hardened={sig['macho_hardened']}/{sig['macho_count']}, "
            f"dev_id={sig['signed_with_developer_id']}, "
            f"Workshop.txt={'present' if ms['rivals_workshop_txt_present'] else 'MISSING'})"
        )
    if report["blockers"]:
        print("\nBlockers:")
        shown = report["blockers"][:12]
        for blocker in shown:
            print(f"  - {blocker}")
        omitted = len(report["blockers"]) - len(shown)
        if omitted > 0:
            print(f"  - ... and {omitted} more (pass --json for the full list)")


def _print_receipt_report(report: Mapping[str, Any]) -> None:
    status = "PASS" if report["ok"] else "INCOMPLETE / FAIL"
    print(
        f"Windows x86-64 Verification Receipt [{status}]: "
        f"{report['passed_count']}/{report['total_items']} passed "
        f"(failed={report['failed_count']}, pending={report['pending_count']}, "
        f"blocked={report['blocked_count']})"
    )
    if report["blockers"]:
        for blocker in report["blockers"]:
            print(f"  - {blocker}")


def _print_gate_report(report: Mapping[str, Any]) -> None:
    status = "PUBLIC-RELEASE READY" if report["ok"] else "NOT READY"
    print(f"=== Desktop Hot Seat Public-Release Gate [{status}] ===\n")
    rs = report.get("readiness_summary")
    if rs:
        local_ok = rs["local_code_and_workflow_ready"]
        ext = rs["external_operator_prerequisites"]
        local_detail = ["workflow parity OK" if rs["workflow_parity_ok"] else "workflow parity FAIL"]
        if rs.get("local_packaging_tools_ready") is True:
            local_detail.append("local host packaging/signing tools OK")
        elif rs.get("local_packaging_tools_ready") is False:
            local_detail.append("local host packaging/signing tools missing")
        print("Readiness Summary:")
        print(
            f"  Local code & workflow readiness: {'PASS' if local_ok else 'FAIL'} "
            f"({'; '.join(local_detail)})"
        )
        print(
            f"  External operator prerequisites: {'READY' if ext['ready'] else 'BLOCKED'} "
            f"({len(ext['action_items'])} remaining)"
        )
        for item in ext["action_items"]:
            print(f"    - {item}")
        print()
    if "workflow_parity" in report:
        _print_workflow_report(report["workflow_parity"])
        print()
    _print_secrets_report(report["secrets"])
    print()
    _print_audit_report(report["release"])
    print()
    win = report["windows_verification"]
    if "failed_count" in win:
        _print_receipt_report(win)
    else:
        print(f"Windows x86-64 Live Verification [PENDING]: {win['blockers'][0]}")


# ------------------------------------------------------------------ CLI


def _build_parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument(
        "--json",
        action="store_true",
        default=argparse.SUPPRESS,
        help="emit machine-readable JSON output",
    )

    ap = argparse.ArgumentParser(
        description=__doc__.splitlines()[0],
        parents=[common],
    )
    sub = ap.add_subparsers(dest="command", required=True)

    p_sec = sub.add_parser(
        "check-secrets",
        parents=[common],
        help="audit the 6 required GitHub Actions signing secrets and print setup commands",
    )
    p_sec.add_argument("--repo", help="GitHub OWNER/REPO slug (default: inferred from git origin)")
    p_sec.add_argument(
        "--secrets-json",
        type=Path,
        help="inspect a local JSON file matching `gh secret list --json name,updatedAt` instead of calling gh",
    )
    p_sec.add_argument(
        "--local-preflight",
        action="store_true",
        help="also report local host signing tool and keychain readiness via package_hotseat.signing_preflight()",
    )

    p_drift = sub.add_parser(
        "check-drift",
        parents=[common],
        help="compare the published `hotseat` release against main across Hot Seat paths",
    )
    p_drift.add_argument("--tag", default=DEFAULT_TAG, help=f"release tag to inspect (default: {DEFAULT_TAG})")
    p_drift.add_argument("--repo", help="GitHub OWNER/REPO slug (default: inferred from git origin)")
    p_drift.add_argument("--head", default="main", help="git ref to compare freshness against (default: main)")
    p_drift.add_argument(
        "--published-sha",
        help="compare this explicit commit SHA against --head without calling GitHub",
    )
    p_drift.add_argument("--release-json", type=Path, help="read release metadata JSON from a local file")
    p_drift.add_argument(
        "--max-commits",
        type=int,
        default=25,
        help="maximum number of unshipped Hot Seat commits to list (default: 25)",
    )
    p_drift.add_argument(
        "--require-fix",
        action="append",
        default=[],
        metavar="PR_OR_SHA",
        help="require an additional PR number (e.g. 9048) or commit SHA to be included in the release",
    )

    p_wf = sub.add_parser(
        "check-workflow",
        parents=[common],
        help="verify .github/workflows/hotseat-bundle.yml matches release-gate secrets, assets, and guards 1-to-1",
    )
    p_wf.add_argument(
        "--workflow",
        type=Path,
        help=f"workflow YAML path to inspect (default: {WORKFLOW_REL_PATH})",
    )

    p_aud = sub.add_parser(
        "audit-release",
        parents=[common],
        help="audit the published `hotseat` GitHub Release (or local dir/fixture) read-only",
    )
    p_aud.add_argument("--tag", default=DEFAULT_TAG, help=f"release tag to audit (default: {DEFAULT_TAG})")
    p_aud.add_argument("--repo", help="GitHub OWNER/REPO slug (default: inferred from git origin)")
    p_aud.add_argument("--head", default="main", help="git ref to compare freshness against (default: main)")
    p_aud.add_argument("--from-dir", type=Path, help="audit local archives + SHA256SUMS.txt in this directory")
    p_aud.add_argument("--release-json", type=Path, help="read release metadata JSON from a local file")
    p_aud.add_argument("--latest-json", type=Path, help="read latest release metadata JSON from a local file")
    p_aud.add_argument("--sha256sums", type=Path, help="read SHA256SUMS.txt from a local file")
    p_aud.add_argument("--allow-draft", action="store_true", help="do not fail when auditing a draft release")
    p_aud.add_argument(
        "--allow-unsigned",
        action="store_true",
        help="do not fail when the audited prerelease is still unsigned (still checks integrity & freshness)",
    )
    p_aud.add_argument(
        "--skip-git-freshness",
        action="store_true",
        help="skip git commit lag and critical-fix ancestry checks",
    )
    p_aud.add_argument(
        "--verify-macos-signature",
        action="store_true",
        help="download (or read from --from-dir) the macOS zip, unpack with ditto, and verify signatures",
    )
    p_aud.add_argument(
        "--require-fix",
        action="append",
        default=[],
        metavar="PR_OR_SHA",
        help="require an additional PR number (e.g. 9048) or commit SHA to be included in the release",
    )

    p_win = sub.add_parser(
        "windows-checklist",
        parents=[common],
        help="print/export the 8-item Windows x86-64 Civ VI verification checklist or validate a receipt",
    )
    p_win.add_argument(
        "--format",
        choices=("markdown", "json", "receipt"),
        default="markdown",
        help="output format when generating the checklist (default: markdown)",
    )
    p_win.add_argument("--out", type=Path, help="write checklist or receipt template to this file")
    p_win.add_argument(
        "--validate-receipt",
        type=Path,
        metavar="RECEIPT_JSON",
        help="validate a completed Windows verification receipt JSON file",
    )

    p_gate = sub.add_parser(
        "gate",
        parents=[common],
        help="run check-secrets + audit-release + Windows receipt check as one public-release gate",
    )
    p_gate.add_argument("--tag", default=DEFAULT_TAG, help=f"release tag to audit (default: {DEFAULT_TAG})")
    p_gate.add_argument("--repo", help="GitHub OWNER/REPO slug (default: inferred from git origin)")
    p_gate.add_argument("--head", default="main", help="git ref to compare freshness against (default: main)")
    p_gate.add_argument("--local-preflight", action="store_true", help="include local host signing preflight")
    p_gate.add_argument(
        "--verify-macos-signature",
        action="store_true",
        help="also download and verify signatures on the published macOS zip",
    )
    p_gate.add_argument(
        "--windows-receipt",
        type=Path,
        help="completed Windows x86-64 verification receipt JSON file",
    )
    return ap


def main(argv: Sequence[str] | None = None) -> int:
    parser = _build_parser()
    args = parser.parse_args(argv)
    as_json = bool(getattr(args, "json", False))

    try:
        if args.command == "check-secrets":
            report = check_secrets(
                repo=args.repo,
                secrets_json_path=args.secrets_json,
                include_local_preflight=args.local_preflight,
            )
            if as_json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                _print_secrets_report(report)
            return EXIT_READY if report["ok"] else EXIT_NOT_READY

        if args.command == "check-drift":
            report = check_release_drift(
                tag=args.tag,
                repo=args.repo,
                head_ref=args.head,
                published_sha=args.published_sha,
                release_json_path=args.release_json,
                extra_fixes=args.require_fix,
                max_commits=args.max_commits,
            )
            if as_json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                _print_drift_report(report)
            return EXIT_READY if report["ok"] else EXIT_NOT_READY

        if args.command == "check-workflow":
            report = check_workflow_parity(workflow_path=args.workflow)
            if as_json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                _print_workflow_report(report)
            return EXIT_READY if report["ok"] else EXIT_NOT_READY

        if args.command == "audit-release":
            report = audit_release(
                tag=args.tag,
                repo=args.repo,
                head_ref=args.head,
                from_dir=args.from_dir,
                release_json_path=args.release_json,
                latest_json_path=args.latest_json,
                sha256sums_path=args.sha256sums,
                allow_draft=args.allow_draft,
                allow_unsigned=args.allow_unsigned,
                skip_git_freshness=args.skip_git_freshness,
                verify_macos_signature=args.verify_macos_signature,
                extra_fixes=args.require_fix,
            )
            if as_json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                _print_audit_report(report)
            return EXIT_READY if report["ok"] else EXIT_NOT_READY

        if args.command == "windows-checklist":
            if args.validate_receipt is not None:
                report = validate_windows_receipt(args.validate_receipt)
                if as_json:
                    print(json.dumps(report, indent=2, sort_keys=True))
                else:
                    _print_receipt_report(report)
                return EXIT_READY if report["ok"] else EXIT_NOT_READY

            checklist = build_windows_checklist()
            fmt = "json" if as_json and args.format == "markdown" else args.format
            if fmt == "receipt":
                rendered = json.dumps(checklist["receipt_template"], indent=2) + "\n"
            elif fmt == "json":
                rendered = json.dumps(checklist, indent=2, sort_keys=True) + "\n"
            else:
                rendered = render_windows_checklist_markdown(checklist)
            if args.out is not None:
                args.out.parent.mkdir(parents=True, exist_ok=True)
                args.out.write_text(rendered, encoding="utf-8")
                if not as_json:
                    print(f"wrote {args.out}")
                else:
                    print(json.dumps({"ok": True, "wrote": str(args.out), "format": fmt}, indent=2))
            else:
                sys.stdout.write(rendered)
            return EXIT_READY

        if args.command == "gate":
            report = run_full_gate(
                tag=args.tag,
                repo=args.repo,
                head_ref=args.head,
                include_local_preflight=args.local_preflight,
                verify_macos_signature=args.verify_macos_signature,
                windows_receipt=args.windows_receipt,
            )
            if as_json:
                print(json.dumps(report, indent=2, sort_keys=True))
            else:
                _print_gate_report(report)
            return EXIT_READY if report["ok"] else EXIT_NOT_READY

        raise GateError(f"unknown command: {args.command}")
    except GateError as err:
        if as_json:
            print(json.dumps({"ok": False, "error": str(err)}, indent=2, sort_keys=True))
        else:
            print(f"error: {err}", file=sys.stderr)
        return EXIT_ERROR


if __name__ == "__main__":
    raise SystemExit(main())
