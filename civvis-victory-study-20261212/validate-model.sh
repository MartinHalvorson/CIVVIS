set -eu
for label in priorLate priorBoth;do
 nice -n18 python3 -B "$D/evidence/replay_tournament.py" "$label" 121810003 --binary "$D/prior_probe" --draws
done
for label in old current sources;do
 bin="$D/diagnostic/target/ci/gene_screen"
 if test "$label" = sources;then bin="$D/explicit/explicit";fi
 nice -n18 python3 -B "$D/evidence/replay_tournament.py" "$label" 121810000 --binary "$bin"
done
