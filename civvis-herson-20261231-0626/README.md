# Research before Rocketry

Read study.md first. These files contain derived observations from recorded play and matched rows from simulations. No recorded game is played forward from an alternative order.

## Verify with Python 3.11 or later

Run these in the extracted directory. A successful cmp prints nothing.

```
shasum -a 256 -c checksums.sha256
shasum -a 256 -c protocol.sha256
python3 native.py > native.new
cmp native.txt native.new
python3 persistence.py > persistence.new
cmp persistence.txt persistence.new
python3 pair_tables.py > tables.new
cmp tables.txt tables.new
```

## Recorded play

The dev group covers December 11–30 and check covers December 1–10 UTC. Each row of dev.csv or check.csv summarizes a recording. The first unpillaged Lab in a fully powered city qualifies. Each lights row is an adjacent-turn power transition oriented from unpowered to powered. Each fuel row is a first frame with at least one unpowered Lab. Follow rows describe the same IDs in future recordings. Actual rows match the outgoing offer to the recorded response. A verified order can have no close. Price is the in-game controller's valuation of the quoted terms.

For the planner comparisons, candidate means the first attempt in fuel-1.patch and selected means the selected version in fuel-3.patch. Each JSON file reports frame counts by run plus every changed decision. An earlier proposal may also suppress a later repeat on a historical tape. The audit and selected files describe the corresponding boards for those two builds. Cost compares the selected version to the original. CPU instructions and cycles are from the entire decision process on the fixed tape.

Raw host recordings are intentionally omitted. cases.json pins the ledger tags and SHA-256 checksums of runs/<tag>/events.jsonl.gz at d5a06633. To regenerate in a private checkout, put each verified recording here under its file field. Use a checkout of the revision in source as base and set PYTHONPATH to its tools directory. Run reduce.py, machine.py, fuel.py, lights.py and follow.py with dev and then check. For actual.py, run receipts.py dev first. Run review.py for the first Oxford quotes. Build civvis_orders with developer-tools and the CI profile, as in build.sh, once on the base and once for each independent patch. Put the executables here as before, candidate and selected. Use run_orders.py dev and run_orders.py check, then repeat with selected as the second parameter. Run audit.py and audit_selected.py with each group to recheck against the recorded boards. The whole sequence can be long. Avoid running a local game during the timing sample.

## Controller checks

With a CIVVIS checkout at the commit in quote-commit, extract the old controller with the following commands. Set REPO to the checkout path. The code plays the recorded replies through a fixture. The subsequent adjusted offer is synthetic.

```
git -C "$REPO" show "$(cat quote-base):tools/civ6_control/mod/CivvisControlAgent.lua" > old-agent.lua
python3 quoted_replay.py "$REPO" dev check > replay.new
cmp quote-audit.log replay.new
```

## Simulated games

The separate lab-games.zip contains the full simulation rows, frozen genomes and readback scripts. Both profiles share a baseline between three comparisons on each map. The new controller and planner changes are outside this experiment.

## Plant repair and replay integrity

For the separate repair check, apply plant.patch on top of fuel-3.patch and save the build as fixed. Run damage.py and plant_replay.py after the earlier comparisons. Run integrity.py for the complete order streams. It checks the order sequence after removing only the Coal differences, then compares the active treatments. The final verification runs on the archived comparison data without rebuilding executables.
