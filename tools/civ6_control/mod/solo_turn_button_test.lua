-- While a CIVVIS rival plays, Civ VI's End Turn button says what it says in the base
-- game (`quietButton`, CivvisSoloMark.lua). Run from the repository root:
--   lua5.1 tools/civ6_control/mod/solo_turn_button_test.lua
local f = assert(io.open("tools/civ6_control/mod/CivvisSoloMark.lua"));
local source = f:read("*a"); f:close();
local from = assert(source:find("local function quietButton(open)", 1, true));
local _, to = source:find("\nend\n", from, true);
local body = source:sub(from, to) .. "\nreturn quietButton;";

local NAMED, WAIT = "WAITING FOR JOHN C...", "PLEASE WAIT";
local WAIT_TIP = "Other players are taking their turns, please wait...";
local function world(change)
	local w = { ["local"] = 0, active = false, alive = true, multiplayer = false, writes = 0 };
	for k, v in pairs(change or {}) do w[k] = v; end
	local function control(text, tip)
		local c = { text = text, tip = tip };
		function c:GetText() return self.text; end
		function c:SetText(t) self.text = t; w.writes = w.writes + 1; end
		function c:GetToolTipString() return self.tip; end
		function c:SetToolTipString(t) self.tip = t; w.tips = (w.tips or 0) + 1; end
		return c;
	end
	w.label = control(w.says or NAMED, "WAITING FOR JOHN CURTIN");
	w.button = control(nil, "Waiting for players[NEWLINE](John Curtin) ");
	local controls = { ["/InGame/ActionPanel/EndTurnText"] = w.label, ["/InGame/ActionPanel/EndTurnButton"] = w.button };
	if w.replaced then controls = {}; end
	local env = {
		type = type,
		GameConfiguration = { IsAnyMultiplayer = function() return w.multiplayer; end },
		Game = { GetLocalPlayer = function() return w["local"]; end },
		Players = { [0] = { IsAlive = function() return w.alive; end, IsTurnActive = function() return w.active; end } },
		ContextPtr = { LookUpControl = function(_, path) return controls[path]; end },
		Locale = { Lookup = function(tag)
			return assert(({ LOC_ACTION_PANEL_PLEASE_WAIT = WAIT, LOC_ACTION_PANEL_PLEASE_WAIT_TOOLTIP = WAIT_TIP })[tag], tag);
		end },
		home = function() return w.home; end,
	};
	local chunk = assert(loadstring(body, "quietButton"));
	setfenv(chunk, env);
	w.quiet = chunk();
	return w;
end
local open = { seat = 4, person = 0 };
local function kept(w, why) assert(w.label.text == (w.says or NAMED) and w.writes == 0, why); end

local w = world();
w.quiet(open);
assert(w.label.text == WAIT and w.label.tip == nil, "the button names nobody");
assert(w.button.tip == WAIT_TIP, "nor does its tooltip");
w.quiet(open);
assert(w.writes == 1, "it is written once, not every frame");
w.label.text = NAMED;
w.quiet(open);
assert(w.label.text == WAIT, "and again when the panel is drawn again");

-- The stock panel can put PLEASE WAIT back after truncating a name
-- without clearing the label tooltip. A mod may redraw just the button.
w = world({ says = WAIT });
w.quiet(open);
assert(w.label.tip == nil and w.button.tip == WAIT_TIP and w.writes == 0, "stale tooltips on PLEASE WAIT");
w.quiet(open);
assert(w.tips == 2, "no writes on a clean frame");
w.button.tip = "Waiting (John Curtin)";
w.quiet(open);
assert(w.button.tip == WAIT_TIP and w.tips == 3, "button tooltip alone");
w.label.tip = NAMED;
w.quiet(open);
assert(w.label.tip == nil and w.tips == 4, "label tooltip alone");

w = world({ home = 0 });
w.quiet(nil);
assert(w.label.text == WAIT, "between two rivals' turns as well");

w = world({ active = true, says = "NEXT TURN" });
w.quiet(open);
kept(w, "the person's own turn is the panel's");
w = world({ multiplayer = true });
w.quiet(open);
kept(w, "real people are named: a Hot Seat or network game");
w = world({ ["local"] = 4 });
w.quiet(open);
kept(w, "not while a rival is the local player");
w = world({ alive = false });
w.quiet(open);
kept(w, "a defeated person's button is the panel's");
w = world();
w.quiet(nil);
kept(w, "no person yet, while a game loads");
w = world({ replaced = true });
w.quiet(open);
kept(w, "a Mod's own panel without these controls");
print("solo_turn_button_test: ok");
