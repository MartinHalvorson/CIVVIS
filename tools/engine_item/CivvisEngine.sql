-- Civ VI looks its game core library up here (DLC/Expansion2/Config/Expansion2_Config.xml
-- fills the row the same way). Ours starts the CIVVIS engine and hands everything through
-- to the game's own library (gamecore.rs). A row another mod has changed is left alone:
-- that mod needs its library more than this one does, for the CIVVIS app can still be opened.
UPDATE GameCores
SET PackageId = '5b0c1f6e-3a0d-4c55-9d5b-7a1f0c6f2e94', DllPrefix = 'CivvisGameCore'
WHERE GameCore = 'Expansion2' AND DllPrefix = 'GameCore_XP2';
