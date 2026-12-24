# aftership9314.zsh: once #9314 has merged, bring main into #9329, then #9329 into #9348. No compiling.
S=/Users/civvis/civvis-dominate-1221-scratch; R=Civvis-operator/CIVVIS
export PATH=$HOME/.cargo/bin:$PATH
for i in {1..120}; do
  state=$(gh pr view 9314 -R $R --json state -q .state < /dev/null)
  [ "$state" = MERGED ] && break
  [ "$state" = CLOSED ] && { echo "#9314 was closed"; exit 1; }
  sleep 45
done
[ "$state" = MERGED ] || { echo "#9314 has not merged"; exit 1; }
F=/Users/civvis/civvis-floods-enrich-their-floodplains-9856; C=/Users/civvis/civvis-disasters-take-the-citizen-at-work-3dab
echo "== #9329"; zsh $S/forward.zsh $F 9329 origin/main || exit 1
echo "== #9348"; zsh $S/forward.zsh $C 9348 $(git -C $F rev-parse HEAD) || exit 1
