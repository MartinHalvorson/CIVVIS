-- Only the Workshop package carrying a verified planner includes this file.
-- The app keeps its existing transport. Otherwise the Mark context owns one
-- code image and a separate, lazily constructed engine for each assigned seat.
-- The agents call the same order dispatcher in either case. The gameplay
-- context never runs a planner, and the planner never receives game objects.
-- Ships in one file with CivvisSoloLive.lua
do
	local X = ExposedMembers;
	X.CivvisRivalsAppLane, X.CivvisRivalsTactics = nil, nil;
	-- A save can be loaded from inside a game, and Civ VI keeps ExposedMembers. Should
	-- the game before still have its planner, it lets go of it here.
	local before = X.CivvisSoloPlanner;
	if type(before) == "table" and before.leave then pcall(before.leave); end
	X.CivvisSoloPlanner, X.CivvisRivalsEngine = nil, nil;

	local function diagnostic(reason, state)
		X.CivvisRivalsEngine = state or reason;
		-- Keep board data and errors that might quote it off the player's log.
		pcall(function() Automation.Log("CIVVIS_SOLO embedded " .. reason .. "\n"); end);
	end

	-- The planner has no reader for these. Whatever it is sent stays in its
	-- journal to the end of the game, in memory and in every search of it.
	-- test_workshop_planner_events.py fails when a reader asks for one.
	local unread = {};
	for kind in ([[actions await blocked build_hint builder_naval_land_clear
			clan_dispersed clan_treated combat_frame controller_clock controller_wake
			cultist_dissent deal_action_names deal_probe debug_api dismissed
			end_turn_retry_deferred end_turn_settle_hold end_turn_wait
			escort_cap_unresolved export_timing founding_hold hero operation_refused
			orders orders_queue parking_readiness policy_deck_readback
			policy_deck_request pulse_tick queue_move_departure_released
			queue_move_departure_wait queued_paths replan_frame residual
			residual_unblock secret_society settler_barbarian_combat_capture_hold
			soothsayer_disaster soothsayer_sacrifice stall_probe tiles_delta
			tiles_done turn turn_retry_settled vampire_castle wc_ballot_context
			wc_ballot_hooked wc_ballot_verdict wc_outcome zombie_defense zombie_project]]):gmatch("%S+") do
		unread[kind] = true;
	end
	-- Events that prove the open seat is actively scanning the map or executing
	-- orders (excluding periodic heartbeats such as pulse_tick and stall_probe).
	local progressKinds = {};
	for kind in ([[combat_frame order order_failed order_verified orders
			orders_queue replan_frame strike_reserve_released tiles tiles_delta
			tiles_done]]):gmatch("%S+") do
		progressKinds[kind] = true;
	end

	-- Before encoding, keep the dispatch counters that emit handles
	-- locally. Only the barter ledger reads successes back from the
	-- worker's own reply. Keep every buy and every unclassified row.
	local function discards(kind, payload)
		if kind == "order_verified" then
			return payload.order_kind ~= nil and payload.order_kind ~= "buy";
		end
		return unread[kind] and kind ~= "orders" and kind ~= "orders_queue";
	end

	-- A seat counts its turns from the start of the game, and one that starts in a
	-- later era does not begin at turn 1 (CivvisSoloSeat.lua). What is open here,
	-- what was missed and the log go by the game's own turns.
	local function late()
		local start = GameConfiguration.GetStartTurn and tonumber(GameConfiguration.GetStartTurn()) or 1;
		return math.max(0, start - 1);
	end

	-- A complete batch or no answer at all. Match the brain's SQLite rows,
	-- including the per-frame sequence numbers and its government guard.
	local function number(field)
		if field == "" then return nil; end
		assert(field:match("^%-?%d+$"));
		return assert(tonumber(field));
	end
	local function decode(answer, request, owner)
		local turn, frame, count, pos = answer:match("^(%d+)\t(%d+)\t(%d+)\n()");
		count = tonumber(count);
		assert(tonumber(turn) == request.turn and tonumber(frame) == request.frame
			and count and count < 10000);
		local rows = {};
		for i = 1, count do
			local last = assert(answer:find("\n", pos, true));
			local kind, subject, verb, x, y = answer:sub(pos, last - 1):match(
				"^([%w_]+)\t([^\t\r\n]*)\t([^\t\r\n]*)\t([^\t\r\n]*)\t([^\t\r\n]*)$");
			assert(kind);
			pos = last + 1;
			-- Returning to an old government restarts anarchy. While the
			-- host shows a transition, do not redirect it to another one.
			local current = owner.government;
			if kind ~= "government" or (not current and not next(owner.seen))
					or (current and (verb == current or not owner.seen[verb])) then
				rows[#rows + 1] = {
					kind = kind, subject = number(subject), verb = verb ~= "" and verb or nil,
					x = number(x), y = number(y), turn = request.turn, frame = request.frame,
					seq = request.frame * 10000 + #rows, run = owner.config.RunTag
				};
			end
		end
		assert(pos == #answer + 1);
		return rows;
	end

	local function setup()
		if GameConfiguration.IsAnyMultiplayer() or CivvisSoloLineup() == "firaxis" then return; end
		local plans = CivvisControlConfig.SoloDeploymentLanes;
		assert(type(plans) == "table");
		if CivvisSoloLive() then
			-- Use the confirmed Mixed, Split and Strong assignments from
			-- the app for this load. For fixed strategies and the Site
			-- table the game has the exact same name it announced to the app.
			if CivvisControlConfig.SoloNamed == true then
				X.CivvisRivalsAppLane = function(id)
					if X.CivvisSoloPlans then return plans[X.CivvisSoloPlans[id]] or "civvis"; end
					local mode = GameConfiguration.GetValue("CIVVIS_LINEUP");
					if mode == "mixed" or mode == "split" or mode == "strong" then return; end
					local name, assigned = X.CivvisRivalsAgent(id);
					if not assigned then return plans[name]; end
				end
			end
			return;
		end
		-- The game uses its own Lua build. Confirm a thread really can
		-- yield and resume before allowing it to hold anyone's turn.
		local co = coroutine;
		local test = co.create(function() co.yield(); return true; end);
		assert(co.resume(test) and co.status(test) == "suspended");
		local ok, returned = co.resume(test);
		assert(ok and returned == true and co.status(test) == "dead");
		-- A failed include cannot reuse an image left by another load.
		CivvisPlanner = nil;
		include("CivvisPlanner");
		local code = CivvisPlanner;
		assert(type(code) == "table" and code.version == 1 and type(code.new) == "function");

		local workers, bridge, alive, started = {}, {}, true, false;
		local dispatched = false;
		-- Older saves have no setting. Only an explicit opt-in can skip a look.
		local quick = GameConfiguration.GetValue("CIVVIS_QUICK_TURNS");
		local quickTurns = quick == true or quick == 1;
		-- Resolve the saved deal first. Only the worker profile changes.
		local extra = GameConfiguration.GetValue("CIVVIS_LIVE_RULES");
		local liveRules = extra == true or extra == 1;
		local seats = 0;
		local pending, watched, idle, working, executing, frames, progressed = nil, nil, 0, 0, 0, 0, false;
		-- Where a seat's turn goes, in seconds: up to its first board, the
		-- engine, its orders up to the next board, those after its last answer,
		-- and from its end turn to the next player. Only an automated game
		-- keeps the line, and tools/workshop_game.py adds the lines up.
		local times, stage;
		local function account(open, dt)
			if times then
				times[stage] = times[stage] + dt;
				times.frames = times.frames + 1;
			end
			if open == watched then return; end
			if times then
				local t, w = times, workers[watched.seat];
				pcall(function()
					Automation.Log(string.format("CIVVIS_SOLO time seat=%d turn=%d looks=%d board=%.3f thinking=%.3f orders=%.3f last=%.3f closing=%.3f frames=%d work=%d\n",
						watched.seat, watched.turn, t.looks, t.board, t.thinking, t.orders, t.last, t.closing, t.frames,
						w and w.turn == watched.turn and w.spent or 0));
				end);
			end
			times, stage = open and { looks = open.foreseen and 1 or 0, board = 0, thinking = 0, orders = 0, last = 0, closing = 0, frames = 0 }, "board";
		end
		-- ★ A RIVAL PLANS ITS FIRST LOOK WHILE THE PERSON STILL PLAYS. At turn 88
		-- of a Large game with nine rivals the first looks took 11 of a round's
		-- 28 seconds, and all of it stood between the person and their next turn.
		-- So a seat is read and planned ahead a few milliseconds a draw (`ahead`
		-- below), in the person's turn and while another seat's orders run. When
		-- its own turn opens, its agent compares what the plan rests on
		-- (CivvisSoloSeat.lua, `foresaw`). If that stands, the orders go out at
		-- once. If not, the engine takes the plan back and answers as if it had
		-- never made one (src/bin/civvis_orders/session/ahead.rs).
		--
		-- How far ahead the seats get depends on the computer and on how long the
		-- person plays. So a game no longer plays move for move the same on two
		-- computers; it plays as well.
		--
		-- `foresight` is the plan at work, one at a time: an engine that has begun
		-- one has to finish it. `scout` is the seat whose board is being read.
		local foresight, scout, order = nil, nil, {};
		local function live()
			return alive and X.CivvisSoloPlanner == bridge;
		end
		local function drop()
			alive, pending, foresight, scout = false, nil, nil, nil;
			for _, w in pairs(workers) do
				w.engine, w.events, w.answer, w.ahead = nil, {}, nil, nil;
			end
			-- No engine takes the tables that `foresee` set aside any more.
			if code and code.release then code.release(); end
		end
		-- This interface is over. One listener or port of it that is still held holds
		-- all of it, and the planner's code alone takes 100 MB.
		function bridge.leave()
			drop();
			code, CivvisPlanner = nil, nil;
		end
		local function stop(reason)
			if not live() then return; end
			drop();
			-- The current seat already has the human mark. Let the usual
			-- press/release handshake finish it. Leave future seats unmarked,
			-- so Firaxis and the Workshop priorities take over on their turns.
			X.CivvisAiFixRest, X.CivvisRivalsTactics = nil, nil;
			if reason then
				diagnostic(reason);
				local open = X.CivvisSoloOpen;
				if open and not open.close then pcall(X.CivvisSoloClose, open.seat, "planner"); end
			end
		end

		-- Do not suppress Firaxis plans or Workshop priorities for a
		-- reserved rival the game actually opened as a computer. A late
		-- mark cannot give that turn back. Keep the roster for next time.
		local others, missed, now = nil, {}, 0;
		local function resting(seat)
			local w = workers[seat];
			return w ~= nil and w.back ~= nil and now < w.back;
		end
		bridge.rests = resting;
		local function rest(unmarked)
			local list = others;
			for id in pairs(workers) do
				if id == unmarked or resting(id) then list = list .. id .. ","; end
			end
			X.CivvisAiFixRest = list;
		end
		function bridge.turn(unmarked, turn)
			if not live() or not started then return; end
			now = turn;
			rest(unmarked);
			if unmarked and not resting(unmarked) then
				missed[unmarked] = turn;
				diagnostic("missed turn");
			end
		end

		-- What goes wrong in one rival's turn is that rival's alone. The turn
		-- ends as it stands, and on its next one the rival has a new engine,
		-- which gets the whole board as after a load. What the engine could not
		-- do it may not do again while the board has whatever it was. So a rival
		-- that fails again is Civ VI's and the Workshop priorities' for 8 turns,
		-- then for 27, then for 64. Ten good turns wipe the slate clean.
		local stuck, stuckAt = 0, 0;
		local function fail(seat, reason, waited)
			if not live() then return; end
			local w = workers[seat];
			-- Each of these kept the person waiting for most of a minute, so
			-- the third in a row is the last for everybody.
			if waited then stuck, stuckAt = now - stuckAt > 10 and 1 or stuck + 1, now; end
			if not started or not w or stuck > 2 then stop(reason); return; end
			if pending and pending.owner == w then pending = nil; end
			if foresight and foresight.owner == w then foresight = nil; end
			w.engine, w.answer, w.events, w.bytes, w.ahead, w.room = nil, nil, {}, 0, nil, nil;
			-- The first turn back is playable. A failure ten turns later
			-- already has ten turns of recovery behind it.
			w.failures = (w.back and now - w.back >= 10 and 0 or w.failures) + 1;
			w.back, w.whole, missed[seat] = now + w.failures ^ 3, true, now;
			rest();
			diagnostic(string.format("%s seat=%d turn=%d again=%d", reason, seat, now, w.back), "missed turn");
			-- This leaves another seat's turn alone, and one already closing.
			pcall(X.CivvisSoloClose, seat, "planner");
		end

		-- Stop at a regular checkpoint even if the UI clock has only
		-- frame resolution. Only the generated engine calls this, from
		-- inside its own Lua coroutine. No yield crosses a native callback.
		local clock = (UI and UI.GetElapsedTime) or (os and os.clock) or function() return 0; end;
		-- Even when the clock only advances between callbacks, slow
		-- frames shorten the next slice. Keep a hard cap in either case.
		local slice, slowSlice, stillSlice = 0.024, 0.036, 0.060;
		local limit, charged, draw = 512, nil, 0;
		local lastDraw, priorDraw = 0, 0;
		local olderDraw, oldestDraw, quietFrames = 0, 0, 0;
		local recent, slower, arrival, measured;
		local shortSlices, sampling, quietPair, samples = 0, 0, 0, 0;
		local firstLow, firstHigh, fallbackDraw, recovered;
		local unconfirmedDraw, smallBatches;
		local previousDt, previousLimit;
		-- On Mac, UI.GetElapsedTime can stay fixed for a whole callback.
		-- SQLite's clock advances inside it. Read the time at the edges
		-- and every 32 checkpoints, more often near an extended deadline.
		local query = DB and DB.Query;
		local function seconds()
			if not query then return; end
			local ok, rows = pcall(query, "SELECT (julianday('now') - 2440587.5) * 86400 AS seconds");
			local row = ok and type(rows) == "table" and rows[1];
			local t = type(row) == "table" and tonumber(row.seconds);
			if t and t > 0 and t < math.huge then return t; end
			query = nil;
		end
		local budget, deadline, decisionBudget, wallDeadline;
		local wallTarget, lastFrame, scrolling;
		local nextProbe, longWait;
		local stride = 32;
		-- `true`: a large copy checks the clocks between blocks. It still
		-- costs the same amount of work towards Quick Turns.
		-- "large": the engine's memory is about to grow, which can take longer than
		-- a draw. A plan made ahead leaves that for a turn that is not the person's.
		local function checkpoint(why)
			if why == "large" then
				if foresight and foresight.working == true and not X.CivvisSoloOpen then co.yield(true); end
				return;
			elseif why then
				if clock() >= deadline or (wallDeadline and (seconds() or 0) >= wallDeadline) then
					co.yield();
				end
				return;
			end
			budget = budget - 1;
			if budget <= 0 or (budget % 4 == 0 and clock() >= deadline) then
				co.yield();
			elseif wallDeadline and budget == nextProbe then
				local t = seconds();
				if t and t >= wallDeadline then
					co.yield();
				else
					-- Check the last 8 ms in smaller steps to limit overshoot.
					nextProbe = budget - (longWait and t and wallDeadline - t < 0.008 and 8 or stride);
				end
			end
		end
		local function run(request)
			local w = request.owner;
			if not w.engine then
				w.room = nil;
				w.engine = code.new(request.seat or request.open.seat, checkpoint);
				-- The rest of this slice belongs to the first decision.
				decisionBudget = budget;
			end
			-- A plan made ahead keeps its rows apart until it begins (`settle`).
			local input = request.input or table.concat(request.lines, "\n", 0);
			request.lines, request.before = nil, nil;
			local result = w.engine:decide(input, checkpoint);
			request.input = nil;
			return decode(result, request, w);
		end
		-- How long a plan made ahead may work in one draw (`share`), so that the
		-- person sees none of it. A stretch of 24 draws without any work says how
		-- long a draw takes here (`calm`) and how many of them come late anyway
		-- (`rough`); then follow six of 48 with it. Once those take a seventh longer
		-- on average, or more of them come late, the work stops for twelve draws
		-- (`doubt`). If they are about as slow without it, the computer has another pace now:
		-- a processor 4.5 times as slow went from 12 to 22 ms a draw and back every few
		-- seconds, and the share, cut each time, ended at nothing (2027-01-01). If not,
		-- and below 80 a second if that happens twice running (`warned`), the share
		-- shrinks, and each time it takes twice as long until it grows again:
		-- a display that waits for its beat shows a late draw at once. What was learned
		-- holds for the next turn as well.
		--
		-- Below 45 a second a draw may take a quarter longer, and where it waits for the
		-- graphics side, most of it is free for this: on that processor a draw took 39 ms
		-- with 24 ms of work in each of them and 36 to 39 with none. Every plan made ahead
		-- saves the person three times as much there, so the share starts with a sixth of a
		-- draw and grows by half until draws first take longer with it (`sure`), or the
		-- computer has another pace. `learned` is the pace the share was last learned at.
		local calm, rough, share, held, hold, hush, sure, learned = nil, 0, 0.003, 0, 4, 0.5, false, nil;
		local seen, stretches, doubt, warned = {}, 0, nil, false;
		-- The work in the draws of `seen`, and what it could have been: a stretch with little
		-- of it says nothing of the share.
		local used, given = 0, 0;
		local function anew() seen, used, given = {}, 0, 0; end
		local SLOW = 1 / 45;
		local function measure()
			local sum, late, count = 0, 0, 0;
			for i = 2, #seen do -- the first still belongs to the stretch before
				if seen[i] < 0.15 then sum, count = sum + seen[i], count + 1; end
			end
			local mean = count > 0 and sum / count or 0;
			for i = 2, #seen do
				if seen[i] < 0.15 and seen[i] > (calm or mean) * 1.6 then late = late + 1; end
			end
			return mean, late, count;
		end
		-- Three fifths of a draw, but 10 ms at least (60 a second and more) and 24 at most.
		local function cap() return math.max(0.010, math.min(0.024, calm * 0.6)); end
		local function adopt(mean)
			if learned == nil or mean > learned * 1.3 or mean * 1.3 < learned then
				learned, held, hold, sure = mean, 0, 4, false;
				if mean > SLOW then share = math.max(share, mean / 6); end
			end
			calm = mean;
			share = math.min(share, cap());
		end
		-- A moving map makes no difference: the draws measured for all this were those of a map
		-- that was panned all through the person's turn.
		local function allowance(dt)
			-- A turn opens with a burst of its own.
			if hush > 0 then hush, doubt = hush - dt, nil; anew(); return; end
			seen[#seen + 1] = dt;
			local slow = calm ~= nil and calm > SLOW;
			if calm == nil or stretches >= 6 then
				if #seen >= 25 then
					local mean, late, count = measure();
					if count >= 12 then
						adopt(mean);
						rough, stretches = late / count, 0;
					end
					anew();
				end
			elseif doubt then
				if #seen >= 13 then
					-- With work now against without: late draws say nothing of the mean.
					local mean, _, count = measure();
					if count >= 8 and mean > calm * 1.1 and (doubt == 0 or doubt <= mean * (slow and 1.25 or 1.15)) then
						adopt(mean);
					elseif calm > 1 / 80 and doubt > 0 and not warned then
						-- Where the pace changes by itself it may just have changed back. Once more.
						warned = true;
					else
						share, held, hold, sure, warned = math.max(0.0015, share * 0.85), hold, math.min(slow and 8 or 64, hold * 2), true, false;
						if count >= 8 and mean > calm * 1.1 then calm = mean; end
					end
					stretches, doubt = stretches + 1, nil;
					anew();
				end
			elseif #seen > 4 then
				local mean, late, count = measure();
				local most = math.max(calm * (slow and 1.25 or 1.15), 0.0115);
				local longer = count >= 12 and mean > most * (#seen >= 49 and 1 or 1.05);
				-- Four late ones of 48 are as many as a whole stretch may have.
				local latish = late > (rough + 0.05) * 48;
				if calm > 1 / 80 and count >= 12 and mean < calm * 0.85 then
					-- Draws are quicker now than without work before: the map is another, or
					-- the processor clocks up once it has work (22 ms a draw without any, 11
					-- with 8 ms of it). A share that fitted in before can be what the draws
					-- wait for now.
					adopt(mean);
					share = math.min(share, cap() * 0.8);
					anew();
				elseif (longer or latish) and used < given * 0.25 then
					-- Not for our work, for there was hardly any. Measured anew.
					calm = nil;
					anew();
				elseif longer or latish then
					doubt = longer and mean or 0;
					anew();
				elseif #seen >= 49 then
					stretches = stretches + 1;
					if used > given * 0.6 then
						warned = false;
						if held > 0 then
							held = held - 1;
						elseif count >= 12 then
							sure = sure or mean > calm * 1.08;
							share = math.min(cap(), share + math.max(0.0005, share / (slow and not sure and 2 or 8)));
						end
					end
					anew();
				end
			end
			if calm == nil or doubt or stretches >= 6 then return; end
			return share;
		end
		-- Whether the city-states' time is used (`idly`), and whether a rival reads its
		-- coming board while the core is at work, when the person is waiting anyway.
		local BETWEEN, WHILE_BUSY = true, false;
		local function shelve(w, turn)
			w.skipped = turn;
			if scout == w then scout = nil; end
		end
		-- Whether somebody has broken a plan since it was made. Then it is made again.
		-- `limit`: in stretches of so many seconds, "more" until it is known.
		local function check(w, turn, limit)
			local ok, stale = pcall(w.stale, limit);
			if ok and stale == "more" then return stale; end
			if not ok or not stale then return false; end
			local id = w.ahead.seat;
			w.ahead.round = nil; -- `ahead` reads its board next
			pcall(function()
				Automation.Log(string.format("CIVVIS_SOLO ahead seat=%d turn=%d renewed\n", id, turn));
			end);
			return true;
		end
		-- Nobody is left to plan for this round. A plan that somebody's moves have broken
		-- since is made again now, while another rival's orders are carried out, and not in
		-- its own turn with everybody waiting. One seat a draw, each once while those orders
		-- go out and once when they are done.
		local function renew(turn, current)
			local open = X.CivvisSoloOpen;
			local at = current + (open and open.close and 100 or 0);
			for _, id in ipairs(order) do
				local w = workers[id];
				local a = w.ahead;
				if id > current and w.stale and a and a.rows and a.round == turn and a.checked ~= at
						and w.skipped ~= turn and not resting(id) and Players[id]:IsAlive() then
					a.checked = at;
					check(w, turn);
					return true;
				end
			end
		end
		-- The rival whose turn comes next. What the one before it did can break its plan at
		-- the last moment, and from there on the core is at work until its turn opens: its
		-- board could not be read, and it began to think with everybody waiting (about 1 s,
		-- three times a round on turns 146 to 149 with nine rivals). So its plan is looked at
		-- as soon as the orders of the one before are done, ahead of all others, and a new
		-- board is read before that turn is given back (`holds`). True for a draw's work.
		local function following(open, turn)
			open.boardAsked = true;
			for _, id in ipairs(order) do
				if id > open.seat and Players[id]:IsAlive() then
					local w = workers[id];
					if resting(id) or not w.look or w.whole or not (w.engine or w.room) or w.skipped == turn
							or (w.turn or turn) >= turn or (scout and scout ~= w) then return; end
					local a = w.ahead;
					-- Nor is an engine asked that is at work on a plan of an earlier round still.
					if a and (a.round == turn or a.thread) then
						if not a.rows or not w.stale then return; end
						a.checked = open.seat + 100;
						if not check(w, turn) then return true; end
					end
					-- A plan under way for a later one waits (`ahead` takes it up again).
					foresight, scout, w.chosen, w.early, open.boardFor = nil, w, turn, nil, w;
					return true;
				end
			end
		end
		-- Whether the turn of `open` is kept for the board of the next rival. A core that does
		-- not come to rest (a message can stay pending until End Turn) is not waited for.
		local function holds(open, dt)
			if open.boardFor == nil or scout ~= open.boardFor then return false; end
			dt = math.min(dt, 0.1);
			if UI.IsGameCoreBusy() or UI.IsProcessingMessages() then open.boardStuck = (open.boardStuck or 0) + dt; end
			open.boardWait = (open.boardWait or 0) + dt;
			if open.boardWait < 2 and (open.boardStuck or 0) < 0.3 then return true; end
			-- It reads that board in its own turn, and the others plan on beside the core.
			shelve(open.boardFor, open.turn);
			open.boardFor = nil;
			return false;
		end
		-- In the person's turn a plan that was made before it opened is looked at once, before
		-- anybody else's is made: an emergency begins as a turn does. When all are made, each is
		-- looked at again and again, for what the person does breaks plans as well: one every
		-- half second, in the stretches that the person does not notice, and after each new
		-- plan twice as long after it. A person at war breaks some with every attack.
		local REST, due, asking = 5, 0, nil;
		local function unsure(turn)
			for _, id in ipairs(order) do
				local w = workers[id];
				local a = w.ahead;
				if w.stale and a and a.early and a.rows and a.round == turn then a.early = nil; return w; end
			end
		end
		local function again(turn)
			local now, best = seconds(), nil;
			if not now or (now < due and due - now < 1) then return; end
			for _, id in ipairs(order) do
				local w = workers[id];
				local a = w.ahead;
				if w.stale and a and a.rows and a.round == turn and w.skipped ~= turn and not resting(id) and Players[id]:IsAlive() then
					if not w.remade or w.remade.turn ~= turn then w.remade = { turn = turn, rest = REST, at = now + REST }; end
					if now >= w.remade.at and (not best or w.remade.at < best.remade.at) then best = w; end
				end
			end
			due = now + 0.5;
			if best then best.remade.at = now + best.remade.rest; end
			return best;
		end
		local function recheck(turn, limit)
			local w = asking;
			asking = nil;
			if not (w.ahead and w.ahead.rows and w.ahead.round == turn) then return; end
			local found = check(w, turn, limit);
			if found == "more" then
				asking = w;
			elseif found and w.remade and w.remade.turn == turn then
				w.remade.rest = w.remade.rest * 2;
				w.remade.at = (seconds() or 0) + w.remade.rest;
			end
			return true;
		end
		local function atWork()
			local ok, busy = pcall(function() return UI.IsGameCoreBusy() or UI.IsProcessingMessages(); end);
			return ok and busy;
		end
		-- One draw of work for a turn that has not opened yet.
		-- `current`: the seat whose turn it is, while its orders are carried out.
		-- `between`: all of ours have had their turn, and `turn` is the next one.
		local function ahead(turn, seconds_, current, between)
			if foresight == nil then
				if scout and ((scout.turn or turn) >= turn or scout.chosen ~= turn) then scout = nil; end
				if not scout and not current and not between then
					asking = asking or unsure(turn);
					-- The core may be at work on what the person just asked for.
					if asking and atWork() then return; end
					if asking and recheck(turn, seconds_) then return true; end
				end
				if not scout then
					for _, id in ipairs(order) do
						local w = workers[id];
						local begun = w.ahead;
						-- Set aside in the person's turn (`checkpoint`), or for the next rival's
						-- board (`following`). One of an earlier round, whose turn never opened as
						-- ours, is ended here as well: nothing new can be asked before.
						if current and id > current and begun and begun.thread then
							foresight = begun;
							return true;
						end
						-- Only a seat whose engine already knows the game, and
						-- whose turn this round is still to come. After a load it is told
						-- with its first plan, if its memory was made then (`foresee`).
						if (not current or id > current) and w.look and (w.engine or w.room) and not w.whole
								and w.skipped ~= turn and (w.turn or turn) < turn
								-- A plan of an earlier round can be half made still: it was set
								-- aside and that turn never opened as ours. Its own turn ends it
								-- (`settle`). The engine must not be asked again before.
								and not (w.ahead and (w.ahead.round == turn or w.ahead.thread))
								and not (between and w.waited == turn)
								and not resting(id) and Players[id]:IsAlive() then
							scout, w.chosen, w.early = w, turn, between;
							break;
						end
					end
				end
				if not scout then
					if current then return renew(turn, current); end
					if not between then asking = again(turn); end
					return asking ~= nil;
				end
				if atWork() and not (WHILE_BUSY and (current or between)) then return; end
				local w = scout;
				w.reading = true;
				local ok, state = pcall(w.look, seconds_, turn, not current and not between);
				w.reading = nil;
				if ok and not state and between then
					-- Not yet. It is asked again in the person's turn.
					w.waited, scout = turn, nil;
				elseif not ok or not state then
					shelve(w, turn);
				elseif state == "done" then
					scout = nil;
					local a = w.ahead;
					if a and a.round == turn and a.thread then foresight = a; else w.skipped = turn; end
				end
				return true;
			end
			local job = foresight;
			local begin = clock();
			local wall = seconds();
			budget, stride, longWait = wall and 1536 or 96, 8, false;
			deadline, wallDeadline = begin + seconds_, wall and wall + seconds_;
			nextProbe = budget - stride;
			job.working = between and "between" or true;
			local resumed, result = co.resume(job.thread, job);
			job.working = nil;
			stride, wallDeadline = 32, nil;
			if resumed and co.status(job.thread) == "suspended" then
				if result == true then foresight = nil; end
				return true;
			end
			foresight, job.thread = nil, nil;
			if resumed then
				job.rows = result;
				-- The Dedications it chose: Civ VI takes them as the turn starts (CivvisSolo.sql).
				local wish = {};
				for _, row in ipairs(result or {}) do
					if row.kind == "dedication" and row.verb then wish[#wish + 1] = row.verb; end
				end
				if #wish > 0 then
					X.CivvisSoloWishes = X.CivvisSoloWishes or {};
					X.CivvisSoloWishes[job.seat] = Game.GetEras():GetCurrentEra() .. ":," .. table.concat(wish, ",") .. ",";
				end
				return true;
			end
			-- No turn is open that this could end. The rival has a new engine by its
			-- own turn, as after a load, and after the third time plans no more ahead.
			local w = job.owner;
			w.ahead, w.engine, w.events, w.bytes, w.whole = nil, nil, {}, 0, true;
			w.brittle = (w.brittle or 0) + 1;
			if w.brittle >= 3 then w.look = nil; end
			diagnostic(string.format("plan ahead failed seat=%d turn=%d", job.seat, turn), X.CivvisRivalsEngine);
			return true;
		end
		-- How long a draw takes here without our work in it: the second shortest of the last
		-- eight such draws. One with work (`spent`) says nothing: where a draw waits for the
		-- graphics side it is no longer with 20 ms of ours in it, and less our part a slow
		-- computer's 39 ms passed for 12 (2027-01-01). Nor does one in which the open rival
		-- read its board. True if this draw had a plan's work in it beside a core that was
		-- opening a turn (`carryOn`).
		local beats, beat, spent, read, carried = {}, 0, nil, false, nil;
		local function measure(dt, open)
			local took, before, worked = spent, read, carried;
			spent, read, carried = nil, type(open) == "table" and open.reading == true, nil;
			if took and took > 0.002 or before or read then return worked; end
			table.insert(beats, 1, dt);
			beats[9] = nil;
			local low, second = math.huge, math.huge;
			for _, one in ipairs(beats) do
				if one < low then low, second = one, low; elseif one < second then second = one; end
			end
			beat = second < math.huge and second or low;
			return worked;
		end
		-- How long a rival may read in a draw while everybody waits for its board and a draw
		-- without work takes more than 20 ms: two of those, as its planner may take (`window`).
		-- At 16 ms a board of 130 took eight draws of 25 ms, with work in only a third of that
		-- time. nil leaves it at the usual stretch.
		local function patient(moving)
			if beat > 0.020 and query ~= nil and not moving then return math.min(stillSlice, 2 * beat); end
		end
		local function pace(dt, open, moving)
			local worked = measure(dt, open);
			if open then open.readFor = patient(moving); end
			return worked;
		end
		-- Whether the rival whose turn comes next still waits for its plan.
		local function hasty(open)
			for _, id in ipairs(order) do
				if id > open.seat and Players[id]:IsAlive() then
					local w = workers[id];
					local a = w.ahead;
					return not resting(id) and w.look ~= nil and w.skipped ~= open.turn and not (a and a.rows and a.round == open.turn);
				end
			end
			return false;
		end
		-- How long planning for later may take of a draw when the person waits anyway. Scripts
		-- of the interface and the core share one lock, and the core needs it for every order:
		-- beside 0, 6, 12, 20 and 30 ms of ours in each draw an order took it 12, 17, 23, 31
		-- and 46 ms, while the length of a draw alone made no difference (turns 145 to 149,
		-- nine rivals, this Mac). Opening the next turn took it 0.46, 0.52, 0.58, 0.69 and
		-- 0.71 s. So orders get short stretches beside them, longer ones if the next rival has
		-- no plan yet and everybody would wait for it, and the next turn's opening long ones.
		--
		-- On a computer that draws fewer than 50 times a second an order takes the core 50 ms
		-- and a plan 7 s: with 4 ms a draw 25 of 32 plans were unfinished as their turn opened
		-- (the same game with a processor 4.5 times slower). So orders get no shorter stretch
		-- there than the rest, and while none waits in an open turn and the map stands still,
		-- the planner takes what a draw has to spare anyway.
		local function gap(open, moving)
			local ok, busy = pcall(UI.IsGameCoreBusy);
			local slow = beat > 0.020 and query ~= nil;
			if ok and busy and not (open and open.quiet == "closed") then
				return slow and 0.018 or open and hasty(open) and 0.010 or 0.004;
			end
			-- The turn of `open` is over and kept only for the next rival's board (`holds`).
			if open and open.boardFor ~= nil and scout == open.boardFor then return patient(moving) or 0.018; end
			return slow and open and not moving and math.max(0.018, math.min(slowSlice, 0.9 * beat)) or 0.018;
		end
		-- Civ VI works for a while before a rival's turn begins: 0.5 s on a fast Mac, and 3.3 s
		-- for one with eighteen cities, whose Great Works it weighs against every place for them
		-- (in its own AI's game as well, 2027-01-02). Nobody was planning then, and a plan that
		-- was not finished kept the person waiting for another 1.7 s. So it goes on beside that,
		-- `from`'s own first, whose turn is the next to wait for, and then those after it.
		-- No board is read here, and once Civ VI rests the turn's own agent has the say.
		local function carryOn(turn, from, moving, open)
			if not atWork() then return; end
			local job;
			for _, id in ipairs(order) do
				local a = id >= from and workers[id].ahead;
				if a and a.thread and a.round == turn and not a.open and not resting(id) then job = a; break; end
			end
			if not job then return; end
			-- A plan under way for a later one waits (`ahead` takes it up again).
			foresight = job;
			local began = seconds();
			ahead(turn, job.seat ~= from and gap(open, moving)
				or moving and 0.018 or math.max(0.018, math.min(slowSlice, 0.9 * beat)), from);
			spent, carried = began and (seconds() or began) - began, true;
		end
		-- What the person's turn was good for, in the log of an automated game: its draws, how
		-- long one took without work, the share at the end, and the seconds worked in all.
		local early = nil;
		local function tell()
			local e = early;
			early = nil;
			pcall(function()
				Automation.Log(string.format("CIVVIS_SOLO early turn=%d draws=%d draw=%.4f share=%.4f worked=%.3f\n", e.turn, e.draws, calm or 0, share, e.worked));
			end);
		end
		local function idly(open, dt, moving)
			if not order[1] then return; end
			if open then
				-- Its agent reads its own board in these draws.
				if open.reading then return; end
				-- No more of a draw than a rival's own planning takes on a fast display
				-- (`window`): here orders and the next turn's start wait for the draws. A
				-- person whose turns take ten seconds leaves most plans to this part.
				if open.close and not open.boardAsked and following(open, open.turn) then return; end
				local from = seconds();
				ahead(open.turn, gap(open, moving), open.seat);
				spent = from and (seconds() or from) - from;
			else
				local turn, me = Game.GetCurrentGameTurn(), Game.GetLocalPlayer();
				-- While Civ VI plays the person's seat itself, the local player is an
				-- observer, whose id has no player behind it.
				local known = type(turn) == "number" and me and me >= 0 and Players[me] and not workers[me];
				if not known or not Players[me]:IsTurnActive() then
					if early then tell(); end
					calm, hush = nil, 0.5;
					-- City-states and barbarians play now: 3 s a round on a fast Mac, 9 on
					-- one three times slower. The person waits already, so the first rivals
					-- of the next round get on with it. A turn that opens differently is
					-- taken back, as one planned while the person plays.
					if not known or not BETWEEN then return; end
					for _, id in ipairs(order) do
						if (workers[id].turn or turn) < turn and not resting(id) and Players[id]:IsAlive() then
							carryOn(turn, id, moving);
							return;
						end
					end
					local from = seconds();
					ahead(turn + 1, gap(), nil, true);
					spent = from and (seconds() or from) - from;
					return;
				end
				local time = allowance(dt);
				early = early or { turn = turn, draws = 0, worked = 0 };
				early.draws = early.draws + 1;
				if time then
					local from = seconds();
					ahead(turn, time);
					spent = from and (seconds() or from) - from;
					used, given = used + (spent or 0), given + time;
					early.worked = early.worked + (spent or 0);
				end
			end
			-- What this leaves behind is cleared in small bites as well.
			if X.CivvisSoloTidy then pcall(X.CivvisSoloTidy, not open); end
		end
		local function advance(open, dt, moving)
			if not live() then return; end
			local worked = pace(dt, open, moving);
			if pending and (pending.open ~= open or open.close
					or (open.turn ~= pending.turn + late() and not pending.spoilt)) then
				fail(pending.open.seat, "turn changed while deciding");
				return;
			end
			-- The harness may speed up the UI clock. The same scaling
			-- applies to frame deltas, unlike the cost of a planner step.
			local scale = tonumber(X.CivvisTimeScale) or 1;
			if scale < 1 or scale > 4 then scale = 1; end
			dt = math.max(0, dt or 0) / scale;
			account(open, dt);
			-- At 24 Hz a quiet frame costs 42 ms. Subtracting at most
			-- 17 ms would charge the entire 24 ms slice before any work.
			-- Require three quiet frames to raise the allowance above 60 Hz
			-- timing, so a pause or a single slow draw cannot inflate it.
			if not open or not pending then
				lastFrame = nil;
				shortSlices, sampling, samples, measured = 0, 0, 0, false;
				fallbackDraw, unconfirmedDraw, recovered = nil, nil, false;
			end
			if sampling > 0 then
				-- The previous callback can report the last busy draw. Take
				-- the faster of two complete pairs to reject a lone pause.
				if sampling == 3 then quietPair = (lastDraw + dt) / 2; end
				-- A slow draw can take more than 100 ms. Measure down to
				-- 2 Hz only when both pairs are slow. This affects the
				-- batch size, never the time charged to the turn timeout.
				if sampling == 1 then
					local pair = (lastDraw + dt) / 2;
					local low, high = math.min(quietPair, pair), math.max(quietPair, pair);
					local earlier = draw;
					fallbackDraw, unconfirmedDraw, smallBatches, recovered = nil, nil, 0, false;
					draw = math.min(low, 0.5);
					if samples == 1 then
						firstLow, firstHigh = low, high;
					elseif firstLow > 0.1 and low > 0.1 and high - low > low * 0.08 then
						-- On a variable display the quickest pair can be too
						-- quick. Keep the median of all four pairs in reserve.
						local middle = (math.max(firstLow, low) + math.min(firstHigh, high)) / 2;
						fallbackDraw = math.min(middle, high, 0.5);
					end
					-- Both pairs can catch the fast part of a slow cycle.
					-- Keep the earlier draw in mind for a modest drop only.
					if not fallbackDraw and low > 0.1 and earlier > low * 1.08 and low >= earlier * 0.75 then
						unconfirmedDraw = (earlier + low) / 2;
					end
				end
				priorDraw, lastDraw = lastDraw, dt;
				sampling = sampling - 1;
			elseif worked then
				-- The draw just measured had a plan's work in it (`carryOn`). It is no quiet one.
			elseif not open or (not pending and not charged) then
				local quiet = math.min(lastDraw, priorDraw, 1 / 15);
				draw = math.min(dt, math.max(1 / 60, quiet));
				quietFrames = quietFrames + 1;
				oldestDraw, olderDraw, priorDraw, lastDraw = olderDraw, priorDraw, lastDraw, dt;
			end
			if not charged then previousDt, recent = nil, nil; end
			if not open then
				watched, charged = nil, nil;
				idly(nil, dt, moving);
				return;
			end
			if open ~= watched then
				watched, idle, working, executing, frames, charged, now = open, 0, 0, 0, 0, nil, open.turn;
				progressed, open.embeddedProgressed = open.embeddedProgressed == true, nil;
				scrolling = 0;
			end
			if open.close then
				stage = "closing";
				idly(open, dt, moving);
				return;
			end
			frames = frames + 1;
			if charged then
				-- With a frame-resolution clock, estimate script time from
				-- the frame following a yield, excluding the normal UI draw.
				-- A slow refresh rate alone must not starve every later seat.
				-- Pair consecutive updates. The host can report a short
				-- draw and then account for both callbacks in the next one.
				local cost, target, faster = charged, wallTarget or slice, false;
				if charged == 0 then
					-- Confirm a slow idle draw against the first pair with
					-- work. Rendering may have recovered as the turn opened.
					if recent and previousDt then
						local busy = (dt + previousDt) / 2;
						-- The last report alone can just be expensive work.
						-- Require the draw to have rebounded on delivery or
						-- one update later, and a full slice of excess time.
						if slower and math.max(arrival, previousDt) > slower and busy > slower + slowSlice then
							recent = slower;
						end
						if busy >= recent then draw, measured = recent, true; end
						recent = nil;
					end
					-- Below 21 Hz a 24 ms share leaves too little of the
					-- turn for work. Allow up to half a draw, at most 36 ms.
					-- An advancing clock still stops at the 24 ms deadline.
					target = math.max(slice, math.min(slowSlice, draw / 2));
					cost = dt - draw;
					if previousDt then
						cost = (dt + previousDt - 2 * draw) * limit / (previousLimit + limit);
						-- A consistently expensive planner also runs small
						-- batches. Require a cheap pair before correcting drift.
						if unconfirmedDraw and cost < target / 2 then
							fallbackDraw, unconfirmedDraw = unconfirmedDraw, nil;
						end
						-- Even with the script, this pair is faster than
						-- two measured draws. Ignore small timing jitter.
						faster = measured and (dt + previousDt) / 2 < draw * 0.9;
					end
					previousDt, previousLimit = dt, limit;
				else
					previousDt, recent = nil, nil;
				end
				-- A refresh cap can hide a whole slice. In that case grow
				-- by at most 12.5% per frame until the clock sees the work.
				if charged == 0 then cost = math.max(cost, target * 0.8); end
				-- If drawing suddenly speeds up after a slow sample, a
				-- frame clock could hide the whole cost of the script.
				-- In that case never grow beyond the opening batch.
				local cap = charged == 0 and draw > 0.1 and 512 or 1536;
				if charged == 0 and recovered then cap = 320; end
				limit = math.max(64, math.min(cap, math.floor(limit * (1 + target / cost) / 2)));
				-- Measure when even small batches are slow. Recheck
				-- once if the minimum batch stays well over budget
				-- or rendering recovers during the same decision.
				-- Each check costs four quiet frames plus one for lag.
				if charged == 0 and samples < 2 then
					local slow = (not measured and limit <= 256 and cost >= target * 0.9)
						or (limit == 64 and cost >= target * 1.25);
					shortSlices = slow and shortSlices + 1 or 0;
					if shortSlices == 6 or faster then
						shortSlices, sampling, samples, measured = 0, 5, samples + 1, true;
					end
				else
					shortSlices = 0;
				end
				-- Allow the second check even while watching for drift.
				-- After twelve small batches adjust by at most 24 ms.
				-- Keep the lower cap once both checks are spent.
				if charged == 0 and sampling == 0 and (fallbackDraw or unconfirmedDraw) and limit <= 192 then
					smallBatches = smallBatches + 1;
					if smallBatches >= 12 and fallbackDraw then
						if fallbackDraw > draw then
							draw, recovered = math.min(fallbackDraw, draw + slice), samples == 2;
						end
						fallbackDraw = nil;
					end
				else
					smallBatches = 0;
				end
				charged = nil;
			end
			-- A live decision can take more than the turn's idle budget,
			-- especially when creating a seat's engine on the first board.
			-- Bound the whole turn, including replans, even without a clock.
			-- No frame takes this long but the one after the computer slept.
			local request, passed = pending, math.min(dt, 2);
			if request then
				working, progressed = working + passed, false;
			else
				executing = executing + passed;
				if progressed then
					idle = 0;
				else
					idle = idle + passed;
				end
			end
			-- Two minutes without a single dispatch since loading is too slow
			-- for this computer. A later timeout can be one busy seat (Windows
			-- v13, t91 and t100). Keep its limit and the repeated-wait cutoff.
			if working > 120 and not dispatched then stop("time limit"); return; end
			if working > 120 or idle > 40 or executing > 300 or frames > 15000 then fail(open.seat, "time limit", true); return; end
			if not request then
				if times.looks > 0 then
					stage = "last";
					idly(open, dt, moving);
				elseif not open.reading then
					carryOn(open.turn, open.seat, moving, open);
				end
				if progressed then progressed, open.embeddedProgressed = false, nil; return true; end
				return;
			end
			-- Leave two idle frames for the last script and a delayed
			-- report. Compare corresponding draws in the next two pairs:
			-- a regular long/short rhythm is fine, a pause is not.
			-- Only reuse slow draws under the 512-checkpoint cap.
			-- Keep both checks available during the decision.
			if quietFrames >= 6 then
				local a, b = (oldestDraw + olderDraw) / 2, (priorDraw + lastDraw) / 2;
				local quicker = math.min(a, b);
				local change = math.max(math.abs(oldestDraw - priorDraw), math.abs(olderDraw - lastDraw));
				if quicker > 0.1 and change <= quicker * 0.08 then
					recent = math.min((a + b) / 2, 0.5);
					-- Two quiet pairs can catch the fast part of a slow
					-- cycle. Keep the first pair only if the draws got
					-- quicker and delivery outlasted both recent draws.
					local falling = oldestDraw >= olderDraw and olderDraw > priorDraw and priorDraw >= lastDraw;
					slower, arrival = falling and dt > priorDraw and math.min(a, 0.5), dt;
				end
			end
			quietFrames = 0;
			if times.last > 0 then times.orders, times.last = times.orders + times.last, 0; end
			stage = "thinking";
			-- On Mac reading the map and cities could take 130 ms in
			-- the same draw as this update. Start planning on the next
			-- draw. Keep the usual timeout and charge no checkpoints.
			if request.fresh then
				request.fresh = nil;
				-- The extra draw clears recent before the first busy pair.
				-- Carry it through only if delivery has already rebounded
				-- to the slower pair. The busy draws must still confirm it.
				if recent and slower and arrival >= slower then request.rebound = recent; end
				return true;
			end
			if request.rebound then recent, request.rebound = request.rebound, nil; end
			-- Sampling is part of the same time and frame allowance.
			if sampling > 0 then return true; end
			local begin = clock();
			budget, deadline = limit, begin + slice * scale;
			-- Use unscaled seconds. On slow displays allow a quiet draw
			-- or half a busy frame, normally up to 36 ms. A single late update
			-- cannot extend the next batch. Restart after a clock jump.
			local wall = seconds();
			local busyFrame = math.min(dt, lastFrame or 0);
			local window = math.max(0.018, math.min(slowSlice, math.max(draw, busyFrame / 2)));
			-- On a PC with 4 GB a draw took 25 ms of every 57 while a rival
			-- was thinking. With a still camera let the planner work for two
			-- quiet draws: nine rivals' rounds took 547 s in place of 651.
			if wall and not moving and draw > 0.020 then
				window = math.max(window, math.min(stillSlice, 2 * draw));
			end
			-- A 200 ms draw plus planning can time out a large attack.
			-- After 24 s, allow a sixth of the shorter of the last two
			-- frames, up to 45 ms. Require both frames and the average
			-- to leave more than the usual 36 ms at that fraction.
			local slowFrame = 6 * slowSlice;
			longWait = wall and not moving and working > 24 and working > frames * slowFrame and busyFrame > slowFrame;
			if longWait then window = math.max(window, math.min(0.045, busyFrame / 6)); end
			nextProbe = limit - 32;
			-- Give a moving map more frequent draws on a responsive
			-- display. A long drag on a large board can otherwise use
			-- up the turn before the seat finishes. Share eight seconds
			-- of short batches across its replans and skip slow frames.
			if moving and window < slice and busyFrame < 1 / 30 and scrolling < 8 then
				scrolling = scrolling + passed;
				window = 0.008;
				deadline = begin + window * scale;
			end
			lastFrame, wallDeadline = dt, wall and wall + window;
			-- Startup uses the same slice and timeout. Counting it toward
			-- Quick Turns could skip a replan after loading a saved game.
			decisionBudget = request.owner.engine and limit;
			local resumed, result = co.resume(request.thread, request);
			if not resumed then fail(open.seat, "invalid decision"); return; end
			spent = wall and (seconds() or wall) - wall;
			if decisionBudget then
				request.owner.spent = request.owner.spent + decisionBudget - budget;
			end
			if co.status(request.thread) == "dead" then
				pending = nil;
				if X.CivvisSoloOpen ~= open or open.close then fail(open.seat, "late decision"); return; end
				request.thread, request.rows = nil, result;
				-- A plan that no longer stands is only finished, to be taken back.
				if request.spoilt then return true; end
				times.looks = times.looks + 1;
				request.owner.answer = request;
			else
				-- On a busy Mac we spent 1.3 seconds planning over 39 seconds
				-- of draws. Charge only the work we could time. Leave frozen
				-- clocks and large jumps to the original frame estimate.
				charged, wallTarget = (clock() - begin) / scale, nil;
				if charged == 0 and wall then
					local t = seconds();
					if t and t > wall and t - wall < 0.5 then
						charged, wallTarget = t - wall, window;
					end
				end
			end
			return true;
		end

		-- Each seat holds only its own port. Append the exact UTF-8 lines
		-- used by the desktop worker, including receipts between decisions.
		-- A state closes one frame, even when its answer has no orders.
		function bridge.connect(seat, config, congress)
			assert(live() and not started and not workers[seat]);
			local w = { config = config, events = {}, bytes = 0, seen = {}, spent = 0, failures = 0 };
			w.congress = congress;
			workers[seat], seats = w, seats + 1;
			local port = {};
			-- Not for the rest of a turn its engine failed in, either.
			function port.live() return live() and not resting(seat); end
			-- `look` reads one draw's worth of this seat's coming board.
			-- `stale` says whether the plan made on it is broken by now.
			function port.loaded(look, stale) w.loaded, w.look, w.stale = true, look, stale; end
			-- What there is to this turn, planned ahead: nil is nothing, false a plan
			-- of another turn that this one has to take back.
			function port.foreseen(turn)
				local a = live() and not resting(seat) and w.ahead;
				if a then return a.turn == turn; end
			end
			-- Whether this seat has memory for an engine that has answered nothing yet, and
			-- whether its first plan is a rehearsal whatever the rival has (`CivvisSolo.look`).
			function port.unasked()
				local cold = w.engine == nil and w.room ~= nil;
				return cold, cold and w.room == "rehearsal";
			end
			-- Its turn has opened. A plan that `stands` is this turn's first answer,
			-- as soon as it is ready. One that does not has to be finished first if it
			-- was begun; if not, only its facts go to the engine, with the next board.
			function port.settle(turn, stands, why)
				local a, open = w.ahead, X.CivvisSoloOpen;
				if not a or not open or open.seat ~= seat then return; end
				if foresight == a then foresight = nil; end
				pcall(function()
					Automation.Log(string.format("CIVVIS_SOLO ahead seat=%d turn=%d %s%s\n", seat, open.turn,
						stands and "kept" or "undone", stands and (a.thread and " unfinished" or "") or " " .. tostring(why)));
				end);
				a.open = open;
				if stands then
					w.ahead, w.answer, w.turn, w.spent = nil, nil, open.turn, 0;
					if a.thread then
						pending = a;
					else
						w.answer = a;
						-- The agent can come by before this turn's first draw.
						if open == watched then times.looks = times.looks + 1; else open.foreseen = true; end
					end
				elseif a.lines then
					local lines = a.lines;
					lines[0], lines[#lines] = nil, nil; -- the request, and the end of its last row
					lines[#lines] = nil; -- the board
					w.bytes = 0;
					for _, line in ipairs(w.events) do lines[#lines + 1] = line; end
					for _, line in ipairs(lines) do w.bytes = w.bytes + #line; end
					w.events, w.ahead = lines, a.before;
				elseif a.thread then
					a.spoilt, pending = true, a;
				end
			end
			-- The seat's next board asks for no more than what it has learned
			-- (`onlyLearned` in CivvisSoloSeat.lua).
			function port.learns(turn, frame, only) w.learns = only and { turn = turn, frame = frame } or nil; end
			function port.busy() return live() and pending ~= nil and pending.owner == w; end
			-- Whether this seat's next board goes to a new engine, which has
			-- seen nothing of the map (`exportTiles`).
			function port.whole() return w.whole == true; end
			function port.closing(turn)
				local open = X.CivvisSoloOpen;
				return open and open.seat == seat and open.turn == turn + late() and open.close == "agent";
			end
			port.discards = discards;
			local function government(payload)
				local current = payload.government;
				w.government = type(current) == "string" and current ~= "" and current or nil;
				if w.government then w.seen[w.government] = true; end
			end
			function port.emit(kind, payload, line, queued)
				if not live() or kind == "await" or payload.terminal_snapshot then return; end
				if kind == "seat" then
					if payload.local_player ~= seat then stop("wrong seat"); return; end
					w.seat = line;
				end
				if resting(seat) then return; end
				-- A late queue notification cannot reopen a seat that has
				-- already requested handoff. Keep receipts for the next turn.
				if kind == "state" and not w.reading and port.closing(payload.turn) then return; end
				local turn = (tonumber(payload.turn) or 0) + late();
				local current = X.CivvisSoloOpen;
				if progressKinds[kind] and current and current.seat == seat
						and not current.close and turn == current.turn then
					idle, progressed, current.activity = 0, true, true;
					if current ~= watched then current.embeddedProgressed = true; end
				end
				if kind == "orders" and payload.source == "civvis" and w.answer
						and w.answer.turn == payload.turn and w.answer.frame == (payload.frame or 0) then
					dispatched = true;
					-- Another seat's receipt cannot confirm a retry. Wait for
					-- each missed rival to dispatch on a later turn.
					local state = X.CivvisRivalsEngine;
					if state == "ready" or state == "missed turn" then
						for id, since in pairs(missed) do
							if (seat == id and turn > since) or not Players[id]:IsAlive() then
								missed[id] = nil;
							end
						end
						if not next(missed) then diagnostic("active"); end
					end
					-- Counts from the dispatcher, not the board, plan or order details.
					pcall(function()
						Automation.Log(string.format("CIVVIS_SOLO decided seat=%d turn=%d frame=%d seen=%d applied=%d refused=%d queued=%d\n",
							seat, turn, w.answer.frame, payload.seen or 0, payload.applied or 0, payload.refused or 0, queued));
					end);
				elseif kind == "strike_reserve_released" and w.plan and type(payload.rows) == "number" then
					-- A reserve whose target disappeared leaves the queue
					-- without a host request. Count only explicit releases.
					if w.releaseTurn ~= payload.turn then
						w.releaseTurn, w.released = payload.turn, 0;
					end
					w.released = w.released + payload.rows;
				elseif kind == "orders_queue" and w.plan then
					-- Cumulative for this seat and turn, even when another
					-- replan drains only watches. A rollover can arrive late.
					pcall(function()
						Automation.Log(string.format("CIVVIS_SOLO queue seat=%d turn=%d queued=%d applied=%d refused=%d released=%d\n",
							seat, turn, payload.queued, payload.applied, payload.refused,
							w.releaseTurn == payload.turn and w.released or 0));
					end);
				end
				if unread[kind] then return; end
				w.bytes = w.bytes + #line;
				if w.bytes > 24 * 1024 * 1024 then fail(seat, "board limit"); return; end
				w.events[#w.events + 1] = line;
				if kind ~= "state" then return; end
				local open = X.CivvisSoloOpen;
				local frame = payload.frame or 0;
				if w.reading then
					-- An early board: this seat's turn has not opened.
					local before = w.ahead;
					w.events[0] = string.format('{"seat":%d,"turn":%d,"frame":0,"plan":"%s","format":"tsv","table":"%s","ahead":true%s}',
						seat, payload.turn, w.plan, w.table, before and ',"undo":true' or "");
					w.events[#w.events + 1] = "";
					w.ahead = { owner = w, seat = seat, turn = payload.turn, frame = 0, round = turn, early = w.early,
						thread = co.create(run), lines = w.events, before = before };
					w.events, w.bytes = {}, 0;
					government(payload);
					return true;
				end
				if not started or not w.plan or not open or open.seat ~= seat
						or open.turn ~= turn or open.close or pending
						or (w.answer and (w.answer.turn > payload.turn
							or (w.answer.turn == payload.turn and w.answer.frame >= frame)))
						or (w.ahead and w.ahead.thread) then
					fail(seat, "unexpected board");
					return;
				end
				w.answer = nil;
				-- Who it is and what game this is was said once, at the start.
				if w.whole and w.seat then table.insert(w.events, 1, w.seat); end
				w.whole = nil;
				government(payload);
				if w.turn ~= open.turn then w.turn, w.spent = open.turn, 0; end
				local learns = w.learns;
				local only = learns and learns.turn == payload.turn and learns.frame == frame;
				local head = string.format('{"seat":%d,"turn":%d,"frame":%d,"plan":"%s","format":"tsv","table":"%s"%s%s}',
					seat, payload.turn, frame, w.plan, w.table, w.ahead and ',"undo":true' or "", only and ',"learned":true' or "");
				w.ahead, w.learns = nil, nil;
				w.events[0], w.events[#w.events + 1] = head, "";
				pending = { owner = w, open = open, turn = payload.turn, frame = frame, thread = co.create(run),
					fresh = true, input = table.concat(w.events, "\n", 0) };
				w.events, w.bytes = {}, 0;
				-- Acknowledge only a state included in a planner request.
				return true;
			end
			-- Whether a round in which every seat thinks as long as this one
			-- has on this turn is a long wait: 2.5 seconds of thinking on a
			-- fast computer. Counted in checkpoints and not by the clock, so
			-- the speed of the computer does not count. What was thought
			-- before the turn opened is no wait and is left out.
			function port.costly(turn)
				return quickTurns and w.turn == turn + late() and w.spent * seats > 75000;
			end
			function port.ready(turn, frame)
				local a = w.answer;
				if live() and a and a.open == X.CivvisSoloOpen and not a.open.close
						and a.turn == turn and a.frame == frame then return #a.rows; end
			end
			function port.rows(turn, frame)
				if port.ready(turn, frame) then return w.answer.rows; end
				return {};
			end
			return port;
		end

		-- UI contexts load in either order. Invite this game's agents
		-- synchronously once all contexts are present. Only a successfully
		-- included body can acknowledge the invitation.
		local wanted;
		function bridge.wants(id) return live() and wanted and wanted[id]; end
		-- In a loaded game no engine knows the board yet, and the first round took twice as
		-- long as the next: each rival's engine was made and told of it with the person
		-- waiting. So their memory is made as the loading screen goes, in steps of 30 to
		-- 200 ms that would show in play, and all plan ahead from the person's first turn
		-- on. What a first plan takes grows with the game: 175 pages on turn 1, 288 to
		-- 345 on turn 145 of a game with nine rivals. In a game's first 20 turns that plan is
		-- only a rehearsal (`CivvisSolo.look`).
		local function foresee()
			local turn = Game.GetCurrentGameTurn();
			local played = turn - late();
			if not code.prepare then return; end
			-- The lineup includes defeated rivals in case they are liberated.
			-- Leave their engines for their first turn back. A table reserved
			-- here can otherwise sit unused for the rest of the game.
			local living = {};
			for _, id in ipairs(order) do
				if Players[id] and Players[id]:IsAlive() then living[#living + 1] = workers[id]; end
			end
			if #living == 0 then return; end
			local made = code.prepare(#living, math.min(400, 180 + math.floor(1.5 * played)));
			for i = 1, math.min(made, #living) do
				local w = living[i];
				w.room, w.turn = played < 20 and "rehearsal" or true, turn - 1;
			end
			if X.CivvisSoloTidy then X.CivvisSoloTidy(false, true); end
		end
		-- Each engine is told who else of ours plays, and which seat it is:
		-- `tourist,jack:me,holy`. Those without a victory of their own leave
		-- Religion to one that plays for it (src/strategies.rs, `sit_at`).
		local function start(list, rest, barred)
			if started or not live() then return false; end
			wanted = {};
			for _, id in ipairs(list) do wanted[id] = true; end
			pcall(function() LuaEvents.CivvisSoloPlannerReady(); end);
			wanted = nil;
			local assigned, names, cannot = {}, {}, {};
			for _, id in ipairs(barred or {}) do cannot[id] = true; end
			for i, id in ipairs(list) do
				local w = workers[id];
				if not w or not w.loaded then stop("missing seat"); return false; end
				local ok, name, save = pcall(X.CivvisRivalsAgent, id, list);
				if not ok or not plans[name] then stop("missing plan"); return false; end
				w.config.VictoryLane = plans[name];
				if w.congress then w.congress(liveRules); end
				w.plan = liveRules and plans[name] or "workshop:" .. name;
				names[i] = name .. (cannot[id] and ":no-prophet" or "");
				if save and plans[name] ~= "civvis" then assigned[id] = name; end
			end
			for i, id in ipairs(list) do
				local name = names[i];
				names[i] = name .. ":me";
				workers[id].table = table.concat(names, ",");
				names[i] = name;
			end
			others = rest or ",";
			X.CivvisAiFixRest = others;
			X.CivvisSoloPlans, started = assigned, true;
			for _, id in ipairs(list) do
				if workers[id].look then order[#order + 1] = id; end
			end
			table.sort(order);
			pcall(foresee);
			-- Publish only the two switches used by these workers. An older save
			-- can have different settings from a new game's defaults.
			X.CivvisRivalsTactics = { competition = liveRules, quick = quickTurns };
			diagnostic("ready");
			pcall(function()
				Automation.Log("CIVVIS_SOLO module " .. code.module .. "\n");
				Automation.Log("CIVVIS_SOLO tactics " .. (liveRules and "experimental" or "standard") .. "\n");
			end);
			return true;
		end
		CivvisEmbedded = {
			start = start,
			rests = resting,
			noteActivity = function(open)
				if live() and open and open == X.CivvisSoloOpen and not open.close then
					idle, progressed = 0, true;
					if open ~= watched then open.embeddedProgressed = true; end
				end
			end,
			timeout = function()
				local open = X.CivvisSoloOpen;
				if open then fail(open.seat, "time limit", true); end
			end,
			advance = function(open, dt, moving)
				local ok, progressed = pcall(advance, open, dt, moving);
				if not ok then stop("update error"); return; end
				return progressed;
			end,
			holds = holds,
			finishFrame = function()
				if pending then pending.fresh = nil; end
			end,
			shutdown = function()
				if X.CivvisSoloPlanner == bridge then
					stop();
					X.CivvisSoloPlanner, X.CivvisRivalsEngine, X.CivvisRivalsTactics = nil, nil, nil;
				end
				-- Also when the next game's interface has loaded before this one is gone.
				bridge.leave();
			end,
		};
		X.CivvisSoloPlanner = bridge;
		CivvisSoloLive = live;
		-- Keep the discovery, camera and watchdog path of a person's
		-- Single Player game. Never inherit a stale app's run or database.
		CivvisControlConfig = { RequireHarness = true, SoloEmbedded = true };
	end
	if not pcall(setup) then diagnostic("unavailable"); end
end
