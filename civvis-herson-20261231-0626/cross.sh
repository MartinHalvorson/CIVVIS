set -eu
export PYTHONPATH="$LAB/base/tools"
for group in dev check;do
 while ! grep -qE '^[0-9]+ [0-9]+ [0-9]+ [0-9]+$' orders-$group.log 2>/dev/null;do
  if grep -qsE 'Traceback|AssertionError' orders-$group.log;then tail -4 orders-$group.log;exit 1;fi
  sleep 15
 done
 bash gate.sh python3 -u audit.py "$group" >audit-$group.log 2>&1
 bash gate.sh python3 -u quiet.py "$group" >quiet-$group.log 2>&1
 tail -1 quiet-$group.log
done
if test -s brief-before/civvis-t11-20261229T042750Z.jsonl.gz;then
 bash gate.sh python3 -u cost.py >cost.log 2>&1
 tail -2 cost.log
fi
