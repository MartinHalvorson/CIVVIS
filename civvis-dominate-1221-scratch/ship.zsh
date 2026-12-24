# ship.zsh WORKTREE TAG PR: all checks under the power guard, then ship
S=/Users/civvis/civvis-dominate-1221-scratch
nice -n 10 zsh $S/powerguard.zsh zsh $S/suitefast.zsh $1 $2 && zsh $S/shiponly.zsh $1 $2 $3
