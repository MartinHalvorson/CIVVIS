set -euo pipefail
cp "$B" "$D/control"
shasum -a 256 "$D/control"
for lane in science culture; do
 args=()
 if [ "$lane" = culture ]; then args+=(--stop-at-first-victory); fi
 CIVVIS_COMMIT="$(git rev-parse HEAD^)" nice -n 11 "$D/control" --strict-arm --with "$D/$lane.txt" --victory "$lane" --label base --games 5 --start-seed 121288000 --jobs 3 --out "$D/$lane-control.jsonl" "${args[@]}"
done
