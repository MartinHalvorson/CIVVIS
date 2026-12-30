set -eu
export PYTHONPATH="$LAB/base/tools"
cd "$LAB"
while ! test -s before;do
 if grep -q '^error' build-before.log;then exit 1;fi
 sleep 12
done
test -x before
cd base
git apply --no-index --check ../guard-1.patch
git apply --no-index ../guard-1.patch
cmp src/ai/advanced/units/native_wartime_trade.rs /Users/civvis/civvis-traders-under-attack-0f0f/src/ai/advanced/units/native_wartime_trade.rs
bash ../gate.sh bash ../build.sh after >../build-after.log 2>&1
cd ..
shasum -a 256 before after > builds.sha256
bash gate.sh python3 -u replay.py before plain > plain.log 2>&1
bash gate.sh python3 -u replay.py after guarded > guarded.log 2>&1
