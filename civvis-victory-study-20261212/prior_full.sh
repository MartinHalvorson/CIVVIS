set -eu
test -e "$D/prior_probe"
test "$(shasum -a256 "$D/prior_probe"|cut -d' ' -f1)" != "$(shasum -a256 "$D/failed-prior-smoke/prior_probe" | cut -d' ' -f1)"
nice -n 17 python3 "$D/prior_draw_check.py" > "$D/prior-draw.log" 2>&1 || { tail -16 "$D/prior-draw.log"; exit 1; }
test "$(cat "$D/draws.ok")" = "$(shasum -a 256 "$D/prior_probe" | cut -d' ' -f1)"
tail -2 "$D/prior-draw.log"
nice -n 16 python3 "$D/priorrun.py" smoke priorBoth priorLate > "$D/prior-smoke.log" 2>&1 || { tail -12 "$D/prior-smoke.log"; exit 1; }
tail -3 "$D/prior-smoke.log"
nice -n 16 python3 "$D/priorrun.py" run 192 3 priorBoth priorLate > "$D/prior-run.log" 2>&1 || { tail -12 "$D/prior-run.log"; exit 1; }
tail -4 "$D/prior-run.log"
