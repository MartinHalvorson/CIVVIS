set -eu
r="$D/legacy"
seeds=$(python3 -c 'print(",".join(str(s)for a,n in [(61129001,20),(121280000,48)]for s in range(a,a+n)))')
for i in old modern;do
 if [[ "$i" = old ]];then
  p="$r/target/ci/deps"
  lib="$(ls "$p"/libcivvis-*.rlib)"
  src="$r/source/src/bin/science_race.rs"
 else
  p="$PWD/target/ci/deps"
  lib="$p/libcivvis-034bc2af794daad7.rlib"
  src="$D/science_race.rs"
 fi
 python3 "$D/evidence/terrain.py" "$src" > "$r/$i-cast.rs"
 nice -n 19 rustc --edition=2021 -Awarnings -C debug-assertions=no --crate-name initial "$r/$i-cast.rs" -L dependency="$p" --extern civvis="$lib" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$r/$i-cast"
 mkdir -p "$r/boards-$i"
 if [[ ! -f "$r/boards-$i/done" ]];then
   TRIAL_WRITE_START="$r/boards-$i" nice -n 19 "$r/$i-cast" --victory science --field oldguard --rival-space-floor 62 --rival-victory-pace 175 --seeds "$seeds" >"$r/$i-cast.jsonl"
   touch "$r/boards-$i/done"
 fi
 wc -l "$r/$i-cast.jsonl"
done
mkdir -p "$r/boards-oldbynew"
TRIAL_READ_START="$r/boards-old" TRIAL_WRITE_START="$r/boards-oldbynew" nice -n19 "$r/modern-cast" --victory science --field oldguard --rival-space-floor 62 --rival-victory-pace 175 --seeds "$seeds" >"$r/oldbynew.jsonl"
wc -l "$r/oldbynew.jsonl"
