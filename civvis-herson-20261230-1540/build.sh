set -eu
export CARGO_TARGET_DIR="$LAB/bench" CARGO_PROFILE_CI_OPT_LEVEL=1 CARGO_PROFILE_CI_CODEGEN_UNITS=128 CARGO_PROFILE_CI_INCREMENTAL=true
cargo build --locked --profile ci --features developer-tools --bin civvis_orders -j1
cp -c "$CARGO_TARGET_DIR/ci/civvis_orders" "$LAB/$1"
