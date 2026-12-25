State 16:27, 2026-12-24
MERGED: #9523 #9540 #9558 #9553. queue5.zsh is landing #9544, then #9488 (GitHub measures the anchor on each).
1. Combined run "combo55" (scratch worktree 4cd9 = main + #9544 #9488 #9509 #9476 #9561 #9348): results in combo55.log, combo55-*.rc, combo55-suite.log. Only the pinned replay may fail.
2. Then, one by one, with `python3 ghanchor.py WORKTREE PR entryPR.txt` after merging main: #9561 (entry9561.txt; body: replace "Do not merge yet"), #9509 (simulated: 300 maps, +1.4 turns sooner, error 1.1), #9476 (fingerprint settled 16:22), #9348 last (settlepins.py).
3. Closed: a dearer building first when a leftover is held (no effect, order_prototype.patch in the session scratchpad).
4. Session 58852 only does short test starts; it writes first before a long game.
