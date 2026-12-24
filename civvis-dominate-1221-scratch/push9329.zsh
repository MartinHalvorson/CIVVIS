# push9329.zsh: once the current checks of #9329 have ended, update its text and push the two fixes.
export PATH=$HOME/.cargo/bin:$PATH
S=/Users/civvis/civvis-dominate-1221-scratch; W=/Users/civvis/civvis-floods-enrich-their-floodplains-9856; R=Civvis-operator/CIVVIS
for i in {1..60}; do
  gh pr checks 9329 -R $R < /dev/null > $S/checks9329.txt 2>&1
  grep -q 'rust-unit-tests-fourth' $S/checks9329.txt && ! awk -F'\t' '$2=="pending"' $S/checks9329.txt | grep -q . && break
  sleep 30
done
awk -F'\t' '$2!="pass"{print $2, $1, $3, $4}' $S/checks9329.txt
gh pr edit 9329 -R $R --body-file $S/body9329.md < /dev/null
cd $W && nice -n 10 git push 2>&1 | tail -2
