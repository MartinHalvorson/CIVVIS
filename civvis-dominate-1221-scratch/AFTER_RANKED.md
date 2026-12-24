# After 68290 writes that the tenth ranked game has ended
9323 and 9410 MERGED 12:31 by another session through martbot-1 (not by me). Held, all drafts: 9329 9372 9427 9431 9464. Also draft: 9401 (needs a live check by 58852), 9348 (after 9329).
0. 9329 CONFLICTS since #9374 took anchor v95 (0xb144_83b2_5cd2_034e): merge main, renumber its entry to v96, build, re-measure with repin.py, then ship. 9348 the same after it. The other six merged cleanly against 42365a4541 (12:10).
0b. 9464 (draft, new 12:30, worktree ~/civvis-a-sunk-tile-is-coast-2c62): sunk tiles are coast; ships before or with 9427. REPLAYED 12:40: 8 of 8 idle turns get the Wonder. Still: suite + soak + anchor, and `audit` with the new menu check (src/bin/audit.rs).
0c. 9427 REPLAYED 12:20: barriers 25 -> 0, other 657 orders the same.
0d. #9400 (merged 12:20) moved src/rules* to crates/civvis-rules/src/*: 9329 and 9348 claim src/rules.rs, src/rules/tests.rs, src/validate.rs -> new paths in their bodies; every held PR must be merged with main and re-checked before it ships.
1. 9329 after step 0 (mark ready again): `zsh ghship.zsh WORKTREE PR` (9323 proven by replay 6/6; 9410 by replay 20 moved).
2. 58852's long game may come right after: ask before any build. Then remove HOLD.
3. 9427 -> 9431 -> 9372 (stacked on 9431): suitefast each (anchor may move: repin.py, docs/ELO_REPINS.md), build orders, replay with --victory civvis: why_order.py / why_project.py / why_conversion.py (expect no barrier, no circuses in loyal cities, no fossil switch with full Power), fill bodies, mark ready, ship.
4. 9348: merge main, renumber anchor, suite, ship.
5. 9431 + 9372 REPLAYED 12-24 12:05 with a GitHub build: circuses 171 -> 0, conversions 18 -> 5 (all explained). Still to do: suite + soak. 9427: same way (hotseat-bundle, release=none), then why_order.py.
6. TEST (simulation only, never merge while #8568 has no live verdict): the default build takes Walls, Castles and Star Forts LAST among buildings unless the city is threatened. In BasicAi::pick_item's cheapest-first list (src/ai/production_choice.rs, `buildable.sort_by_shared`). Read cities, Production, science at t60/t100, cities lost, alive at t100; two separate rounds of maps. Prototype READY: walls_last.patch in this folder, already applied in ~/civvis-leader-tourism-follows-the-host-4cd9 on b301c178d5 (never compiled). It reuses the tag `walls-after-districts` (on the live list; its own effect is pinned on), so screen that tag on/off. Old prototypes: old_prototype_1223.patch.

## Added 12:52
- #9329: main merged (3d455e93c6), anchor v97 = 16,992 / 0x83ee_1377_9f97_680b measured by GitHub. Full suite + soak still to run on that merge.
- #9431, #9372 (stacked), #9427: main merged 12:43. collaboration-policy failed on GitHub's own rate limit (403), rerun.
- #9476 Twilight Valor (new): suite + soak + anchor; collides with #9329 on the rules fingerprint: whichever merges second runs `tools/rules_fingerprint.py --write`.
- Twilight Valor simulation: NOT needed, the logs settle it (~55 health a game).

## State 13:42
- Tenth game ended 13:08. Combined suite of the five on cb22605b78: 10,808 passed, soak + audit clean. Hold lifted in all five bodies.
- Merging in the background: #9464 + #9431, then #9372. Then #9427 (clashes with #9431 in production_choice.rs, right answer = production_choice_9372_plus_9427.rs, git rerere remembers it), then #9329 (measure the anchor again if main moved it), then #9348.
- #9488 Wonder plots and #9476 Twilight Valor: 14/14, need suite + soak here (#9476 clashes with #9329 on the rules fingerprint).
- 58852 has the Mac for about two hours from 13:45: no builds until it writes. Then Walls-last simulation.
- 13:50: #9401 proven live (single-20261224T213953Z), merging too. From #9498 the app gives each rival its own goal: replay computer seats with --victory culture, science, religious AND diplomatic. 58852's long game (five engine rivals, new map) runs now; logs with Game_RandomEvents.csv in games/races1 of its scratchpad, for the lost-forest surcharge.

## State 14:17
- MERGED: #9464, #9431, #9401, #9372. In flight: #9427 (ghship9427.log), #9329 (ghanchor9329.log: GitHub measures the anchor, script pins and ships).
- After 58852's game ends (it writes): 1) build gene_screen from main and from #9509, run ~/civvis-runs/2026-12-24-shared-goals/goal/run.zsh in a COPY of that folder (ARMS="civvis:civvis:civvis", also culture-only and religion-only mixes), 2) one combined suite + soak for #9509 + #9488 + #9476, 3) ship, 4) #9348.

