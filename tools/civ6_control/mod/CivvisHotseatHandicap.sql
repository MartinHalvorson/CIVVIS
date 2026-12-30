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
-- Yields and combat XP count one step more. The game pays its AI +8%,
-- +20% and +10% at Prince, +40%, +100% and +50% at Deity. See
-- docs/fidelity/native-difficulty-xp-2026-12-25.json for the combat test.
CREATE TEMP TABLE CivvisHandicapLadder
    (Level INTEGER, Combat INTEGER);
INSERT INTO CivvisHandicapLadder VALUES (0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6);

-- A family is one set of clones. `4` is a level's whole package, for a seat
-- the game gives nothing (a Hot Seat human), Prince's step of yields included.
-- `RAISE_4_TO_5` is only the steps from the level Civ VI already gives its
-- own AI at its row's Difficulty (Prince is 0, Deity 4) up to a higher level:
-- what makes a Deity AI a Lv 9 AI. The game ships no rung past Deity, so the
-- base stops at 4.
CREATE TEMP TABLE CivvisHandicapFamilies
    (Family TEXT, Steps INTEGER, Combat INTEGER);
-- Prince pays the first step of yields, XP and (Standard Rules only)
-- one technology and one civic boost. Deity paid five of each on turn 1.
-- Combat Strength still starts at King.
INSERT INTO CivvisHandicapFamilies
SELECT '' || Level, Level + 1, Combat
FROM CivvisHandicapLadder;
INSERT INTO CivvisHandicapFamilies
SELECT 'RAISE_' || Base.Level || '_TO_' || Top.Level,
    Top.Level - Base.Level, Top.Combat - Base.Combat
FROM CivvisHandicapLadder AS Top JOIN CivvisHandicapLadder AS Base
    ON Base.Level < Top.Level AND Base.Level <= 4;

CREATE TEMP TABLE CivvisHandicapEffects (Family TEXT, StockId TEXT, Amount INTEGER);
-- Read live LinearScaleFromDefaultHandicap (Value = offset, Extra = per-step)
-- from ModifierArguments so overhaul mods (e.g. Harmony in Diversity) that
-- rescale HIGH_DIFFICULTY_* keep exact parity; fall back to Civ VI's stock
-- values only when a table lacks LinearScaleFromDefaultHandicap.
WITH Defaults(Suffix, DefOffset, DefStep) AS (VALUES
    ('SCIENCE_SCALING', 0, 8), ('CULTURE_SCALING', 0, 8), ('FAITH_SCALING', 0, 8),
    ('PRODUCTION_SCALING', 0, 20), ('GOLD_SCALING', 0, 20), ('UNIT_XP_SCALING', 0, 10),
    ('FREE_TECH_BOOSTS', 0, 1), ('FREE_CIVIC_BOOSTS', 0, 1), ('COMBAT_SCALING', -1, 1)),
Scales AS (
    SELECT tm.ModifierId AS StockId,
        CASE WHEN ma.Type = 'LinearScaleFromDefaultHandicap'
             THEN CAST(ma.Value AS INTEGER)
             WHEN ma.Type = 'ARGTYPE_IDENTITY'
             THEN CAST(ma.Value AS INTEGER)
             ELSE d.DefOffset END AS BaseOffset,
        CASE WHEN ma.Type = 'LinearScaleFromDefaultHandicap'
             THEN CAST(ma.Extra AS INTEGER)
             WHEN ma.Type = 'ARGTYPE_IDENTITY'
             THEN 0
             ELSE d.DefStep END AS PerStep
    FROM Defaults AS d
    JOIN TraitModifiers AS tm ON tm.TraitType = 'TRAIT_LEADER_MAJOR_CIV'
        AND tm.ModifierId = 'HIGH_DIFFICULTY_' || d.Suffix
    LEFT JOIN ModifierArguments AS ma ON ma.ModifierId = tm.ModifierId AND ma.Name = 'Amount'
)
INSERT INTO CivvisHandicapEffects
SELECT f.Family, s.StockId,
    CASE WHEN f.Family LIKE 'RAISE_%'
         THEN f.Steps * s.PerStep
         ELSE s.BaseOffset + f.Steps * s.PerStep END
FROM CivvisHandicapFamilies AS f CROSS JOIN Scales AS s;

-- Control and AI fix can both load this file in one game. Exclude already
-- installed effects from all three inserts without masking other SQL errors.
DELETE FROM CivvisHandicapEffects
WHERE EXISTS (SELECT 1 FROM Modifiers
    WHERE ModifierId = 'CIVVIS_HANDICAP_' || Family || '_' || StockId);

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
