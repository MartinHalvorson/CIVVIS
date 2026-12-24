# shipnext.zsh: ship #9308, then #9314, each only after its own full local run has passed and the one before it has merged.
S=/Users/civvis/civvis-dominate-1221-scratch
export PATH=$HOME/.cargo/bin:$PATH
for job in "s9308 9308 /Users/civvis/civvis-government-only-cards-1fcc" "s9314 9314 /Users/civvis/civvis-improvement-neighbours-f7e1"; do
  set -- ${=job}
  until [ -s $S/$1.ok ]; do grep -q '^STOP' $S/$1.out 2>/dev/null && { echo "$1 did not pass"; tail -20 $S/$1.out; exit 1; }; sleep 15; done
  echo "$1 passed: $(cat $S/$1.ok)"
  zsh $S/shiponly.zsh $3 $1 $2
  state=$(gh pr view $2 -R Civvis-operator/CIVVIS --json state -q .state < /dev/null); echo "#$2 is $state"
  [ "$state" = MERGED ] || exit 1
done
