-- Only the Workshop package carrying a verified planner includes this file.
-- The app keeps its existing transport. Otherwise the Mark context owns one
-- code image and a separate, lazily constructed engine for each assigned seat.
-- The agents call the same order dispatcher in either case. The gameplay
-- context never runs a planner, and the planner never receives game objects.
-- Ships in one file with CivvisSoloLive.lua
do
	local X = ExposedMembers;
	X.CivvisRivalsAppLane, X.CivvisRivalsTactics = nil, nil;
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
		local pending, watched, idle, working, frames = nil, nil, 0, 0, 0;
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
			times, stage = open and { looks = 0, board = 0, thinking = 0, orders = 0, last = 0, closing = 0, frames = 0 }, "board";
		end
		local function live()
			return alive and X.CivvisSoloPlanner == bridge;
		end
		local function stop(reason)
			if not live() then return; end
			alive, pending = false, nil;
			-- The current seat already has the human mark. Let the usual
			-- press/release handshake finish it. Leave future seats unmarked,
			-- so Firaxis and the Workshop priorities take over on their turns.
			X.CivvisAiFixRest, X.CivvisRivalsTactics = nil, nil;
			for _, w in pairs(workers) do
				w.engine, w.events, w.answer = nil, {}, nil;
			end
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
			w.engine, w.answer, w.events, w.bytes = nil, nil, {}, 0;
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
		local slice, slowSlice = 0.024, 0.036;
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
		-- With vertical sync a frame lasts until the screen's next refresh. At
		-- 60 Hz an 18 ms batch and a 5 ms draw filled 23 of 33 ms, and planning
		-- ran 54% of the time. No clock shows that gap. So lengthen the batch in
		-- steps while the frames stay as long as they were, and step back when
		-- they do not. A frame that waits for nothing gets longer with the first
		-- step and keeps its usual batch.
		local room = { extra = 0, step = 0.004, hold = 0, fails = 0, late = 0, seen = 0 };
		local function fill(dt, full)
			local prior = room.prior;
			room.prior = room.on and dt or nil;
			if not prior or not room.prior then room.seen = 1; return; end
			local pair = (dt + prior) / 2;
			-- A batch cut short, as a decision's last one, says nothing about
			-- the full one unless its frames were long all the same.
			if not full and (not room.base or pair <= room.base + 0.0015) then return; end
			if not room.base then
				-- The quickest of four pairs: a pause is no measure.
				room.low, room.count = math.min(room.low or pair, pair), (room.count or 0) + 1;
				if room.count < 4 then return; end
				room.base, room.batch, room.low, room.count = room.low, room.window, nil, nil;
				room.seen, room.late = 2, 0;
			end
			-- The first frame after a step still belongs to the batch before it.
			room.seen = room.seen + 1;
			if room.seen < 3 then return; end
			room.seen = 1;
			if pair > room.base + 0.0015 then
				room.late = room.late + 1;
				if room.trying then
					room.extra = math.max(0, room.extra - room.step - 0.001);
					room.step, room.fails = 0.002, math.min(room.fails + 1, 5);
					room.hold, room.trying, room.late = 10 * 2 ^ room.fails, nil, 0;
				elseif room.late >= 2 then
					-- Drawing itself takes longer now, or the usual batch would.
					if room.extra == 0 then room.base, room.batch = nil, nil; end
					room.extra = math.max(0, room.extra - 0.002);
					room.hold, room.late = math.max(room.hold, 20), 0;
				end
				return;
			end
			room.late, room.hold = math.max(0, room.late - 0.25), room.hold - 1;
			room.trying = room.hold <= 0 and room.batch + room.extra + room.step <= 0.036;
			if room.trying then room.extra = room.extra + room.step; end
		end
		local function checkpoint()
			budget = budget - 1;
			if budget <= 0 or (budget % 4 == 0 and clock() >= deadline) then
				co.yield();
			elseif wallDeadline and budget == nextProbe then
				local t = seconds();
				if t and t >= wallDeadline then
					co.yield();
				else
					-- Check the last 8 ms in smaller steps to limit overshoot.
					nextProbe = budget - (longWait and t and wallDeadline - t < 0.008 and 8 or 32);
				end
			end
		end
		local function run(request)
			local w = request.owner;
			if not w.engine then
				w.engine = code.new(request.open.seat, checkpoint);
				-- The rest of this slice belongs to the first decision.
				decisionBudget = budget;
			end
			local result = w.engine:decide(request.input, checkpoint);
			request.input = nil;
			return decode(result, request, w);
		end
		local function advance(open, dt, moving)
			if not live() then return; end
			if pending and (pending.open ~= open or open.close or open.turn ~= pending.turn + late()) then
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
			elseif not open or (not pending and not charged) then
				local quiet = math.min(lastDraw, priorDraw, 1 / 15);
				draw = math.min(dt, math.max(1 / 60, quiet));
				quietFrames = quietFrames + 1;
				oldestDraw, olderDraw, priorDraw, lastDraw = olderDraw, priorDraw, lastDraw, dt;
			end
			if not charged then previousDt, recent = nil, nil; end
			if not open then
				watched, charged = nil, nil;
				return;
			end
			if open ~= watched then
				watched, idle, working, frames, charged, now = open, 0, 0, 0, nil, open.turn;
				scrolling = 0;
			end
			if open.close then stage = "closing"; return; end
			frames = frames + 1;
			if charged then
				-- With a frame-resolution clock, estimate script time from
				-- the frame following a yield, excluding the normal UI draw.
				-- A slow refresh rate alone must not starve every later seat.
				-- Pair consecutive updates. The host can report a short
				-- draw and then account for both callbacks in the next one.
				local cost, target, faster = charged, wallTarget or slice, false;
				if wallTarget and dt > charged then fill(dt, charged > wallTarget * 0.85); else room.prior = nil; end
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
				local cap = charged == 0 and draw > 0.1 and 512 or room.extra > 0 and 2560 or 1536;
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
			if request then working = working + passed; else idle = idle + passed; end
			-- Two minutes without a single dispatch since loading is too slow
			-- for this computer. A later timeout can be one busy seat (Windows
			-- v13, t91 and t100). Keep its limit and the repeated-wait cutoff.
			if working > 120 and not dispatched then stop("time limit"); return; end
			if working > 120 or idle > 40 or frames > 15000 then fail(open.seat, "time limit", true); return; end
			if not request then
				if times.looks > 0 then stage = "last"; end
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
			budget = limit;
			-- Use unscaled seconds. On slow displays allow a quiet draw
			-- or half a busy frame, normally up to 36 ms. A single late update
			-- cannot extend the next batch. Restart after a clock jump.
			local wall = seconds();
			local busyFrame = math.min(dt, lastFrame or 0);
			local window = math.max(0.018, math.min(0.036, math.max(draw, busyFrame / 2)));
			-- At fewer than four updates a second a large attack can time
			-- out waiting for draws. After 24 s of work on a stationary map
			-- allow one sixth of the shorter of the last two frames, up to
			-- 45 ms. Keep the UI clock deadline and the whole turn limit.
			longWait = wall and not moving and working > 24 and working > frames / 4 and busyFrame > 6 * 0.036;
			if longWait then window = math.min(0.045, busyFrame / 6); end
			deadline = begin + slice * scale;
			-- A map that moves keeps its short frames.
			room.on = wall and not moving and not longWait and window < slowSlice;
			if room.on then
				room.window = window;
				window = (room.batch or window) + room.extra;
				deadline = begin + math.max(slice, window) * scale;
			end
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
			if decisionBudget then
				request.owner.spent = request.owner.spent + decisionBudget - budget;
			end
			if co.status(request.thread) == "dead" then
				pending = nil;
				if X.CivvisSoloOpen ~= open or open.close then fail(open.seat, "late decision"); return; end
				request.thread, request.rows = nil, result;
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
			function port.loaded() w.loaded = true; end
			-- Whether this seat's next board goes to a new engine, which has
			-- seen nothing of the map (`exportTiles`).
			function port.whole() return w.whole == true; end
			function port.closing(turn)
				local open = X.CivvisSoloOpen;
				return open and open.seat == seat and open.turn == turn + late() and open.close == "agent";
			end
			port.discards = discards;
			function port.emit(kind, payload, line, queued)
				if not live() or kind == "await" or payload.terminal_snapshot then return; end
				if kind == "seat" then
					if payload.local_player ~= seat then stop("wrong seat"); return; end
					w.seat = line;
				end
				if resting(seat) then return; end
				-- A late queue notification cannot reopen a seat that has
				-- already requested handoff. Keep receipts for the next turn.
				if kind == "state" and port.closing(payload.turn) then return; end
				local turn = (tonumber(payload.turn) or 0) + late();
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
				if not started or not w.plan or not open or open.seat ~= seat
						or open.turn ~= turn or open.close or pending
						or (w.answer and (w.answer.turn > payload.turn
							or (w.answer.turn == payload.turn and w.answer.frame >= frame))) then
					fail(seat, "unexpected board");
					return;
				end
				w.answer = nil;
				-- Who it is and what game this is was said once, at the start.
				if w.whole and w.seat then table.insert(w.events, 1, w.seat); end
				w.whole = nil;
				local current = payload.government;
				w.government = type(current) == "string" and current ~= "" and current or nil;
				if w.government then w.seen[w.government] = true; end
				if w.turn ~= open.turn then w.turn, w.spent = open.turn, 0; end
				local head = string.format('{"seat":%d,"turn":%d,"frame":%d,"plan":"%s","format":"tsv","table":"%s"}',
					seat, payload.turn, frame, w.plan, w.table);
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
			-- a game plays the same on every computer.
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
			timeout = function()
				local open = X.CivvisSoloOpen;
				if open then fail(open.seat, "time limit", true); end
			end,
			advance = function(open, dt, moving)
				local ok, progressed = pcall(advance, open, dt, moving);
				if not ok then stop("update error"); return; end
				return progressed;
			end,
			finishFrame = function()
				if pending then pending.fresh = nil; end
			end,
			shutdown = function()
				if X.CivvisSoloPlanner == bridge then
					stop();
					X.CivvisSoloPlanner, X.CivvisRivalsEngine, X.CivvisRivalsTactics = nil, nil, nil;
				end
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
