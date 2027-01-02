-- BasicGameOptions creates one picker in both Create Game and Advanced Setup.
-- Keep the saved key. New local games use the site lineup. Civ VI owns
-- GameDifficulty and every Computer slot. A separate pick is opt-in.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer, SupportsInternetMultiplayer,
   SupportsPlayByCloud)
VALUES
  ('CivvisLineup', 'Choose AI', 'CIVVIS AI fix keeps normal Civ VI rules (no modded units or balance changes) with an offline Single Player AI engine, no external app (not an LLM), or pick Firaxis AI / both. Set AI bonuses under Advanced Setup -> CIVVIS bonuses.',
   'CivvisLineups', 'site', 'Game', 'CIVVIS_LINEUP', 'BasicGameOptions', 45, 0, 0, 0),
  ('CivvisShowStrategies', 'Show CIVVIS strategies', 'Hover over a leader portrait in the top right to see the strategy and bonus level of a CIVVIS opponent you have met.',
   'bool', 1, 'Game', 'CIVVIS_SHOW_STRATEGIES', 'BasicGameOptions', 46, 0, 0, 0),
  ('CivvisOpenBook', 'CIVVIS open playbooks', 'See how CIVVIS opponents you have met change plans under Reports -> Global. Leave off to keep their decisions secret.',
   'bool', 0, 'Game', 'CIVVIS_OPEN_BOOK', 'GameOptions', 216, 0, 0, 0);

-- Only Single Player runs the planner inside Civ VI. A missing setting
-- on an older save keeps every opportunity to reconsider a move.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsHotSeat, SupportsLANMultiplayer,
   SupportsInternetMultiplayer, SupportsPlayByCloud)
VALUES
  ('CivvisQuickTurns', 'Faster CIVVIS turns', 'Speeds up long late-game Single Player turns by skipping extra re-checks after exploring new tiles (combat still re-plans). Leave off for full planning. The optional desktop app always uses full planning.',
   'bool', 0, 'Game', 'CIVVIS_QUICK_TURNS', 'GameOptions', 217, 0, 0, 0, 0),
  ('CivvisLiveRules', 'CIVVIS competition tactics', 'Recommended. Adds economic and military rules tuned for competitive Civ VI games (e.g., aggressive opponents attack sooner with an army lead). Turn off for baseline civvis.ai simulator settings.',
   'bool', 1, 'Game', 'CIVVIS_LIVE_RULES', 'GameOptions', 218, 0, 0, 0, 0),
  ('CivvisLastSeen', 'CIVVIS last sightings', 'CIVVIS opponents remember plot details and foreign cities as they last saw them. After loading a save they must see those places again to recover their detail.',
   'bool', 1, 'Game', 'CIVVIS_LAST_SEEN', 'GameOptions', 219, 0, 0, 0, 0),
  ('CivvisHideHUD', 'Hide HUD between turns', 'Reduce flashing by hiding the main interface and yield icons from the first CIVVIS opponent until your turn. You can still watch the map, answer leaders and open the pause menu.',
   'bool', 0, 'Game', 'CIVVIS_HIDE_HUD', 'GameOptions', 220, 0, 0, 0, 0),
  ('CivvisAnimations', 'Opponent animations', 'Shorter waits between your turns. Play or skip the marches and battles of everybody you are at peace with. Wars with you, barbarians and your own turn always follow your Quick Movement and Quick Combat options.',
   'CivvisAnimations', 'normal', 'Game', 'CIVVIS_ANIMATIONS', 'GameOptions', 221, 0, 0, 0, 0);

-- Like GameSpeeds in SetupParameters.xml, two mutually exclusive rows
-- write the same game setting. A network host opts in. In the staging
-- room the regular GameOptions section is available on every platform.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsSinglePlayer, SupportsHotSeat)
VALUES
  ('CivvisNetworkLineup', 'Choose AI', 'Experimental multiplayer. Choose CIVVIS strategies for Computer slots, then set CIVVIS bonuses. Civ VI handles orders. The desktop app stays off.',
   'CivvisLineups', 'firaxis', 'Game', 'CIVVIS_LINEUP', 'GameOptions', 45, 0, 0);

-- The tutorial, the scenarios and the rulesets of other mods keep the
-- opponents made for them. Without this their screens offer our AI too,
-- and picked.
INSERT INTO ParameterDependencies
  (ParameterId, ConfigurationGroup, ConfigurationId, Operator, ConfigurationValue)
SELECT ParameterId, 'Game', 'RULESET', 'Exists', 'RULESET_STANDARD,RULESET_EXPANSION_1,RULESET_EXPANSION_2'
FROM Parameters WHERE ParameterId IN ('CivvisLineup', 'CivvisNetworkLineup', 'CivvisShowStrategies',
  'CivvisOpenBook', 'CivvisQuickTurns', 'CivvisLiveRules', 'CivvisLastSeen', 'CivvisHideHUD',
  'CivvisAnimations');

INSERT INTO ParameterDependencies
  (ParameterId, ConfigurationGroup, ConfigurationId, Operator, ConfigurationValue)
VALUES
  ('CivvisLineup',   'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisShowStrategies', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisShowStrategies', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisNetworkLineup', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisOpenBook', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisOpenBook', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisQuickTurns', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisQuickTurns', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisLiveRules', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisLiveRules', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisLastSeen', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisLastSeen', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisHideHUD', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisHideHUD', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisAnimations', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisAnimations', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis');

INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex) VALUES
  ('CivvisAnimations', 'normal', 'Normal', 'As your Quick Movement and Quick Combat options say.', 1),
  ('CivvisAnimations', 'fast', 'Fast', 'You see every march and battle, at three times the speed.', 2),
  ('CivvisAnimations', 'skip', 'Skip', 'Units appear where they end up, and battles are as short as with Quick Combat.', 3),
  ('CivvisLineups', 'mixed',    'CIVVIS - Mixed AI Strategies', 'Computer opponents start with different top-rated CIVVIS strategies and adapt to the victories available.', 10),
  ('CivvisLineups', 'firaxis',  'Firaxis (original AI)', 'All computer opponents use the original Civilization VI AI. Turns off CIVVIS strategies and the CIVVIS report for this game.', 11),
  ('CivvisLineups', 'split',    'CIVVIS + Firaxis', 'Alternate CIVVIS and original Firaxis opponents in computer slot order, starting with CIVVIS. Use at least two opponents to face both.', 12),
  ('CivvisLineups', 'strong',   'Strongest', 'Opponents race for Science and Culture. In Single Player with three, five, seven or nine opponents and all victories enabled, one can also pursue Religion.', 15),
  ('CivvisLineups', 'site',     'CIVVIS - civvis.ai lineup', 'Recommended default. Mixes top-rated CIVVIS strategies (ranked at civvis.ai, proven beating Lv 8 Deity with zero AI bonuses) so each opponent follows a real plan and keeps it when you reload.', 9),
  ('CivvisLineups', 'jack',     'JackOfAllTrades', 'Balanced / Adaptive: weighs its position and pivots toward whichever victory path is most open.', 20),
  ('CivvisLineups', 'forward',  'ForwardSettle', 'Expansion: adaptive planner that founds new cities wherever another city pays back its cost.', 21),
  ('CivvisLineups', 'foundry',  'HammerTime', 'Industry (formerly ProdMaxxer): builds Mines, Workshops and Factories first, then channels high Production into an open victory.', 22),
  ('CivvisLineups', 'tally',    'RunUpTheScore', 'Score: collects points from districts and wonders, then turns to Science or another open victory.', 23),
  ('CivvisLineups', 'holy',     'LeapOfFaith', 'Religion (formerly HolyRoller): races for a Great Prophet, builds Holy Sites and sends Apostle waves for a Religious victory.', 30),
  ('CivvisLineups', 'tourist',  'CultureShock', 'Culture (formerly TouristTrap): builds Theater Squares and Great Works to push Tourism for a Culture victory.', 40),
  ('CivvisLineups', 'moonshot', 'MoonshotFactory', 'Science (formerly MoonshotMaven): prioritizes Campuses, industry and Spaceports to race through space projects for a Science victory.', 50),
  ('CivvisLineups', 'swing',    'SwingVote', 'Diplomacy: courts city-states, banks Diplomatic Favor and contests World Congress and Statue of Liberty for a Diplomatic victory.', 60),
  ('CivvisLineups', 'siege',    'SiegeTheDay', 'Domination: assembles a combined field army (and late air power) to capture original capitals for a Domination victory.', 70);
