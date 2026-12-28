"""Installed bytes, source fingerprints and settings can move independently."""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import test_workshop_parity as fixtures
import workshop_status as status
from civ6_control import rivals


class Rollout(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.stage = self.root / "ready"
        self.package = self.stage / "content"
        self.item = self.root / str(status.upload.ITEM)
        self.package.mkdir(parents=True)
        self.wasm = self.root / "site.wasm"
        self.wasm.write_bytes(b"site")
        files = {status.PLANNER: "approved", "CivvisRivals.lua": 'local build = ""\n',
                 rivals.MANIFEST: f'<Mod id="{rivals.MOD_ID}" version="13">'
                 '<File>CivvisRivals.lua</File><File>CivvisPlanner.lua</File></Mod>'}
        files["CivvisRivals.lua"] = f'local build = "{rivals.build_id(files)}"\n'
        for name, text in files.items():
            (self.package / name).write_bytes(text.encode())
        shutil.copytree(self.package, self.item)
        self.proof = dict.fromkeys(status.CHECKS, True)

    def check(self, approved=None, **options):
        def website(wasm, folder):
            self.assertEqual(wasm, self.wasm)
            if folder is None:
                return {}
            self.assertNotIn(folder, (self.package, self.item))
            self.assertEqual((folder / status.PLANNER).read_bytes(), b"approved")
            return self.proof

        with patch.object(status, "website", side_effect=website):
            return status.status(approved or self.stage, self.item, self.wasm, **options)

    def workshop(self):
        app, item = status.upload.APP, status.upload.ITEM
        folder = self.root / "workshop"
        actual = folder / "content" / str(app) / str(item)
        actual.parent.mkdir(parents=True)
        self.item.rename(actual)
        self.item = actual
        # The metadata cache already knows about the new manifest, but
        # WorkshopItemsInstalled still names the version on disk.
        size = sum(f.stat().st_size for f in actual.iterdir())
        manifest = folder / f"appworkshop_{app}.acf"
        manifest.write_text(f'''"AppWorkshop" {{
            "appid" "{app}"
            "WorkshopItemsInstalled" {{ "{item}" {{ "manifest" "123" "size" "{size}" }} }}
            "WorkshopItemDetails" {{ "{item}" {{ "manifest" "456" }} }}
        }}''')
        return manifest, dict(result=1, consumer_app_id=app, file_size=str(size), manifest="123")

    def test_public_companion_needs_a_verified_release_and_keeps_the_other_verdicts(self):
        with self.assertRaisesRegex(ValueError, "trusted companion"):
            self.check(public_companion=True)
        with patch("workshop_delivery.check") as check:
            self.assertNotIn("companion", self.check())
            check.assert_not_called()
            for match in (False, True, None):
                check.return_value = {"verified": True, "matched": match}
                report = self.check(companion=self.root, public_companion=True)
                self.assertTrue(report["installed"]["exact"])
                self.assertEqual(report["approved_vs_site"], self.proof)
                self.assertIs(report["matched"], match is True)
                check.assert_called_with(self.root, status.digests(self.package), public=True)

    def test_public_check_uses_installed_manifest_even_if_the_available_version_is_newer(self):
        from civ6_control import steam_workshop
        _, row = self.workshop()
        with patch.object(steam_workshop, "details", return_value={status.upload.ITEM: row}) as get:
            self.assertTrue(self.check()["matched"])
            get.assert_not_called()
            self.assertTrue(self.check(public_steam=True)["matched"])
            get.assert_called_once_with([status.upload.ITEM])
            row["manifest"] = "456"
            report = self.check(public_steam=True)
            self.assertFalse(report["matched"])
            self.assertTrue(report["installed"]["exact"])
            self.assertEqual(report["steam"]["installed_manifest"], "123")
            self.assertEqual(report["steam"]["published_manifest"], "456")
            row["manifest"] = "123"
            (self.item / status.PLANNER).write_bytes(b"tampered")
            changed = self.check(public_steam=True)
            self.assertTrue(changed["steam"]["matched"])
            self.assertFalse(changed["installed"]["exact"])
            self.assertFalse(changed["matched"])

    def test_public_check_keeps_independent_results_when_steam_cannot_confirm_the_download(self):
        from civ6_control import steam_workshop
        path, row = self.workshop()
        with patch.object(steam_workshop, "details") as get:
            for change in (dict(result=9), dict(consumer_app_id=1), dict(file_size="1"),
                           dict(manifest=None), dict(manifest="0")):
                with self.subTest(change=change):
                    get.return_value = {status.upload.ITEM: dict(row, **change)}
                    self.assertFalse(self.check(public_steam=True)["matched"])
            get.side_effect = OSError("offline")
            report = self.check(public_steam=True)
            self.assertTrue(report["installed"]["exact"])
            self.assertTrue(report["approved_vs_site"]["deals_match"])
            self.assertFalse(report["matched"])
            self.assertIn("offline", report["steam"]["error"])
            get.side_effect = None
            get.return_value = {status.upload.ITEM: row}
            path.write_text(path.read_text().replace("WorkshopItemsInstalled", "Unknown"))
            self.assertFalse(self.check(public_steam=True)["matched"])
            path.unlink()
            self.assertFalse(self.check(public_steam=True)["matched"])

    def test_exact_files_do_not_establish_play_or_follow_a_later_website(self):
        self.assertTrue(self.check()["matched"])
        installed = self.check(self.package)
        self.assertEqual(installed["gameplay"], "not_checked")
        self.assertEqual(installed["installed"]["version"], 13)
        for field in status.CHECKS:
            for drift in (None, False):
                self.proof[field] = drift
                report = self.check()
                self.assertFalse(report["matched"])
                self.assertTrue(report["installed"]["exact"])
                self.proof[field] = True

    def test_equal_sizes_changed_bytes_extra_missing_and_no_execution_from_steam(self):
        (self.item / status.PLANNER).write_bytes(b"tampered")
        (self.item / "CivvisRivals.lua").unlink()
        (self.item / "extra").write_bytes(b"extra")
        report = self.check()
        self.assertFalse(report["matched"])
        self.assertTrue(report["approved_vs_site"]["settings_match"])
        self.assertEqual(report["installed"]["changed"], [status.PLANNER])
        self.assertEqual(report["installed"]["missing"], ["CivvisRivals.lua"])
        self.assertEqual(report["installed"]["extra"], ["extra"])
        with self.assertRaisesRegex(ValueError, "separate trusted release"):
            self.check(self.item)

    def test_failed_site_download_preserves_independent_install_check(self):
        with patch.object(status, "download", side_effect=OSError("offline")):
            report = status.status(self.stage, self.item)
        self.assertTrue(report["installed"]["exact"])
        self.assertEqual(report["approved_vs_site"]["error"], "offline")
        self.assertFalse(report["matched"])

    def test_no_links_or_nonfiles(self):
        (self.item / "subfolder").mkdir()
        self.assertIsNone(self.check()["installed"]["exact"])
        (self.item / "subfolder").rmdir()
        try:
            (self.item / "alias").symlink_to(self.item / status.PLANNER)
        except OSError:
            self.skipTest("cannot create symbolic links")
        self.assertIsNone(self.check()["installed"]["exact"])
        with self.assertRaises(ValueError):
            self.check(self.item / "alias")

    def test_completed_legacy_receipt_proves_every_byte_but_no_embedded_strategy(self):
        (self.item / status.PLANNER).unlink()
        (self.item / rivals.MANIFEST).write_text(f'<Mod id="{rivals.MOD_ID}" version="12"/>')
        report = self.check()
        self.assertEqual(report["installed"]["version"], 12)
        self.assertFalse(report["installed"]["exact"])
        self.assertEqual(report["approved"]["version"], 13)
        record = dict(item=status.upload.ITEM, build="4a" * 6, version=12,
                      sha256=status.digests(self.item), finished=123)
        receipt = self.stage / "upload.json"
        receipt.write_text(json.dumps(record))
        report = self.check(receipt)
        self.assertTrue(report["installed"]["exact"])
        self.assertFalse(report["installed"]["planner_present"])
        self.assertIsNone(report["approved_vs_site"]["settings_match"])
        self.assertFalse(report["matched"])
        (self.item / "CivvisRivals.lua").write_bytes(b"other")
        self.assertFalse(self.check(receipt)["installed"]["exact"])
        for fields in (dict(finished=None), dict(item=2), dict(sha256={})):
            receipt.write_text(json.dumps({**record, **fields}))
            with self.assertRaises(ValueError):
                self.check(receipt)

    def test_stale_stage_stamp_and_missing_installation(self):
        shutil.rmtree(self.item)
        self.assertIsNone(self.check()["installed"]["exact"])
        (self.package / status.PLANNER).write_bytes(b"stale")
        with self.assertRaisesRegex(ValueError, "build stamp"):
            self.check()

    def test_compare_website_revision_independently_from_settings(self):
        proof = dict(wasm_sha256=hashlib.sha256(b"site").hexdigest(), site_commit="c" * 40,
                     shared_sha256="a" * 64, settings_match=True)
        with patch.object(subprocess, "run") as run, patch.object(status.workshop_sources, "revision") as source:
            run.return_value.stdout = json.dumps(proof)
            source.return_value = "b" * 64
            mismatch = status.website(self.wasm, self.package)
            self.assertTrue(mismatch["settings_match"])
            self.assertFalse(mismatch["shared_source_match"])
            source.assert_called_once_with(proof["site_commit"])
            source.side_effect = ValueError()
            self.assertIsNone(status.website(self.wasm, self.package)["shared_source_match"])
            self.wasm.write_bytes(b"restaged")
            with self.assertRaisesRegex(ValueError, "browser file changed"):
                status.website(self.wasm, self.package)

    @unittest.skipUnless(shutil.which("lua5.1"), "requires the release machine's Lua 5.1")
    def test_rollout_separates_drift_while_release_still_rejects_it(self):
        fixtures.WorkshopParityTests().compare("""
import {rollout} from './workshop_parity.mjs';
const site = (path, arg) => path === '/status' ? {commit:'b'.repeat(40)} : ask(path, arg);
assert.equal(rollout(site).settings_match, null);
const left = {...worker('left'), treatments:['wrong']};
writeFileSync(folder + '/CivvisPlanner.lua', `
  CivvisPlanner={version=1,module='${"a".repeat(64)}',shared='${"b".repeat(64)}',new=function()
    return {decide=function(self,input)
      if input:find('roster',1,true) then return [=[{"left":"Left","right":"Right"}]=] end
      if input:find('workshop:left',1,true) then return [=[${JSON.stringify(left)}]=] end
      return [=[${JSON.stringify(worker('right'))}]=]
    end}
  end}`);
const drift = rollout(site, folder);
assert.equal(drift.picker_match, true);
assert.equal(drift.settings_match, false);
assert.deepEqual(drift.differences, [{name:'left',missing:['left'],extra:['wrong']}]);
assert.equal(drift.deals_match, true);
assert.equal(drift.shared_sha256, 'b'.repeat(64));
assert.throws(() => check(folder, ask), /settings differ/);
const changed = (path,arg) => {
  const reply = site(path,arg);
  if (arg?.seed === 4294967295) reply.players.reverse();
  return reply;
};
assert.equal(drift.deals, 3);
assert.deepEqual(drift.deal_differences, []);
const reordered = rollout(changed,folder);
assert.equal(reordered.deals_match, false);
assert.deepEqual(reordered.deal_differences, [
  {seats:2,seed:4294967295,workshop:['right','left'],site:['left','right'],same_opponents:true},
]);
const mixed = (path,arg) => {
  const reply = changed(path,arg);
  if (arg?.seed === 1) reply.players[1].ai_agent = 'stock';
  return reply;
};
const draws = rollout(mixed, folder);
assert.equal(draws.deals_match, false);
assert.equal(draws.deals, 3);
assert.equal(draws.error, undefined);
assert.deepEqual(draws.differences, drift.differences);
assert.deepEqual(draws.deal_differences, [
  {seats:2,seed:1,workshop:['left','right'],site:['stock','right'],same_opponents:false},
  ...reordered.deal_differences,
]);
// A broken later response must not look like a completed comparison.
const partial = rollout((path,arg) => {
  const reply = mixed(path,arg);
  if (arg?.seed === 2147483648) reply.seed = 0;
  return reply;
}, folder);
assert.ok(partial.error);
assert.equal(partial.deals_match, null);
assert.equal(partial.deals, undefined);
assert.equal(partial.deal_differences, undefined);
assert.deepEqual(partial.differences, drift.differences);
roster.push({name:'new',username:'New'});
assert.equal(rollout(site,folder).picker_match, false);
""")


if __name__ == "__main__":
    unittest.main()
