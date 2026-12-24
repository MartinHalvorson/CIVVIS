# chain3.zsh PID: once PID (the #9369 run) ends, ship it, then test and ship #9329, #9372, #9323 in turn. One heavy job at a time; ships wait for each other.
D=/Users/civvis/civvis-dominate-1221-scratch; export PATH=$HOME/.cargo/bin:$PATH CARGO_PROFILE_CI_LTO=off CARGO_PROFILE_CI_CODEGEN_UNITS=256
say() { echo "$(date +%H:%M) $*" }
ship() { while ! mkdir $D/ship.lock 2>/dev/null; do sleep 15; done; zsh $D/shiponly.zsh $1 $2 $3 > $D/$2-shiponly.log 2>&1; say "#$3 ship ended: $(tail -1 $D/$2-shiponly.log)"; rmdir $D/ship.lock }
msg() { printf "%s\n\nComputer: mbp-m5-max-128\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>\n" "$1" }
main_in() { git -C $1 fetch -q origin main < /dev/null; msg "Merge remote-tracking branch 'origin/main'" > $D/mergemsg.txt; git -C $1 merge -q --no-ff -F $D/mergemsg.txt origin/main > $D/mergeout.txt 2>&1 || { git -C $1 merge --abort; return 1 } }
while kill -0 $1 2>/dev/null; do sleep 5; done
W=/Users/civvis/civvis-loyal-cities-skip-the-circuses-024c
if [ -s $D/s9369.ok ]; then say "#9369 passed $(cat $D/s9369.ok)"; ship $W s9369 9369 & else say "#9369 DID NOT PASS"; fi

W=/Users/civvis/civvis-floods-enrich-their-floodplains-9856
while [ -e $D/HOLD ]; do sleep 60; done
if (cd $W && nice -n 5 python3 $D/repin.py $W $D/entry9329.md); then
  if [ -n "$(git -C $W status --porcelain)" ]; then git -C $W add src/main.rs docs/ELO_REPINS.md; msg "Measure the replay anchor again on top of main" | git -C $W commit -q -F -; fi
  if nice -n 5 zsh $D/suitefast.zsh $W s9329 > $D/s9329-run.log 2>&1; then say "#9329 passed $(cat $D/s9329.ok)"; ship $W s9329 9329 & else say "#9329 DID NOT PASS: $(tail -1 $D/s9329-run.log)"; fi
else say "#9329 anchor could not be measured"; fi

for x in "9372 /Users/civvis/civvis-working-plants-keep-their-fuel-f2f6" "9323 /Users/civvis/civvis-a-held-prophet-learns-astrology-c0b1"; do
  P=${x%% *}; W=${x#* }
  main_in $W || { say "#$P clashes with main"; continue }
  if nice -n 5 zsh $D/suitefast.zsh $W s$P > $D/s$P-run.log 2>&1; then say "#$P passed $(cat $D/s$P.ok)"; ship $W s$P $P & else say "#$P DID NOT PASS: $(tail -1 $D/s$P-run.log)"; fi
done
wait; say "chain3 finished"
