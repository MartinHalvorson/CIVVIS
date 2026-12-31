set -eu
while ! test -s dev.log;do if grep -qs Traceback fetch.log;then exit 1;fi;sleep 10;done
cd base
bash "$LAB/gate.sh" bash "$LAB/build.sh" before
