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
-- attaching anything. Only match Firaxis's three Ancient AI rows.
CREATE TEMP TABLE CivvisAncientUnits AS
SELECT Unit, MinDifficulty FROM MajorStartingUnits
WHERE Era = 'ERA_ANCIENT' AND District = 'DISTRICT_CITY_CENTER' AND AiOnly = 1 AND Quantity = 1
AND ((Unit = 'UNIT_WARRIOR' AND NotStartTile = 1 AND MinDifficulty = 'DIFFICULTY_KING'
        AND OnDistrictCreated = 0 AND DifficultyDelta = 1)
    OR (Unit = 'UNIT_BUILDER' AND NotStartTile = 0 AND MinDifficulty = 'DIFFICULTY_KING'
        AND OnDistrictCreated = 1 AND DifficultyDelta = 0.5)
    OR (Unit = 'UNIT_SETTLER' AND NotStartTile = 0 AND MinDifficulty = 'DIFFICULTY_EMPEROR'
        AND OnDistrictCreated = 1 AND DifficultyDelta = 0.5));

CREATE TEMP TABLE CivvisMajorEffects AS
SELECT ModifierId FROM TraitModifiers
WHERE TraitType = 'TRAIT_LEADER_MAJOR_CIV'
AND EXISTS (SELECT 1 FROM Modifiers
    WHERE Modifiers.ModifierId = 'CIVVIS_HANDICAP_0_' || TraitModifiers.ModifierId);

INSERT INTO GlobalParameters (Name, Value)
SELECT 'CIVVIS_EXACT_OPENING', '1'
WHERE (SELECT COUNT(DISTINCT Unit) FROM CivvisAncientUnits) = 3
AND (SELECT COUNT(*) FROM MajorStartingUnits WHERE Era = 'ERA_ANCIENT' AND AiOnly = 1) = 3
AND (SELECT COUNT(*) FROM CivvisMajorEffects
     WHERE ModifierId NOT IN ('HIGH_DIFFICULTY_FREE_TECH_BOOSTS', 'HIGH_DIFFICULTY_FREE_CIVIC_BOOSTS')) = 7;

DELETE FROM TraitModifiers
WHERE TraitType = 'TRAIT_LEADER_MAJOR_CIV' AND ModifierId IN (SELECT ModifierId FROM CivvisMajorEffects)
AND EXISTS (SELECT 1 FROM GlobalParameters WHERE Name = 'CIVVIS_EXACT_OPENING');

DELETE FROM MajorStartingUnits
WHERE Era = 'ERA_ANCIENT' AND District = 'DISTRICT_CITY_CENTER' AND AiOnly = 1
AND EXISTS (SELECT 1 FROM CivvisAncientUnits u
    WHERE u.Unit = MajorStartingUnits.Unit AND u.MinDifficulty = MajorStartingUnits.MinDifficulty)
AND EXISTS (SELECT 1 FROM GlobalParameters WHERE Name = 'CIVVIS_EXACT_OPENING');

DROP TABLE CivvisMajorEffects;
DROP TABLE CivvisAncientUnits;
