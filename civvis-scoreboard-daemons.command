#!/bin/zsh
# Starts the scoreboard conductor, the victory recorder and the Lv 8 video
# daemon when they are not running (Elo goal 2026-12-13). Opened in Terminal,
# whose file permissions they need, by com.civvis.scoreboard-daemons.
cd ~
pgrep -f 'civvis-scoreboard-conductor[.]zsh' >/dev/null || nohup ~/civvis-scoreboard-conductor.zsh >/dev/null 2>&1 &!
pgrep -f 'civvis-victory-recorder[.]zsh' >/dev/null || nohup ~/civvis-victory-recorder.zsh >/dev/null 2>&1 &!
pgrep -f 'civvis-lv8-video[.]py' >/dev/null || nohup python3 ~/civvis-lv8-video.py >/dev/null 2>&1 &!
sleep 1; print "scoreboard daemons checked $(date)"
