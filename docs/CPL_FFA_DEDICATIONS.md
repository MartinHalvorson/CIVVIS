# Early Golden Ages in league practice

In BBG and CPL practice the first two ages offer **Drums of War** in
the same slot used for Exodus of the Evangelists in Gathering Storm.
The wire name `COMMEMORATION_RELIGIOUS` and the save key
`exodus_of_the_evangelists` stay the same. On a saved practice game
check the ruleset before interpreting that name. Older results that
granted extra religious movement in this slot need separate analysis.

## What the city and player receive

These are the Golden and Heroic effects in the simulator. The amounts
for cities are before citywide percentage bonuses.

| Choice | Check in practice |
| --- | --- |
| Pen, Brush and Voice | Each working specialty district gives 2 Culture and 1 Gold. A pillaged Campus or an Aqueduct adds neither. The 10 percentage point Inspiration bonus still applies. |
| Drums of War | A working Encampment adds 1 Production. Each working Barracks or Stable, Armory and Military Academy adds 1 more. Unique replacements use their family. |
| Drums of War | Production toward military orders through the Information Era gets 15 additional percentage points. No extra rate applies to Settlers or Builders. |
| Drums of War | Once revealed, Horses, Iron and Niter each add 2 per turn even with no connected source. Normal stockpile limits apply. |
| Drums of War | Defeating a unit grants Culture. A 24-strength land unit pays 9 on Online and 19 on Standard, with the fractional part discarded. |

Drums grants no upkeep discount, Prophet points, spread charges or
religious movement. Its ordinary or Dark Age quest is one point for
each Great Person earned or purchased. A quest and a Golden Age power
follow separate rules. For example Georgia can qualify for both.

A Heroic city with a working Encampment and Barracks, holding both
dedications, gains **2 Culture, 1 Gold and 2 Production**. The extra rate
for training a Warrior applies on top of its city's Production. The
same pair of choices in Gathering Storm leaves that city with just
1 extra Culture and gives the player the religious powers instead.

## Evidence and limits

The [BBG 7.5.1 rules](https://github.com/CivilizationVIBetterBalancedGame/BetterBalancedGame/blob/75788da7a1a35443a8ece91ec0e58c27fa620f30/sql/XP1/Other_XP1_or_XP2.sql#L70-L185)
change the Culture amount and add Gold at lines 73–82. They remove
the old religious modifiers at line 89, grant the new ones at lines
91–155 and set the quest at line 185. The maintenance row and the
old building Culture rows are comments.

The military and support class test follows To Arms. Both use
`MODIFIER_PLAYER_CITIES_ADJUST_MILITARY_UNITS_PRODUCTION`.
The installed `Expansion2/Data/Expansion1_Moments.xml` names the
modifier at lines 646–647. Drums also supplies explicit start and end
eras. The simulator uses its usual district activity, replacement,
combat strength and rounding rules. These interpretations can be
checked against a private host record. They have unit tests here and
have no independent host measurement in this comparison.

See the [FFA strategy](CPL_FFA_STRATEGY.md) and the
[opening review](CPL_FFA_OPENINGS.md) to compare actual choices.
Check the final observation for each era, including all Heroic
choices. Do not credit a delayed choice for earlier output.
