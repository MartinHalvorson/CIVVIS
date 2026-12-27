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

    def check(self, approved=None):
        def website(wasm, folder):
            self.assertEqual(wasm, self.wasm)
            if folder is None:
                return {}
            self.assertNotIn(folder, (self.package, self.item))
            self.assertEqual((folder / status.PLANNER).read_bytes(), b"approved")
            return self.proof

        with patch.object(status, "website", side_effect=website):
            return status.status(approved or self.stage, self.item, self.wasm)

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
assert.equal(rollout(changed,folder).deals_match, false);
roster.push({name:'new',username:'New'});
assert.equal(rollout(site,folder).picker_match, false);
""")


if __name__ == "__main__":
    unittest.main()
