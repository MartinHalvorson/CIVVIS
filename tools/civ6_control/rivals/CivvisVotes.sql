-- The World Congress gives two Diplomatic points or takes them away. Left to itself
-- every rival votes to give them to itself, and whoever leads wins that vote with a
-- few more votes than each of them. Not favored means the vote to take them away.
-- A rule strategy cannot do this: in a test all five rivals followed one with the
-- same list and still voted for themselves. The game asks only a leader's lists.
-- Loaded when every computer opponent is CIVVIS (`CivvisRivalsOpponents` in the manifest).
-- A ruleset without a World Congress gets no list.
INSERT INTO AiListTypes (ListType)
SELECT DISTINCT 'CIVVIS_LEADER_VOTES' FROM Types
WHERE Type IN ('WC_RES_DIPLOVICTORY', 'WC_RES_WORLD_RELIGION');
INSERT INTO AiLists (ListType, LeaderType, System)
SELECT ListType, 'TRAIT_LEADER_MAJOR_CIV', 'Resolutions' FROM AiListTypes
WHERE ListType = 'CIVVIS_LEADER_VOTES';
INSERT INTO AiFavoredItems (ListType, Item, Favored)
SELECT 'CIVVIS_LEADER_VOTES', Type, 0 FROM Types
WHERE Type IN ('WC_RES_DIPLOVICTORY', 'WC_RES_WORLD_RELIGION');

-- Theater Squares and what stands in them: 6% from turn 61 to turn 100. Only a rival on the way to a Culture victory builds them.
INSERT INTO AiListTypes (ListType) VALUES ('CIVVIS_LEADER_STAGES');
INSERT INTO AiLists (ListType, LeaderType, System) VALUES ('CIVVIS_LEADER_STAGES', 'TRAIT_LEADER_MAJOR_CIV', 'Districts');
INSERT INTO AiFavoredItems (ListType, Item, Favored)
SELECT 'CIVVIS_LEADER_STAGES', DistrictType, 0 FROM Districts
WHERE DistrictType IN ('DISTRICT_THEATER') OR DistrictType IN
(SELECT CivUniqueDistrictType FROM DistrictReplaces WHERE ReplacesDistrictType IN ('DISTRICT_THEATER'));
