set -euo pipefail
C="$D/legacy"
REV="$(git rev-parse 97a6dbd1ac)"
export REV C
mkdir -p "$C/source"
if [ ! -f "$C/source.ok" ];then
 git archive "$REV" Cargo.toml Cargo.lock build.rs src data deploy web mods tools docs/gene_ledger.json GENE_HEURISTIC_RANKING.md | tar -xf - -C "$C/source"
 echo "$REV" >"$C/source.ok"
fi
cd "$C/source"
export CARGO_TARGET_DIR="$C/target"
export CIVVIS_COMMIT="$REV"
nice -n 17 cargo build --locked --profile ci --features developer-tools --bin science_race --jobs 2 
if [ ! -f "$C/race" ];then cp "$C/target/ci/science_race" "$C/race"; else cmp "$C/target/ci/science_race" "$C/race";fi
shasum -a256 "$C/race"
python3 - <<'PY'
from pathlib import Path
import os
c=Path(os.environ['C'])
src=Path('src/bin/science_race.rs').read_text()
needle='println!("{}", arm.as_json());'
assert src.count(needle)==1
(c/'names.rs').write_text(src.replace(needle, 'println!("{}", json!({"active":arm.treatments(), "manifest":arm.as_json()}));'))
PY
p="$C/target/ci/deps"
export CARGO_MANIFEST_DIR="$PWD"
export CARGO_PKG_VERSION=0.6.0
nice -n 18 rustc --edition=2021 -C debug-assertions=no --crate-name names "$C/names.rs" -L dependency="$p" --extern civvis="$(ls "$p"/libcivvis-*.rlib)" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$C/names"
shasum -a256 "$C/names"
