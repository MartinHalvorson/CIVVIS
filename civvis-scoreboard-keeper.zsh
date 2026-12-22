#!/bin/zsh
# launchd tick: retry publishes that failed, then ensure the scoreboard daemons
# are running in the background via civvis-bg-broker (never opening a Terminal window).
# Off switch: touch ~/.civvis-scoreboard-daemons-off
set -u
[[ -e $HOME/.civvis-scoreboard-daemons-off ]] && exit 0
PATH=/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH
python3 "$HOME/civvis-scoreboard-republish.py"

missing=()
/usr/bin/pgrep -f 'civvis-scoreboard-conductor[.]zsh' >/dev/null || missing+=(conductor)
/usr/bin/pgrep -f 'civvis-victory-recorder[.]zsh' >/dev/null || missing+=(victory-recorder)
/usr/bin/pgrep -f 'civvis-lv8-video[.]py' >/dev/null || missing+=(lv8-video)
(( ${#missing} == 0 )) && exit 0

print -r -- "$(date -u +%FT%TZ) scoreboard daemon(s) absent (${(j:,:)missing}); starting in background via civvis-bg-broker"
py="/opt/homebrew/opt/python@3.14/bin/python3.14"
[[ -x "$py" ]] || py="python3"
if [[ ! -x "$HOME/.local/bin/civvis-bg-broker" ]]; then
  print -r -- "$(date -u +%FT%TZ) missing $HOME/.local/bin/civvis-bg-broker; refusing to open a Terminal window"
  exit 1
fi
out=$("$py" "$HOME/.local/bin/civvis-bg-broker" run --wait 10 launch-scoreboard 2>&1)
rc=$?
print -r -- "$(date -u +%FT%TZ) broker launch-scoreboard rc=${rc}: ${out}"
exit "$rc"
