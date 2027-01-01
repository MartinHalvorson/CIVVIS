#!/usr/bin/env python3
"""The engine is left out of an upload only when the site can still serve it.

`beta/upload_tree.py` deletes a file from the tree that is about to become
civvis.ai. The file is the engine, and a site without it is a page that
never starts. So what is held here is every way the deletion could be wrong:
a lane nobody named, a Worker that would answer 404, a copy that is missing
or is not the engine, no tool to read a copy with. And the other half, that
a file Cloudflare Pages will not take is said here by name and fails the run
before the upload does.

    python3 beta/upload_tree_test.py

`brotli` is stood in for, so that this runs the same on a machine without
it: a `brotli` on the path that reads zlib, and copies written to match. One
test at the end uses the real one where there is one.
"""

from __future__ import annotations

import contextlib
import gzip
import importlib.util
import io
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest import mock

BETA = Path(__file__).resolve().parent
ROOT = BETA.parent
sys.path.insert(0, str(BETA))

import upload_tree  # noqa: E402

STAND_IN = """#!/usr/bin/env python3
import sys, zlib
assert sys.argv[1] == "-dc", sys.argv
data = open(sys.argv[2], "rb").read()
try:
    # A file that starts with "!" is one this tool writes out and then
    # fails on, as a decoder does that meets bytes after the end of a stream.
    sys.stdout.buffer.write(zlib.decompress(data[1:] if data[:1] == b"!" else data))
except zlib.error:
    sys.exit(1)
sys.exit(1 if data[:1] == b"!" else 0)
"""

WORKER = "export default {};\n" + upload_tree.WORKER_SERVES_COPIES + "request, env, url, response) {}\n"


def engine_of(lane: str) -> bytes:
    """An engine for a lane: not the other lane's, and not small enough for
    two to be told apart by luck."""
    return b"\0asm\1\0\0\0" + (lane.encode() + bytes(range(256))) * 40


class Site(unittest.TestCase):
    """A site of two lanes in a directory of its own, a stand-in `brotli`
    first on the path."""

    def setUp(self):
        made = tempfile.TemporaryDirectory()
        self.addCleanup(made.cleanup)
        self.site = Path(made.name) / "site"
        tools = Path(made.name) / "tools"
        tools.mkdir()
        (tools / "brotli").write_text(STAND_IN, encoding="utf-8")
        (tools / "brotli").chmod(0o755)
        self.empty = Path(made.name) / "nothing"
        self.empty.mkdir()
        self.path = f"{tools}{os.pathsep}{os.environ.get('PATH', '')}"
        patched = mock.patch.dict(os.environ, {"PATH": self.path})
        patched.start()
        self.addCleanup(patched.stop)
        os.environ.pop("GITHUB_ACTIONS", None)
        for where in ("", "test"):
            lane = self.lane(where)
            (lane / "assets").mkdir(parents=True)
            engine = engine_of(where or "root")
            (lane / "civvis.wasm").write_bytes(engine)
            (lane / "civvis.wasm.br").write_bytes(zlib.compress(engine))
            (lane / "civvis.wasm.gz").write_bytes(gzip.compress(engine, mtime=0))
            (lane / "index.html").write_text("<!doctype html>", encoding="utf-8")
            (lane / "assets" / "app.js").write_text("// the viewer", encoding="utf-8")
        (self.site / "_worker.js").write_text(WORKER, encoding="utf-8")

    def lane(self, where: str) -> Path:
        return self.site / where if where else self.site

    def files(self) -> list[str]:
        return sorted(path.relative_to(self.site).as_posix() for path in self.site.rglob("*") if path.is_file())

    def run_it(self, *arguments: str, actions: bool = False) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        environment = {"GITHUB_ACTIONS": "true"} if actions else {}
        with mock.patch.dict(os.environ, environment), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = upload_tree.main([str(self.site), *arguments])
        return code, out.getvalue(), err.getvalue()


class WhatIsLeftOut(Site):
    def test_a_named_lane_loses_its_engine_and_nothing_else(self):
        before = self.files()
        code, out, err = self.run_it("--serve-from-copies", "test")
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(self.files(), [name for name in before if name != "test/civvis.wasm"])
        # The other lane's engine is the file it was.
        self.assertEqual((self.site / "civvis.wasm").read_bytes(), engine_of("root"))
        size = len(engine_of("test"))
        self.assertIn(f"/test/civvis.wasm: left out of the upload ({size:,} bytes)", out)
        self.assertIn("bytes of brotli", out)
        self.assertIn("bytes of gzip", out)
        self.assertNotIn("/civvis.wasm: left out", out.replace("/test/civvis.wasm", ""))

    def test_the_root_lane_is_named_root(self):
        code, out, _ = self.run_it("--serve-from-copies", "root")
        self.assertEqual(code, 0)
        self.assertFalse((self.site / "civvis.wasm").exists())
        self.assertTrue((self.site / "test" / "civvis.wasm").is_file())
        self.assertIn("/civvis.wasm: left out of the upload", out)

    def test_both_lanes_can_be_named(self):
        code, out, _ = self.run_it("--serve-from-copies", "root", "test")
        self.assertEqual(code, 0)
        self.assertEqual([name for name in self.files() if name.endswith("civvis.wasm")], [])
        self.assertEqual(out.count("left out of the upload"), 2)

    def test_with_no_lane_named_nothing_is_touched(self):
        before = self.files()
        for arguments in ((), ("--serve-from-copies",)):
            code, out, err = self.run_it(*arguments)
            self.assertEqual((code, err), (0, ""))
            self.assertEqual(self.files(), before)
            self.assertIn("nothing to leave out", out)

    def test_a_lane_that_is_not_a_lane_is_refused(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as refused:
            upload_tree.main([str(self.site), "--serve-from-copies", "beta"])
        self.assertEqual(refused.exception.code, 2)
        self.assertTrue((self.site / "test" / "civvis.wasm").is_file())

    def test_a_tree_that_is_not_there_is_refused(self):
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(upload_tree.main([str(self.site / "nowhere")]), 2)

    def test_a_named_lane_with_no_engine_is_said_and_is_not_a_failure(self):
        (self.site / "test" / "civvis.wasm").unlink()
        code, out, err = self.run_it("--serve-from-copies", "test")
        self.assertEqual((code, err), (0, ""))
        self.assertIn("kept: /test/civvis.wasm: no engine in the tree to leave out", out)

    def test_run_twice_is_run_once(self):
        self.run_it("--serve-from-copies", "test")
        after = self.files()
        code, _, err = self.run_it("--serve-from-copies", "test")
        self.assertEqual((code, err), (0, ""))
        self.assertEqual(self.files(), after)


class WhenTheSiteCouldNotServeIt(Site):
    """Each of these keeps the engine: the upload is what it would have been
    without this script, and the run says why."""

    def kept(self, why: str):
        before = self.files()
        code, out, err = self.run_it("--serve-from-copies", "test")
        self.assertEqual((code, err), (0, ""), out)
        self.assertEqual(self.files(), before)
        self.assertEqual((self.site / "test" / "civvis.wasm").read_bytes(), engine_of("test"))
        size = len(engine_of("test"))
        self.assertIn(f"kept: /test/civvis.wasm: uploaded as it is ({size:,} bytes), because {why}", out)
        self.assertNotIn("left out", out)

    def test_a_worker_that_does_not_serve_copies(self):
        (self.site / "_worker.js").write_text("export default {};\n", encoding="utf-8")
        self.kept("the tree's _worker.js does not serve the engine from its copies")

    def test_no_worker_at_all(self):
        (self.site / "_worker.js").unlink()
        self.kept("the tree's _worker.js does not serve the engine from its copies")

    def test_the_lanes_own_worker_does_not_count(self):
        # The Worker is the deployment's, at the root of the tree.
        shutil.move(self.site / "_worker.js", self.site / "test" / "_worker.js")
        self.kept("the tree's _worker.js does not serve the engine from its copies")

    def test_no_brotli_copy(self):
        (self.site / "test" / "civvis.wasm.br").unlink()
        self.kept("it has no brotli copy (civvis.wasm.br)")

    def test_no_gzip_copy(self):
        (self.site / "test" / "civvis.wasm.gz").unlink()
        self.kept("it has no gzip copy (civvis.wasm.gz)")

    def test_a_brotli_copy_of_another_engine(self):
        shutil.copy(self.site / "civvis.wasm.br", self.site / "test" / "civvis.wasm.br")
        self.kept("its brotli copy (civvis.wasm.br) does not decode to the engine")

    def test_a_gzip_copy_of_another_engine(self):
        shutil.copy(self.site / "civvis.wasm.gz", self.site / "test" / "civvis.wasm.gz")
        self.kept("its gzip copy (civvis.wasm.gz) does not decode to the engine")

    def test_a_brotli_copy_that_does_not_decode(self):
        (self.site / "test" / "civvis.wasm.br").write_bytes(b"not brotli")
        self.kept("its brotli copy (civvis.wasm.br) does not decode to the engine")

    def test_a_brotli_copy_the_tool_fails_on_whatever_it_wrote_first(self):
        (self.site / "test" / "civvis.wasm.br").write_bytes(b"!" + zlib.compress(engine_of("test")))
        self.kept("its brotli copy (civvis.wasm.br) does not decode to the engine")

    def test_a_gzip_copy_that_does_not_decode(self):
        for junk in (b"not gzip", b"", gzip.compress(engine_of("test"))[:-9]):
            (self.site / "test" / "civvis.wasm.gz").write_bytes(junk)
            self.kept("its gzip copy (civvis.wasm.gz) does not decode to the engine")

    def test_a_copy_that_is_the_engine_but_for_its_last_byte(self):
        engine = engine_of("test")
        (self.site / "test" / "civvis.wasm.gz").write_bytes(gzip.compress(engine[:-1] + bytes([engine[-1] ^ 1])))
        self.kept("its gzip copy (civvis.wasm.gz) does not decode to the engine")
        (self.site / "test" / "civvis.wasm.gz").write_bytes(gzip.compress(engine))
        (self.site / "test" / "civvis.wasm.br").write_bytes(zlib.compress(engine + b"\0"))
        self.kept("its brotli copy (civvis.wasm.br) does not decode to the engine")

    def test_no_brotli_to_read_the_copy_with(self):
        with mock.patch.dict(os.environ, {"PATH": str(self.empty)}):
            self.kept("there is no brotli here to read its brotli copy with")

    def test_on_a_runner_it_is_a_warning_on_the_run(self):
        (self.site / "test" / "civvis.wasm.gz").unlink()
        code, out, err = self.run_it("--serve-from-copies", "test", actions=True)
        self.assertEqual((code, err), (0, ""))
        self.assertIn("::warning title=An engine was not left out of the upload::/test/civvis.wasm: uploaded as it is", out)


class TheLimitOfOneFile(Site):
    """Cloudflare Pages takes no file over 25 MiB. The limit is made small
    here, and the engines are what they were."""

    def setUp(self):
        super().setUp()
        self.limit = len(engine_of("test")) - 1
        patched = mock.patch.object(upload_tree, "FILE_LIMIT", self.limit)
        patched.start()
        self.addCleanup(patched.stop)

    def test_the_limit_is_twenty_five_mebibytes(self):
        # Read from the script as it is written: the module here has the
        # small limit of these tests.
        fresh = importlib.util.spec_from_file_location("upload_tree_as_written", BETA / "upload_tree.py")
        module = importlib.util.module_from_spec(fresh)
        fresh.loader.exec_module(module)
        self.assertEqual(module.FILE_LIMIT, 26_214_400)
        # The same wall `beta/publish.sh` holds each lane's other files to.
        self.assertIn("file_limit=26214400\n", (BETA / "publish.sh").read_text(encoding="utf-8"))

    def test_an_engine_over_it_is_left_out_without_being_named(self):
        before = self.files()
        code, out, err = self.run_it()
        self.assertEqual((code, err), (0, ""), out)
        self.assertEqual(self.files(), [name for name in before if not name.endswith("civvis.wasm")])
        self.assertEqual(out.count(f", over the {self.limit:,} Cloudflare Pages takes in one file); the site serves it from"), 2)

    def test_an_engine_at_the_limit_is_not_over_it(self):
        with mock.patch.object(upload_tree, "FILE_LIMIT", len(engine_of("test"))):
            before = self.files()
            code, out, _ = self.run_it()
            self.assertEqual(code, 0)
            self.assertEqual(self.files(), before)
            self.assertIn("nothing to leave out", out)

    def test_only_the_lane_whose_engine_is_over(self):
        (self.site / "civvis.wasm").write_bytes(b"\0asm small")
        (self.site / "civvis.wasm.br").write_bytes(zlib.compress(b"\0asm small"))
        (self.site / "civvis.wasm.gz").write_bytes(gzip.compress(b"\0asm small"))
        code, out, _ = self.run_it()
        self.assertEqual(code, 0)
        self.assertTrue((self.site / "civvis.wasm").is_file())
        self.assertFalse((self.site / "test" / "civvis.wasm").exists())

    def test_an_engine_over_it_that_cannot_be_left_out_fails_the_run(self):
        (self.site / "test" / "civvis.wasm.gz").unlink()
        (self.site / "civvis.wasm").write_bytes(b"\0asm small")
        (self.site / "civvis.wasm.br").write_bytes(zlib.compress(b"\0asm small"))
        (self.site / "civvis.wasm.gz").write_bytes(gzip.compress(b"\0asm small"))
        code, out, err = self.run_it()
        self.assertEqual(code, 1)
        self.assertTrue((self.site / "test" / "civvis.wasm").is_file())
        size = len(engine_of("test"))
        self.assertEqual(
            err,
            f"/test/civvis.wasm is {size:,} bytes, over the {self.limit:,} that Cloudflare Pages takes in one file, "
            "and cannot be served from its copies instead: it has no gzip copy (civvis.wasm.gz)\n")

    def test_on_a_runner_that_is_an_error_on_the_run(self):
        (self.site / "_worker.js").write_text("export default {};\n", encoding="utf-8")
        code, _, err = self.run_it(actions=True)
        self.assertEqual(code, 1)
        self.assertEqual(err.count("::error title=A file Cloudflare Pages will not take::"), 2)
        self.assertIn("::error title=A file Cloudflare Pages will not take::/civvis.wasm is ", err)
        self.assertIn("::error title=A file Cloudflare Pages will not take::/test/civvis.wasm is ", err)

    def test_any_other_file_over_it_fails_the_run_by_name(self):
        (self.site / "test" / "assets" / "atlas.webp").write_bytes(b"x" * (self.limit + 1))
        (self.site / "assets" / "film.mp4").write_bytes(b"x" * (self.limit + 5))
        code, out, err = self.run_it()
        self.assertEqual(code, 1)
        # The engines were over it too, and could be left out: they are.
        self.assertEqual(out.count("left out of the upload"), 2)
        self.assertEqual(err.splitlines(), [
            f"/assets/film.mp4 is {self.limit + 5:,} bytes, over the {self.limit:,} that Cloudflare Pages takes in one file",
            f"/test/assets/atlas.webp is {self.limit + 1:,} bytes, over the {self.limit:,} that Cloudflare Pages takes in one file",
        ])

    def test_a_copy_over_it_fails_the_run_too(self):
        # The day the engine's own copy is too large there is nothing left
        # to leave out, and the run has to say so before the upload does.
        (self.site / "test" / "civvis.wasm.gz").write_bytes(gzip.compress(engine_of("test"), compresslevel=0))
        self.assertGreater((self.site / "test" / "civvis.wasm.gz").stat().st_size, self.limit)
        (self.site / "civvis.wasm").unlink()
        code, _, err = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("/test/civvis.wasm.gz is ", err)
        self.assertFalse((self.site / "test" / "civvis.wasm").exists())


class WhereItRuns(unittest.TestCase):
    def test_the_worker_that_ships_serves_the_engine_from_its_copies(self):
        worker = (BETA / "_worker.js").read_text(encoding="utf-8")
        self.assertEqual(worker.count(upload_tree.WORKER_SERVES_COPIES), 1)
        # A copy first, and the file only of a deployment that has no gzip
        # copy: what Pages says of a file a deployment has dropped may be an
        # earlier deployment's file.
        self.assertIn(
            "  const encoded = await precompressedCopy(request, env, url) || await engineFromItsGzipCopy(request, env, url);\n"
            "  const response = encoded ? encoded.copy : await env.ASSETS.fetch(request);\n",
            worker,
        )

    def test_the_worker_that_asked_for_the_file_first_is_not_one_that_serves_copies(self):
        self.assertNotIn("engineOfLastResort", upload_tree.WORKER_SERVES_COPIES)
        self.assertNotIn("engineOfLastResort", (BETA / "_worker.js").read_text(encoding="utf-8"))

    def test_the_publish_writes_the_copies_this_reads(self):
        publish = (BETA / "publish.sh").read_text(encoding="utf-8")
        self.assertIn('> "$out/civvis.wasm.gz"', publish)
        allowed = 'case "$file" in *.wasm|*.bin|*.js|*.json|*.css|*.html) ;; *) continue ;; esac'
        packing = publish.partition(allowed)[2].partition("pids+=($!)")[0]
        self.assertIn('"$out"/assets/engine-halves/*.bin) pack_engine_part "$file" &', packing)
        self.assertIn('*) brotli -q 11 --lgwin=24 -f -o "$file.br" "$file" &', packing)

    def test_the_site_is_checked_and_kept_whole_and_then_uploaded_without(self):
        workflow = (ROOT / ".github/workflows/to-test-auto-30.yml").read_text(encoding="utf-8")
        ran = "run: python3 beta/upload_tree.py site --serve-from-copies test\n"
        self.assertEqual(workflow.count("beta/upload_tree.py"), 1)
        self.assertEqual(workflow.count(ran), 1)
        at = workflow.index(ran)
        # After the checks that serve a lane from disk, engine and all.
        for before in ("run: ./beta/worker_test.py", "./beta/verify.py --dist site --mount root",
                       "./beta/verify.py --dist site --mount test"):
            self.assertLess(workflow.index(before), at, before)
        # After the site is kept, so that the kept site has both engines:
        # the function maps kept beside it are read against them.
        self.assertLess(workflow.index("name: civvis-site\n"), at)
        # And before the one step that uploads.
        self.assertEqual(workflow.count("pages deploy site "), 1)
        self.assertLess(at, workflow.index("pages deploy site "))
        # Whether or not this run uploads: a run that only builds says the
        # same things about the tree.
        step = workflow[workflow.rindex("      - name:", 0, at):at]
        self.assertNotIn("if:", step)

    def test_brotli_is_on_the_runner_that_uploads(self):
        workflow = (ROOT / ".github/workflows/to-test-auto-30.yml").read_text(encoding="utf-8")
        self.assertIn("install-apt-packages.sh binaryen brotli", workflow)

    @unittest.skipUnless(shutil.which("brotli"), "no brotli on this machine")
    def test_with_the_real_brotli(self):
        with tempfile.TemporaryDirectory() as made:
            site = Path(made) / "site"
            lane = site / "test"
            lane.mkdir(parents=True)
            engine = engine_of("test")
            (lane / "civvis.wasm").write_bytes(engine)
            (lane / "civvis.wasm.gz").write_bytes(gzip.compress(engine))
            subprocess.run(["brotli", "-q", "5", "-f", "-o", str(lane / "civvis.wasm.br"), str(lane / "civvis.wasm")], check=True)
            (site / "_worker.js").write_text(WORKER, encoding="utf-8")
            ran = subprocess.run(
                [sys.executable, str(BETA / "upload_tree.py"), str(site), "--serve-from-copies", "test"],
                capture_output=True, text=True, check=False,
                env={key: value for key, value in os.environ.items() if key != "GITHUB_ACTIONS"})
            self.assertEqual((ran.returncode, ran.stderr), (0, ""), ran.stdout)
            self.assertFalse((lane / "civvis.wasm").exists())
            self.assertIn("/test/civvis.wasm: left out of the upload", ran.stdout)
            # And a brotli file of something else is caught by the real one.
            (lane / "civvis.wasm").write_bytes(engine)
            (lane / "civvis.wasm.br").write_bytes(b"\x0b\x02\x80other\x03")
            ran = subprocess.run(
                [sys.executable, str(BETA / "upload_tree.py"), str(site), "--serve-from-copies", "test"],
                capture_output=True, text=True, check=False,
                env={key: value for key, value in os.environ.items() if key != "GITHUB_ACTIONS"})
            self.assertEqual(ran.returncode, 0)
            self.assertTrue((lane / "civvis.wasm").is_file())
            self.assertIn("its brotli copy (civvis.wasm.br) does not decode to the engine", ran.stdout)

    def test_it_is_a_script_the_workflow_can_run(self):
        mode = (BETA / "upload_tree.py").stat().st_mode
        self.assertTrue(mode & stat.S_IXUSR)


if __name__ == "__main__":
    unittest.main()
