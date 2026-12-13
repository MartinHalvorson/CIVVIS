set -u
test "$(git rev-parse HEAD)" = "$(cat "$D/integrated-head")" || exit 2
export CARGO_TARGET_DIR="$PWD/target"
export CARGO_BUILD_JOBS=5
export RUST_TEST_THREADS=5
cd "$PWD"
function verify_cargo_command(){
 local label="$1";shift
 local log="$D/check-$label.log"
 echo "$(date -u) starting $label"
 nice -n 16 cargo "$@" > "$log" 2>&1
 local result=$?
 echo "$(date -u) $label exit $result"
 tail -3 "$log"|cut -c1-135
 return $result
}
result=0
verify_cargo_command integrated test --profile ci --locked || result=1
verify_cargo_command integrated-race test --profile ci --locked --features developer-tools --bin science_race || result=1
verify_cargo_command integrated-cli build --profile ci --locked --features developer-tools --bin science_race || result=1
echo "suite result $result"
exit "$result"
