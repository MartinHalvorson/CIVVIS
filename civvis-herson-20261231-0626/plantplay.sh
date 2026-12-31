set -eu
export PYTHONPATH="$LAB/repaired/tools"
while ! test -s damaged-plants.json || ! test -x fixed;do if grep -qsE '^error|Traceback' build-fixed.log damage.log;then tail -7 build-fixed.log; exit 1;fi;sleep 12;done
bash gate.sh python3 -u plant_replay.py >plantplay.log 2>&1 || { tail plantplay.log;exit 1;}
tail -2 plantplay.log
