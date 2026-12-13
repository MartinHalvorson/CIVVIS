# Victory policy study

Local handoff in case of power interruption. Updated 2026-12-12 at 17:46 UTC.
The active branch is the draft of #7070. The report is
`docs/eval/2026-12-12-victory-gene-recovery.md`. The evidence source,
raw runs and protocols stay in this directory. Only the deterministic
archive and the four claimed source and documentation paths belong on
the PR. The study leaves the operator halt, active game and host alone.

The 17:37 hotseat game coincided with an external suspension of the
running binaries. All launches are from this experiment's worktree.
Before a rerun inspect the original process and its Python driver.
A stopped process is still live. Never write the same chunk twice.
The games are appended with seed and configuration checks. A partial
last JSON line would need to be backed up and removed after power loss.

Set D to this directory, C to refresh/ followed by the revision in fresh-id.
Use the worktree's tools directory then D on PYTHONPATH for experiments
on the original control. For every trial on C also put C/source/tools first.
`statusnow.py` counts completed games. `capacity.py` reports only the
number of blinded trials and their times. Keep discovery.txt.

* The starting build is 342f7659d859f774d910b0930709efd7103586d5.
  History and early checks are complete. Discovery needs the remaining
  pilot.py and focused.py blocks. All other contributing lists are complete.
  The last settings check is faith.py run. The November study uses
  legacyrun.py replication replication2, the six and saved runs and
  campus18.py run. plus18.py finished. The last scoring and prior
  comparisons are model_exp and prior runs. Keep successful chunks.
* The later build in C has a complete race and a partial decider build.
  newbuild.sh takes the revision as an argument. old_build.sh separately
  produces removed/race. transfer.py and blind.py are already registered
  and active in both lanes. Run old_runner.py register after both races
  exist. Its comparisons are outside primary selection.
* Keep the outcomes of the transfer, new controls, deleted policies,
  subset18 and Faith checks out of selection. Register the two primary
  choices and sample size with select_check.py using discovery only.
  Threshold 0.025, paired first assigned victory. Every blinded map
  counts. Do not read those outcomes before registration.
* After discovery finishes export the pilot with package_study.py pilot.
  Use proof.py switches. Verify all comparisons with evidence/audit.py.
  After registration and completion of each lane's control reservation
  run fresh_run.py confirm for that lane. fresh_boards.py is the matching
  recorded-board probe. Export both transfer and confirm with
  package_study.stage using C. Export removed in the same way.
  Use legacy_evidence.py --campus after the last subset finishes,
  model_evidence.py after both tournament diagnostics, and
  package_study.py allOpen religiousOpen after the Faith tests.
* The first full Rust suite passed. The first full Python run had 13
  timing failures under contention. All 13 passed together in the
  lower-load rerun. Never attribute these machine timings to the AI.
  Verify the finished archive and latest integration build, recheck the
  PR summary, and follow the repository merge process. Keep game claims
  specific to their pinned revision, settings and evidence type.

The remaining November drivers are six_runs.py, cross_runs.py and
legacyrun.py replication replication2. The remaining tournament
commands are modelrun.py 3 189 21 3 current old contact and
priorrun.py run 192 3 priorBoth priorLate. Inspect partial blocks
before restarting the tournament commands. The generator requires
complete, verified chunks. The two transfer lanes were using four
workers each, blind.py six for science and five for culture.

18:34 UTC. While the external pause persisted, set the study drivers to
smaller worker counts at their next block, using sizes_resume.py low.
No process or game controls changed. Use original to undo this for
subsequent blocks when enough power and capacity are available.

18:57–19:07 UTC. The holding session resumed the study workers. The
later decider and removed probes built successfully. Registered the
removed side study and launched both old_runner.py lanes at two
workers each. Keep the planned comparisons blind until registration.
Add the secondary joint tests on the independent maps. select_check.py,
freshprepare.py and fresh_run.py now include three lists per lane and
run the two individual primaries and two joint descriptive tests on
their own control pairs. An isolated dry schedule passed all 18 calls.
The operator asked to finish all work here and then close this Codex
tab. Archive only this thread after delivering results.

19:37 UTC. At 19:22 fixed 2,560 pairs per lane for 81.9% power at
a two-point improvement when 10% of pairs are discordant. At 19:29
the new #7189 source removed 15% of city Culture from Tourism. Before
any reading of reserved outcomes moved the 2,560-pair primary tests to
this source. C still denotes the release in fresh-id. M is the same
setup with modern-id. Use C=M and M/source/tools first on PYTHONPATH
for all primary work. The earlier C/confirm directory gives the
288-map bridge and the new M/confirm holds the 2,560-map primary.
The bridge has all precomputed controls. Never pool the counts.
On M the precise restoration adds 15 or 20 fields and drops four.
Individual field changes must be equal across revisions.

Use select_check.py SCIENCE CULTURE --register 288 --reason ... on C
to lock the choices, sources, fields, tests, and both counts together.
When the blind controls per lane finish launch fresh_run.py confirm
on C. Use fresh_boards.py after registration. For M the preview check
already passed. After the M race builds run todayplan.sh release then
register_today.py and resolve_export.py release in that order. Start
fresh_run.py confirm on M in both lanes with different logs from C.
Run fresh_boards.py under M after decider builds. Each native run
writes its own stage information. The later launch uses all controls
from scratch. Use certify.py "$C" to record the sources and diagnostics,
including M and the 15% removal probe. Export C transfer and removed
then stage("confirm",Path(os.environ["C"]),"bridge") and on M run
stage("confirm",Path(os.environ["C"])). Extract the archive and audit
it. For the same 192 tournaments at 342f with only the 15% contribution
removed, make-sources.sh started the build, then explicit_runner.py
runs the maps. Include it in model_evidence.py after that and the
original models and priors all finish. See discovery.txt and design.md.

20:13 UTC addition. #7194 removed Monopolies effects in stock play.
Check stock-id (b85bbe9d4c) on 288 overlapping maps as specified by
its intent.json. Keep primary as before. Run stockplan.sh preview2,
register_stock.py dry, version_record.py on that revision, then
stockplan.sh release, register_stock.py, resolve_export.py release
when the new binary arrives. Run fresh_run.py stock [lane] [jobs] and
fresh_boards.py in the stock env, certify.py in bridge env for all.
Export stage("stock",Path(os.environ["C"])) once complete. The audit
now covers this as well as after_pin.py --verify. Never pool repeats.
No more changes to planned builds. Keep results of all 2,560 primary
maps sealed until complete. Use only block completion and timing.

21:24 UTC partition. All choices, seed sets, blocks, order within
blocks and tests stay identical. To fit capacity, run the last 20
whole blocks of the 80 primary blocks concurrently in M/confirm-tail
(sessions 46906 S6, 88107 C5). First processes 45476 S 40935 C
each run the original M/confirm and check existing seeds between
blocks. Join each finished tail BEFORE the original reaches block
60 (seed 121301920), when the session has succeeded with 1920 rows
per lane (640 in each of the three arms). Use the TODAY environment:
python3 -B "$D/join_tail.py" science --join (or culture). The helper
insists on the original driver, excludes the active arm, checks the
same command manifests and complete blocks, keeps exact backups and
places the combined data and CPU files in M/confirm. Repeat after
the active arm changes so all THREE arms per lane are joined. This
simply prepopulates the cache for the exact games the original runner
will skip. Verify every .checked, 2560 per file eventually, audit the
sets again before unblinding. No need to stop any job. The join logic
has been checked against synthetic data by test_partition.py.
Use python3 -B "$D/projection.py" to see throughput without outcomes.
The extra block totals and main totals are both shown.

Dec 13 00:17 UTC. The original tool sessions were released, but ps
confirmed the same study drivers and games kept running. No restart.
Progress without unblinding via projection.py and throughput_live.py
(the latter with C pointing at fresh-id), statusnow.py and ps. Use
python3 -B "$D/wait_active.py" SECONDS PID PID ... to wait on those PIDs.
Confirmed and completed both native checks, Faith, 1,400 oldguard games
including all Campus groups, four highly active deleted-rule replays,
plus the priors. Packaged legacy_evidence.py --campus, allOpen and
removed. Deleted-rule audit requires transfer first. Prior comparisons
report in prior-proof.log (189 scored maps) but model_evidence.py for
the full archive needs the sources job to finish first. Merged main at
a32eef8559 once, integration head 9eadc2d2f4 (pushed). 56 focused Python
tests + rustfmt + Ruff pass. Full Rust and rust_quality in flight,
logs check-progress.log, check-integrated*.log, integrated-quality.log.
CLI under target/ci after the integrated tests. Full tools discover
needs another run and fresh PR checks. Additional active PIDs:
  transfer culture 41325 (Science finished). Stage transfer and audit.
  explicit_runner 91617 for the 192 maps with no 15 percent bonus.
  fresh-id confirm => archive bridge 26054 Science 53899 Culture
  stock-id stock => archive stock 51827 Science 51845 Culture
  modern-id confirm => primary 41378 Science 41407 Culture
  modern-id confirm-tail 3163 Science 3179 Culture. See preceding
  partition entry before original passes first 60 blocks. Load the
  app source via env with C=... and PYTHONPATH=$C/source/tools:$PWD/tools:$D.
No intervention with any live game. Study kept isolated from every host.

Dec 13 05:56 UTC. Completed. All six main lists verified at 2560 seeds each. Both candidates missed the win threshold. PR #7070 merged as c8e6b113df9f232228e3a7dec5d49c7068ea56bc and all five paths verified on main. The local production spectator still showed cdc8080ed5 after the 30 minute wait. No live changes. Task worktree removed. The analysis is reproducible from the archive shipped in docs/eval, with current local copies here.
