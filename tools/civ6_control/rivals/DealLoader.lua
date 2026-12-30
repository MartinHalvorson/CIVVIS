-- The game's trade screen ends with a line that takes DealScreen.lua in (DiplomacyDealView.lua:3229). A mod's own copy of the
-- screen may lack it: Better Deal Window has `--include("DiplomacyDealView_", true);`. Every copy starts by taking in
-- Civ6Common and, through ToolTipHelper.lua:1341, this file. Nothing is defined yet then, so ours follows once the game is up:
-- at LoadScreenClose, because LoadGameViewStateDone is over before this screen can listen.
if ContextPtr and ContextPtr:GetID() == "DiplomacyDealView" and not CivvisRivalsDealLoader then
    CivvisRivalsDealLoader = true
    Events.LoadScreenClose.Add(function() include("DiplomacyDealView_CivvisRivals") end)
end
