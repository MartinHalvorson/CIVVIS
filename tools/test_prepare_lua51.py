"""Exercise Ubuntu's single-package path and every return to the normal installer."""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / ".github/scripts/prepare-lua51.sh"


class LuaSetup(unittest.TestCase):
    def prepare(self, fault=""):
        with tempfile.TemporaryDirectory(prefix="runner with spaces ") as tmp:
            root = Path(tmp)
            tools = root / "bin"
            tools.mkdir()
            install = root / ".github/scripts/install-apt-packages.sh"
            install.parent.mkdir(parents=True)
            install.write_text('echo "installed $*"\nexit "$INSTALL_STATUS"\n')
            commands = {
                "timeout": 'test "$1 $2" = "--kill-after=2s 8s"\nshift 2\nexec "$@"',
                "apt-get": ('test "$*" = "-o Acquire::Retries=0 download lua5.1"\n'
                            'test "$FAULT" != download\n'
                            'touch lua5.1_5.1.5_amd64.deb'),
                "dpkg-deb": ('test "$*" = "--extract ./lua5.1_5.1.5_amd64.deb ."\n'
                             'test "$FAULT" != unpack\nmkdir -p usr/bin\n'
                             'cp "$TOOLS/lua5.1" "$TOOLS/luac5.1" usr/bin/'),
                "lua5.1": 'test "$1" = -e && test "$FAULT" != runtime',
                "luac5.1": ('if test "$1" = -v; then echo "Lua 5.$MINOR.5" >&2; exit; fi\n'
                            'test "$*" = "-p -"\ntest "$FAULT" != parse'),
            }
            for name, body in commands.items():
                tool = tools / name
                tool.write_text("#!/bin/sh\nset -eu\n" + body + "\n")
                tool.chmod(0o755)
            added = root / "path"
            added.touch()
            env = dict(os.environ, PATH=str(tools) + os.pathsep + os.environ["PATH"], TOOLS=str(tools),
                       RUNNER_TEMP=tmp, GITHUB_PATH=str(added), FAULT=fault,
                       INSTALL_STATUS="73" if fault == "install" else "0",
                       MINOR="4" if fault in ("version", "install") else "1")
            result = subprocess.run(["bash", str(SCRIPT)], cwd=root, env=env,
                                    capture_output=True, text=True, timeout=10)
            paths = added.read_text().splitlines()
            for entry in paths:
                self.assertTrue(Path(entry).is_relative_to(root))
                for name in ("lua5.1", "luac5.1"):
                    self.assertTrue((Path(entry) / name).is_file())
            return result, paths

    def test_only_the_verified_pair_enters_the_path(self):
        result, paths = self.prepare()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(paths), 1)
        self.assertNotIn("installed", result.stdout)

    def test_a_failed_probe_reaches_the_normal_mirror_fallback(self):
        for fault in ("download", "unpack", "runtime", "version", "parse", "install"):
            with self.subTest(fault=fault):
                result, paths = self.prepare(fault)
                self.assertEqual(result.returncode, 73 if fault == "install" else 0, result.stderr)
                self.assertEqual(paths, [])
                self.assertIn("installed lua5.1\n", result.stdout)


if __name__ == "__main__":
    unittest.main()
