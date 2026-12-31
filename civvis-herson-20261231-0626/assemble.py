from pathlib import Path
def read(name):return Path("study-"+name+".md").read_text().strip()
doc='\n\n'.join(map(read,['start','pairs','metrics','orders','damage','deals']))
tables=Path('tables.txt').read_text().strip().split('\n\n')
assert len(tables)==4
doc=doc.replace('The last two filters require','The recurring shortfall and seller filters require').replace('Only\na fraction of the outages fit','Only\na fraction of the outages met').replace('Three turns after 12 of the 14 new requests the historical board was\nstill observable.', 'For 12 of the 14 proposed purchases there was a recording three turns\nlater.').replace('Every peaceful seller listed at least the','Each chosen seller was at peace and listed at least the').replace('It is not a measured cash gain\nrelative to the original planner.', 'The original planner also kept those sales.').replace('An active Oil or Nuclear plant','An active Oil or Nuclear plant').replace('The market protection','The market protection')
doc+="""

### Wins on matched maps

Changed counts paired games where a recorded game field differed after
excluding run index, genome and timings. Wins and Science wins are counts
out of 300. Gains and losses count the maps where the winner changed
between the tested seat and a rival. The change is in percentage points.

"""+tables[0]+"""

The mixed baseline won 125 times by Diplomacy and once by Religion.
Only 38 of its 300 maps assigned Science to the seat. The comparison
tool flagged differences from live play. By turn 100 the simulated
seat had met 4.22 rivals against 3.72 in the reference games and 88%
survived against 67%. This limits transfer to live play.

In the Science profile all 168 baseline wins were Science victories.
Earlier Chemistry gained seven wins in the first block and gave five
back in the second. Campus building priority lost one win overall.
Power changed zero game records in either profile. A zero there gives
no evidence about the value of actually supplying a Lab with Power.

### Economy and cost

Snapshot values are per-turn Science, known technologies, cities and
per-turn Production, in that order. Changes use only the paired sample
still observed at each turn.

"""+tables[1]+"""

"""+tables[2]+"""

Survival is counted at the end. City and civilian losses are per game.
CPU and elapsed time give 100 times the paired mean log ratio per turn.

"""+tables[3]+"""

Treat these timing differences cautiously. The mixed Power comparison
shows a substantial timing difference even with identical outcomes and
traces. The hosted runs shared machines and did not alternate the order
of the two builds within each timing pair.

## What was decided

Keep the existing research, production and Power defaults. No switch
showed a reliable win gain across the two blocks. The separate native
changes address three specific failures. Count the fuel already spent
powering other cities, exclude damaged plants and allow one matching
price correction within an existing Coal session. Keep the defense,
reserve, cooldown and market checks.

Look for at least ten qualifying requests over the next 200 Deity
Science starts. Link each to a response, a close, stock movements,
powered Lab turns and Science. Check missed sales and attacks on the
same turns. A verified order alone cannot establish delivery. A larger
controlled sample would be needed to claim an effect on win rate.
"""
doc=doc.replace('shared machines and did not alternate the order\nof the two builds within each timing pair.', 'used separate jobs for groups of games. The timing\ncomparison did not interleave the two settings on one machine.')
Path('study.md').write_text(doc)
