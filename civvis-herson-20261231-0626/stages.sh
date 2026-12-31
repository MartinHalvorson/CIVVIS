set -eu
while ! test -f cases.json;do if grep -q Traceback fetch.log;then tail -5 fetch.log;exit 1;fi;sleep 5;done
bash gate.sh python3 -u reduce.py dev >dev.log 2>&1 || { tail dev.log;exit 2;}
tail -3 dev.log
