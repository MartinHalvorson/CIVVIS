set -euo pipefail
C="$D/legacy"
export C
p="$C/target/ci/deps"
mkdir -p "$C/introspect"
cd "$C/introspect"
test -d src || cp -R "$C/source/src" ./
for entry in tools web mods deploy docs GENE_HEURISTIC_RANKING.md data;do test -e "$entry" || ln -s "$C/source/$entry" "$entry";done
cp "$C/source/src/bin/science_race.rs" src/bin/science_race.rs
sed 's/arm\.manifest()/arm.as_json()/g' "$D/flaggen.py" >"$C/legacygen.py"
python3 "$C/legacygen.py"
export CARGO_MANIFEST_DIR=$PWD CARGO_PKG_VERSION=0.6.0
test -s libcivvis.rlib || nice -n18 rustc --edition=2021 --cfg 'feature="developer-tools"' -C codegen-units=2 -C debug-assertions=no --crate-name civvis --crate-type=lib src/lib.rs -L dependency="$p" --extern libm="$(ls "$p"/liblibm-*.rlib)" --extern serde="$(ls "$p"/libserde-*.rlib)" --extern mimalloc="$(ls "$p"/libmimalloc-*.rlib)" --extern memchr="$(ls "$p"/libmemchr-*.rlib)" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o libcivvis.rlib
nice -n18 rustc --edition=2021 -C debug-assertions=no --crate-name flags src/bin/science_race.rs -L dependency="$p" --extern civvis=libcivvis.rlib --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$C/flags"
shasum -a256 "$C/flags"
