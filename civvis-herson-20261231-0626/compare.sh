set -eu
while ! test -x candidate;do if grep -q '^error' build-candidate.log build-before.log;then tail build-candidate.log;exit 1;fi;sleep 15;done
export PYTHONPATH="$LAB/base/tools"
bash gate.sh python3 -u run_orders.py dev >orders-dev.log 2>&1||{ tail orders-dev.log;exit 1;}
tail -1 orders-dev.log
bash gate.sh python3 -u run_orders.py check >orders-check.log 2>&1||{ tail orders-check.log;exit 1;}
tail -1 orders-check.log
