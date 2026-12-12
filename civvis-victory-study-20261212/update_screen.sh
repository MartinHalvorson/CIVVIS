set -eu
python3 -B "$D/gather_to.py" "$1"
python3 -B "$D/followup_gather.py"
python3 -B "$D/pace_get.py" >"$D/pace.log"
python3 -B "$D/evidence/followup.py" >"$D/followup.log"
python3 -B "$D/evidence/verify_sources.py" screens
