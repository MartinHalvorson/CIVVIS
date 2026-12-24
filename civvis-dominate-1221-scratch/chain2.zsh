# chain2.zsh: the full check of #9323, once #9314 has finished compiling its tests.
S=/Users/civvis/civvis-dominate-1221-scratch
while [ ! -e $S/s9314-suite.log ]; do sleep 5; done
nice -n 5 zsh $S/suitefast.zsh /Users/civvis/civvis-a-held-prophet-learns-astrology-c0b1 s9323 > $S/s9323.out 2>&1
tail -14 $S/s9323.out
