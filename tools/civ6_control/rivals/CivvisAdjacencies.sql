-- One marker instead of a long list of exceptions. Plays exactly the same.
--
-- ExcludedAdjacencies says which traits rule a district bonus out. For every bonus of
-- every district on the map the game core compares that bonus with the WHOLE list, by
-- name, again after each order. Civ VI ships 16 rows. Better Balanced Game gives a bonus
-- to one civilization by naming traits of all others, 533 rows in all: on turn 145 with
-- nine rivals 46% of the core's working time went into that search (macOS `sample`,
-- 131 looks, 2026-12-31).
--
-- So each bonus with several rows gets one hidden trait, held by exactly the leaders
-- that the rows ruled out, and that one row. Left as they are:
--   * rows that rule out a civilization without a leader of its own (the barbarians), or
--     with one who leads another civilization too: the marker sits on the leader, because
--     Civ VI's screens skip a leader's hidden traits but not a civilization's;
--   * rows that rule out a city-state: its panel shows every trait of its leader.
CREATE TEMP TABLE CivvisOwnLeaders AS
    SELECT Pair.CivilizationType, Pair.LeaderType FROM CivilizationLeaders AS Pair
    JOIN Civilizations AS Civ ON Civ.CivilizationType = Pair.CivilizationType
    WHERE Civ.StartingCivilizationLevelType = 'CIVILIZATION_LEVEL_FULL_CIV'
    AND (SELECT COUNT(*) FROM CivilizationLeaders AS Led WHERE Led.LeaderType = Pair.LeaderType) = 1;
-- Who holds a trait, through the civilization or as a leader. Unknown to the marker: NULL.
CREATE TEMP TABLE CivvisTraitHolders AS
    SELECT Has.TraitType, Own.LeaderType FROM CivilizationTraits AS Has
    LEFT JOIN CivilizationLeaders AS Pair ON Pair.CivilizationType = Has.CivilizationType
    LEFT JOIN CivvisOwnLeaders AS Own
        ON Own.CivilizationType = Pair.CivilizationType AND Own.LeaderType = Pair.LeaderType
    UNION
    SELECT Has.TraitType, Own.LeaderType FROM LeaderTraits AS Has
    LEFT JOIN CivvisOwnLeaders AS Own ON Own.LeaderType = Has.LeaderType;
CREATE TEMP TABLE CivvisReplacedRows AS
    SELECT TraitType, YieldChangeId FROM ExcludedAdjacencies
    WHERE TraitType IN (SELECT TraitType FROM CivvisTraitHolders)
    AND TraitType NOT IN (SELECT TraitType FROM CivvisTraitHolders WHERE LeaderType IS NULL);
CREATE TEMP TABLE CivvisMarkers AS
    SELECT YieldChangeId, 'TRAIT_CIVVIS_WITHOUT_' || YieldChangeId AS TraitType
    FROM CivvisReplacedRows GROUP BY YieldChangeId HAVING COUNT(*) > 1;

-- OR IGNORE: the same step can run twice, from a download and from a test copy beside it.
INSERT OR IGNORE INTO Types (Type, Kind) SELECT TraitType, 'KIND_TRAIT' FROM CivvisMarkers;
INSERT OR IGNORE INTO Traits (TraitType, InternalOnly) SELECT TraitType, 1 FROM CivvisMarkers;
INSERT OR IGNORE INTO LeaderTraits (LeaderType, TraitType)
    SELECT DISTINCT Holder.LeaderType, Marker.TraitType FROM CivvisMarkers AS Marker
    JOIN CivvisReplacedRows AS Was ON Was.YieldChangeId = Marker.YieldChangeId
    JOIN CivvisTraitHolders AS Holder ON Holder.TraitType = Was.TraitType;
DELETE FROM ExcludedAdjacencies WHERE EXISTS (
    SELECT 1 FROM CivvisReplacedRows AS Was JOIN CivvisMarkers AS Marker
        ON Marker.YieldChangeId = Was.YieldChangeId
    WHERE Was.TraitType = ExcludedAdjacencies.TraitType
    AND Was.YieldChangeId = ExcludedAdjacencies.YieldChangeId);
INSERT INTO ExcludedAdjacencies (TraitType, YieldChangeId)
    SELECT TraitType, YieldChangeId FROM CivvisMarkers;

DROP TABLE CivvisMarkers;
DROP TABLE CivvisReplacedRows;
DROP TABLE CivvisTraitHolders;
DROP TABLE CivvisOwnLeaders;
