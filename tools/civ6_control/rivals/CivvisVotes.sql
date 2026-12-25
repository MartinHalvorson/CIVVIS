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

-- A settling party leaves home with an escort up to one and a half Warriors weaker than
-- whoever stands near its site. On the road it had to be half a Warrior stronger, or it
-- turned to another site: in recorded games a rival's march was given up or redirected
-- again and again while the site stayed free. Now the road asks what the departure asked.
-- A behavior tree is the same for every computer player, so it is changed only here.
UPDATE TreeData SET DefaultData = CASE DefnId WHEN 0 THEN '-1.5' ELSE '-3' END
WHERE TreeName = 'Settle City Op' AND DefnId IN (0, 1) AND NodeId > 15 AND NodeId IN
(SELECT NodeId FROM BehaviorTreeNodes WHERE TreeName = 'Settle City Op' AND NodeType = 'Operation Change Target');
