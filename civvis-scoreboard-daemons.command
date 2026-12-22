#!/bin/zsh
# Manual helper to start the scoreboard conductor, victory recorder and Lv 8
# video daemon detached in the background. com.civvis.scoreboard-daemons now
# uses ~/.local/bin/civvis-bg-broker directly and never opens this in Terminal.
set -u
unsetopt BG_NICE
cd "$HOME" || exit 1
if [[ -x "$HOME/.local/bin/civvis-bg-broker" ]]; then
  "$HOME/.local/bin/civvis-bg-broker" ensure --quiet >/dev/null 2>&1 || true
  if "$HOME/.local/bin/civvis-bg-broker" run launch-scoreboard >/dev/null 2>&1; then
    print "scoreboard daemons checked via civvis-bg-broker $(date)"
    exit 0
  fi
fi
pgrep -f 'civvis-scoreboard-conductor[.]zsh' >/dev/null || nohup "$HOME/civvis-scoreboard-conductor.zsh" >/dev/null 2>&1 &!
pgrep -f 'civvis-victory-recorder[.]zsh' >/dev/null || nohup "$HOME/civvis-victory-recorder.zsh" >/dev/null 2>&1 &!
pgrep -f 'civvis-lv8-video[.]py' >/dev/null || nohup python3 "$HOME/civvis-lv8-video.py" >/dev/null 2>&1 &!
sleep 1; print "scoreboard daemons checked $(date)"
