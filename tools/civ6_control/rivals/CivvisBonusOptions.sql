-- The item includes this after Choose AI. The companion can also add it
-- after the older Steam item. Leave a newer item or a controller's own
-- picker alone, and supply nothing when AI fix is disabled.
CREATE TEMP TABLE CivvisAddPicker AS
SELECT EXISTS (SELECT 1 FROM Parameters WHERE ParameterId = 'CivvisNetworkLineup') AS Network
WHERE EXISTS (SELECT 1 FROM Parameters WHERE ConfigurationGroup = 'Game' AND ConfigurationId = 'CIVVIS_LINEUP')
AND NOT EXISTS (SELECT 1 FROM Parameters WHERE ConfigurationGroup = 'Game' AND ConfigurationId = 'CIVVIS_BONUSES');

INSERT INTO Parameters
  (ParameterId, Name, Description, Domain, DefaultValue, ConfigurationGroup,
   ConfigurationId, GroupId, SortIndex, SupportsLANMultiplayer, SupportsInternetMultiplayer,
   SupportsPlayByCloud)
SELECT 'CivvisBonuses', 'CIVVIS bonuses', 'Set AI difficulty bonuses for CIVVIS opponents independently of your own difficulty. First game? Try Lv 4 (Prince) - No bonuses (CIVVIS beats Lv 8 Deity with zero AI bonuses, even if you usually beat Emperor-Deity), or scale up through Lv 8 (Deity) to Lv 10 (Deity+2). Normal Civ VI rules: human players, city-states and original Firaxis opponents stay untouched.',
   'CivvisBonusLevels', 'difficulty', 'Game', 'CIVVIS_BONUSES', 'GameOptions', 47, Network, Network, Network
FROM CivvisAddPicker;

INSERT INTO ParameterDependencies
  (ParameterId, ConfigurationGroup, ConfigurationId, Operator, ConfigurationValue)
-- StandardEras offers Ancient through Information. GAME_START_ERA is a
-- hash. SetupParameters.lua hashes a whole string before testing a number,
-- so the comma-separated Exists operator only works for string settings.
SELECT * FROM (VALUES
  ('CivvisBonuses',  'Game', 'WORLD_BUILDER', 'NotEquals', 1),
  ('CivvisBonuses',  'Game', 'CIVVIS_LINEUP', 'NotEquals', 'firaxis'),
  ('CivvisBonuses',  'Game', 'GAME_START_ERA', 'NotEquals', 'ERA_FUTURE'),
  ('CivvisBonuses',  'Game', 'RULESET', 'Exists', 'RULESET_STANDARD,RULESET_EXPANSION_1,RULESET_EXPANSION_2')
) WHERE EXISTS (SELECT 1 FROM CivvisAddPicker);

-- The names use Civ VI's one-based difficulty numbers. Keep the default
-- and the two extensions. Use distinct keys for the exact packages so a
-- save with an old raise retains the same database and script behavior.
INSERT INTO DomainValues (Domain, Value, Name, Description, SortIndex)
SELECT * FROM (VALUES
  ('CivvisBonusLevels', 'difficulty', 'Match game difficulty', 'No AI bonuses on Settler through Lv 4 (Prince); matches your chosen game difficulty from Lv 5 (King) to Lv 8 (Deity).', 0),
  ('CivvisBonusLevels', 'ai1', 'Lv 1 (Settler)', 'No AI bonuses. Settler, Chieftain and Warlord differ in the help Civ VI gives human players.', 10),
  ('CivvisBonusLevels', 'ai2', 'Lv 2 (Chieftain)', 'No AI bonuses. Settler, Chieftain and Warlord give computer opponents the same start.', 20),
  ('CivvisBonusLevels', 'ai3', 'Lv 3 (Warlord)', 'No AI bonuses. To get Warlord help yourself, also choose Warlord for your own difficulty.', 30),
  ('CivvisBonusLevels', 'fair4', 'Lv 4 (Prince) - No bonuses', 'Recommended first game. Pure CIVVIS strategy proven beating Lv 8 Deity with zero AI cheats: no bonus yields, XP, Combat Strength, tech or civic boosts, or extra starting units, even in a Deity game.', 40),
  ('CivvisBonusLevels', 'ai4', 'Prince with Firaxis bonuses', 'Civ VI original Prince AI package (+8% Science, Culture and Faith; +20% Production and Gold; +10% unit XP; no extra units or Combat Strength).', 45),
  ('CivvisBonusLevels', 'ai5', 'Lv 5 (King)', '+16% Science, Culture and Faith. +40% Production and Gold. +20% unit XP. +1 Combat Strength. One extra military unit and one Builder.', 50),
  ('CivvisBonusLevels', 'ai6', 'Lv 6 (Emperor)', '+24% Science, Culture and Faith. +60% Production and Gold. +30% unit XP. +2 Combat Strength. Two extra military units, one Builder and one Settler.', 60),
  ('CivvisBonusLevels', 'ai7', 'Lv 7 (Immortal)', '+32% Science, Culture and Faith. +80% Production and Gold. +40% unit XP. +3 Combat Strength. Three extra military units, two Builders and one Settler.', 70),
  ('CivvisBonusLevels', 'ai8', 'Lv 8 (Deity)', '+40% Science, Culture and Faith. +100% Production and Gold. +50% unit XP. +4 Combat Strength. Four extra military units, two Builders and two Settlers.', 80),
  ('CivvisBonusLevels', 'lv9', 'Lv 9 (Deity+1)', 'One step beyond Deity. +48% Science, Culture and Faith. +120% Production and Gold. +60% unit XP. +5 Combat Strength. Five extra military units, three Builders and two Settlers.', 90),
  ('CivvisBonusLevels', 'lv10', 'Lv 10 (Deity+2)', 'Two steps beyond Deity. +56% Science, Culture and Faith. +140% Production and Gold. +70% unit XP. +6 Combat Strength. Six extra military units, three Builders and three Settlers.', 100)
) WHERE EXISTS (SELECT 1 FROM CivvisAddPicker);

DROP TABLE CivvisAddPicker;
