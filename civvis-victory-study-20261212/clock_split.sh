set -eu
S=boost-unlock-research,one-capped-city-calls-engineering,plus_boost-unlock-research+one-capped-city-calls-engineering
RACE="$D/quick" QUICK_STOP=125 nice -n16 python3 "$D/runner.py" early 121285000 24 12 2 "$S" -
nice -n16 python3 "$D/runner.py" pilot 121288000 48 12 2 spaceport-surplus-veto -
