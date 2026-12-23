import subprocess,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'
b=subprocess.run(['gh','pr','view','8917','-R','Civvis-operator/CIVVIS','--json','body','--jq','.body'],capture_output=True,text=True).stdout
i=b.index('Draft claim; implementation is in progress.')
b=b.replace('Draft claim; implementation is in progress.','''Housing and Amenities checked against 56 logged real games (5,509 city-turns), and put right where the shipped database and the logs agree we were wrong:

- A Lighthouse gives a coastal city 2 Housing and not 1.
- Seven civilizations get the Housing and Amenities of their own that we did not model: Maya, Maori (Kupe), Khmer, India, Ottomans, Indonesia, America (Lincoln). One table, `src/game/leader_comforts.rs`. The last two are from the database only; no log has them.
- Mohenjo-Daro waters its Suzerain's cities on a live board too. The host's `IsFreshWater()` answers for the plot alone, and we let it overrule the bonus, so a settler undervalued every dry site.

RESULT

`docs/FIDELITY.md`, "Housing and Amenities of a civilization's own", has the table, what was right already and what is still open.''')
b=b.replace('`src/game/leader_comforts/tests.rs`, `src/game.rs`','`src/game/leader_comforts/tests.rs`, `src/game/city_state_unique_tests.rs`, `src/game.rs`')
b=b.rstrip()
if 'Generated with' not in b: b+='\n\n🤖 Generated with [Claude Code](https://claude.com/claude-code)\n'
open(S+'body8917.md','w').write(b)
