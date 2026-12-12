set -eu
p="$D/diagnostic/target/ci/deps"
mkdir -p "$D/introspect"
git archive HEAD src data docs/gene_ledger.json deploy |tar -xf - -C "$D/introspect"
cd "$D/introspect"
python3 "$D/flaggen.py"
export CARGO_MANIFEST_DIR=$PWD CARGO_PKG_VERSION=0.6.0
nice -n16 rustc --edition=2021 --cfg 'feature="developer-tools"' -C codegen-units=2 -C debug-assertions=no --crate-name civvis --crate-type=lib src/lib.rs -L dependency="$p" --extern libm="$(ls "$p"/liblibm-*.rlib)" --extern serde="$(ls "$p"/libserde-*.rlib)" --extern mimalloc="$(ls "$p"/libmimalloc-*.rlib)" --extern memchr="$(ls "$p"/libmemchr-*.rlib)" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o libcivvis.rlib
nice -n16 rustc --edition=2021 -C debug-assertions=no --crate-name flags src/bin/science_race.rs -L dependency="$p" --extern civvis=libcivvis.rlib --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$D/flags"
