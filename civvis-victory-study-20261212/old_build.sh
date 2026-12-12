set -euo pipefail
cd "$D/removed/source"
export CIVVIS_COMMIT=$(cat "$D/fresh-id")
export CARGO_TARGET_DIR="$D/removed/target"
nice -n 18 cargo build --release --locked --features developer-tools --bin science_race --jobs 2
if test -x "$D/removed/race";then cmp "$CARGO_TARGET_DIR/release/science_race" "$D/removed/race";else cp "$CARGO_TARGET_DIR/release/science_race" "$D/removed/race";fi
shasum -a 256 "$D/removed/race"
