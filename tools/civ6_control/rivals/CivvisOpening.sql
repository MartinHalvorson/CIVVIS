-- Loaded only for an explicit AI level, after CivvisBonuses.sql has
-- copied the enabled trait effects (the expansions remove the boosts).
-- Single Player overwrites all player difficulties at launch. Move the
-- shared major AI package to the gameplay script for this game only.
-- The script reattaches the original effects to ordinary computer seats
-- and selects the fixed effects for the CIVVIS ones. Keep the human
-- modifiers, loyalty rules, city-states, and every basic start intact.
--
-- If a rules mod has replaced the opening or disabled an effect, leave
-- its rules alone. The gameplay script also checks this marker before
-- attaching anything. Base/Assets/Gameplay/Data/Eras.xml gives the same
-- three AI rows in every playable start era. Expansions change some of
-- the military units. Keep the enabled unit for the selected era.
-- Units that come with another district are no part of the opening:
-- RomanHoliday's AI Rework gives its computer players some with a Spaceport.
CREATE TEMP TABLE CivvisStarts AS
SELECT Era, MAX(CASE WHEN NotStartTile = 1 THEN Unit END) AS Military
FROM MajorStartingUnits
WHERE District = 'DISTRICT_CITY_CENTER' AND AiOnly = 1 AND Quantity = 1
AND ((NotStartTile = 1 AND MinDifficulty = 'DIFFICULTY_KING'
        AND OnDistrictCreated = 0 AND DifficultyDelta = 1 AND (
            (Era = 'ERA_ANCIENT' AND Unit = 'UNIT_WARRIOR')
            OR (Era IN ('ERA_CLASSICAL','ERA_MEDIEVAL') AND Unit = 'UNIT_SPEARMAN')
            OR (Era = 'ERA_RENAISSANCE' AND Unit = 'UNIT_PIKEMAN')
            OR (Era = 'ERA_INDUSTRIAL' AND Unit IN ('UNIT_PIKEMAN','UNIT_PIKE_AND_SHOT'))
            OR (Era = 'ERA_MODERN' AND Unit = 'UNIT_RANGER')
            OR (Era IN ('ERA_ATOMIC','ERA_INFORMATION') AND Unit IN ('UNIT_INFANTRY','UNIT_AT_CREW'))))
    OR (Unit = 'UNIT_BUILDER' AND NotStartTile = 0 AND MinDifficulty = 'DIFFICULTY_KING'
        AND OnDistrictCreated = 1 AND DifficultyDelta = 0.5)
    OR (Unit = 'UNIT_SETTLER' AND NotStartTile = 0 AND MinDifficulty = 'DIFFICULTY_EMPEROR'
        AND OnDistrictCreated = 1 AND DifficultyDelta = 0.5))
GROUP BY Era
HAVING COUNT(DISTINCT Unit) = 3 AND SUM(NotStartTile) = 1
AND (SELECT COUNT(*) FROM MajorStartingUnits u WHERE u.Era = MajorStartingUnits.Era AND u.AiOnly = 1
    AND u.District = 'DISTRICT_CITY_CENTER') = 3;

CREATE TEMP TABLE CivvisMajorEffects AS
SELECT ModifierId FROM TraitModifiers
WHERE TraitType = 'TRAIT_LEADER_MAJOR_CIV'
AND EXISTS (SELECT 1 FROM Modifiers
    WHERE Modifiers.ModifierId = 'CIVVIS_HANDICAP_0_' || TraitModifiers.ModifierId);

INSERT INTO GlobalParameters (Name, Value)
SELECT 'CIVVIS_EXACT_OPENING', '1'
WHERE (SELECT COUNT(*) FROM CivvisStarts) = 8
AND (SELECT COUNT(*) FROM CivvisMajorEffects
     WHERE ModifierId NOT IN ('HIGH_DIFFICULTY_FREE_TECH_BOOSTS', 'HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS')) = 7;

DELETE FROM TraitModifiers
WHERE TraitType = 'TRAIT_LEADER_MAJOR_CIV' AND ModifierId IN (SELECT ModifierId FROM CivvisMajorEffects)
AND EXISTS (SELECT 1 FROM GlobalParameters WHERE Name = 'CIVVIS_EXACT_OPENING');

INSERT INTO GlobalParameters (Name, Value)
SELECT 'CIVVIS_OPENING_' || Era, Military FROM CivvisStarts
WHERE EXISTS (SELECT 1 FROM GlobalParameters WHERE Name = 'CIVVIS_EXACT_OPENING');

DELETE FROM MajorStartingUnits
WHERE AiOnly = 1 AND District = 'DISTRICT_CITY_CENTER' AND Era IN (SELECT Era FROM CivvisStarts)
AND EXISTS (SELECT 1 FROM GlobalParameters WHERE Name = 'CIVVIS_EXACT_OPENING');

DROP TABLE CivvisMajorEffects;
DROP TABLE CivvisStarts;
