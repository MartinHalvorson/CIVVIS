set -eu
export C="$D/refresh/$(cat "$D/readback-id")"
export PYTHONPATH="$C/source/tools:$PWD/tools:$D"
mode="$1"
bin="$C/race"
if [[ "$mode" = preview* ]];then bin="$D/preview_plan.py";fi
test -x "$bin"
python3 -B -c 'from pathlib import Path;import lane_force,os;assert lane_force.LANE_FORCE_DIR.is_relative_to(Path(os.environ["C"]))'
result="$C/cli-tests/$mode"
mkdir -p "$result"
for lane in science culture;do
 src="$D/evidence/snapshots/$lane"
 trial="never-an-empty-queue-3"
 if [ "$lane" = culture ];then trial=culture-cold-war-window;fi
 python3 -B -m victory_gene_recovery plan "$src/pre.json" "$src/post.json" --middle "$src/middle.json" --resolve-current --out "$result/$lane" --binary "$bin" --restore "$trial" >"$result/$lane.json"
 python3 -B -c 'import json,sys;q=json.load(open(sys.argv[1]));print(q["target"],len(q["resolution"]["recorded_dropped"]),len(q["dropped"]),len(q["missing"]),q["selected"],{k:tuple(len(x)for x in v.values()) for k,v in q["resolution"]["differences"].items()})' "$result/$lane.json"
done
