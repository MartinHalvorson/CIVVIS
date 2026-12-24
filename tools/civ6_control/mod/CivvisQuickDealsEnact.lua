-- Gameplay-side enactor for accepted CIVVIS offers in wltk's optional Quick
-- Deals mod (person-facing Hot Seat installs only; install.py).
--
-- CIVVIS seats are Hot Seat human slots, so UI-side DealManager.SendWorkingDeal
-- queues proposals for the other seat's turn instead of enacting immediately.
-- DealManager.EnactWorkingDeal is exposed only in GameplayScript contexts and
-- runs the engine's own Deal::Validate() and Deal::Enact() on the shared
-- outgoing working deal. This script grants nothing and modifies no items: it
-- only validates that the outgoing working deal matches the exact CIVVIS quote
-- the human just accepted, and calls DealManager.EnactWorkingDeal(pid, other).
local cfg = CivvisControlConfig or {};

-- Nothing at top level may raise: a gameplay script that throws during load
-- stops silently on this build without exposing its handler.
local hotseat = nil;
pcall(function()
	if GameConfiguration ~= nil and GameConfiguration.IsHotseat ~= nil then
		hotseat = GameConfiguration.IsHotseat();
	end
end);
if hotseat == false then return; end

pcall(function() include("CivvisQuickDealsTerms"); end);

local function read(fn, default)
	local ok, value = pcall(fn);
	if ok and value ~= nil then return value; end
	return default;
end

local function listed(list, id)
	for _, seat in ipairs(list or {}) do
		if tonumber(seat) == id then return true; end
	end
	return false;
end

local function active(pid)
	return cfg.Hotseat == true
		and read(function() return Game.GetLocalPlayer(); end, -1) == pid
		and listed(cfg.HotseatHumanSeats, pid)
		and not listed(cfg.HotseatStubSeats, pid)
		and (not cfg.RequireHarness or read(function()
			return ExposedMembers.CivvisQuickDealsLive(cfg.HarnessRun);
		end, false) == true);
end

local function civvis(pid)
	if not listed(cfg.HotseatSeats, pid) then return false; end
	local player = Players ~= nil and Players[pid] or nil;
	if player ~= nil and type(player.IsHuman) == "function" then
		local ok, human = pcall(function() return player:IsHuman(); end);
		if ok and human == false then return false; end
	end
	return true;
end

local function eligible(pid, other)
	if pid == other or Players == nil then return false; end
	local me, them = Players[pid], Players[other];
	if me == nil or them == nil then return false; end
	if not read(function() return me:IsAlive() and me:IsMajor(); end, false) then return false; end
	if not read(function() return them:IsAlive() and them:IsMajor(); end, false) then return false; end
	return read(function()
		local dip = me:GetDiplomacy();
		return dip ~= nil and dip:HasMet(other) and not dip:IsAtWarWith(other);
	end, false) == true;
end

local function enact(pid, other, expectedKey)
	if type(pid) ~= "number" or type(other) ~= "number" then return false, "bad_player"; end
	if type(expectedKey) ~= "string" or expectedKey == "" then return false, "bad_key"; end
	if CivvisQuickDealsTerms == nil or DealManager == nil
			or type(DealManager.EnactWorkingDeal) ~= "function" then
		return false, "unavailable";
	end
	if not active(pid) then return false, "inactive"; end
	if not civvis(other) then return false, "not_civvis"; end
	if not eligible(pid, other) then return false, "ineligible"; end
	if read(function()
		return DealManager.HasPendingDeal(pid, other) or DealManager.HasPendingDeal(other, pid);
	end, true) then
		return false, "pending_deal";
	end
	local outgoing = read(function() return DealDirection.OUTGOING; end, 0);
	local validResult = read(function() return DealValidationResult.VALID; end, 1);
	local deal = read(function() return DealManager.GetWorkingDeal(outgoing, pid, other); end, nil);
	if deal == nil or read(function() return deal:GetItemCount(); end, 0) <= 0 then
		return false, "empty_deal";
	end
	local actualKey = read(function() return CivvisQuickDealsTerms.key(deal); end, nil);
	if actualKey == nil or actualKey ~= expectedKey then return false, "key_mismatch"; end
	if read(function() return CivvisQuickDealsTerms.favorPrice(deal, pid, other); end, false) ~= true then
		return false, "favor_floor";
	end
	local checked = read(function()
		local res = deal:Validate();
		return res == validResult and deal:IsValid() == true;
	end, false);
	if not checked then return false, "invalid_deal"; end
	local ok, result = pcall(function() return DealManager.EnactWorkingDeal(pid, other); end);
	if not ok then return false, tostring(result); end
	if result ~= validResult then return false, "refused:" .. tostring(result); end
	return true, result;
end

pcall(function()
	if ExposedMembers ~= nil then
		ExposedMembers.CivvisQuickDealsEnact = enact;
	end
end);
print("CivvisQuickDealsEnact: ready");
