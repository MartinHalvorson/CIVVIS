set -eu
while ! test -x before;do if grep -q "^error" build-before.log;then tail build-before.log;exit 1;fi;sleep 8;done
cd base
git apply --check "$LAB/fuel-1.patch"
git apply "$LAB/fuel-1.patch"
bash "$LAB/gate.sh" bash "$LAB/build.sh" candidate
