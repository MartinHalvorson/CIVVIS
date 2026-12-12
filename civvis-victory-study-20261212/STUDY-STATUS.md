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
