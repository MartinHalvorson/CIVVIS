# Playing one opponent under selected duel rules

In Multiplayer Helper 1.8.0, the
[PPL Duel preset](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L439-L471)
[disables declarations of friendship](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/sql/mph_diplomacy_no_fs.sql#L7-L9).
It also uses a 137-turn limit and
[disables Religious victory](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config_BBG.xml#L36-L41).
The switches below let a private CIVVIS simulator game follow selected
diplomacy rules. The preset has other differences. Check the organizer's current rules
for each event and keep automated play outside competition.

## Start a private game

The native and WebAssembly simulator clients can send the following
settings to `/new`. Pick the opponent in the same request. The example
uses Jack and no difficulty bonuses. A human game uses sequential turns.

```json
{
  "num_players": 2, "spectate": false, "teams": [],
  "base_ruleset": "bbg", "game_speed": "online", "max_turns": 137,
  "map_script": "pangaea", "map_topology": "flat", "seed": 20300100,
  "world_age": "new", "start_position": "balanced",
  "barbarians": false, "disasters": 0,
  "difficulty": "prince", "cheat_levels": 0,
  "rival_strategy": "jack", "duel_pacts": false, "duel_trades": "ppl",
  "victory_conditions": {
    "domination": true, "culture": true, "diplomatic": true,
    "science": true, "score": true, "religious": false
  },
  "mercy_rule": null, "required_victory_types": 1
}
```

Check the game state for both `duel_pacts: false` and `duel_trades: "ppl"`
before playing. An absent field leaves that part of the game unchanged. Only an explicit JSON
boolean `false` in a two-player BBG world with no teams enables the
restriction. The deadline, victory conditions and difficulty stay
independent of this switch. The ordinary menu supplies no override.

With pacts off, both sides lose friendship and alliance offers. Open
Borders, peace and declarations of war still follow the usual checks.
Saves and each player's limited view retain both settings. A new game
without the switches clears them.
Older games and practice tables that used a temporary ban for an
experiment acquire no new restriction on reload.

### Restrict trade separately

The trade field accepts the following strings in the same two-player
BBG setting. It leaves the clock, pacts and victory conditions alone.

| `duel_trades` | Items excluded on either side of a deal |
| --- | --- |
| [`ppl`](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L456-L465) | Cities and captured spies |
| [`royal-rumble`](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L376-L387) | Cities, Gold, Gold per turn and strategic resources |

Multiplayer Helper [hides these categories in the trade window](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/ui/Replacements/diplomacydealview_MPH.lua#L102-L176).
The simulator enforces the corresponding limits on actions, including
gifts, demands for Gold, offers to make peace and acceptance of outstanding
deals. Prices for sending a delegation or opening an embassy still apply.
Other items, including luxuries, remain subject to ordinary trade rules.
These two presets are examples. A particular event can choose different
rules.

For pairs with the same civilizations and reversed opponents, see
[the scrimmage comparison](CPL_SCRIMMAGE.md#isolate-friendship).
Choose [sequential turns](CPL_SCRIMMAGE.md#compare-turn-order) to match
the order of play here. Keep simulator matches between agents, human games
and Civilization VI results in separate groups.
