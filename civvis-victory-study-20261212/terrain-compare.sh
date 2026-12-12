set -eu
r="$D/legacy"
seeds=$(python3 -c 'print(",".join(str(s)for a,n in [(61129001,20),(121280000,48)]for s in range(a,a+n)))')
for i in old modern;do
 if [ "$i" = old ];then
  p="$r/target/ci/deps"
  lib="$(ls "$p"/libcivvis-*.rlib)"
  src="$r/source/src/bin/science_race.rs"
 else
  p="$PWD/target/ci/deps"
  lib="$p/libcivvis-034bc2af794daad7.rlib"
  src="$D/science_race.rs"
 fi
 python3 "$D/evidence/terrain.py" "$src" > "$r/$i-start.rs"
 nice -n 18 rustc --edition=2021 -Awarnings -C debug-assertions=no --crate-name initial "$r/$i-start.rs" -L dependency="$p" --extern civvis="$lib" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$r/$i-start"
 nice -n 18 "$r/$i-start" --victory science --field oldguard --rival-space-floor 62 --rival-victory-pace 175 --seeds "$seeds" >"$r/$i-start.jsonl"
 wc -l "$r/$i-start.jsonl"
done
nice -n18 python3 "$D/evidence/terrain.py" --check "$r/old-start.jsonl" "$r/modern-start.jsonl" > "$D/evidence/terrain.csv"
python3 "$D/evidence/terrain.py"
