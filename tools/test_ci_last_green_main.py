#!/usr/bin/env python3
"""`tools/ci_last_green_main.py`: the commit a run on `main` compares with."""

from __future__ import annotations

import contextlib
import http.server
import io
import json
import os
import subprocess
import sys
import threading
import unittest
import unittest.mock
import urllib.error
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ci_last_green_main as tool  # noqa: E402

GREEN = "a1b2c3d4e5" * 4
ENV = {"GITHUB_REPOSITORY": "an/example", "GH_TOKEN": "t", "GITHUB_API_URL": "https://api.example",
       "GITHUB_SERVER_URL": "https://git.example", "GITHUB_SHA": "f" * 40}


class TheLastGreenCommit(unittest.TestCase):
    def ask(self, answer, env=ENV):
        asked = []

        def fetch(url, token):
            asked.append((url, token))
            if isinstance(answer, Exception):
                raise answer
            return answer

        return tool.last_green(env, fetch), asked

    def test_it_is_the_newest_run_of_the_gate_on_main_that_passed(self):
        (sha, said), asked = self.ask({"workflow_runs": [{"head_sha": GREEN}]})
        self.assertEqual(sha, GREEN)
        self.assertIn("https://git.example/an/example/compare/a1b2c3d4e...fffffffff", said)
        self.assertEqual(asked, [(
            "https://api.example/repos/an/example/actions/workflows/tests.yml/runs"
            "?branch=main&event=push&status=success&per_page=1", "t")])

    def test_whatever_goes_wrong_names_no_commit(self):
        """And then the caller tests everything."""
        for answer in ({"workflow_runs": []}, {}, [], None, {"workflow_runs": [{}]}, {"workflow_runs": [None]},
                       {"workflow_runs": [{"head_sha": "main"}]}, {"workflow_runs": [{"head_sha": None}]},
                       {"workflow_runs": [{"head_sha": GREEN + "\n--upload-pack=x"}]},
                       urllib.error.URLError("down"), TimeoutError(), OSError("reset"), ValueError("not JSON"),
                       urllib.error.HTTPError("u", 403, "rate limited", None, None)):
            with self.subTest(answer=answer):
                (sha, said), _ = self.ask(answer)
                self.assertEqual(sha, "")
                self.assertTrue(said)

    def test_outside_a_workflow_run_nobody_is_asked(self):
        for missing in ("GITHUB_REPOSITORY", "GH_TOKEN"):
            with self.subTest(missing=missing):
                (sha, _), asked = self.ask({}, {name: value for name, value in ENV.items() if name != missing})
                self.assertEqual((sha, asked), ("", []))


class TheCommand(unittest.TestCase):
    """As the two actions call it: the commit alone on standard output, and
    success whatever happens, since they run under `set -e`."""

    def play(self, status, body):
        class Answer(http.server.BaseHTTPRequestHandler):
            def do_GET(self):  # noqa: N802
                self.send_response(status)
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *_):
                pass

        with http.server.HTTPServer(("127.0.0.1", 0), Answer) as server:
            threading.Thread(target=server.serve_forever, daemon=True).start()
            try:
                return subprocess.run(
                    [sys.executable, tool.__file__], text=True, capture_output=True, timeout=60,
                    env={**os.environ, **ENV, "no_proxy": "*",
                         "GITHUB_API_URL": f"http://127.0.0.1:{server.server_address[1]}"})
            finally:
                server.shutdown()

    def test_the_commit_is_all_it_prints(self):
        ran = self.play(200, json.dumps({"workflow_runs": [{"head_sha": GREEN}]}).encode())
        self.assertEqual((ran.returncode, ran.stdout), (0, GREEN + "\n"), ran.stderr)
        self.assertIn("the last commit of main whose gate passed", ran.stderr)

    def test_no_commit_is_nothing_and_still_success(self):
        for status, body in ((200, b'{"workflow_runs": []}'), (200, b"<html>"), (403, b"{}"), (502, b"")):
            with self.subTest(status=status, body=body):
                ran = self.play(status, body)
                self.assertEqual((ran.returncode, ran.stdout), (0, ""), ran.stderr)
                self.assertTrue(ran.stderr.strip())

    def test_in_process(self):
        out, err = io.StringIO(), io.StringIO()
        with unittest.mock.patch.dict(os.environ, {"GITHUB_REPOSITORY": "", "GH_TOKEN": ""}), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            self.assertEqual(tool.main(), 0)
        self.assertEqual((out.getvalue(), err.getvalue()), ("", "not inside a workflow run\n"))


class TheActionsAskIt(unittest.TestCase):
    def test_with_the_token_it_reads(self):
        """The two decisions on `main` that rest on what was tested before."""
        actions = Path(__file__).resolve().parent.parent / ".github/actions"
        for name in ("rust-gate-scope", "site-checks"):
            with self.subTest(action=name):
                text = (actions / name / "action.yml").read_text(encoding="utf-8")
                self.assertEqual(text.count('green="$(python3 tools/ci_last_green_main.py)"\n'), 1)
                step = text.split('green="$(python3', 1)[0].rsplit("\n    - ", 1)[1]
                self.assertIn("        GH_TOKEN: ${{ github.token }}\n", step)


if __name__ == "__main__":
    unittest.main()
