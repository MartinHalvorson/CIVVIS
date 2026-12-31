set -eu
while ! test -s check.csv;do if grep -q Traceback more.log;then tail more.log;exit 1;fi;sleep 6;done
bash gate.sh python3 actual.py check >actual-check.log 2>&1
python3 quoted_replay.py "/Users/civvis/civvis-research-coal-quote-9d7e" dev check >quote-audit.log 2>&1
for group in dev check;do
 bash gate.sh python3 lights.py $group >lights-$group.log 2>&1
done
