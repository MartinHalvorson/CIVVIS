"""Jobs that build and test without the evidence archives.

`docs/eval` and `docs/gene_screens` are the record of finished experiments.
On 2026-12-23 they were 1,765 MB of the tree's 1,920 MB, and grew by some
70 MB a day. Every job downloaded and wrote all of it: a median of 50 s and up
to 98 s a job, 15% of all the runner time of the hour measured. A job that
compiles Rust, checks the Lua or reads the history opens none of it.

`repository-ratchets`, which also runs the tooling's own tests, reads the notes
of `docs/eval` and a few of the self-play reports (`eval_manifest.py`,
`genes.py check`), so it leaves out the archives and the reports and brings
back the ones it reads (`tools/checkout_reports.py`). The site's pages are made from the archives. Of
the two jobs that may test them (`published-build` and `cargo-test`), the one
that does brings the rest of the tree when it knows, except compressed recordings (`.github/actions/site-checks`).

The risk of a job whose tree is not the repository's is a file that is there
for everybody and missing on the runner. So this holds, on anybody's machine:

* these jobs omit the same directories and compressed performance recordings;
* every archive file the Rust sources name is one they keep, or one that is
  only cited and never opened;
* no script those jobs run reads the archives.

A job that comes to need them drops the `sparse-checkout` lines and its name
here. A Rust test that reads one more file adds it to `KEPT` and to each checkout.

The Ubuntu jobs that need most of the tree start with the Git objects
cached by `git-objects-auto-1h.yml` and fetch the rest. Both workflows need
to agree on the path, key and Git template folder. The PR policy check
takes just its scripts and the machine registry. The overwrite check needs
full history and reads other files directly from the two revisions under test.
"""

from pathlib import Path
import hashlib
import os
import re
import subprocess
import sys
import tempfile
import unittest

import checkout_reports
from test_ci_gate import workflow_jobs

ROOT = Path(__file__).resolve().parent.parent
WORKFLOWS = ROOT / ".github" / "workflows"

ARCHIVES = ("docs/eval", "docs/gene_screens")
#: Archive files a test opens, checked out all the same.
KEPT = ("docs/eval/2026-11-05-same-turn-wall-handoff.native.json",)
#: Archive files the Rust sources print the name of and never open.
CITED = ("docs/eval/2026-08-18-we-screen-against-a-religion-game-and-lose-a-diplomacy-game.md",)

LEAN = {
    "tests.yml": ("cargo-test", "rust-unit-tests-second", "rust-target-tests",
                  "rust-warnings", "control-mod", "published-build"),
    "games-manual-only.yml": ("build",),
    "live-decisions.yml": ("live-decisions",),
    "speed.yml": ("paired-cost", "paired-cost-baseline"),
    "quality.yml": ("rust-quality",),
    "release.yml": ("build",),
}
PATTERNS = ["/*", *(f"!/{directory}/" for directory in ARCHIVES),
            "!/docs/performance/**/*.gz", *(f"/{path}" for path in KEPT)]
#: The jobs that leave out the reports and archives and bring back what they read.
READS_SOME = (("tests.yml", "repository-ratchets"),)
#: Both site builders need the reports under docs/gene_screens.
SITES = (("to-test-auto-30.yml", "publish"), ("wasm-qualify.yml", "wasm-qualify"))
#: The workflow that keeps a recent `main`'s git objects, and the first two
#: steps of a job that uses them.
KEEPER = WORKFLOWS / "git-objects-auto-1h.yml"
BRINGS_THE_OBJECTS = """\
      - id: objects
        uses: actions/cache/restore@v4
        with:
          path: ~/git-objects
          key: git-objects-none
          restore-keys: git-objects-
        env:
          SEGMENT_DOWNLOAD_TIMEOUT_MINS: 1
      - uses: actions/checkout@v4
        with:
"""
STARTS_FROM_THEM = """\
        env:
          GIT_TEMPLATE_DIR: ${{ steps.objects.outputs.cache-matched-key && '/home/runner/git-objects/template' || '/usr/share/git-core/templates' }}
"""
READS_AN_ARCHIVE = re.compile(r"docs/(?:eval|gene_screens)\b|docs/performance/[\w./{}-]+\.gz\b|[\"'](?:eval|gene_screens)[\"']")

# A script that reads an archive and fetches what it reads, and the one way of
# starting it that does. `test_gene_fires.py` runs it where the file is missing.
FETCHES_ITS_OWN = {"tools/gene_fires.py": "--added-since"}


def reads_an_archive(source: str):
    """Where a script's code names an archive the jobs leave out, if it does.
    Comments do not count, nor does a file the jobs keep."""
    code = "\n".join(line for line in source.splitlines() if not line.lstrip().startswith("#"))
    for path in KEPT:
        code = code.replace(path, "")
    return READS_AN_ARCHIVE.search(code)


def lean_jobs():
    for workflow, names in LEAN.items():
        jobs = workflow_jobs(WORKFLOWS / workflow)
        for name in names:
            yield workflow, name, jobs[name]


def without_comments(job: str) -> str:
    return re.sub(r"(?m)^ *#.*\n", "", job)


def sparse_patterns(job: str):
    """What a job's checkout asks for, or None when it takes the whole tree."""
    found = re.search(r"(?m)^          sparse-checkout: \|\n((?:            \S.*\n?)+)", job)
    return [line.strip() for line in found.group(1).splitlines()] if found else None


class LeanCheckoutTests(unittest.TestCase):
    def test_lean_jobs_leave_out_the_archives_and_nothing_else(self):
        for workflow, name, job in lean_jobs():
            with self.subTest(workflow=workflow, job=name):
                self.assertEqual(sparse_patterns(job), PATTERNS)
                # Cone mode takes directories, and would read these as names.
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)

    def test_no_other_job_of_these_workflows_leaves_them_out(self):
        for workflow, names in LEAN.items():
            for name, job in workflow_jobs(WORKFLOWS / workflow).items():
                if name not in names:
                    with self.subTest(workflow=workflow, job=name):
                        self.assertNotEqual(sparse_patterns(job), PATTERNS)

    def test_site_builds_keep_the_reports_and_leave_only_eval_out(self):
        for workflow, name in SITES:
            with self.subTest(workflow=workflow, job=name):
                job = workflow_jobs(WORKFLOWS / workflow)[name]
                self.assertEqual(sparse_patterns(job), ["/*", "!/docs/eval/"])
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)

    def test_the_sites_checks_bring_all_but_the_archives_before_anything_reads(self):
        checks = (ROOT / ".github/actions/site-checks/action.yml").read_text(encoding="utf-8")
        steps = re.sub(r"(?m)^ *#.*\n", "", checks).split("  steps:\n", 1)[1].split("    - name: ")[1:]
        archives = checkout_reports.COMPRESSED
        self.assertEqual(len(archives), 4)
        self.assertEqual(steps[0], "Bring the reports the pages are made from\n      shell: bash\n      run: git sparse-checkout set --no-cone '/*' "
                         + " ".join(f"'!{pattern}'" for pattern in archives) + "\n")

    def test_the_one_that_reads_some_reports_brings_them_before_anything_reads(self):
        for workflow, name in READS_SOME:
            with self.subTest(workflow=workflow, job=name):
                job = workflow_jobs(WORKFLOWS / workflow)[name]
                self.assertEqual(sparse_patterns(job), ["/*", *(f"!{pattern}" for pattern in checkout_reports.LEFT_OUT)])
                self.assertIn("          sparse-checkout-cone-mode: false\n", job)
                ran = re.findall(r"python3 ((?:tools|beta)/\w+\.py)", re.sub(r"(?m)^ *#.*$", "", job))
                self.assertEqual(ran[0], "tools/checkout_reports.py")

    def test_overwrite_guard_keeps_the_history_and_checks_out_just_its_scripts(self):
        # test_overwrite_guard exercises diff and blame on a clone missing
        # every file's contents, including the versions they need to compare.
        job = workflow_jobs(WORKFLOWS / "overwrite-guard.yml")["overwrite-guard"]
        self.assertEqual(sparse_patterns(job), ["/tools/overwrite_guard.py", "/tools/_common.py"])
        self.assertIn("          sparse-checkout-cone-mode: false\n", job)
        self.assertIn("          filter: blob:none\n", job)
        self.assertIn("          fetch-depth: 0\n", job)
        self.assertNotIn("actions/cache/restore", job)
        self.assertNotIn("GIT_TEMPLATE_DIR", job)

    def test_policy_can_check_a_pull_request_with_only_the_files_it_fetches(self):
        job = workflow_jobs(WORKFLOWS / "collaboration-policy.yml")["collaboration-policy"]
        self.assertIn("          sparse-checkout-cone-mode: false", job)
        self.assertIn("          persist-credentials: false", job)
        self.assertNotIn("GIT_TEMPLATE_DIR", job)
        files = sparse_patterns(job)
        self.assertCountEqual(files, [
            "/tools/civvis_collab.py", "/tools/commit_identity.py",
            "/tools/test_no_personal_information.py", "/tools/_common.py", "/docs/MACHINES.md",
        ])
        # A missing registry silently suppresses advisories. Use a recent branch
        # so the check also loads the rules for names in a description.
        with tempfile.TemporaryDirectory() as tmp:
            for pattern in files:
                path = Path(tmp) / pattern[1:]
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes((ROOT / pattern[1:]).read_bytes())
            subprocess.run([sys.executable, "-E", "-S", "-c", """
import json, sys
from pathlib import Path
sys.path.insert(0, "tools")
import civvis_collab as policy

assert policy.machine_registry()
policy.github_json = lambda *args: []
policy.open_pr_paths = lambda *args: {}
event = Path("event.json")
event.write_text(json.dumps({"pull_request": {
    "number": 1, "draft": True,
    "head": {"ref": "agent/ci/check/task-20261225T000000Z-abcd"},
    "body": policy.format_claim_body(machine="ci", agent="check", task="task",
                                     paths=["docs/X.md"], coordinated=[]),
}}))
sys.exit(policy.check_pr_action(event, "token", "o/r"))
"""], cwd=tmp, check=True, stdout=subprocess.DEVNULL)

    def test_triage_can_render_and_update_the_queue_from_its_checkout(self):
        job = workflow_jobs(WORKFLOWS / "pr-triage-timer.yml")["report"]
        self.assertIn("run: python3 tools/pr_triage_timer.py", job)
        self.assertIn("          sparse-checkout-cone-mode: false", job)
        self.assertIn("          persist-credentials: false", job)
        files = sparse_patterns(job)
        self.assertCountEqual(files, [
            "/tools/pr_triage_timer.py", "/tools/_common.py",
            "/tools/impersonal.py", "/tools/test_no_personal_information.py",
        ])
        # The name filter is imported only when the report is rendered.
        # Run the queue tests with just the runner's files and a mocked API.
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "tools").mkdir()
            for pattern in [*files, "/tools/test_pr_triage_timer.py"]:
                (Path(tmp) / pattern[1:]).write_bytes((ROOT / pattern[1:]).read_bytes())
            result = subprocess.run([sys.executable, "-E", "-S", "-m", "unittest", "test_pr_triage_timer"],
                                    cwd=Path(tmp) / "tools", capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_companion_keeps_its_guide_and_windows_installer_and_publishes_from_archives(self):
        jobs = workflow_jobs(WORKFLOWS / "hotseat-bundle.yml")
        build = jobs["hotseat-bundle"]
        self.assertIn("          sparse-checkout-cone-mode: false", build)
        self.assertEqual(sparse_patterns(build), [
            # Windows exercises the actual install command from this page.
            "/*", "!/beta/", "/beta/battle.html", "!/docs/", "/docs/CIV6_HOTSEAT_RELEASE.md",
        ])
        # Without a checkout, gh needs the repository to be explicit.
        publish = jobs["hotseat-release"]
        self.assertNotIn("uses: actions/checkout@", publish)
        self.assertIn("      GH_REPO: ${{ github.repository }}\n", publish)
        self.assertIn("uses: actions/download-artifact@", publish)
        self.assertIn("sha256sum -c SHA256SUMS.txt", publish)

    def test_the_tooling_suite_has_every_report_when_it_answers_for_the_tree(self):
        """`CIVVIS_CHANGED_FILES` is what narrows the personal-information
        check. The step comes after it is set, and without it asks for all."""
        job = workflow_jobs(WORKFLOWS / "tests.yml")["repository-ratchets"]
        listed = job.index('echo "CIVVIS_CHANGED_FILES=')
        brought = job.index('run: python3 tools/checkout_reports.py $([ -n "$CIVVIS_CHANGED_FILES" ] || echo --all)\n')
        self.assertLess(listed, brought)
        self.assertLess(brought, job.index("run: python3 tools/run_tool_tests.py\n"))

    def test_git_reads_the_patterns_as_meant(self):
        """`git` itself says which files the patterns take, on this tree."""
        def git(*args, **kwargs):
            return subprocess.run(["git", "-C", str(ROOT), *args], capture_output=True, **kwargs)

        with tempfile.TemporaryDirectory() as directory:
            rules = Path(directory) / "rules"
            rules.write_text("\n".join(PATTERNS) + "\n", encoding="utf-8")
            tracked = git("ls-files", "-z", check=True).stdout
            taken = git("sparse-checkout", "check-rules", "-z", "--no-cone",
                        "--rules-file", str(rules), input=tracked)
        if b"usage: git sparse-checkout" in taken.stderr:
            self.skipTest("`git sparse-checkout check-rules` came with Git 2.41")
        self.assertEqual(taken.returncode, 0, taken.stderr)
        files = set(filter(None, tracked.decode().split("\0")))
        left_out = files - set(filter(None, taken.stdout.decode().split("\0")))
        archived = {path for path in files if path.startswith(tuple(f"{d}/" for d in ARCHIVES))}
        archived.update(path for path in files if path.startswith("docs/performance/") and path.endswith(".gz"))
        self.assertEqual(left_out, archived - set(KEPT))
        self.assertLessEqual(set(KEPT), files)

    def test_rust_opens_no_archive_file_that_is_left_out(self):
        named = {}
        for folder in ("src", "crates", "tests", "benches"):
            for source in sorted((ROOT / folder).rglob("*.rs")):
                for number, line in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
                    if line.lstrip().startswith("//"):
                        continue
                    for path in re.findall(r"docs/(?:eval|gene_screens|performance)/[\w./{}-]*", line):
                        if path.startswith("docs/performance/") and not path.endswith(".gz"):
                            continue
                        named.setdefault(path, f"{source.relative_to(ROOT)}:{number}")
        self.assertLessEqual(set(KEPT), set(named), "a file kept for a test that is gone")
        for path, where in named.items():
            with self.subTest(path=path, where=where):
                self.assertIn(path, KEPT + CITED,
                              "the Rust jobs check out without this file: add it to KEPT here "
                              "and to the `sparse-checkout` lists, or to CITED if it is not opened")

    def test_no_script_these_jobs_run_reads_an_archive(self):
        for workflow, name, job in lean_jobs():
            text = job
            for action in re.findall(r"uses: \./(\S+)", job):
                text += (ROOT / action / "action.yml").read_text(encoding="utf-8")
            scripts = set(re.findall(r"(?:tools|beta)/[\w/]+\.(?:py|sh|lua)", text))
            for script in sorted(scripts):
                with self.subTest(workflow=workflow, job=name, script=script):
                    if script in FETCHES_ITS_OWN:
                        started = re.findall(re.escape(script) + r"(?: (\S+))?", without_comments(text))
                        self.assertEqual(set(started), {FETCHES_ITS_OWN[script]})
                        continue
                    self.assertIsNone(reads_an_archive((ROOT / script).read_text(encoding="utf-8")))

    def test_a_script_may_name_a_file_the_jobs_keep(self):
        """`ci_scope.py` lists the files Rust reads, and `KEPT` are among them."""
        for path in KEPT:
            self.assertIsNone(reads_an_archive(f'READ = ("{path}",)\n'))
            self.assertIsNotNone(reads_an_archive(f'READ = ("{path}", "docs/eval/another.md")\n'))
        self.assertIsNotNone(reads_an_archive('READ = "docs/performance/turns.json.gz"'))
        self.assertIsNone(reads_an_archive('READ = "docs/performance/timings.json"'))
        self.assertIsNone(reads_an_archive('READ = "data/performance/headless_benchmark.json"'))
        for path in CITED:
            self.assertIsNotNone(reads_an_archive(f'READ = ("{path}",)\n'))


class ReleaseCheckouts(unittest.TestCase):
    def setUp(self):
        self.jobs = workflow_jobs(WORKFLOWS / "release.yml")

    def test_build_and_simulation_use_the_same_features_even_on_a_previous_site(self):
        # The daily job calls today's workflow on the revision the site serves.
        # Exercise its actual selection against both generations of Cargo.toml.
        build = self.jobs["build"]
        step = build.split("- name: Check whether this revision packs its viewer", 1)
        self.assertEqual(len(step), 2)
        command = step[1].split("run: |", 1)[1].split("      - name:", 1)[0]
        current = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
        for manifest, expected in ((current, "VIEWER_FLAGS=--features=packed-viewer"),
                                   ("[features]\ndeveloper-tools = []\n", "")):
            with self.subTest(expected=expected), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                (root / "Cargo.toml").write_text(manifest, encoding="utf-8")
                output = root / "env"
                output.touch()
                subprocess.run(["bash", "-eo", "pipefail", "-c", command], cwd=root,
                               env={**os.environ, "GITHUB_ENV": str(output)}, check=True)
                self.assertEqual(output.read_text().strip(), expected)
        for subcommand in ("build", "run"):
            invocation, = [line for line in build.splitlines() if f"run: cargo {subcommand} " in line]
            self.assertIn("${{ env.VIEWER_FLAGS }}", invocation.split(" -- simulate")[0])

    def test_intel_download_is_built_on_arm_and_checked_on_intel_before_publishing(self):
        build = self.jobs["build"]
        asset = "civvis-macos-x86_64"
        entry, = [row for row in build.split("- os: ")[1:] if "asset: " + asset in row]
        self.assertEqual(entry.splitlines()[0], "macos-15")
        self.assertIn("target: x86_64-apple-darwin", entry)
        self.assertIn("cache_suffix: -arm64-host", entry)
        self.assertIn("${{ hashFiles('Cargo.lock') }}${{ matrix.cache_suffix }}", build)
        self.assertIn("targets: ${{ matrix.target }}", build)
        self.assertIn("name: ${{ matrix.asset }}", build)
        verify = self.jobs["verify-intel"]
        self.assertIn("needs: build", verify)
        self.assertIn("runs-on: macos-15-intel", verify)
        self.assertIn("uses: actions/download-artifact@", verify)
        self.assertIn("name: " + asset, verify)
        self.assertNotIn("checkout@", verify)
        self.assertIn("needs: [build, verify-intel]", self.jobs["publish"])

    def test_intel_check_runs_the_verified_bytes_and_propagates_failure(self):
        # Run the workflow's shell with a fake runner and a tiny stand-in for the download.
        check = self.jobs["verify-intel"].split("run: |", 1)[1]
        args = "simulate --players 4 --width 24 --height 16 --turns 20 --seed 1"
        with tempfile.TemporaryDirectory() as folder:
            exe = Path(folder) / "civvis-macos-x86_64"
            ran = Path(folder) / "args"
            exe.write_text('#!/bin/sh\necho "$*" >args\nexit "$STATUS"\n', encoding="utf-8")
            checksum = hashlib.sha256(exe.read_bytes()).hexdigest()
            exe.with_suffix(".sha256").write_text(f"{checksum}  {exe.name}\n", encoding="utf-8")

            def run(host="x86_64", arch="x86_64", status=0):
                ran.unlink(missing_ok=True)
                stubs = 'uname() { echo "$HOST_ARCH"; }\nlipo() { echo "$EXE_ARCH"; }\n'
                env = dict(os.environ, HOST_ARCH=host, EXE_ARCH=arch, STATUS=str(status))
                return subprocess.run(["bash", "-c", stubs + check], env=env,
                                      cwd=folder, capture_output=True).returncode

            self.assertEqual(run(), 0)
            self.assertEqual(ran.read_text().strip(), args)
            self.assertNotEqual(run(status=1), 0)
            self.assertTrue(ran.exists())
            for change in ({"host": "arm64"}, {"arch": "arm64"}):
                self.assertNotEqual(run(**change), 0)
                self.assertFalse(ran.exists())
            exe.write_bytes(exe.read_bytes() + b"\n")
            self.assertNotEqual(run(), 0)
            self.assertFalse(ran.exists())

    def test_workspace_outputs_leave_after_upload_and_only_on_cache_miss(self):
        build = self.jobs["build"]
        self.assertIn("ref: ${{ inputs.sha }}", build)
        self.assertIn("id: rust", build)
        self.assertIn("id: dependencies", build)
        self.assertIn("key: cargo-release-deps-v1-${{ matrix.target }}-"
                      "${{ steps.rust.outputs.cachekey }}-${{ hashFiles('Cargo.lock') }}", build)
        self.assertNotIn("restore-keys:", build)
        clean = ("if: steps.dependencies.outputs.cache-hit != 'true'\n"
                 "        run: cargo clean --locked --release --target ${{ matrix.target }} --workspace")
        self.assertLess(build.index("path: dist/*"), build.index(clean))

    def test_only_the_download_page_is_needed_for_publishing(self):
        publish = self.jobs["publish"]
        self.assertIn("ref: ${{ inputs.sha }}", publish)
        self.assertIn("sparse-checkout-cone-mode: false", publish)
        self.assertIn("sparse-checkout: /beta/download.html", publish)
        self.assertIn("set -euo pipefail", publish)
        self.assertIn('assets="$(grep -o ', publish)
        self.assertIn('done <<< "$assets"', publish)

    def test_native_helper_runs_in_isolation_and_the_receipt_gets_the_whole_tree(self):
        _, helper, source = self.jobs["native-candidate"].split("uses: actions/checkout@v4")
        self.assertIn("path: automation", helper)
        self.assertIn("sparse-checkout-cone-mode: false", helper)
        self.assertIn("ref: ${{ inputs.native_source_sha }}", source)
        self.assertNotIn("sparse-checkout", source)
        self.assertNotIn("filter:", source)
        files = ("tools/native_build_artifact.py", "tools/_common.py")
        self.assertCountEqual(sparse_patterns(helper), ["/" + path for path in files])
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "tools").mkdir()
            for path in files:
                (Path(tmp) / path).write_bytes((ROOT / path).read_bytes())
            subprocess.run([sys.executable, "-E", "-S", "tools/native_build_artifact.py", "--help"],
                           cwd=tmp, check=True, stdout=subprocess.DEVNULL)


class KeptObjectsTests(unittest.TestCase):
    def test_every_checkout_of_nearly_the_whole_tree_starts_from_the_kept_objects(self):
        found = []
        for path in sorted(WORKFLOWS.glob("*.yml")):
            for name, job in workflow_jobs(path).items():
                if path == KEEPER or f"            {PATTERNS[0]}\n" not in job:
                    continue
                if name.startswith("hotseat-bundle"):       # not on Ubuntu, where the path is
                    continue
                with self.subTest(workflow=path.name, job=name):
                    found.append((path.name, name))
                    if (path.name, name) == ("release.yml", "build"):
                        # The object template names an absolute Ubuntu path.
                        self.assertIn("runs-on: ${{ matrix.os }}", job)
                        self.assertNotIn("GIT_TEMPLATE_DIR", job)
                        continue
                    steps = without_comments(job).split("    steps:\n", 1)[1]
                    expected = BRINGS_THE_OBJECTS
                    if path.name == "games-manual-only.yml":
                        # First look for the executable. Only a miss needs source.
                        steps = steps[steps.index("      - id: objects\n"):]
                        miss = "        if: steps.kept.outputs.cache-hit != 'true'\n"
                        expected = expected.replace("        with:\n", miss + "        with:\n")
                    self.assertTrue(steps.startswith(expected), steps[:600])
                    checkout = steps[len(expected):].split("\n      - ", 1)[0] + "\n"
                    self.assertTrue(checkout.endswith(STARTS_FROM_THEM), checkout)
                    self.assertIn("    runs-on: ubuntu-latest\n", job)
        self.assertEqual(sorted(found), sorted([*((workflow, name) for workflow, names in LEAN.items() for name in names),
                                                *READS_SOME, *SITES]))

    def test_they_are_kept_where_the_jobs_look_for_them(self):
        keeper = without_comments(KEEPER.read_text(encoding="utf-8"))
        self.assertEqual(sparse_patterns(keeper), ["/*", *(f"!{pattern}" for pattern in checkout_reports.LEFT_OUT)])
        self.assertIn("          path: ~/git-objects\n          key: git-objects-${{ github.run_id }}", keeper)
        self.assertIn("    if: github.ref == 'refs/heads/main'\n", keeper)
        # Nothing but objects is put there: the checkout's configuration may
        # hold a credential, and every pull request can read the cache.
        self.assertIn("          persist-credentials: false\n", keeper)
        self.assertEqual(re.findall(r"(?:mv|cp)\b.*", keeper), ['mv .git/objects "$kept/objects"'])

    def test_git_finds_an_object_the_template_points_at(self):
        """The keeper's own commands, then `git init` as a checkout runs it."""
        script = KEEPER.read_text(encoding="utf-8").split("- name: Lay the objects out for a template\n        run: |\n", 1)[1]
        script = "\n".join(line[10:] for line in script.split("      - uses:", 1)[0].splitlines())
        with tempfile.TemporaryDirectory() as directory:
            home = Path(directory).resolve()
            env = {**{name: value for name, value in os.environ.items() if not name.startswith("GIT_")},
                   "HOME": str(home), "GIT_CONFIG_NOSYSTEM": "1"}

            def run(*command, cwd, **more):
                done = subprocess.run(command, cwd=cwd, env={**env, **more}, capture_output=True, text=True)
                self.assertEqual(done.returncode, 0, done.stderr)
                return done.stdout.strip()

            for name in ("main", "job", "none"):
                (home / name).mkdir()
            run("git", "init", "-q", cwd=home / "main")
            (home / "main/file").write_text("kept\n")
            blob = run("git", "hash-object", "-w", "file", cwd=home / "main")
            run("bash", "-e", "-c", script, cwd=home / "main")
            run("git", "init", "-q", cwd=home / "job", GIT_TEMPLATE_DIR=str(home / "git-objects/template"))
            self.assertEqual(run("git", "cat-file", "blob", blob, cwd=home / "job"), "kept")
            self.assertTrue((home / "job/.git/info").is_dir())


if __name__ == "__main__":
    unittest.main()
