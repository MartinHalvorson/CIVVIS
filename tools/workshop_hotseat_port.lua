-- This file belongs to the disposable lab, outside the mod. Only the
-- second, explicitly scripted seat receives it. The person stand-in
-- keeps the regular Hot Seat controller. No changes to slot ownership.
do
	local config = CivvisControlConfig;
	local seat = 1;
	local port, lines, owner = {}, {}, { config = config, seen = {} };
	local engine, answer, previous, stopped;
	local function log(text)
		Automation.Log("CIVVISLAB hotseat " .. text .. "\n");
		Automation.Log("CIVVISLAB .\n");
	end
	local function fail()
		if not stopped then log("failed"); end
		stopped, answer, lines = true, nil, {};
	end
	local function owns(turn)
		return not stopped and GameConfiguration.IsHotseat() == true
			and Game.GetLocalPlayer() == seat and Game.GetCurrentGameTurn() == turn
			and Players[seat] and Players[seat]:IsTurnActive() == true;
	end

	-- Standard planner event list and TSV decoder
	port.discards = discards;
	local function receive(kind, payload, line)
		if stopped or kind == "await" or payload.terminal_snapshot then return; end
		if kind == "agent_error" then fail(); return; end
		if kind == "seat" then
			assert(payload.local_player == seat and GameConfiguration.IsHotseat() == true);
			log("seat " .. line);
		end
		if kind == "orders" then log("orders " .. line); end
		if unread[kind] then return; end
		if kind == "tiles" or kind == "state" then assert(owns(payload.turn)); end
		lines[#lines + 1] = line;
		local w = { events = lines };
		-- Check the seat's actual view
		if kind ~= "state" then return; end
		local turn, frame = payload.turn, payload.frame or 0;
		if previous then
			assert((turn == previous.turn and frame > previous.frame)
				or (turn == previous.turn + 1 and frame == 0));
		else
			assert(turn == FIRST_TURN and frame == 0);
		end
		previous = { turn = turn, frame = frame };
		if not engine then
			CivvisPlanner = nil;
			include("CivvisPlanner");
			assert(CivvisPlanner.module == "MODULE_SHA");
			engine = CivvisPlanner.new(seat);
			log("loaded " .. CivvisPlanner.module);
		end
		lines[0] = string.format('{"seat":%d,"turn":%d,"frame":%d,"plan":"workshop:jack","format":"tsv","table":"jack:me"}',
			seat, turn, frame);
		lines[#lines + 1] = "";
		local request = { input = table.concat(lines, "\n", 0), turn = turn, frame = frame, open = { seat = seat } };
		lines = {};
		-- Synchronous in this short unattended experiment. The Workshop
		-- scheduler and its Single Player handoff do not run in Hot Seat.
		local result = engine:decide(request.input);
		-- Record the exact request and response
		assert(owns(turn));
		owner.government = type(payload.government) == "string" and payload.government ~= "" and payload.government or nil;
		if owner.government then owner.seen[owner.government] = true; end
		request.rows = decode(result, request, owner);
		request.input = nil;
		answer = request;
	end
	function port.emit(...)
		if not pcall(receive, ...) then fail(); end
	end
	function port.whole() return false; end
	function port.closing() return stopped; end
	function port.costly() return false; end
	-- Single Player asks for a smaller later look here. The rehearsal's planner answers in full.
	function port.learns() end
	function port.ready(turn, frame)
		if answer and turn == answer.turn and frame == answer.frame and owns(turn) then return #answer.rows; end
	end
	function port.rows(turn, frame)
		if port.ready(turn, frame) then
			log("read " .. turn .. " " .. frame);
			return answer.rows;
		end
		fail();
		return {};
	end

	assert(config.Hotseat == true and config.HotseatSeat == seat and config.CivvisDecides == true);
	assert(config.SoloSeat ~= true and not config.RequireHarness and not config.SoloSeats);
	assert(config.ExportState == true and config.RunTag == "embedded-p1");
	Events.LocalPlayerTurnEnd.Add(function() answer = nil; end);
	CivvisPracticePort = port;
	config.SoloEmbedded = true;
	log("installed");
end
