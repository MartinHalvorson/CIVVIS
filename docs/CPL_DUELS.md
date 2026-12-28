# Playing one opponent under selected duel rules

In Multiplayer Helper 1.8.0, the
[PPL Duel preset](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config.xml#L439-L471)
[disables declarations of friendship](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/sql/mph_diplomacy_no_fs.sql#L7-L9).
It also uses a 137-turn limit and
[disables Religious victory](https://github.com/CivilizationVIBetterBalancedGame/MultiplayerHelper/blob/60fd715d8d2f15284720bb7594507ff19cc9eb7f/configuration/Config_BBG.xml#L36-L41).
The setting below isolates the diplomacy rule in a private CIVVIS simulator
game. The preset has other differences. Check the organizer's current rules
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
  "rival_strategy": "jack", "duel_pacts": false,
  "victory_conditions": {
    "domination": true, "culture": true, "diplomatic": true,
    "science": true, "score": true, "religious": false
  },
  "mercy_rule": null, "required_victory_types": 1
}
```

Check the game state for `duel_pacts: false` before playing. A missing
field means the ordinary rules are in force. Only an explicit JSON
boolean `false` in a two-player BBG world with no teams enables the
restriction. The deadline, victory conditions and difficulty stay
independent of this switch. The ordinary menu supplies no override.

Both sides lose friendship and alliance offers. Trade, Open Borders,
peace and declarations of war still follow the usual legality checks.
Saves preserve the restriction, including on each player's limited
view of the world. Starting a new game without the switch clears it.
Older games and practice tables that used a temporary ban for an
experiment acquire no new restriction on reload.

For pairs with the same civilizations and reversed opponents, see
[the scrimmage comparison](CPL_SCRIMMAGE.md#isolate-friendship).
Those games use simultaneous planning. Keep their results separate
from this human practice format and from Civilization VI matches.
