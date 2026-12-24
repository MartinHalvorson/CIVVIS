# ratchets.zsh WORKTREE TAG: GitHub's repository-ratchets steps that read the working tree
S=/Users/civvis/civvis-dominate-1221-scratch; cd $1; c=0
for s in "civvis_worktree_audit.py --selftest" "check_differential_golden.py" "civvis_inert.py --max 0" "rules_fingerprint.py" "gene_fires.py --max 0" "civ6_trajectory_fidelity.py --check --max 0" "genes.py check"; do
  echo "== $s"; python3 tools/${=s} 2>&1 | tail -4; [ ${pipestatus[1]} = 0 ] || { echo "FAILED: $s"; c=1; }
done > $S/$2-ratchets.log 2>&1
G="$HOME/Library/Application Support/Steam/steamapps/common/Sid Meier's Civilization VI"
python3 tools/civ6_fidelity.py --civ6 "$G" --max 0 --out $S/$2-fidelity.md >> $S/$2-ratchets.log 2>&1 || { echo "FAILED: civ6_fidelity" >> $S/$2-ratchets.log; c=1; }
echo $c > $S/$2-ratchets.rc; echo "ratchets $c"
