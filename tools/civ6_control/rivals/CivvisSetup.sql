-- BasicGameOptions creates one picker in both Create Game and Advanced Setup.
-- Keep the saved key and default for older games and Play Now. Civ VI owns
-- GameDifficulty, every Computer slot and the bonuses for those slots.
INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer, SupportsInternetMultiplayer,
   SupportsPlayByCloud)
VALUES
  ('CivvisLineup', 'Choose AI', 'Choose how computer opponents play. CIVVIS AI fix keeps the normal bonuses for your difficulty.',
   'CivvisLineups', 'mixed', 'Game', 'CIVVIS_LINEUP', 'BasicGameOptions', 45, 0, 0, 0),
  ('CivvisOpenBook', 'CIVVIS open playbooks', 'See how rivals you have met change plans in Reports. Leave off to keep their decisions secret.',
   'bool', 0, 'Game', 'CIVVIS_OPEN_BOOK', 'GameOptions', 216, 0, 0, 0),
  ('CivvisBonuses', 'CIVVIS bonuses', 'Give CIVVIS opponents the bonuses of a higher difficulty than yours. They never get fewer than your difficulty gives. Needs an Ancient Era start.',
   'CivvisBonusLevels', 'difficulty', 'Game', 'CIVVIS_BONUSES', 'GameOptions', 215, 0, 0, 0);

INSERT INTO ParameterDependencies
  (ParameterId, ConfigurationGroup, ConfigurationId, Operator, ConfigurationValue)
VALUES
  ('CivvisLineup',   'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisOpenBook', 'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisOpenBook', 'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisBonuses',  'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisBonuses',  'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis');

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

-- The scale of cheating (docs/CHEAT_SCALE.md), given by CivvisBonuses.sql and .lua.
INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex) VALUES
  ('CivvisBonusLevels', 'difficulty', 'As your difficulty', 'The bonuses Civilization VI gives every computer opponent at your difficulty. Nothing extra.', 10),
  ('CivvisBonusLevels', 'lv5',  'Lv 5 (King)', 'Like King''s AI: +16% Science, Culture and Faith, +40% Production and Gold, +1 Combat Strength and extra starting units.', 20),
  ('CivvisBonusLevels', 'lv6',  'Lv 6 (Emperor)', 'Like Emperor''s AI: +24% Science, Culture and Faith, +60% Production and Gold, +2 Combat Strength and extra starting units.', 30),
  ('CivvisBonusLevels', 'lv7',  'Lv 7 (Immortal)', 'Like Immortal''s AI: +32% Science, Culture and Faith, +80% Production and Gold, +3 Combat Strength and extra starting units.', 40),
  ('CivvisBonusLevels', 'lv8',  'Lv 8 (Deity)', 'Like Deity''s AI: +40% Science, Culture and Faith, +100% Production and Gold, +4 Combat Strength and extra starting units.', 50),
  ('CivvisBonusLevels', 'lv9',  'Lv 9 (Deity+1)', 'One step past Deity: +48% Science, Culture and Faith, +120% Production and Gold, +5 Combat Strength and extra starting units.', 60),
  ('CivvisBonusLevels', 'lv10', 'Lv 10 (Deity+2)', 'Two steps past Deity: +56% Science, Culture and Faith, +140% Production and Gold, +6 Combat Strength and extra starting units.', 70);
