-- The end of CivvisSolo.sql: Civ VI's own AI makes no plans for a seat the CIVVIS engine plays.
--
-- That file takes away the plans it finds when it loads (950). RomanHoliday's AI Rework 5 adds
-- seven kinds later (1092 to 1094), three of them to settle a new city, the kind that stopped
-- the game core. So take away what has come since, once the other mods have loaded.
INSERT INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_PLANS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'AiOperationTypes')
AND EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS')
AND Item NOT IN (SELECT Item FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS');
INSERT INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_WARS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'PerWarOperationTypes')
AND EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS')
AND Item NOT IN (SELECT Item FROM AiFavoredItems WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS');
