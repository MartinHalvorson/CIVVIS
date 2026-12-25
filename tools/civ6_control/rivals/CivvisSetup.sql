-- BasicGameOptions creates one picker in both Create Game and Advanced Setup.
-- Keep the saved key and default for older games and Play Now. Civ VI owns
-- GameDifficulty and every Computer slot. A separate pick is opt-in.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer, SupportsInternetMultiplayer,
   SupportsPlayByCloud)
VALUES
  ('CivvisLineup', 'Choose AI', 'Choose CIVVIS AI fix, the original Firaxis AI, or both. Set CIVVIS bonuses in Advanced Setup.',
   'CivvisLineups', 'mixed', 'Game', 'CIVVIS_LINEUP', 'BasicGameOptions', 45, 0, 0, 0),
  ('CivvisOpenBook', 'CIVVIS open playbooks', 'See how rivals you have met change plans in Reports. Leave off to keep their decisions secret.',
   'bool', 0, 'Game', 'CIVVIS_OPEN_BOOK', 'GameOptions', 216, 0, 0, 0),
  ('CivvisBonuses', 'CIVVIS bonuses', 'Choose the AI bonuses for CIVVIS opponents. Human players, city-states and original Firaxis opponents keep their normal rules.',
   'CivvisBonusLevels', 'difficulty', 'Game', 'CIVVIS_BONUSES', 'GameOptions', 55, 0, 0, 0);

INSERT INTO ParameterDependencies
  (ParameterId, ConfigurationGroup, ConfigurationId, Operator, ConfigurationValue)
VALUES
  ('CivvisLineup',   'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisOpenBook', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisOpenBook', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisBonuses',  'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisBonuses',  'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisBonuses',  'Game', 'GAME_START_ERA', 'Equals', 'ERA_ANCIENT'),
  ('CivvisBonuses',  'Game', 'RULESET', 'Exists', 'RULESET_STANDARD,RULESET_EXPANSION_1,RULESET_EXPANSION_2');

INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex) VALUES
  ('CivvisLineups', 'mixed',    'CIVVIS - Mixed AI Strategies', 'Computer opponents start with different top-rated CIVVIS strategies and adapt to the victories available.', 10),
  ('CivvisLineups', 'firaxis',  'Firaxis (original AI)', 'All computer opponents use the original Civilization VI AI. Turns off CIVVIS strategies and the CIVVIS report for this game.', 11),
  ('CivvisLineups', 'split',    'CIVVIS + Firaxis', 'Alternate CIVVIS and original Firaxis opponents in computer slot order, starting with CIVVIS. Use at least two opponents to face both.', 12),
  ('CivvisLineups', 'strong',   'Strongest', 'Every opponent takes the path the game''s AI wins with most: science, and culture for one in five.', 15),
  ('CivvisLineups', 'jack',     'JackOfAllTrades', 'Every rival weighs its position and chooses its own path.', 20),
  ('CivvisLineups', 'holy',     'HolyRoller', 'Race for a Great Prophet, then spread a religion.', 30),
  ('CivvisLineups', 'tourist',  'TouristTrap', 'Build a cultural core and turn Great Works into tourism.', 40),
  ('CivvisLineups', 'moonshot', 'MoonshotMaven', 'Develop Campuses and industry to win the space race.', 50),
  ('CivvisLineups', 'swing',    'SwingVote', 'Earn envoys, accumulate Favor and pursue diplomatic wonders.', 60),
  ('CivvisLineups', 'siege',    'SiegeTheDay', 'Prepare a combined army and threaten original capitals.', 70);

-- The names use Civ VI's one-based difficulty numbers. Keep the default
-- and the two extensions. Use distinct keys for the exact packages so a
-- save with an old raise retains the same database and script behavior.
INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex) VALUES
  ('CivvisBonusLevels', 'difficulty', 'Match game difficulty', 'Use the normal bonuses for each computer opponent. No overrides.', 0),
  ('CivvisBonusLevels', 'ai1', 'Lv 1 (Settler)', 'No AI bonuses. Settler, Chieftain and Warlord differ in the help Civ VI gives human players.', 10),
  ('CivvisBonusLevels', 'ai2', 'Lv 2 (Chieftain)', 'No AI bonuses. Settler, Chieftain and Warlord give computer opponents the same start.', 20),
  ('CivvisBonusLevels', 'ai3', 'Lv 3 (Warlord)', 'No AI bonuses. Prince gives opponents their first yield and XP bonuses.', 30),
  ('CivvisBonusLevels', 'ai4', 'Lv 4 (Prince)', '+8% Science, Culture and Faith. +20% Production and Gold. +10% unit XP. No extra units or Combat Strength.', 40),
  ('CivvisBonusLevels', 'ai5', 'Lv 5 (King)', '+16% Science, Culture and Faith. +40% Production and Gold. +20% unit XP. +1 Combat Strength. One extra Warrior and one Builder.', 50),
  ('CivvisBonusLevels', 'ai6', 'Lv 6 (Emperor)', '+24% Science, Culture and Faith. +60% Production and Gold. +30% unit XP. +2 Combat Strength. Two extra Warriors, one Builder and one Settler.', 60),
  ('CivvisBonusLevels', 'ai7', 'Lv 7 (Immortal)', '+32% Science, Culture and Faith. +80% Production and Gold. +40% unit XP. +3 Combat Strength. Three extra Warriors, two Builders and one Settler.', 70),
  ('CivvisBonusLevels', 'ai8', 'Lv 8 (Deity)', '+40% Science, Culture and Faith. +100% Production and Gold. +50% unit XP. +4 Combat Strength. Four extra Warriors, two Builders and two Settlers.', 80),
  ('CivvisBonusLevels', 'lv9', 'Lv 9 (Deity+1)', 'One step beyond Deity. +48% Science, Culture and Faith. +120% Production and Gold. +60% unit XP. +5 Combat Strength. Five extra Warriors, three Builders and two Settlers.', 90),
  ('CivvisBonusLevels', 'lv10', 'Lv 10 (Deity+2)', 'Two steps beyond Deity. +56% Science, Culture and Faith. +140% Production and Gold. +70% unit XP. +6 Combat Strength. Six extra Warriors, three Builders and three Settlers.', 100);
