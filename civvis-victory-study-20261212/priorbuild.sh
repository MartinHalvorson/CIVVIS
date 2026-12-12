set -eu
python3 "$D/priorbuild.py"
cd "$D/priorbin"
p="$D/diagnostic/target/ci/deps"
export CARGO_MANIFEST_DIR="$D/diagnostic"
nice -n17 rustc --edition=2021 -C opt-level=3 -C debug-assertions=no -C codegen-units=1 --crate-name prior_probe gene_screen.rs -L dependency="$p" --extern civvis="$(ls "$p"/libcivvis-*.rlib)" --extern serde="$(ls "$p"/libserde-*.rlib)" --extern serde_json="$(ls "$p"/libserde_json-*.rlib)" -o "$D/prior_probe"
shasum -a256 "$D/prior_probe"
