-- Clone the enabled stock AI bonus effects but don't put these clones on
-- TRAIT_LEADER_MAJOR_CIV. A gameplay script attaches them to selected seats.
-- The cloned arguments are fixed per level, independent of the lobby rung.
-- Joining TraitModifiers matters: Rise & Fall and Gathering Storm remove the
-- two era boost effects from the trait even though their definitions remain.
CREATE TEMP TABLE CivvisHandicapEffects (Level INTEGER, StockId TEXT, Amount INTEGER);
WITH Levels(Level, Combat) AS (VALUES (1, 0), (2, 1), (3, 2), (4, 4)),
Effects(Suffix, PerLevel) AS (VALUES
    ('SCIENCE_SCALING', 8), ('CULTURE_SCALING', 8), ('FAITH_SCALING', 8),
    ('PRODUCTION_SCALING', 20), ('GOLD_SCALING', 20), ('UNIT_XP_SCALING', 10),
    ('FREE_TECH_BOOSTS', 1), ('FREE_CIVIC_BOOSTS', 1), ('COMBAT_SCALING', 0))
INSERT INTO CivvisHandicapEffects
SELECT Level, ModifierId, CASE WHEN PerLevel = 0 THEN Combat ELSE Level * PerLevel END
FROM Levels CROSS JOIN Effects
JOIN TraitModifiers ON TraitType = 'TRAIT_LEADER_MAJOR_CIV'
    AND ModifierId = 'HIGH_DIFFICULTY_' || Suffix;

-- Settlers and builders arrive in the first city, just like MajorStartingUnits
-- OnDistrictCreated. Use the game's own first-city grants (pantheons).
INSERT INTO CivvisHandicapEffects VALUES
    (1, 'FERTILITY_RITES_BUILDER_MODIFIER', 1),
    (2, 'FERTILITY_RITES_BUILDER_MODIFIER', 1),
    (3, 'FERTILITY_RITES_BUILDER_MODIFIER', 2),
    (4, 'FERTILITY_RITES_BUILDER_MODIFIER', 2),
    (2, 'RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER', 1),
    (3, 'RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER', 1),
    (4, 'RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER', 2);

INSERT INTO Modifiers
    (ModifierId, ModifierType, RunOnce, Permanent, SubjectRequirementSetId)
SELECT 'CIVVIS_HANDICAP_' || Level || '_' || StockId,
    ModifierType, RunOnce, Permanent, SubjectRequirementSetId
FROM CivvisHandicapEffects JOIN Modifiers ON ModifierId = StockId;

INSERT INTO ModifierArguments (ModifierId, Name, Type, Value, Extra, SecondExtra)
SELECT 'CIVVIS_HANDICAP_' || Level || '_' || StockId, Name,
    CASE WHEN Name = 'Amount' THEN 'ARGTYPE_IDENTITY' ELSE Type END,
    CASE WHEN Name = 'Amount' THEN CAST(Amount AS TEXT) ELSE Value END,
    CASE WHEN Name <> 'Amount' THEN Extra END,
    CASE WHEN Name <> 'Amount' THEN SecondExtra END
FROM CivvisHandicapEffects JOIN ModifierArguments ON ModifierId = StockId;

INSERT INTO ModifierStrings (ModifierId, Context, Text)
SELECT 'CIVVIS_HANDICAP_' || Level || '_' || StockId, Context, Text
FROM CivvisHandicapEffects JOIN ModifierStrings ON ModifierId = StockId;

DROP TABLE CivvisHandicapEffects;
