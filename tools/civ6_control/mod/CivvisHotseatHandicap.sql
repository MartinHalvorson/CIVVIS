-- Clone the enabled stock AI bonus effects but don't put these clones on
-- TRAIT_LEADER_MAJOR_CIV. A gameplay script attaches them to selected seats.
-- The cloned arguments are fixed per level, independent of the lobby rung.
-- Joining TraitModifiers matters: Rise & Fall and Gathering Storm remove the
-- two era boost effects from the trait even though their definitions remain.
--
-- The scale of cheating: a level is that many steps of the AI bonuses over
-- Prince. 1 to 4 are King to Deity as the game ships them. 5 and 6 are Lv 9
-- and Lv 10, the two steps past Deity the game has no difficulty for: each
-- shipped per-step amount carried on (data/cheat_scale.json holds the same
-- numbers for the simulator; HandicapSQLTest holds this file to both).
-- Yields alone count one step more: the game pays its AI +8% and +20% at
-- Prince already, and +40% and +100% at Deity
-- (docs/fidelity/native-difficulty-yields-2026-12-24.json).
CREATE TEMP TABLE CivvisHandicapLadder
    (Level INTEGER, Combat INTEGER, Builders INTEGER, Settlers INTEGER);
INSERT INTO CivvisHandicapLadder VALUES
    (0, 0, 0, 0), (1, 1, 1, 0), (2, 2, 1, 1), (3, 3, 2, 1), (4, 4, 2, 2),
    (5, 5, 3, 2), (6, 6, 3, 3);

-- A family is one set of clones. `4` is a level's whole package, for a seat
-- the game gives nothing (a Hot Seat human), Prince's step of yields included.
-- `RAISE_4_TO_5` is only the steps from the level Civ VI already gives its
-- own AI at its row's Difficulty (Prince is 0, Deity 4) up to a higher level:
-- what makes a Deity AI a Lv 9 AI. The game ships no rung past Deity, so the
-- base stops at 4.
CREATE TEMP TABLE CivvisHandicapFamilies
    (Family TEXT, YieldSteps INTEGER, Steps INTEGER, Combat INTEGER, Builders INTEGER, Settlers INTEGER);
-- `0` is what the game pays its AI at Prince, one step of yields and nothing
-- else: only a Single Player seat that is to match such an AI takes it.
INSERT INTO CivvisHandicapFamilies
SELECT '' || Level, Level + 1, Level, Combat, Builders, Settlers
FROM CivvisHandicapLadder;
INSERT INTO CivvisHandicapFamilies
SELECT 'RAISE_' || Base.Level || '_TO_' || Top.Level,
    Top.Level - Base.Level, Top.Level - Base.Level, Top.Combat - Base.Combat,
    Top.Builders - Base.Builders, Top.Settlers - Base.Settlers
FROM CivvisHandicapLadder AS Top JOIN CivvisHandicapLadder AS Base
    ON Base.Level < Top.Level AND Base.Level <= 4;

CREATE TEMP TABLE CivvisHandicapEffects (Family TEXT, StockId TEXT, Amount INTEGER);
WITH Effects(Suffix, PerYieldStep, PerStep) AS (VALUES
    ('SCIENCE_SCALING', 8, 0), ('CULTURE_SCALING', 8, 0), ('FAITH_SCALING', 8, 0),
    ('PRODUCTION_SCALING', 20, 0), ('GOLD_SCALING', 20, 0), ('UNIT_XP_SCALING', 0, 10),
    ('FREE_TECH_BOOSTS', 0, 1), ('FREE_CIVIC_BOOSTS', 0, 1), ('COMBAT_SCALING', 0, 0))
INSERT INTO CivvisHandicapEffects
SELECT Family, ModifierId, CASE WHEN PerYieldStep = 0 AND PerStep = 0 THEN Combat
    ELSE YieldSteps * PerYieldStep + Steps * PerStep END
FROM CivvisHandicapFamilies CROSS JOIN Effects
JOIN TraitModifiers ON TraitType = 'TRAIT_LEADER_MAJOR_CIV'
    AND ModifierId = 'HIGH_DIFFICULTY_' || Suffix;

-- Settlers and builders arrive in the first city, just like MajorStartingUnits
-- OnDistrictCreated. Use the game's own first-city grants (pantheons). A
-- family that adds none of a unit has no clone for it.
INSERT INTO CivvisHandicapEffects
SELECT Family, 'FERTILITY_RITES_BUILDER_MODIFIER', Builders
FROM CivvisHandicapFamilies WHERE Builders > 0;
INSERT INTO CivvisHandicapEffects
SELECT Family, 'RELIGIOUS_SETTLEMENTS_SETTLER_MODIFIER', Settlers
FROM CivvisHandicapFamilies WHERE Settlers > 0;

INSERT INTO Modifiers
    (ModifierId, ModifierType, RunOnce, Permanent, SubjectRequirementSetId)
SELECT 'CIVVIS_HANDICAP_' || Family || '_' || StockId,
    ModifierType, RunOnce, Permanent, SubjectRequirementSetId
FROM CivvisHandicapEffects JOIN Modifiers ON ModifierId = StockId;

INSERT INTO ModifierArguments (ModifierId, Name, Type, Value, Extra, SecondExtra)
SELECT 'CIVVIS_HANDICAP_' || Family || '_' || StockId, Name,
    CASE WHEN Name = 'Amount' THEN 'ARGTYPE_IDENTITY' ELSE Type END,
    CASE WHEN Name = 'Amount' THEN CAST(Amount AS TEXT) ELSE Value END,
    CASE WHEN Name <> 'Amount' THEN Extra END,
    CASE WHEN Name <> 'Amount' THEN SecondExtra END
FROM CivvisHandicapEffects JOIN ModifierArguments ON ModifierId = StockId;

INSERT INTO ModifierStrings (ModifierId, Context, Text)
SELECT 'CIVVIS_HANDICAP_' || Family || '_' || StockId, Context, Text
FROM CivvisHandicapEffects JOIN ModifierStrings ON ModifierId = StockId;

DROP TABLE CivvisHandicapEffects;
DROP TABLE CivvisHandicapFamilies;
DROP TABLE CivvisHandicapLadder;
