set -eu
export PYTHONPATH="$LAB/base/tools"
while ! test -x guarded;do if grep -qsE '^error' build-guarded.log;then tail -7 build-guarded.log;exit 1;fi;sleep 10;done
for g in dev check;do
 bash gate.sh python3 -u run_final.py $g >guarded-$g.log 2>&1 || { tail -5 guarded-$g.log;exit 1;}
 tail -1 guarded-$g.log
done
