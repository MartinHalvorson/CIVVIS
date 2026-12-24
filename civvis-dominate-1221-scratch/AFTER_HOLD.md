#9177 MERGED 12-24 03:34 local (f4531eb61b); #9137 #9153 #9163 #9170 closed as contained in it.
When session 58852 says Civ is closed (I need ~20 minutes: two full check runs):
1. #9187 (worktree civvis-wonders-plazas-and-prizes-f096): main is merged LOCALLY, NOT PUSHED; pins are main's (16,248 / v82).
   cp body9187.md over the PR body; repin.py WORKTREE repin9187.md (becomes v83; add src/main.rs + docs/ELO_REPINS.md are already in the claims);
   fix the numbers in body9187.md ("16,249 decisions; 16,270 with it"); commit; push; rm HOLD; ship.zsh WORKTREE wonders 9187.
2. #9197 (civvis-the-cards-a-government-leaves-behind-acd2): forwarded to fade002b74 and pushed; ship.zsh WORKTREE cards 9197.
#9234 MERGED (d94664b52b); told 58852.
After a squash merge of a stacked parent: merge main up to the squash's parent, then `git merge -s ours <squash>` once the trees are proven equal.
