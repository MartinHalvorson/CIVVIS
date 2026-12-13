set -eu
function verify_removed_trial() {
 nice -n 18 python3 -B "$D/evidence/replay_games.py" removed "$1" "$2" --seed "$3" --race "$D/removed/race"
}
verify_removed_trial culture culture-coverage 121290025
verify_removed_trial science research-grants-first 121290049
verify_removed_trial culture suzerain-cards 121290034
verify_removed_trial science suzerain-cards 121290125
