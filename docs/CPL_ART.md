# Teotihuacan in the private Mac lab

Keep the [league pack](CPL_MATCHES.md) intact. The private Firaxis runner
checks its digests and stages a disposable copy. It skips Expanded’s custom
rendering actions because some of its assets fail to load on the Mac host.
Every database action, gameplay script and lobby setting stays in place.

A game that drafts Spearthrower Owl needs Teotihuacan’s civilization and
culture definitions. A Seven Seas opening failed twice before the first
save when all rendering actions were skipped. Restoring the complete
Teotihuacan art package also failed. The renderer tried to open a Windows
shared-data path even with the package list emptied.

For this draft alone, the runner [registers](../tools/civ6_control/cpl_art.py)
the two definitions from the verified local install in a fresh directory
without asset packages. The disposable manifest keeps the action’s load
order. The original mod files and Workshop subscription are untouched.
This supports private autoplay. It does not test custom graphics in a
player’s game.

## Check a new release

Use the private [lab](CIV6_LAB.md#private-cpl-practice-against-rhai) on a
free profile with a new output directory. Compare the same draft and seeds.
For an Owl assignment, verify the actual leader in the recorded slot,
`skipped_expansion_art_actions` of 16 front-end and 19 in-game actions,
the board digest, the gameplay checks and consecutive saves past the
turn-ten vote. For other drafts expect 16 and 20. Keep failed launches
as diagnostics and exclude them from match results.
