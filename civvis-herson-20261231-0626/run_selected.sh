set -eu
export PYTHONPATH="$LAB/base/tools"
while ! test -x selected;do if grep -qsE '^error|FAILED' build-selected.log fuel-binary3.log;then tail -7 build-selected.log;exit 1;fi;sleep 10;done
for g in dev check;do
 bash gate.sh python3 -u run_selected.py $g >final-$g.log 2>&1 || { tail -5 final-$g.log;exit 1;}
 tail -1 final-$g.log
 bash gate.sh python3 -u quiet_selected.py $g >terse-$g.log 2>&1 || { tail -5 terse-$g.log;exit 1;}
 tail -1 terse-$g.log
done
bash gate.sh python3 -u cost-final.py >cost-final.log 2>&1 || { tail -6 cost-final.log;exit 1;}
tail -2 cost-final.log
