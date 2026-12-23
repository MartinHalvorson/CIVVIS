p='src/game/power_tests.rs'; s=open(p).read()
i=s.index('    // What the live host charged a six-player'); j=s.index('    assert_eq!(\n        penalty(&mut game, 39.0, 6.0)',i)
s=s[:i]+'''    // Rows of six-player logs where nobody else emitted yet.
    for (ours, favor) in [(6.0, 1.0), (13.0, 3.0), (19.0, 5.0), (27.0, 7.0)] {
        assert_eq!(penalty(&mut game, ours, 0.0), favor, "{ours} points");
    }
'''+s[j:]
open(p,'w').write(s)
s=open('src/game/actions/diplomacy.rs').read(); i=s.index("    /// Favor a turn `pid`'s emissions cost"); j=s.index('    pub(in crate::game) fn carbon_favor_penalty',i)
s=s[:i]+'''    /// Favor a turn `pid`'s emissions cost: 1 for each 3 points it emitted on
    /// its last turn above the average civilization, at most 20
    /// (`FAVOR_CO2_DIVISOR`, `FAVOR_CO2_MINIMUM`). Last turn's and not the
    /// lifetime total, and the average counts the civilizations that have
    /// fallen as emitting nothing. Of 69 logged turns where ours were the
    /// world's only emissions the live host charged exactly this on 54, and 1
    /// more on 15 where the log rounds what we emitted.
'''+s[j:]
open('src/game/actions/diplomacy.rs','w').write(s)
s=open('docs/FIDELITY.md').read().rstrip('\n')
assert 'Favor lost to capitals' not in s
s+='''

## Favor lost to capitals and to carbon (2026-12-23)

The host prints where each turn's Favor comes from. Over 60 live games of
2026-12-22 two of our three penalties were wrong. (The third, for Grievances,
is right.)

**Captured capitals.** `FAVOR_PER_OWNED_ORIGINAL_CAPITAL` (-5) is about
civilizations. The penalty is there on all 103 logged turns holding a rival's
capital and on none of the 149 holding only a city-state's; we charged both.

**Carbon.** We charged for lifetime emissions, which only grow, so one coal
plant led to the full 20 and stayed there. The host charges for the turn's:
`floor((ours - all civilizations' / civilizations) / FAVOR_CO2_DIVISOR)`, at
most 20, where a fallen civilization still counts in the divisor.

| Emitted this turn, nobody else yet, 6 civilizations | Turns | Host charges | The rule |
|---|---|---|---|
| 6 | 9 | 1 | 1 |
| 7 | 11 | 2 | 1 or 2 (the log rounds) |
| 13 | 15 | 3 | 3 |
| 14 | 4 | 4 | 3 or 4 |
| 19, 20 | 25 | 5 | 5 |
| 26, 27 | 5 | 7 | 7 |

Where others emit too the log has only the world's total, and that includes
emissions that are no living civilization's: 319 of 337 such turns are possible
under the rule, and none can prove it. A divisor of the living civilizations
fits 51 of the 69 rows above, and 2 or 4 in place of 3 at most 24.

It is not small: the penalty cost 15 of the 60 games Favor, up to 620 of 786
earned.

**The climate on the live board.** The host's level counts climate points, and
sea level rise N takes N + 1 of them, as `RandomEvents` says and our simulator
had it. In 31 of 32 games the 1 m band first floods on the turn the level reads
3, and the others are nearly as punctual. The import took the level for the
rise, so the Flood Barrier's price and the worth of clean power ran one step
ahead. It also put the host's CO2, which counts in points, on a board that
counts in thousandths of one: 500 points of ours read as half a point, and the
Carbon Recapture project's value saw a clean world.

Still open: whether Carbon Recapture lowers the turn's penalty as well as the
lifetime total. No logged game ran it.
'''
s=s.replace("""nothing. Where it lands: `Game::climate_phase` is the level, through""","""nothing. Where it lands: `Game::climate_phase` is the level, through""")
open('docs/FIDELITY.md','w').write(s)
