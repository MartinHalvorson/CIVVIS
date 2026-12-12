set -eu
S=base,trimEcon,switch,clock,space,swap_settler-brake-counts-the-wanderer,science-building-first,science-multiplier-payoff,boosted-bargain-first-2,early-cities-keep-their-distance
C=base,trimEcon,culture-seat-fills-its-district-slots,culture-deck-seats-the-great-person-cards,culture-seat-monuments-2,culture-cold-war-window,artstart,arts,earlyArts
export RACE="$D/quick" QUICK_STOP=125
nice -n 15 python3 "$D/runner.py" early 121285000 24 12 3 "$S" "$C"
