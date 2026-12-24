export PATH=$HOME/.cargo/bin:$PATH
S=/Users/civvis/civvis-dominate-1221-scratch; W=/Users/civvis/civvis-emissions-follow-the-host-7d4c; cd $W
python3 $S/repin.py $W $S/em-entry.md || exit 1
if ! git diff --quiet; then git add src/main.rs docs/ELO_REPINS.md; git commit -qm "Re-pin the anchor after the emissions rules

Computer: mbp-m5-max-128
Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>"; fi
zsh $S/suiteonly.zsh $W em8983 8983
