# Every batch: games played and planned, seeds, and what is known of the build

Games are counted on the rows (different seeds with a game row), not taken from the plan. Commit, clean or unclean, seeds and plan are what each file's own header reports. 135 files have a header and 17 have none.

## What can be played again

- **Clean (95 files):** the header reports a build from exactly this commit. The same seeds and flags should give the same games. None of them was played twice to prove it.
- **Unclean (40 files):** the source had changes that were not committed when it was built. The commit is only the base they were made on. An exact replay is NOT proven, and the base commit alone will not hold the rule or switch some of these files tested. The arms of some of these local batches were also chosen by an environment variable (`CIVVIS_EXP`, `CIVVIS_BIG`), which the header does not record. The header does keep the SHA-256 of the program that played. Read their results as recorded observations.

League tables from a clean commit: `gene_screen --deployment-genome --table-mix cpl:100 --games N --start-seed S --target-mix civvis,civvis,science,science,culture,religion,diplomatic,domination,score,production --trace --out FILE`. Other tables name their own players and difficulty, and some batches had other goals or flags; `marks-and-readings.md` says which. "Kept by" is where the commit is still found. The rows themselves (several GB) are on the machine of the claim, not in the repository.

## Partial files, excluded

- `buildfirst/s8_off.jsonl`: 0 of 150 games.
- `buildfirst/s8_culture.jsonl`: 2 of 150 games.
- `buildfirst/ours_off.jsonl`: 63 of 200 games.
- `buildfirst/ours_culture.jsonl`: 84 of 200 games.

These local runs were paused on 2026-12-30 at 07:49 PST, because a real game needed the machine, and never finished. No verdict uses them (`marks-and-readings.md`, "The local part-files are not used for the verdict"). The same tables were played in full on GitHub: `buildfirst/h_s8_*`, `buildfirst/h_ours_*`. Every other file with a header holds all its planned games.

## Files with a header

| Rows | Games: on the rows, of planned | Seeds planned | Table | Commit | Kept by | Build |
|---|---|---|---|---|---|---|
| `free/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `9bfd162ae10f` | #12924 | clean |
| `free/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `9bfd162ae10f` | #12924 | clean |
| `paid/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `6359b974b12d` | #12924 | clean |
| `paid/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `6359b974b12d` | #12924 | clean |
| `base/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `2ee2acfc7c5d` | #12924 | clean |
| `base/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `2ee2acfc7c5d` | #12924 | clean |
| `smoke/fresh.jsonl` | 12 of 12 | 995300000-995300011 | 6 players, deity | `93f81164257a` | #12924 | clean |
| `smoke/science.jsonl` | 12 of 12 | 995400000-995400011 | 6 players, king | `93f81164257a` | #12924 | clean |
| `why/off.jsonl` | 24 of 24 | 995300000-995300023 | 6 players, deity | `ad3f3a96901c` | #12924 | clean |
| `why/on.jsonl` | 24 of 24 | 995300000-995300023 | 6 players, deity | `ad3f3a96901c` | #12924 | clean |
| `free2/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `93f81164257a` | #12924 | clean |
| `free2/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `93f81164257a` | #12924 | clean |
| `census/king.jsonl` | 40 of 40 | 995400000-995400039 | 6 players, king | `ad3f3a96901c` | #12924 | UNCLEAN: base commit only |
| `census/deity.jsonl` | 40 of 40 | 995300000-995300039 | 6 players, deity | `ad3f3a96901c` | #12924 | UNCLEAN: base commit only |
| `plaza/timing-king.jsonl` | 40 of 40 | 995400000-995400039 | 6 players, king | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `plaza/timing-deity.jsonl` | 40 of 40 | 995300000-995300039 | 6 players, deity | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `cpl-strong/cpl.jsonl` | 200 of 200 | 995700000-995700199 | league, 10 players | `ad3f3a96901c` | #12924 | UNCLEAN: base commit only |
| `plaza/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `plaza/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `plaza/cpl.jsonl` | 200 of 200 | 995800000-995800199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `cpl/cpl.jsonl` | 600 of 600 | 995600000-995600599 | league, 10 players | `ad3f3a96901c` | #12924 | clean |
| `routes-cpl/cpl.jsonl` | 200 of 200 | 995850000-995850199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `price/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `price/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `price/cpl.jsonl` | 200 of 200 | 995910000-995910199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `golden/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `golden/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `golden/cpl.jsonl` | 200 of 200 | 995920000-995920199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `package/science.jsonl` | 200 of 200 | 995400000-995400199 | 6 players, king | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `package/fresh.jsonl` | 300 of 300 | 995300000-995300299 | 6 players, deity | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `package/cpl.jsonl` | 200 of 200 | 995930000-995930199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `people/gpp.jsonl` | 200 of 200 | 995960000-995960199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `people/prod.jsonl` | 200 of 200 | 995960000-995960199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `cards/look.jsonl` | 24 of 24 | 995940000-995940023 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `where/prodnew.jsonl` | 200 of 200 | 995960000-995960199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `where/foodnew.jsonl` | 200 of 200 | 995960000-995960199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `invest/inv_prod.jsonl` | 60 of 60 | 995930000-995930059 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `invest/inv_settler.jsonl` | 60 of 60 | 995930000-995930059 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `invest/inv_builder.jsonl` | 60 of 60 | 995930000-995930059 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `invest/inv_build.jsonl` | 60 of 60 | 995930000-995930059 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `queues/q.jsonl` | 16 of 16 | 995880000-995880015 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `settlers/nine.jsonl` | 120 of 120 | 995890100-995890219 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `earlycards/colo.jsonl` | 100 of 100 | 995870000-995870099 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `earlycards/urban.jsonl` | 100 of 100 | 995870000-995870099 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `free/build.jsonl` | 200 of 200 | 996000000-996000199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `free/free.jsonl` | 200 of 200 | 996000000-996000199 | league, 10 players | `93f81164257a` | #12924 | UNCLEAN: base commit only |
| `buildfirst/mixed_culture.jsonl` | 200 of 200 | 996100000-996100199 | league, 10 players | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `buildfirst/mixed_both.jsonl` | 200 of 200 | 996100000-996100199 | league, 10 players | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `buildfirst/mixed_off.jsonl` | 200 of 200 | 996100000-996100199 | league, 10 players | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `buildfirst/s8_off.jsonl` | **0 of 150** | 996300000-996300149 | 8 players, prince | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `buildfirst/s8_culture.jsonl` | **2 of 150** | 996300000-996300149 | 8 players, prince | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `science/stay.jsonl` | 200 of 200 | 996700000-996700199 | league, 10 players | `897a99b83a02` | #13031 | clean |
| `science/name75.jsonl` | 200 of 200 | 996700000-996700199 | league, 10 players | `7becba91ac93` | #13031 | clean |
| `science/off.jsonl` | 200 of 200 | 996700000-996700199 | league, 10 players | `368f97d0279c` | #13031 | clean |
| `buildfirst/ours_off.jsonl` | **63 of 200** | 996200000-996200199 | league, 10 players | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `buildfirst/ours_culture.jsonl` | **84 of 200** | 996200000-996200199 | league, 10 players | `f278668396b3` | #13018, #13031 | UNCLEAN: base commit only |
| `buildfirst/h_ours_rule.jsonl` | 200 of 200 | 996200000-996200199 | league, 10 players | `5ee510e672df` | #13018, #13031 | clean |
| `buildfirst/h_s8_rule.jsonl` | 150 of 150 | 996300000-996300149 | 8 players, prince | `5ee510e672df` | #13018, #13031 | clean |
| `buildfirst/h_s12_rule.jsonl` | 150 of 150 | 996400000-996400149 | 12 players, prince | `5ee510e672df` | #13018, #13031 | clean |
| `buildfirst/h_s8c_rule.jsonl` | 150 of 150 | 996500000-996500149 | 8 players, prince | `5ee510e672df` | #13018, #13031 | clean |
| `buildfirst/h_s10c_rule.jsonl` | 150 of 150 | 996600000-996600149 | 10 players, prince | `5ee510e672df` | #13018, #13031 | clean |
| `buildfirst/h_ours_off.jsonl` | 200 of 200 | 996200000-996200199 | league, 10 players | `98ed099f6dfa` | main | clean |
| `buildfirst/h_s8_off.jsonl` | 150 of 150 | 996300000-996300149 | 8 players, prince | `98ed099f6dfa` | main | clean |
| `buildfirst/h_s12_off.jsonl` | 150 of 150 | 996400000-996400149 | 12 players, prince | `98ed099f6dfa` | main | clean |
| `buildfirst/h_s8c_off.jsonl` | 150 of 150 | 996500000-996500149 | 8 players, prince | `98ed099f6dfa` | main | clean |
| `buildfirst/h_s10c_off.jsonl` | 150 of 150 | 996600000-996600149 | 10 players, prince | `98ed099f6dfa` | main | clean |
| `combo/B.jsonl` | 200 of 200 | 996800000-996800199 | league, 10 players | `5edddb94584c` | #13031 | clean |
| `buildfirst/h_s10_off.jsonl` | 150 of 150 | 996550000-996550149 | 10 players, prince | `98ed099f6dfa` | main | clean |
| `buildfirst/h_s10_rule.jsonl` | 150 of 150 | 996550000-996550149 | 10 players, prince | `5ee510e672df` | #13018, #13031 | clean |
| `combo/C.jsonl` | 200 of 200 | 996800000-996800199 | league, 10 players | `2cc1b39ef6a0` | #13031 | clean |
| `combo/D.jsonl` | 200 of 200 | 996800000-996800199 | league, 10 players | `2cc1b39ef6a0` | #13031 | clean |
| `combo/A.jsonl` | 200 of 200 | 996800000-996800199 | league, 10 players | `5995926300cb` | main | clean |
| `open/mix2_S.jsonl` | 150 of 150 | 997000000-997000149 | league, 10 players | `fae690524fa5` | #13018 | clean |
| `open/ours2_S.jsonl` | 150 of 150 | 997100000-997100149 | league, 10 players | `fae690524fa5` | #13018 | clean |
| `open/s10b_S.jsonl` | 150 of 150 | 997200000-997200149 | 10 players, prince | `fae690524fa5` | #13018 | clean |
| `open/mix2_K.jsonl` | 150 of 150 | 997000000-997000149 | league, 10 players | `fa5e41db7a1a` | #13018 | clean |
| `open/ours2_K.jsonl` | 150 of 150 | 997100000-997100149 | league, 10 players | `fa5e41db7a1a` | #13018 | clean |
| `open/s10b_K.jsonl` | 150 of 150 | 997200000-997200149 | 10 players, prince | `fa5e41db7a1a` | #13018 | clean |
| `eureka/gift.jsonl` | 200 of 200 | 997500000-997500199 | league, 10 players | `7e6d4c47907c` | #13031 | clean |
| `open/s12b_rule.jsonl` | 120 of 120 | 997800000-997800119 | 12 players, prince | `1db39317128b` | #13018 | clean |
| `eureka/ledger.jsonl` | 80 of 80 | 998000000-998000079 | league, 10 players | `faf845274ff3` | #13031 | clean |
| `open/s12b_main.jsonl` | 120 of 120 | 997800000-997800119 | 12 players, prince | `852f373b1bc4` | main | clean |
| `open/mix2_X.jsonl` | 150 of 150 | 997000000-997000149 | league, 10 players | `cf7570f834d3` | #13018, #13090 | clean |
| `open/ours2_X.jsonl` | 150 of 150 | 997100000-997100149 | league, 10 players | `cf7570f834d3` | #13018, #13090 | clean |
| `open/s10b_X.jsonl` | 150 of 150 | 997200000-997200149 | 10 players, prince | `cf7570f834d3` | #13018, #13090 | clean |
| `t75/ffa75.jsonl` | 400 of 400 | 997700000-997700399 | league, 10 players | `9ee0640d44f6` | #13031 | clean |
| `eureka/groups.jsonl` | 400 of 400 | 998100000-998100399 | league, 10 players | `ba4da792f951` | #13031 | clean |
| `gifts/eight.jsonl` | 500 of 500 | 998900000-998900499 | league, 10 players | `74da227ec65b` | #13169 | clean |
| `eureka/switches.jsonl` | 300 of 300 | 998600000-998600299 | league, 10 players | `dbaa5443636d` | main | clean |
| `hall/one.jsonl` | 500 of 500 | 1000500000-1000500499 | league, 10 players | `338c504d3b3b` | #13169 | clean |
| `boosts/one.jsonl` | 500 of 500 | 999400000-999400499 | league, 10 players | `768858d3c104` | #13187 | clean |
| `library/gift.jsonl` | 400 of 400 | 999900000-999900399 | league, 10 players | `878bf1005b70` | #13169 | clean |
| `dupes/one.jsonl` | 500 of 500 | 1001500000-1001500499 | league, 10 players | `98fca5fe7080` | #13169 | clean |
| `repair/one.jsonl` | 500 of 500 | 1002500000-1002500499 | league, 10 players | `ce0cc8813f16` | #13169 | clean |
| `swaps/one.jsonl` | 500 of 500 | 1001000000-1001000499 | league, 10 players | `a9e897a4a098` | #13169 | clean |
| `wonders/eight.jsonl` | 500 of 500 | 1002000000-1002000499 | league, 10 players | `4d523663428d` | #13169 | clean |
| `claims/one.jsonl` | 500 of 500 | 1003500000-1003500499 | league, 10 players | `685dac04887d` | #13169 | clean |
| `early/one.jsonl` | 500 of 500 | 1003000000-1003000499 | league, 10 players | `ba0d34a0b239` | #13169 | clean |
| `colosseum/look.jsonl` | 60 of 60 | 1005000000-1005000059 | league, 10 players | `32c3b5326501` | #13169 | clean |
| `arenas/one.jsonl` | 500 of 500 | 1004000000-1004000499 | league, 10 players | `37a9901e25df` | #13169 | clean |
| `colosseum/a.jsonl` | 500 of 500 | 1006000000-1006000499 | league, 10 players | `4eb3068957bf` | #13169 | clean |
| `colosseum/b.jsonl` | 500 of 500 | 1006500000-1006500499 | league, 10 players | `4eb3068957bf` | #13169 | clean |
| `space/look.jsonl` | 100 of 100 | 1007000000-1007000099 | league, 10 players | `dbe5c5c73cc6` | #13169 | clean |
| `colosseum/c.jsonl` | 500 of 500 | 1010000000-1010000499 | league, 10 players | `4eb3068957bf` | #13169 | clean |
| `colship/base.jsonl` | 200 of 200 | 1011000000-1011000199 | league, 10 players | `a744009a5dad` | main | clean |
| `sites/one.jsonl` | 500 of 500 | 1009000000-1009000499 | league, 10 players | `d5f5bd728cd1` | #13169 | clean |
| `oxford/a.jsonl` | 500 of 500 | 1008000000-1008000499 | league, 10 players | `8c3344bb7c90` | #13169 | clean |
| `oxford/b.jsonl` | 500 of 500 | 1008500000-1008500499 | league, 10 players | `8c3344bb7c90` | #13169 | clean |
| `colship/commit.jsonl` | 200 of 200 | 1011000000-1011000199 | league, 10 players | `77b032d6593e` | #13332 | clean |
| `colosseum/why.jsonl` | 60 of 60 | 1012000000-1012000059 | league, 10 players | `8915f0c39534` | #13169 | clean |
| `allied/look.jsonl` | 60 of 60 | 1012500000-1012500059 | league, 10 players | `74251cc5a488` | #13169 | clean |
| `setups/look.jsonl` | 40 of 40 | 1015000000-1015000039 | league, 10 players | `74251cc5a488` | #13169 | clean |
| `republic/look.jsonl` | 40 of 40 | 1017000000-1017000039 | league, 10 players | `c88f807bbf78` | #13169 | clean |
| `republic/look2.jsonl` | 40 of 40 | 1017100000-1017100039 | league, 10 players | `ddac20cc5f7e` | #13169 | clean |
| `five/a.jsonl` | 500 of 500 | 1020000000-1020000499 | league, 10 players | `bee91e1c1651` | #13169 | clean |
| `mills/look.jsonl` | 40 of 40 | 1021000000-1021000039 | league, 10 players | `ad24d05f466b` | #13169 | clean |
| `digs/look.jsonl` | 40 of 40 | 1023000000-1023000039 | league, 10 players | `802f2f3d4aee` | #13169 | clean |
| `five/b.jsonl` | 500 of 500 | 1020500000-1020500499 | league, 10 players | `bee91e1c1651` | #13169 | clean |
| `late/one.jsonl` | 500 of 500 | 1022000000-1022000499 | league, 10 players | `802f2f3d4aee` | #13169 | clean |
| `confirm/one.jsonl` | 500 of 500 | 1024000000-1024000499 | league, 10 players | `b650fd18733e` | #13169 | clean |
| `together/look.jsonl` | 40 of 40 | 1025000000-1025000039 | league, 10 players | `6cf8f4619f50` | #13169 | clean |
| `wonders2/look.jsonl` | 40 of 40 | 1026000000-1026000039 | league, 10 players | `45b0f36572c9` | #13169 | clean |
| `liang/look.jsonl` | 40 of 40 | 1029000000-1029000039 | league, 10 players | `fe5af31a14e1` | #13169 | clean |
| `parks/one.jsonl` | 500 of 500 | 1028000000-1028000499 | league, 10 players | `59d6d50cca1c` | #13169 | clean |
| `growth/one.jsonl` | 500 of 500 | 1027000000-1027000499 | league, 10 players | `14c7ca0859d4` | #13169 | clean |
| `points/one.jsonl` | 500 of 500 | 1032000000-1032000499 | league, 10 players | `4b175a807bf9` | #13169 | clean |
| `wider/league8.jsonl` | 400 of 400 | 1030000000-1030000399 | 8 players, prince | `80193e598dfe` | #13434 | clean |
| `wider/standard8.jsonl` | 400 of 400 | 1030400000-1030400399 | 8 players, prince | `80193e598dfe` | #13434 | clean |
| `wider/league10.jsonl` | 300 of 300 | 1030800000-1030800299 | league, 10 players | `80193e598dfe` | #13434 | clean |
| `liang/look2.jsonl` | 40 of 40 | 1029000100-1029000139 | league, 10 players | `7c2d116202f6` | #13169 | clean |
| `count/one.jsonl` | 500 of 500 | 1033000000-1033000499 | league, 10 players | `eb937bbdf523` | #13169 | clean |
| `ledger/look.jsonl` | 40 of 40 | 1034000000-1034000039 | league, 10 players | `dfe2eda0bb5e` | #13169 | clean |
| `onefriend/look.jsonl` | 40 of 40 | 1035000000-1035000039 | league, 10 players | `52c5ddef074d` | #13169 | clean |
| `conquest/one.jsonl` | 300 of 300 | 1036000000-1036000299 | league, 10 players | `a8498031ee2a` | #13169 | clean |
| `army/look.jsonl` | 40 of 40 | 1037000000-1037000039 | league, 10 players | `a8498031ee2a` | #13169 | clean |

## Files without a header

Written by other programs of the repository, which name no commit in the file. Where GitHub played them, the run's title gives the commit's first ten characters.

| Rows | Different seeds | Commit by the run's title | Run |
|---|---|---|---|
| `ffa/one.jsonl` | 1 | not recorded | local |
| `ffa/g503406.jsonl` | 1 | not recorded | local |
| `ffa/g503405.jsonl` | 1 | not recorded | local |
| `ffa/g503403.jsonl` | 1 | not recorded | local |
| `ffa/g503402.jsonl` | 1 | not recorded | local |
| `ffa/g503404.jsonl` | 1 | not recorded | local |
| `ffa/g503401.jsonl` | 1 | not recorded | local |
| `named/nodip_rule.jsonl` | 150 | `cef51685c8` | 52811069640 |
| `named/nodip_main.jsonl` | 150 | `5995926300` | 52811101367 |
| `named/nodip_science.jsonl` | 150 | `5995926300` | 52811101367 |
| `named/mix_rule.jsonl` | 200 | `cef51685c8` | 52811005282 |
| `named/chal_rule.jsonl` | 150 | `cef51685c8` | 52811005282 |
| `named/mix_main.jsonl` | 200 | `5995926300` | 52811036720 |
| `named/chal_main.jsonl` | 150 | `5995926300` | 52811036720 |
| `named/mix_all.jsonl` | 200 | `a26597a6da` | 52817706197 |
| `open/n10b_X.jsonl` | 150 | `cf7570f834` | 52832474653 |
| `open/n10b_K.jsonl` | 150 | `fa5e41db7a` | 52832565983 |
