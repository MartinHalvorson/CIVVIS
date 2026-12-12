set -eu
cd "$D"
python3 "$D/rocketry-setup.py"
cd - >/dev/null
p="$PWD/target/ci/deps"
export CARGO_MANIFEST_DIR="$PWD"
nice -n 19 rustc --edition=2021 --cfg 'feature="developer-tools"' -C opt-level=1 -C debug-assertions=no -C codegen-units=16 --crate-name trace "$D/rocketry.rs" -L dependency="$p" --extern civvis="$p/libcivvis-034bc2af794daad7.rlib" --extern serde_json="$p/libserde_json-5d92e8a1d79db490.rlib" -o "$D/rocket_trace"
nice -n 17 python3 -B "$D/trace-rocket.py" base full withdraw no_campus-claims-the-free-slot-2
