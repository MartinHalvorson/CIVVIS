# chain.zsh: start the next full check when the one before it has finished compiling its tests.
S=/Users/civvis/civvis-dominate-1221-scratch
rm -f $S/s9308-suite.log $S/s9314-suite.log
while [ ! -e $S/s9302-suite.log ]; do sleep 5; done
nice -n 5 zsh $S/suitefast.zsh /Users/civvis/civvis-government-only-cards-1fcc s9308 > $S/s9308.out 2>&1 &
while [ ! -e $S/s9308-suite.log ]; do sleep 5; done
nice -n 5 zsh $S/suitefast.zsh /Users/civvis/civvis-improvement-neighbours-f7e1 s9314 > $S/s9314.out 2>&1 &
wait
tail -14 $S/s9308.out; echo ----; tail -14 $S/s9314.out
