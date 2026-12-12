set -euo pipefail
# Build a stamped, standalone fresh control. It never touches a live launcher.
commit="$(git rev-parse "$1")"
C="$D/refresh/$commit"
if [ ! -f "$C/instrumented" ]; then
 zsh "$D/refresh.sh" "$commit"
fi
export C
cd "$C/source"
test "$(cat "$C/instrumented")" = "$commit"
if ! grep -q 'fn record_milestones(' src/bin/science_race.rs; then
 patch -s -p1 < "$D/evidence/observer-probe.diff"
fi
test ! -e src/bin/science_race.rs.rej
export CIVVIS_COMMIT=$commit
export CARGO_TARGET_DIR="$C/target"
nice -n 13 cargo build --locked --release --features developer-tools --bin science_race --jobs 3
if [ -f "$C/race" ]; then cmp "$C/target/release/science_race" "$C/race";else cp "$C/target/release/science_race" "$C/race";fi
shasum -a 256 "$C/race"
nice -n 16 cargo build --locked --release --features developer-tools --bin civvis_orders --jobs 2
if [ -f "$C/decider" ];then cmp "$C/target/release/civvis_orders" "$C/decider";else cp "$C/target/release/civvis_orders" "$C/decider";fi
shasum -a 256 "$C/decider"
