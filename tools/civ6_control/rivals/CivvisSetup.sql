-- BasicGameOptions creates one picker in both Create Game and Advanced Setup.
-- Keep the saved key. New local games use the site lineup. Civ VI owns
-- GameDifficulty and every Computer slot. A separate pick is opt-in.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer, SupportsInternetMultiplayer,
   SupportsPlayByCloud)
VALUES
  ('CivvisLineup', 'Choose AI', 'Choose CIVVIS AI fix, the original Firaxis AI, or both. Set CIVVIS bonuses in Advanced Setup.',
   'CivvisLineups', 'site', 'Game', 'CIVVIS_LINEUP', 'BasicGameOptions', 45, 0, 0, 0),
  ('CivvisShowStrategies', 'Show CIVVIS strategies', 'Hover over a leader portrait in the top right to see the strategy of a CIVVIS opponent you have met.',
   'bool', 0, 'Game', 'CIVVIS_SHOW_STRATEGIES', 'BasicGameOptions', 46, 0, 0, 0),
  ('CivvisOpenBook', 'CIVVIS open playbooks', 'See how rivals you have met change plans in Reports. Leave off to keep their decisions secret.',
   'bool', 0, 'Game', 'CIVVIS_OPEN_BOOK', 'GameOptions', 216, 0, 0, 0);

-- Only Single Player runs the planner inside Civ VI. A missing setting
-- on an older save keeps every opportunity to reconsider a move.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsHotSeat, SupportsLANMultiplayer,
   SupportsInternetMultiplayer, SupportsPlayByCloud)
VALUES
  ('CivvisQuickTurns', 'Faster CIVVIS turns', 'On long turns the built-in AI can skip a third look at newly explored land. Leave off for full planning. Attacks can still trigger another look. The desktop app always uses full planning.',
   'bool', 0, 'Game', 'CIVVIS_QUICK_TURNS', 'GameOptions', 217, 0, 0, 0, 0),
  ('CivvisLiveRules', 'CIVVIS competition tactics', 'Use the economic and military decisions from CIVVIS competition games. Rivals keep their assigned victory goals. Turn off to use their civvis.ai settings.',
   'bool', 1, 'Game', 'CIVVIS_LIVE_RULES', 'GameOptions', 218, 0, 0, 0, 0),
  ('CivvisLastSeen', 'CIVVIS last sightings', 'CIVVIS rivals remember plot details and foreign cities as they last saw them. After loading a save they must see those places again to recover their detail.',
   'bool', 0, 'Game', 'CIVVIS_LAST_SEEN', 'GameOptions', 219, 0, 0, 0, 0);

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
  'CivvisOpenBook', 'CivvisQuickTurns', 'CivvisLiveRules', 'CivvisLastSeen');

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
  ('CivvisLastSeen', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis');

INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex) VALUES
  ('CivvisLineups', 'mixed',    'CIVVIS - Mixed AI Strategies', 'Computer opponents start with different top-rated CIVVIS strategies and adapt to the victories available.', 10),
  ('CivvisLineups', 'firaxis',  'Firaxis (original AI)', 'All computer opponents use the original Civilization VI AI. Turns off CIVVIS strategies and the CIVVIS report for this game.', 11),
  ('CivvisLineups', 'split',    'CIVVIS + Firaxis', 'Alternate CIVVIS and original Firaxis opponents in computer slot order, starting with CIVVIS. Use at least two opponents to face both.', 12),
  ('CivvisLineups', 'strong',   'Strongest', 'Most opponents aim for Science and one in five for Culture. In Single Player with five opponents and all victories enabled, one can also race for Religion.', 15),
  ('CivvisLineups', 'site',     'CIVVIS - civvis.ai lineup', 'Play the top-rated civvis.ai strategies. One opponent can draw a different plan, including ProdMaxxer. The same rivals keep their plans when you load a save.', 9),
  ('CivvisLineups', 'jack',     'JackOfAllTrades', 'Every rival weighs its position and chooses its own path.', 20),
  ('CivvisLineups', 'forward',  'ForwardSettle', 'Play the adaptive strategy with expansion wherever a new city can repay its cost.', 21),
  ('CivvisLineups', 'foundry',  'ProdMaxxer', 'Build industry first, then choose a victory that is still open.', 22),
  ('CivvisLineups', 'holy',     'HolyRoller', 'Race for a Great Prophet, then spread a religion.', 30),
  ('CivvisLineups', 'tourist',  'TouristTrap', 'Build a cultural core and turn Great Works into tourism.', 40),
  ('CivvisLineups', 'moonshot', 'MoonshotMaven', 'Develop Campuses and industry to win the space race.', 50),
  ('CivvisLineups', 'swing',    'SwingVote', 'Earn envoys, accumulate Favor and pursue diplomatic wonders.', 60),
  ('CivvisLineups', 'siege',    'SiegeTheDay', 'Prepare a combined army and threaten original capitals.', 70);
