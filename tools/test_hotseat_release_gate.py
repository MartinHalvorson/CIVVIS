#!/usr/bin/env python3
"""Hermetic unit tests for `tools/hotseat_release_gate.py`."""

from __future__ import annotations

import hashlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import hotseat_release_gate as gate  # noqa: E402
import package_hotseat as pack  # noqa: E402
import test_no_personal_information as no_pii  # noqa: E402

THIN = bytes.fromhex("cffaedfe") + b"\0" * 28
SHA_A = "a" * 64
SHA_B = "b" * 64
SHA_C = "c" * 64


def _proc(stdout: str = "", stderr: str = "", returncode: int = 0):
    return type("Done", (), {"stdout": stdout, "stderr": stderr, "returncode": returncode})()


def _signed_body(sha: str, run_id: str = "50000000001", *, arm64: bool = True) -> str:
    lines = [
        "CIVVIS for Civilization VI: play a Hot Seat game of your own Civ VI against CIVVIS.",
        "",
        "macOS: signed with a Developer ID and notarized by Apple.",
        "Windows: signed. With the game, so far tested to turn 57 on one Snapdragon laptop, not yet on an Intel or AMD computer.",
    ]
    if arm64:
        lines.append("Windows on ARM (Snapdragon): take civvis-hotseat-windows-arm64.zip.")
    lines.append("")
    lines.append(f"Built from {sha} by run {run_id}.")
    return "\n".join(lines) + "\n"


def _unsigned_body(sha: str, run_id: str = "49991194101") -> str:
    return (
        "CIVVIS for Civilization VI: play a Hot Seat game of your own Civ VI against CIVVIS.\n\n"
        "macOS: not signed with a Developer ID, so a browser download is stopped on first open.\n"
        "Windows: not signed, so SmartScreen warns on first open. With the game, so far tested to turn 57 on one Snapdragon laptop, not yet on an Intel or AMD computer.\n"
        "Windows on ARM (Snapdragon): take civvis-hotseat-windows-arm64.zip.\n\n"
        f"Built from {sha} by run {run_id}.\n"
    )


def _release_payload(
    *,
    tag: str = "hotseat",
    prerelease: bool = True,
    draft: bool = False,
    target_sha: str = "1" * 40,
    body: str | None = None,
    include_arm64: bool = False,
    include_sums: bool = True,
    mac_sha: str = SHA_A,
    win_sha: str = SHA_B,
    arm_sha: str = SHA_C,
    published_at: str = "2026-12-24T12:00:00Z",
    asset_updated_at: str | None = None,
) -> dict:
    updated = asset_updated_at or published_at
    assets = [
        {"name": gate.MACOS_ASSET, "size": 1024, "digest": f"sha256:{mac_sha}", "updated_at": updated},
        {"name": gate.WINDOWS_X64_ASSET, "size": 2048, "digest": f"sha256:{win_sha}", "updated_at": updated},
    ]
    if include_arm64:
        assets.append({
            "name": gate.WINDOWS_ARM64_ASSET,
            "size": 2000,
            "digest": f"sha256:{arm_sha}",
            "updated_at": updated,
        })
    if include_sums:
        assets.append({
            "name": gate.CHECKSUM_ASSET,
            "size": 256,
            "digest": "sha256:" + "d" * 64,
            "updated_at": updated,
        })
    return {
        "tag_name": tag,
        "name": "CIVVIS for Civilization VI (hot seat)",
        "draft": draft,
        "prerelease": prerelease,
        "target_commitish": target_sha,
        "published_at": published_at,
        "html_url": "https://github.com/OWNER/CIVVIS/releases/tag/hotseat",
        "body": _signed_body(target_sha, arm64=include_arm64) if body is None else body,
        "assets": assets,
    }


def _sha_text(*, include_arm64: bool = False, mac_sha: str = SHA_A, win_sha: str = SHA_B,
              arm_sha: str = SHA_C) -> str:
    rows = [
        f"{mac_sha}  {gate.MACOS_ASSET}",
        f"{win_sha}  {gate.WINDOWS_X64_ASSET}",
    ]
    if include_arm64:
        rows.append(f"{arm_sha}  {gate.WINDOWS_ARM64_ASSET}")
    return "\n".join(rows) + "\n"


def _make_git_repo(root: Path) -> dict[str, str]:
    """Create a small real temporary git repo with base, 3 critical fixes, and an unrelated doc commit."""
    def git(*args: str) -> str:
        res = subprocess.run(
            ["git", "-C", str(root), *args],
            check=True,
            capture_output=True,
            text=True,
        )
        return res.stdout.strip()

    git("init", "-b", "main")
    git("config", "user.name", "CIVVIS Test")
    git("config", "user.email", "test@civvis.invalid")

    def commit(rel: str, content: str, msg: str) -> str:
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")
        git("add", rel)
        git("commit", "-m", msg)
        return git("rev-parse", "HEAD")

    base = commit("tools/package_hotseat.py", "# base\n", "Initial packaging (#8177)")
    fix_9048 = commit(
        "tools/civ6_control/rivals/Workshop.txt",
        "workshop\n",
        "Harden desktop hot seat signing checks and Windows parity (#9048)",
    )
    fix_9307 = commit(
        "tools/civ6_control/mod/CivvisControlHeartbeat.lua",
        "-- fixed\n",
        "Hot Seat: seat watch crash fix (#9307)",
    )
    fix_9331 = commit(
        "tools/civ6_control/mod/NotificationPanel_Civvis.lua",
        "-- fixed\n",
        "Hot Seat: notification list memory corruption fix (#9331)",
    )
    unrelated = commit("README.md", "# unrelated change\n", "Update unrelated docs (#9350)")
    return {
        "base": base,
        "fix_9048": fix_9048,
        "fix_9307": fix_9307,
        "fix_9331": fix_9331,
        "unrelated": unrelated,
    }


def _complete_windows_receipt() -> dict:
    receipt = gate.build_windows_receipt_template()
    receipt["environment"].update(
        {
            "windows_version": "Windows 11 Pro 24H2 (26100)",
            "arch": "x86_64",
            "bundle_sha256": SHA_B,
            "bundle_revision": "9" * 40,
            "civ6_version": "1.0.12.54 Gathering Storm",
            "directx_tested": ["DX11", "DX12"],
            "steam_library_path_kind": "default_program_files_x86",
            "recorded_at_utc": "2026-12-24T17:00:00Z",
        }
    )
    for item_id, entry in receipt["items"].items():
        entry["status"] = "pass"
        entry["notes"] = f"verified {item_id}"
        for field in list(entry["evidence"]):
            entry["evidence"][field] = f"measured-{field}"
    return receipt


class CheckSecretsTest(unittest.TestCase):
    def test_zero_signing_secrets_reports_all_six_missing_with_clean_setup_commands(self):
        report = gate.check_secrets(
            secrets_list=[
                {"name": "CLOUDFLARE_ACCOUNT_ID", "updatedAt": "2026-08-04T10:29:47Z"},
                {"name": "CLOUDFLARE_API_TOKEN", "updatedAt": "2026-08-04T10:28:14Z"},
            ]
        )
        self.assertFalse(report["ok"])
        self.assertFalse(report["public_release_ready"])
        self.assertEqual(report["required_total"], 6)
        self.assertEqual(report["configured_count"], 0)
        self.assertEqual(report["missing_count"], 6)
        self.assertEqual(report["other_repository_secrets_count"], 2)
        self.assertFalse(report["macos_signing_ready"])
        self.assertFalse(report["macos_notarization_ready"])
        self.assertFalse(report["windows_signing_ready"])
        self.assertEqual(len(report["setup_commands"]), 6)
        # Setup commands must never leak personal info or hardcode a repository owner.
        serialized = json.dumps(report)
        self.assertEqual(list(no_pii.findings(serialized.encode("utf-8"))), [])

    def test_partial_signing_secrets_tracks_each_platform_readiness_independently(self):
        mac_only = gate.check_secrets(
            secrets_list=[
                {"name": "APPLE_DEVELOPER_ID_P12"},
                {"name": "APPLE_DEVELOPER_ID_P12_PASSWORD"},
            ]
        )
        self.assertFalse(mac_only["ok"])
        self.assertTrue(mac_only["macos_signing_ready"])
        self.assertFalse(mac_only["macos_notarization_ready"])
        self.assertFalse(mac_only["windows_signing_ready"])
        self.assertEqual(mac_only["configured_count"], 2)
        self.assertEqual(mac_only["missing_count"], 4)

        all_six = gate.check_secrets(
            secrets_list=[{"name": spec.name, "updatedAt": "2026-12-24T16:00:00Z"}
                          for spec in gate.REQUIRED_SECRETS]
        )
        self.assertTrue(all_six["ok"])
        self.assertTrue(all_six["macos_signing_ready"])
        self.assertTrue(all_six["macos_notarization_ready"])
        self.assertTrue(all_six["windows_signing_ready"])
        self.assertEqual(all_six["missing"], [])
        self.assertEqual(all_six["setup_commands"], [])
        self.assertEqual(all_six["blockers"], [])

    def test_live_gh_query_always_passes_explicit_repo_flag(self):
        seen: list[list[str]] = []

        def fake_run(cmd, **_kwargs):
            seen.append([str(x) for x in cmd])
            return _proc(stdout=json.dumps([{"name": s.name} for s in gate.REQUIRED_SECRETS]))

        report = gate.check_secrets(
            repo="OWNER/CIVVIS",
            run=fake_run,
            which=lambda _: "/usr/local/bin/gh",
        )
        self.assertTrue(report["ok"])
        self.assertEqual(
            seen,
            [["gh", "secret", "list", "-R", "OWNER/CIVVIS", "--json", "name,updatedAt"]],
        )

    def test_missing_gh_or_bad_json_raises_gate_error_and_exits_2(self):
        with self.assertRaises(gate.GateError):
            gate.check_secrets(repo="OWNER/CIVVIS", which=lambda _: None)

        with tempfile.TemporaryDirectory() as scratch:
            bad = Path(scratch) / "bad.json"
            bad.write_text("{not-json", encoding="utf-8")
            buf_out, buf_err = io.StringIO(), io.StringIO()
            with redirect_stdout(buf_out), redirect_stderr(buf_err):
                code = gate.main(["check-secrets", "--secrets-json", str(bad), "--json"])
            self.assertEqual(code, gate.EXIT_ERROR)
            parsed = json.loads(buf_out.getvalue())
            self.assertFalse(parsed["ok"])
            self.assertIn("error", parsed)

    def test_local_preflight_embeds_package_hotseat_signing_preflight(self):
        def fake_run(cmd, **_kwargs):
            return _proc(stdout="     0 valid identities found\n")

        report = gate.check_secrets(
            secrets_list=[],
            include_local_preflight=True,
            run=fake_run,
            which=lambda _: "/usr/bin/tool",
            environ={},
            system="darwin",
        )
        self.assertIn("local_preflight", report)
        self.assertEqual(report["local_preflight"]["platform"], "macos")
        self.assertFalse(report["local_preflight"]["ready_for_developer_id"])

    def test_required_secrets_match_hotseat_bundle_workflow(self):
        workflow = (pack.REPO / ".github" / "workflows" / "hotseat-bundle.yml").read_text(encoding="utf-8")
        for spec in gate.REQUIRED_SECRETS:
            self.assertIn(f"secrets.{spec.name}", workflow)


class AuditReleaseTest(unittest.TestCase):
    def test_parse_sha256sums_handles_valid_and_malformed_inputs(self):
        entries, errs = gate.parse_sha256sums(
            f"{SHA_A}  ./{gate.MACOS_ASSET}\r\n{SHA_B} *{gate.WINDOWS_X64_ASSET}\n"
        )
        self.assertEqual(errs, [])
        self.assertEqual(entries, {gate.MACOS_ASSET: SHA_A, gate.WINDOWS_X64_ASSET: SHA_B})

        _, bad_errs = gate.parse_sha256sums("not-a-sha  foo.zip\n")
        self.assertEqual(len(bad_errs), 1)

        _, dup_errs = gate.parse_sha256sums(f"{SHA_A}  a.zip\n{SHA_B}  a.zip\n")
        self.assertTrue(any("duplicate" in e for e in dup_errs))

        _, empty_errs = gate.parse_sha256sums("   \n")
        self.assertEqual(empty_errs, ["SHA256SUMS.txt is empty"])

    def test_prerelease_and_not_latest_guards_catch_misconfiguration(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            shas = _make_git_repo(repo)
            fixes = (
                gate.CriticalFix(9048, shas["fix_9048"], "fix 9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "fix 9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "fix 9331"),
            )

            # All green: prerelease=True, draft=False, latest=v0.7.12, signed, fresh, 3 assets covered.
            good = gate.audit_release(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(target_sha=shas["fix_9331"], include_arm64=True),
                latest_payload={"tag_name": "v0.7.12"},
                sha256sums_text=_sha_text(include_arm64=True),
                critical_fixes=fixes,
            )
            self.assertTrue(good["ok"], good["blockers"])
            self.assertEqual(good["url"], "https://civvis.ai/github/releases/tag/hotseat")
            self.assertEqual(good["revision_freshness"]["commits_behind"], 1)
            self.assertEqual(good["revision_freshness"]["hotseat_commits_behind"], 0)
            self.assertEqual(good["revision_freshness"]["missing_critical_fixes"], [])

            # Prerelease=False OR latest==hotseat MUST fail!
            hijacked = gate.audit_release(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(prerelease=False, target_sha=shas["fix_9331"]),
                latest_payload={"tag_name": "hotseat"},
                sha256sums_text=_sha_text(),
                critical_fixes=fixes,
            )
            self.assertFalse(hijacked["ok"])
            self.assertFalse(hijacked["prerelease_guard"]["ok"])
            self.assertEqual(len(hijacked["prerelease_guard"]["errors"]), 2)

            # Draft release fails by default, passes when allow_draft=True.
            draft = gate.audit_release(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(draft=True, target_sha=shas["fix_9331"]),
                latest_payload={"tag_name": "v0.7.12"},
                sha256sums_text=_sha_text(),
                critical_fixes=fixes,
            )
            self.assertFalse(draft["ok"])
            draft_ok = gate.audit_release(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(draft=True, target_sha=shas["fix_9331"]),
                latest_payload={"tag_name": "v0.7.12"},
                sha256sums_text=_sha_text(),
                allow_draft=True,
                critical_fixes=fixes,
            )
            self.assertTrue(draft_ok["ok"], draft_ok["blockers"])

    def test_sha256sums_catches_missing_arm64_entry_and_digest_mismatch(self):
        # windows-arm64 asset present in release, but missing from SHA256SUMS.txt.
        uncovered = gate.audit_release(
            repo="OWNER/CIVVIS",
            release_payload=_release_payload(include_arm64=True),
            latest_payload={"tag_name": "v0.7.12"},
            sha256sums_text=_sha_text(include_arm64=False),
            skip_git_freshness=True,
        )
        self.assertFalse(uncovered["ok"])
        self.assertEqual(uncovered["sha256sums_integrity"]["uncovered_archives"],
                         [gate.WINDOWS_ARM64_ASSET])

        # Digest mismatch on macOS zip.
        mismatch = gate.audit_release(
            repo="OWNER/CIVVIS",
            release_payload=_release_payload(mac_sha=SHA_A),
            latest_payload={"tag_name": "v0.7.12"},
            sha256sums_text=_sha_text(mac_sha="f" * 64),
            skip_git_freshness=True,
        )
        self.assertFalse(mismatch["ok"])
        self.assertFalse(mismatch["sha256sums_integrity"]["digest_checks"][gate.MACOS_ASSET]["matches"])

    def test_revision_freshness_flags_stale_release_missing_9048_9307_9331(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            shas = _make_git_repo(repo)
            fixes = (
                gate.CriticalFix(9048, shas["fix_9048"], "fix 9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "fix 9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "fix 9331"),
            )
            stale = gate.audit_release(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(
                    target_sha=shas["base"],
                    body=_unsigned_body(shas["base"]),
                    include_arm64=True,
                ),
                latest_payload={"tag_name": "v0.7.12"},
                sha256sums_text=_sha_text(include_arm64=True),
                critical_fixes=fixes,
            )
            self.assertFalse(stale["ok"])
            self.assertTrue(stale["prerelease_guard"]["ok"])
            self.assertTrue(stale["sha256sums_integrity"]["ok"])
            self.assertFalse(stale["revision_freshness"]["ok"])
            self.assertFalse(stale["signing_claims"]["ok"])
            self.assertEqual(stale["revision_freshness"]["commits_behind"], 4)
            self.assertEqual(stale["revision_freshness"]["hotseat_commits_behind"], 3)
            missing_prs = [f["pr"] for f in stale["revision_freshness"]["missing_critical_fixes"]]
            self.assertEqual(missing_prs, [9048, 9307, 9331])

            # Target commitish vs notes Built from mismatch is caught too.
            disagree = gate.audit_release(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(
                    target_sha=shas["fix_9331"],
                    body=_signed_body(shas["base"]),
                ),
                latest_payload={"tag_name": "v0.7.12"},
                sha256sums_text=_sha_text(),
                critical_fixes=fixes,
            )
            self.assertFalse(disagree["revision_freshness"]["ok"])
            self.assertTrue(any("disagrees" in e for e in disagree["revision_freshness"]["errors"]))

    def test_from_dir_hashes_real_files_and_detects_tampering(self):
        with tempfile.TemporaryDirectory() as scratch:
            d = Path(scratch)
            mac = d / gate.MACOS_ASSET
            win = d / gate.WINDOWS_X64_ASSET
            mac.write_bytes(b"fake mac zip bytes")
            win.write_bytes(b"fake win zip bytes")
            mac_sha = hashlib.sha256(mac.read_bytes()).hexdigest()
            win_sha = hashlib.sha256(win.read_bytes()).hexdigest()
            (d / gate.CHECKSUM_ASSET).write_text(
                f"{mac_sha}  {gate.MACOS_ASSET}\n{win_sha}  {gate.WINDOWS_X64_ASSET}\n",
                encoding="utf-8",
            )
            ok = gate.audit_release(from_dir=d, allow_unsigned=True)
            self.assertTrue(ok["ok"], ok["blockers"])
            self.assertTrue(ok["sha256sums_integrity"]["ok"])

            # Tamper 1 byte in macOS zip -> checksum fails.
            mac.write_bytes(b"fake mac zip byte!")
            tampered = gate.audit_release(from_dir=d, allow_unsigned=True)
            self.assertFalse(tampered["ok"])
            self.assertFalse(tampered["sha256sums_integrity"]["ok"])

    def test_verify_macos_archive_checks_bundle_signature_manifest_and_workshop_txt(self):
        dev_id_info = (
            "Executable=/x/CIVVIS.app/Contents/MacOS/civvis-hotseat\n"
            "CodeDirectory v=20500 size=512 flags=0x10000(runtime) hashes=10+7 location=embedded\n"
            "Authority=Developer ID Application: Example Studio (TEAM123456)\n"
            "Timestamp=Dec 24, 2026 at 3:00:00 AM\n"
            "TeamIdentifier=TEAM123456\n"
        )
        adhoc_info = (
            "CodeDirectory v=20400 size=400 flags=0x2(adhoc) hashes=8+5 location=embedded\n"
            "Signature=adhoc\n"
            "TeamIdentifier=not set\n"
        )

        def make_fake_runner(*, dev_id: bool, include_workshop: bool):
            def fake_run(cmd, **_kwargs):
                parts = [str(x) for x in cmd]
                if parts[:3] == ["ditto", "-x", "-k"]:
                    dest = Path(parts[-1])
                    app = dest / "CIVVIS.app"
                    (app / "Contents/MacOS").mkdir(parents=True, exist_ok=True)
                    (app / "Contents/Frameworks/civ6_control/rivals").mkdir(parents=True, exist_ok=True)
                    (app / "Contents/MacOS/civvis-hotseat").write_bytes(THIN)
                    (app / "Contents/Frameworks/bundle.json").write_text(
                        json.dumps({"revision": "9" * 40, "signing": "notarized" if dev_id else "adhoc"}),
                        encoding="utf-8",
                    )
                    if include_workshop:
                        (app / "Contents/Frameworks/civ6_control/rivals/Workshop.txt").write_text(
                            "ok\n", encoding="utf-8"
                        )
                    return _proc()
                if parts[:2] == ["codesign", "-dvv"]:
                    return _proc(stderr=dev_id_info if dev_id else adhoc_info)
                if parts[:3] == ["xcrun", "stapler", "validate"] or parts[:2] == ["spctl", "--assess"]:
                    return _proc(returncode=0 if dev_id else 1, stderr="" if dev_id else "rejected")
                return _proc()
            return fake_run

        with tempfile.TemporaryDirectory() as scratch:
            zip_path = Path(scratch) / gate.MACOS_ASSET
            zip_path.write_bytes(b"zip-payload")
            expected = hashlib.sha256(b"zip-payload").hexdigest()

            ok = gate.verify_macos_archive(
                zip_path,
                expected_sha256=expected,
                require_developer_id=True,
                require_hardened=True,
                check_notarization=True,
                run=make_fake_runner(dev_id=True, include_workshop=True),
                system="darwin",
            )
            self.assertTrue(ok["ok"], ok["errors"])
            self.assertTrue(ok["bundle_manifest_found"])
            self.assertTrue(ok["rivals_workshop_txt_present"])
            self.assertTrue(ok["signature"]["signed_with_developer_id"])
            self.assertTrue(ok["signature"]["stapled"])
            self.assertTrue(ok["signature"]["gatekeeper_accepted"])

            bad = gate.verify_macos_archive(
                zip_path,
                expected_sha256=expected,
                require_developer_id=True,
                require_hardened=True,
                check_notarization=True,
                run=make_fake_runner(dev_id=False, include_workshop=False),
                system="darwin",
            )
            self.assertFalse(bad["ok"])
            self.assertFalse(bad["rivals_workshop_txt_present"])
            self.assertFalse(bad["signature"]["signed_with_developer_id"])
            self.assertTrue(any("Workshop.txt" in e for e in bad["errors"]))


class WindowsChecklistTest(unittest.TestCase):
    def test_checklist_has_all_eight_windows_verification_proofs_and_no_pii(self):
        checklist = gate.build_windows_checklist()
        self.assertEqual(checklist["item_count"], 8)
        ids = [item["id"] for item in checklist["items"]]
        self.assertEqual(
            ids,
            [
                "doctor_paths",
                "non_admin_mod_install",
                "automation_log_crlf",
                "sqlite_attach_orders",
                "sqlite_attach_spaces",
                "dx11_dx12_detection",
                "hotseat_turns_and_cover",
                "stop_and_ctrl_c",
            ],
        )
        md = gate.render_windows_checklist_markdown(checklist)
        for needle in (
            "doctor",
            "Program Files (x86)",
            "Automation.log",
            "CRLF",
            "C:\\Temp\\civvis runs",
            "CivilizationVI.exe",
            "CivilizationVI_DX12.exe",
            "--stop",
            "Ctrl-C",
        ):
            self.assertIn(needle, md)
        self.assertEqual(list(no_pii.findings(md.encode("utf-8"))), [])
        self.assertEqual(list(no_pii.findings(json.dumps(checklist).encode("utf-8"))), [])

    def test_receipt_validation_enforces_all_eight_proofs_and_metadata(self):
        with tempfile.TemporaryDirectory() as scratch:
            blank_path = Path(scratch) / "blank.json"
            blank_path.write_text(json.dumps(gate.build_windows_receipt_template()), encoding="utf-8")
            blank = gate.validate_windows_receipt(blank_path)
            self.assertFalse(blank["ok"])
            self.assertEqual(blank["pending_count"], 8)
            self.assertEqual(blank["passed_count"], 0)

            good_data = _complete_windows_receipt()
            good_path = Path(scratch) / "good.json"
            good_path.write_text(json.dumps(good_data), encoding="utf-8")
            good = gate.validate_windows_receipt(good_path)
            self.assertTrue(good["ok"], good["blockers"])
            self.assertEqual(good["passed_count"], 8)

            # Missing DX12 in directx_tested fails validation.
            no_dx12 = _complete_windows_receipt()
            no_dx12["environment"]["directx_tested"] = ["DX11"]
            no_dx12_path = Path(scratch) / "no_dx12.json"
            no_dx12_path.write_text(json.dumps(no_dx12), encoding="utf-8")
            res_dx = gate.validate_windows_receipt(no_dx12_path)
            self.assertFalse(res_dx["ok"])
            self.assertTrue(any("DX12" in b for b in res_dx["blockers"]))

            # Marking pass with an empty evidence field fails validation.
            empty_ev = _complete_windows_receipt()
            empty_ev["items"]["sqlite_attach_spaces"]["evidence"]["orders_source"] = ""
            empty_ev_path = Path(scratch) / "empty_ev.json"
            empty_ev_path.write_text(json.dumps(empty_ev), encoding="utf-8")
            res_ev = gate.validate_windows_receipt(empty_ev_path)
            self.assertFalse(res_ev["ok"])
            self.assertEqual(res_ev["failed"], ["sqlite_attach_spaces"])

            # Wrong schema version raises GateError (exit 2).
            bad_schema = Path(scratch) / "bad_schema.json"
            bad_schema.write_text(json.dumps({"schema_version": "wrong", "items": {}}), encoding="utf-8")
            with self.assertRaises(gate.GateError):
                gate.validate_windows_receipt(bad_schema)

    def test_cli_exports_receipt_and_validates_with_strict_exit_codes(self):
        with tempfile.TemporaryDirectory() as scratch:
            out_path = Path(scratch) / "receipt.json"
            buf = io.StringIO()
            with redirect_stdout(buf):
                code = gate.main(["windows-checklist", "--format", "receipt", "--out", str(out_path)])
            self.assertEqual(code, gate.EXIT_READY)
            self.assertTrue(out_path.is_file())

            # Blank receipt exits 1.
            buf_val = io.StringIO()
            with redirect_stdout(buf_val):
                code_blank = gate.main(["--json", "windows-checklist", "--validate-receipt", str(out_path)])
            self.assertEqual(code_blank, gate.EXIT_NOT_READY)
            self.assertEqual(json.loads(buf_val.getvalue())["pending_count"], 8)

            # Completed receipt exits 0.
            out_path.write_text(json.dumps(_complete_windows_receipt()), encoding="utf-8")
            buf_ok = io.StringIO()
            with redirect_stdout(buf_ok):
                code_ok = gate.main(["windows-checklist", "--validate-receipt", str(out_path), "--json"])
            self.assertEqual(code_ok, gate.EXIT_READY)
            self.assertTrue(json.loads(buf_ok.getvalue())["ok"])


class CheckDriftTest(unittest.TestCase):
    def test_strategy_and_tactics_edits_count_without_simulator_or_report_noise(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            _make_git_repo(repo)

            def commit(paths, content):
                for rel in paths:
                    path = repo / rel
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_text(content, encoding="utf-8")
                subprocess.run(["git", "add", "--", *paths], cwd=repo, check=True)
                subprocess.run(["git", "commit", "-qm", "Fixture update"], cwd=repo, check=True)
                return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=repo, text=True).strip()

            def drift(base):
                return gate.check_release_drift(repo_root=repo, published_sha=base, critical_fixes=())

            registry = "src/ai/advanced/genes.rs"
            genes = """pub(super) const DEPLOYMENT_GENOME: &[&str] = &[
    "first",
];
pub(super) const BATCH_COLUMNS: &[i32] = &[
    1,
];
pub(super) const VERDICTS: &[i32] = &[
    2,
];
"""
            published = commit([registry], genes)
            report = genes.replace("1,", "7,").replace("2,", "3,")
            commit([registry], report)
            commit(["src/ai/advanced/battle_planner/tests.rs", "src/bin/civvis_orders/unit_tests.rs",
                    "src/ai/advanced/tests/tactics.rs", "src/host_tactics.rs", "src/bin/gene_screen.rs",
                    "src/bin/civvis_orders/embedded.rs", "data/strategy_elo.json", "docs/gene_ledger.json",
                    "deploy/live-screen-rules.txt"], "unrelated")
            clean = drift(published)
            self.assertTrue(clean["ok"], clean["blockers"])
            self.assertEqual(clean["hotseat_commits_behind"], 0)

            tactic = commit(["src/bin/civvis_orders/city_fire.rs"], "changed move")
            stale = drift(published)
            self.assertFalse(stale["ok"])
            self.assertEqual(stale["hotseat_commits_behind"], 1)
            self.assertEqual(stale["unshipped_hotseat_commits"][0]["sha"], tactic)

            changed = [commit([rel], "changed") for rel in (
                "src/ai/advanced/battle_planner/native_capital_relief.rs", "src/strategies.rs",
                "src/mirror/board.rs", "src/game/pathfinding/hidden_routes.rs",
                "deploy/live-force-on.txt", "deploy/hotseat-force-on.txt",
                "deploy/lane-force-on/science.txt")]
            changed.append(commit([registry], report.replace('"first"', '"second"')))
            report = drift(tactic)
            self.assertEqual(report["hotseat_commits_behind"], len(changed))
            self.assertEqual([c["sha"] for c in report["unshipped_hotseat_commits"]], changed[::-1])

    def test_drift_fails_closed_if_git_cannot_count_planner_changes(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            published = _make_git_repo(repo)["unrelated"]

            def fail_count(args, **kwargs):
                if "rev-list" in args and "--" in args:
                    return _proc(returncode=1)
                return subprocess.run(args, **kwargs)

            with self.assertRaisesRegex(gate.GateError, "could not count"):
                gate.check_release_drift(repo_root=repo, published_sha=published,
                                         run=fail_count, critical_fixes=())


    def test_check_drift_up_to_date_ignores_non_hotseat_commits(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            shas = _make_git_repo(repo)
            fixes = (
                gate.CriticalFix(9048, shas["fix_9048"], "fix 9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "fix 9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "fix 9331"),
            )
            report = gate.check_release_drift(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(
                    target_sha=shas["fix_9331"],
                    published_at="2026-12-03T04:33:27Z",
                    asset_updated_at="2026-12-26T05:43:23Z",
                ),
                critical_fixes=fixes,
            )
            self.assertTrue(report["ok"], report["blockers"])
            self.assertEqual(report["drift_status"], "up_to_date")
            self.assertEqual(report["commits_behind"], 1)
            self.assertEqual(report["commits_ahead"], 0)
            self.assertEqual(report["hotseat_commits_behind"], 0)
            self.assertEqual(report["unshipped_hotseat_commits"], [])
            self.assertEqual(report["release_published_at"], "2026-12-03T04:33:27Z")
            self.assertEqual(report["latest_asset_updated_at"], "2026-12-26T05:43:23Z")

    def test_check_drift_stale_lists_exact_unshipped_hotseat_commits_only(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            shas = _make_git_repo(repo)
            fixes = (
                gate.CriticalFix(9048, shas["fix_9048"], "fix 9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "fix 9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "fix 9331"),
            )
            report = gate.check_release_drift(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                published_sha=shas["base"],
                critical_fixes=fixes,
            )
            self.assertFalse(report["ok"])
            self.assertEqual(report["drift_status"], "stale")
            self.assertEqual(report["commits_behind"], 4)
            self.assertEqual(report["commits_ahead"], 0)
            self.assertEqual(report["hotseat_commits_behind"], 3)
            self.assertEqual([c["pr"] for c in report["unshipped_hotseat_commits"]], [9331, 9307, 9048])
            self.assertEqual(report["unshipped_hotseat_commits_truncated"], 0)
            self.assertEqual(list(no_pii.findings(json.dumps(report).encode("utf-8"))), [])

    def test_check_drift_diverged_branch_release_still_computes_unshipped_hotseat_commits(self):
        with tempfile.TemporaryDirectory() as scratch:
            repo = Path(scratch)
            shas = _make_git_repo(repo)
            # Simulate a release published from a PR branch commit off fix_9048 (not an ancestor of main).
            subprocess.run(
                ["git", "-C", str(repo), "checkout", "-b", "release-branch", shas["fix_9048"]],
                check=True,
                capture_output=True,
            )
            (repo / "tools/civ6_hotseat.py").write_text("# branch-only fix\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(repo), "add", "tools/civ6_hotseat.py"], check=True)
            subprocess.run(
                ["git", "-C", str(repo), "commit", "-m", "Branch-only Hot Seat change"],
                check=True,
                capture_output=True,
            )
            branch_sha = subprocess.run(
                ["git", "-C", str(repo), "rev-parse", "HEAD"],
                check=True,
                capture_output=True,
                text=True,
            ).stdout.strip()
            subprocess.run(["git", "-C", str(repo), "checkout", "main"], check=True, capture_output=True)

            fixes = (
                gate.CriticalFix(9048, shas["fix_9048"], "fix 9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "fix 9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "fix 9331"),
            )
            report = gate.check_release_drift(
                repo="OWNER/CIVVIS",
                repo_root=repo,
                release_payload=_release_payload(target_sha=branch_sha),
                critical_fixes=fixes,
            )
            self.assertFalse(report["ok"])
            self.assertEqual(report["drift_status"], "diverged")
            self.assertFalse(report["published_is_ancestor_of_head"])
            self.assertEqual(report["merge_base_sha"], shas["fix_9048"])
            self.assertEqual(report["commits_ahead"], 1)
            self.assertEqual(report["commits_behind"], 3)
            self.assertEqual(report["hotseat_commits_behind"], 2)
            self.assertEqual([c["pr"] for c in report["unshipped_hotseat_commits"]], [9331, 9307])
            self.assertEqual([f["pr"] for f in report["missing_critical_fixes"]], [9307, 9331])

    def test_check_drift_cli_exit_codes_and_output(self):
        head_sha = subprocess.run(
            ["git", "-C", str(pack.REPO), "rev-parse", "HEAD"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout.strip()
        buf = io.StringIO()
        with redirect_stdout(buf):
            code = gate.main(["check-drift", "--published-sha", head_sha, "--head", "HEAD", "--json"])
        self.assertEqual(code, gate.EXIT_READY)
        parsed = json.loads(buf.getvalue())
        self.assertTrue(parsed["ok"])
        self.assertEqual(parsed["drift_status"], "up_to_date")
        self.assertEqual(parsed["hotseat_commits_behind"], 0)


class WorkflowParityTest(unittest.TestCase):
    def test_live_hotseat_bundle_workflow_matches_release_gate_one_to_one(self):
        report = gate.check_workflow_parity(repo_root=pack.REPO)
        self.assertTrue(report["ok"], report["blockers"])
        self.assertTrue(report["secrets"]["ok"])
        self.assertEqual(
            report["secrets"]["workflow_secrets"],
            sorted(spec.name for spec in gate.REQUIRED_SECRETS),
        )
        self.assertTrue(report["assets"]["ok"])
        self.assertEqual(
            report["assets"]["workflow_archives"],
            sorted(gate.KNOWN_ARCHIVE_ASSETS),
        )
        self.assertTrue(report["assets"]["checksum_verified"])
        self.assertTrue(report["assets"]["tag_matches"])
        self.assertTrue(report["permissions_and_guards"]["ok"])
        self.assertTrue(report["pr_paths"]["ok"])
        self.assertEqual(report["pr_paths"]["uncovered_runtime_paths"], [])
        self.assertEqual(list(no_pii.findings(json.dumps(report).encode("utf-8"))), [])

    def test_release_checks_cannot_skip_an_archive_replay_or_its_checksum(self):
        orig = (pack.REPO / gate.WORKFLOW_REL_PATH).read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as scratch:
            path = Path(scratch) / "bundle.yml"
            for step in ("capture", "reference", "compare", "needs: archive-parity", "sha256sum -c -"):
                with self.subTest(step=step):
                    path.write_text(orig.replace(step, "omitted"), encoding="utf-8")
                    report = gate.check_workflow_parity(workflow_path=path, repo_root=Path(scratch))
                    self.assertFalse(report["permissions_and_guards"]["ok"])

    def test_workflow_parity_catches_secret_asset_permission_and_path_drift(self):
        orig = (pack.REPO / gate.WORKFLOW_REL_PATH).read_text(encoding="utf-8")
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)

            # 1. Undocumented secret in workflow -> fails missing_from_gate.
            wf_extra_secret = root / "extra_secret.yml"
            wf_extra_secret.write_text(
                orig + "\n# EXTRA: ${{ secrets.EXTRA_SIGN_KEY }}\n", encoding="utf-8"
            )
            rep_extra = gate.check_workflow_parity(workflow_path=wf_extra_secret, repo_root=root)
            self.assertFalse(rep_extra["ok"])
            self.assertEqual(rep_extra["secrets"]["missing_from_gate"], ["EXTRA_SIGN_KEY"])

            # 2. Missing required secret in workflow -> fails missing_from_workflow.
            wf_missing_secret = root / "missing_secret.yml"
            wf_missing_secret.write_text(
                orig.replace("secrets.WINDOWS_SIGN_COMMAND", "env.NO_SIGN"), encoding="utf-8"
            )
            rep_missing = gate.check_workflow_parity(workflow_path=wf_missing_secret, repo_root=root)
            self.assertFalse(rep_missing["ok"])
            self.assertEqual(rep_missing["secrets"]["missing_from_workflow"], ["WINDOWS_SIGN_COMMAND"])

            # 3. Unknown archive asset name in workflow -> fails assets parity.
            wf_extra_asset = root / "extra_asset.yml"
            wf_extra_asset.write_text(
                orig + "\n# civvis-hotseat-linux-x86_64.zip\n", encoding="utf-8"
            )
            rep_asset = gate.check_workflow_parity(workflow_path=wf_extra_asset, repo_root=root)
            self.assertFalse(rep_asset["ok"])
            self.assertEqual(
                rep_asset["assets"]["missing_from_gate"], ["civvis-hotseat-linux-x86_64.zip"]
            )

            # 4. Top-level write permission or dropped --latest=false -> fails permissions_and_guards.
            wf_bad_perm = root / "bad_perm.yml"
            wf_bad_perm.write_text(
                orig.replace("permissions:\n  contents: read", "permissions:\n  contents: write", 1)
                    .replace("--latest=false", ""),
                encoding="utf-8",
            )
            rep_perm = gate.check_workflow_parity(workflow_path=wf_bad_perm, repo_root=root)
            self.assertFalse(rep_perm["ok"])
            self.assertFalse(rep_perm["permissions_and_guards"]["top_level_contents_read_only"])
            self.assertFalse(rep_perm["permissions_and_guards"]["release_edit_prerelease_not_latest"])

            # 5. Unmapped runtime PR trigger path -> fails pr_paths parity.
            wf_unmapped = root / "unmapped.yml"
            wf_unmapped.write_text(
                orig.replace(
                    "      - .github/workflows/hotseat-bundle.yml",
                    "      - tools/new_untracked_hotseat_helper.py\n      - .github/workflows/hotseat-bundle.yml",
                    1,
                ),
                encoding="utf-8",
            )
            rep_path = gate.check_workflow_parity(workflow_path=wf_unmapped, repo_root=root)
            self.assertFalse(rep_path["ok"])
            self.assertEqual(
                rep_path["pr_paths"]["uncovered_runtime_paths"],
                ["tools/new_untracked_hotseat_helper.py"],
            )

            # CLI returns 0 on real workflow and 1 on drifted workflow.
            buf_ok, buf_bad = io.StringIO(), io.StringIO()
            with redirect_stdout(buf_ok):
                code_ok = gate.main(["check-workflow", "--json"])
            with redirect_stdout(buf_bad):
                code_bad = gate.main(["check-workflow", "--workflow", str(wf_extra_secret), "--json"])
            self.assertEqual(code_ok, gate.EXIT_READY)
            self.assertEqual(code_bad, gate.EXIT_NOT_READY)


class CombinedGateAndRepoInvariantsTest(unittest.TestCase):
    def test_run_full_gate_distinguishes_local_readiness_from_external_prerequisites(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            repo = root / "repo"
            repo.mkdir()
            shas = _make_git_repo(repo)

            def fake_run(cmd, **_kwargs):
                if list(cmd)[:2] == ["security", "find-identity"]:
                    return _proc(stdout="     0 valid identities found\n")
                return subprocess.run(cmd, **_kwargs)

            saved = gate.CRITICAL_HOTSEAT_FIXES
            gate.CRITICAL_HOTSEAT_FIXES = (
                gate.CriticalFix(9048, shas["fix_9048"], "9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "9331"),
            )
            try:
                rep = gate.run_full_gate(
                    repo="OWNER/CIVVIS",
                    repo_root=repo,
                    include_local_preflight=True,
                    secrets_list=[
                        {"name": "CLOUDFLARE_ACCOUNT_ID"},
                        {"name": "CLOUDFLARE_API_TOKEN"},
                    ],
                    release_payload=_release_payload(
                        target_sha=shas["base"],
                        body=_unsigned_body(shas["base"]),
                        include_arm64=True,
                    ),
                    latest_payload={"tag_name": "v0.7.13"},
                    sha256sums_text=_sha_text(include_arm64=True),
                    run=fake_run,
                    which=lambda _: "/usr/bin/tool",
                    environ={},
                    system="darwin",
                )
                rep_linux = gate.run_full_gate(
                    repo="OWNER/CIVVIS",
                    repo_root=repo,
                    include_local_preflight=True,
                    secrets_list=[],
                    release_payload=_release_payload(
                        target_sha=shas["base"],
                        body=_unsigned_body(shas["base"]),
                        include_arm64=True,
                    ),
                    latest_payload={"tag_name": "v0.7.13"},
                    sha256sums_text=_sha_text(include_arm64=True),
                    run=fake_run,
                    which=lambda _: "/usr/bin/tool",
                    environ={},
                    system="linux",
                )
            finally:
                gate.CRITICAL_HOTSEAT_FIXES = saved

            self.assertFalse(rep["ok"])
            self.assertTrue(rep["workflow_parity"]["ok"])
            rs = rep["readiness_summary"]
            self.assertTrue(rs["local_code_and_workflow_ready"])
            self.assertTrue(rs["local_packaging_tools_ready"])
            self.assertTrue(rs["workflow_parity_ok"])
            self.assertTrue(rep_linux["readiness_summary"]["local_code_and_workflow_ready"])
            self.assertIsNone(rep_linux["readiness_summary"]["local_packaging_tools_ready"])
            ext = rs["external_operator_prerequisites"]
            self.assertFalse(ext["ready"])
            self.assertEqual(ext["signing_secrets"]["configured_count"], 0)
            self.assertEqual(len(ext["signing_secrets"]["missing_names"]), 6)
            self.assertEqual(ext["published_release"]["drift_status"], "stale")
            self.assertEqual(ext["published_release"]["hotseat_commits_behind"], 3)
            self.assertEqual(ext["windows_x86_64_playtest"]["passed_count"], 0)
            self.assertEqual(len(ext["action_items"]), 3)

            rendered = io.StringIO()
            with redirect_stdout(rendered):
                gate._print_gate_report(rep)
            out = rendered.getvalue()
            self.assertIn("Local code & workflow readiness: PASS", out)
            self.assertIn("External operator prerequisites: BLOCKED", out)
            self.assertEqual(list(no_pii.findings(out.encode("utf-8"))), [])
            self.assertEqual(list(no_pii.findings(json.dumps(rep).encode("utf-8"))), [])

    def test_run_full_gate_passes_only_when_secrets_release_and_windows_receipt_all_pass(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            repo = root / "repo"
            repo.mkdir()
            shas = _make_git_repo(repo)
            receipt_path = root / "win.json"
            receipt_path.write_text(json.dumps(_complete_windows_receipt()), encoding="utf-8")

            all_secrets = [{"name": s.name} for s in gate.REQUIRED_SECRETS]
            rel = _release_payload(target_sha=shas["fix_9331"], include_arm64=True)
            sums = _sha_text(include_arm64=True)

            # Temporarily test with matching critical fixes for the synthetic repo.
            saved = gate.CRITICAL_HOTSEAT_FIXES
            gate.CRITICAL_HOTSEAT_FIXES = (
                gate.CriticalFix(9048, shas["fix_9048"], "9048"),
                gate.CriticalFix(9307, shas["fix_9307"], "9307"),
                gate.CriticalFix(9331, shas["fix_9331"], "9331"),
            )
            try:
                # Without Windows receipt -> not ready.
                no_win = gate.run_full_gate(
                    repo="OWNER/CIVVIS",
                    repo_root=repo,
                    secrets_list=all_secrets,
                    release_payload=rel,
                    latest_payload={"tag_name": "v0.7.12"},
                    sha256sums_text=sums,
                )
                self.assertFalse(no_win["ok"])
                self.assertTrue(no_win["secrets"]["ok"])
                self.assertTrue(no_win["release"]["ok"])
                self.assertFalse(no_win["windows_verification"]["ok"])

                # With Windows receipt -> ready!
                all_ok = gate.run_full_gate(
                    repo="OWNER/CIVVIS",
                    repo_root=repo,
                    secrets_list=all_secrets,
                    release_payload=rel,
                    latest_payload={"tag_name": "v0.7.12"},
                    sha256sums_text=sums,
                    windows_receipt=receipt_path,
                )
                self.assertTrue(all_ok["ok"], all_ok["blockers"])
                self.assertEqual(all_ok["blockers"], [])
            finally:
                gate.CRITICAL_HOTSEAT_FIXES = saved

    def test_default_critical_hotseat_fixes_exist_in_this_repository(self):
        shallow_res = subprocess.run(
            ["git", "-C", str(pack.REPO), "rev-parse", "--is-shallow-repository"],
            capture_output=True,
            text=True,
            check=False,
        )
        is_shallow = shallow_res.returncode == 0 and shallow_res.stdout.strip() == "true"
        for fix in gate.CRITICAL_HOTSEAT_FIXES:
            self.assertRegex(fix.sha, r"^[0-9a-f]{40}$")
            self.assertGreater(fix.pr, 0)
            self.assertTrue(fix.summary.strip())
            if not is_shallow:
                res = subprocess.run(
                    ["git", "-C", str(pack.REPO), "cat-file", "-e", f"{fix.sha}^{{commit}}"],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res.returncode, 0, f"missing commit for #{fix.pr}: {fix.sha}")

    def test_release_gate_module_compiles_without_syntax_warnings(self):
        res = subprocess.run(
            [sys.executable, "-W", "error", "-m", "py_compile", str(HERE / "hotseat_release_gate.py")],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, res.stderr)


if __name__ == "__main__":
    unittest.main()
