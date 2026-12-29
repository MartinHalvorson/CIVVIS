-- Loaded under Gathering Storm after CivvisVotes.sql and overhaul mods
-- (e.g. Better Balanced Game, Real Era Stop) that delete rows from
-- Resolutions without deleting the matching Types entries.
DELETE FROM AiFavoredItems
WHERE ListType = 'CIVVIS_LEADER_VOTES'
  AND Item NOT IN (SELECT ResolutionType FROM Resolutions);
DELETE FROM AiLists
WHERE ListType = 'CIVVIS_LEADER_VOTES'
  AND ListType NOT IN (SELECT ListType FROM AiFavoredItems);
DELETE FROM AiListTypes
WHERE ListType = 'CIVVIS_LEADER_VOTES'
  AND ListType NOT IN (SELECT ListType FROM AiFavoredItems);
