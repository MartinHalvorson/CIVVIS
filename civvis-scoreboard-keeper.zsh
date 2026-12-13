#!/bin/zsh
# launchd tick: retry publishes that failed, then reopen the scoreboard daemons
# if the conductor is gone.
# Off switch: touch ~/.civvis-scoreboard-daemons-off
[[ -e $HOME/.civvis-scoreboard-daemons-off ]] && exit 0
PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH
python3 $HOME/civvis-scoreboard-republish.py
/usr/bin/pgrep -f 'civvis-scoreboard-conductor[.]zsh' >/dev/null && exit 0
print "$(date -u +%FT%TZ) conductor absent; reopening daemons"
/usr/bin/open -g -a Terminal $HOME/civvis-scoreboard-daemons.command
