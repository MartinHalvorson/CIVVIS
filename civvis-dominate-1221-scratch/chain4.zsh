# chain4.zsh PID: once PID (chain3) ends, merge main into #9410, test it and ship it. One heavy job at a time; ships wait for each other.
D=/Users/civvis/civvis-dominate-1221-scratch; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
say() { echo "$(date +%H:%M) $*" }
ship() { while ! mkdir $D/ship.lock 2>/dev/null; do sleep 15; done; zsh $D/shiponly.zsh $1 $2 $3 > $D/$2-shiponly.log 2>&1; say "#$3 ship ended: $(tail -1 $D/$2-shiponly.log)"; rmdir $D/ship.lock }
msg() { printf "%s\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" "$1" }
while kill -0 $1 2>/dev/null; do sleep 5; done
while [ -e $D/HOLD ]; do sleep 60; done
W=/Users/civvis/civvis-districts-stay-above-the-sea-e842
git -C $W fetch -q origin main < /dev/null; msg "Merge remote-tracking branch 'origin/main'" > $D/mergemsg4.txt
if git -C $W merge -q --no-ff -F $D/mergemsg4.txt origin/main > $D/mergeout4.txt 2>&1; then
  if nice -n 5 zsh $D/suitefast.zsh $W s9410 > $D/s9410-run.log 2>&1; then say "#9410 passed $(cat $D/s9410.ok)"; ship $W s9410 9410; else say "#9410 DID NOT PASS: $(tail -1 $D/s9410-run.log)"; fi
else git -C $W merge --abort; say "#9410 clashes with main"; fi
say "chain4 finished"
