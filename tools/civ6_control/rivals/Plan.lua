-- Pure decisions over one player's observations. The build prepends the Elo
-- tables and condition IDs. No RNG calls and no dependence on table iteration
-- order. Ages, cooldowns and opening windows are in Standard-speed turns.
local function earlyReligion(s)
    return s.age < 140 and s.era < 4
end

local function available(s, lane)
    if not s.enabled[lane] then return false end
    if lane == "holy" then
        return s.founded or s.prophet or (s.canFound and earlyReligion(s))
    end
    return true
end

local function ranked(enabled, elo, religion, seats, seed)
    local choices = {}
    for _, lane in ipairs(lanes) do
        if enabled[lane] and (lane ~= "holy" or religion) then choices[#choices+1] = lane end
    end
    table.sort(choices, function(a, b)
        if elo[a] == elo[b] then return a < b end
        return elo[a] > elo[b]
    end)
    -- Deal Score before checking the founder restrictions so a swap
    -- cannot take the only religion seat away from its eligible leader.
    if enabled.tally and seats and seats >= 3 then
        local last = #choices + 1
        table.insert(choices, seed % 2 == 1 and math.min(seats, last) or last, "tally")
    end
    return choices
end

-- Deal once for the table. If a leader cannot recruit a Prophet, swap
-- the religion opening with a legal founder. Dropping a lane from just
-- one player's rotation can duplicate a specialty and lose another.
local function mixedOpenings(config, order, excluded)
    local dealt = {}
    if config.mode ~= "mixed" and config.mode ~= "split" then return dealt end
    if not config.enabled.holy or #order < 2 then return dealt end
    -- If everyone has the same options, the ordinary per-seat draft suffices.
    local allowed, blocked = false, false
    for _, id in ipairs(order) do
        if excluded(id) then blocked = true else allowed = true end
    end
    if not (allowed and blocked) then return dealt end
    local elo = ratings[reference(config.duel, config.enabled)]
    local choices = ranked(config.enabled, elo, true, #order, config.seed)
    local width = math.min(#choices, #order)
    for i, id in ipairs(order) do
        dealt[id] = choices[1 + ((i - 1 + config.seed) % width)]
    end
    for _, id in ipairs(order) do
        if dealt[id] == "holy" and excluded(id) then
            for _, other in ipairs(order) do
                if dealt[other] ~= "holy" and not excluded(other) then
                    dealt[id], dealt[other] = dealt[other], dealt[id]
                    break
                end
            end
        end
    end
    return dealt
end

local function draft(s, elo)
    if s.dealt and earlyReligion(s) and available(s, s.dealt) then return s.dealt end
    -- A late start, a closed religion race or no eligible founders.
    local mixed = s.mode == "mixed" or s.mode == "split"
    local choices = ranked(s.enabled, elo, available(s, "holy"), mixed and s.seats, s.seed)
    if #choices == 0 then return "score" end
    local width = math.min(#choices, s.seats)
    return choices[1 + ((s.seat + s.seed) % width)]
end

-- "Strongest" deals what the game's own AI wins with, which is not what a
-- CIVVIS strategy wins with: the ratings above come from the simulator. In 146
-- real six-player Deity games that a stock AI won with every victory enabled
-- it took science 105 times, score 18, culture 17, diplomacy 3, religion 3 and
-- conquest never. Religion and conquest are out of the running while a proven path is
-- open. Duels end differently and keep the ratings.
local record = {moonshot = 14, tourist = 4, swing = -8}
local function proven(s)
    if s.mode == "strong" and not s.duel and (s.enabled.moonshot or s.enabled.tourist) then return record end
end

-- Close enough to another victory to finish that one first. `nearly`: a step away from it, with one civilization left to
-- convert, one session of the World Congress to go or nine tenths of the visitors.
local function finishing(s, lane, nearly)
    if lane == "swing" then return s.dvp >= (nearly and s.goal - 3 or 0.7 * s.goal) end
    if lane == "tourist" then return (s.tourOwn or 0) >= (nearly and 0.9 or 0.7) end
    local won = s.faithOwn or 0
    return lane == "holy" and s.majors ~= nil and 3 * won >= 2 * s.majors and (not nearly or won >= s.majors - 1)
end

-- adaptive_early_victory.rs, split_opening. Only the public roster
-- determines the scarce races. Count from the last computer seat so
-- two Jacks do not both spend the opening chasing the same Prophet.
local function adaptiveOpening(s)
    if (s.mode ~= "jack" and s.mode ~= "forward") or s.age >= 50 or s.turnLimit < 400 then return end
    local open, majors = s.enabled, s.originalMajors
    if majors < 2 or (majors >= 4 and s.era > 2 and not open.swing) then return end
    if open.moonshot and not (open.swing or open.tourist or open.holy) then return "moonshot" end
    if majors == 2 then
        if open.swing and (s.era >= 4 or open.holy) then return "swing" end
        if available(s, "holy") then return "holy" end
        if open.tourist then return "tourist" end
        return
    end
    local scarce
    if s.era >= 2 then
        scarce = {"swing", "holy", "swing"}
    elseif majors <= 4 and open.tourist and s.difficulty >= majors + 2 then
        scarce = {"holy"}
    elseif majors <= 4 then
        scarce = {"holy", "swing"}
    else
        scarce = {"swing", "holy"}
    end
    local after = s.seats - s.seat - 1
    for _, key in ipairs(scarce) do
        if open[key] then
            if after == 0 then
                if available(s, key) then return key end
                break
            end
            after = after - 1
        end
    end
    if open.tourist then return "tourist" end
    if open.moonshot and majors >= 4 and s.scoreEnabled then return "moonshot" end
    if open.swing then return "swing" end
    if available(s, "holy") then return "holy" end
end

-- JackOfAllTrades compares the opening prior to investments that can still
-- pay. A faith bank is no longer evidence for religion once founding closes.
local function choose(s, old)
    -- The full planner keeps its original identity across the turn to Science.
    -- Mirror it here in Standard turns (80 Online), including on reload.
    local mixed = s.mode == "mixed" or s.mode == "split"
    local elo = ratings[reference(s.duel, s.enabled)]
    local picked = mixed and not old.opening and draft(s, elo)
    local points = mixed and (old.opening == "tally" or picked == "tally")
    if s.enabled.tally and (s.mode == "tally" or points) then
        if 100 * s.age >= 32 * math.min(s.turnLimit, 500) then
            for _, lane in ipairs({"moonshot", "swing", "tourist"}) do
                if s.enabled[lane] then return lane, "tally" end
            end
        end
        return "score", "tally"
    end
    -- ProdMaxxer (production_first.rs) spends the first 48% of the
    -- shorter of the game clock and the speed clock building industry.
    -- Choose by time even when loading a save played by the companion.
    if s.mode == "foundry" then
        if 100 * s.age < 48 * math.min(s.turnLimit, 500) then return "foundry", "foundry" end
        for _, lane in ipairs({"moonshot", "tourist", "swing"}) do
            if s.enabled[lane] then return lane, "foundry" end
        end
        return "score", "foundry"
    end
    local known = proven(s)
    local opening = old.opening
    if not opening then
        if known then
            local culture = s.enabled.tourist and ((s.seat + s.seed) % 5 == 0 or not s.enabled.moonshot)
            opening = culture and "tourist" or "moonshot"
        else
            opening = picked or (s.mode == "strong" and draft(s, elo)) or s.mode
            -- Between two players a religion needs only the other one's cities. In our Deity test duels it won five games of
            -- eight, the first on turn 58 (Online), and the simulator's ratings do not know that.
            if s.duel and opening ~= s.mode and available(s, "holy") then opening = "holy" end
        end
    end
    -- Remember the identity separately from its current target. Keep
    -- an opening already written into a save while it remains possible.
    local adaptive = adaptiveOpening(s)
    if adaptive and old.lane and available(s, old.lane) then adaptive = old.lane end
    local pressure = {
        holy = (s.founded and 42 or 0) + (s.prophet and 30 or 0) + math.min(s.sites * 7, 21),
        tourist = math.min(s.theaters * 9, 36) + math.min(35, s.tourism / 4)
            + math.min(14, math.max(0, (s.culture - s.science) / 3)),
        moonshot = math.min(s.campuses * 8, 32) + math.min(16, math.max(0, (s.science - s.culture) / 3))
            + (s.rocketry and 45 or 0) + (s.spaceports > 0 and 35 or 0),
        swing = math.min(60, 60 * s.dvp / s.goal) + math.min(15, s.favor / 12),
        siege = math.min(32, s.troops * 3) + (s.atWar and 8 or 0) + (s.advantage and 15 or 0),
    }
    local best, top = "score", -math.huge
    local score = {}
    for _, lane in ipairs(lanes) do
        if available(s, lane) and (not known or known[lane]) then
            local prior = known and known[lane] or math.max(-8, math.min(14, (elo[lane] - 1300) / 45))
            score[lane] = pressure[lane] + prior + (lane == opening and 36 or 0)
            if score[lane] > top then best, top = lane, score[lane] end
        end
    end
    -- Four points for Liberty can end the game, but only a legal build
    -- should interrupt a committed race. Keep an expedition moving.
    if score.moonshot and s.launched then return "moonshot", opening end
    if score.swing and s.statueReady and s.statueOpen and s.dvp >= s.goal - 4 then
        return "swing", opening
    end
    -- A named specialist keeps its assignment despite a rival plan's
    -- higher score. Keep the two immediate finishes above, and adapt if
    -- the chosen victory is disabled or the Prophet race has closed.
    if score[s.mode] then return s.mode, opening end
    if adaptive and score[adaptive] and not s.rocketry then return adaptive, opening end
    -- Every win of these rivals in our recorded Deity games was a space win. The
    -- game's own AI orders a Spaceport one to three turns after Rocketry whatever
    -- the plan, but under another plan nothing hurries it: the seat with the most
    -- Science changed its plan twenty turns later and lost to one with half as much.
    if score.moonshot and s.rocketry and not pressure[s.mode] and not finishing(s, old.lane) then
        return "moonshot", opening
    end
    if old.lane and score[old.lane] then
        -- From a Spaceport it is fifty turns to the win, so a victory that is only a step away comes first.
        if s.age < old.since + 18 or top < score[old.lane] + 14 or finishing(s, old.lane, true) then return old.lane, opening end
    end
    return best, opening
end

local function objective(s, lane)
    if lane == "foundry" then return "INDUSTRY" end
    if lane == "holy" then
        if not s.founded and not s.prophet then return "FOUND" end
        if not s.founded then return "TEMPLE" end
        if s.temples == 0 or (s.cities >= 3 and s.sites < 2) then return "TEMPLE" end
        return "SPREAD"
    elseif lane == "tourist" then
        if s.theaters >= 2 and (s.era >= 3 or s.humanism) then return "TOUR" end
        return "STAGE"
    elseif lane == "moonshot" then
        if s.spaceports > 0 then
            if s.needsTech then return "RESEARCH" end
            return s.launched and "LASER" or "LAUNCH"
        end
        if s.rocketry then return "PORT" end
        if s.cities >= 3 and s.campuses >= 2 then return "INDUSTRY" end
        return "CAMPUS"
    elseif lane == "swing" then
        if s.statueOpen and s.statueReady then return "STATUE" end
        return s.era >= 2 and "CONGRESS" or "ENVOYS"
    elseif lane == "siege" then
        if s.flight then return "AIR" end
        if s.troops >= 4 and s.melee and (s.atWar or s.advantage) then return "SIEGE" end
        return "MUSTER"
    end
    return "SCORE"
end

-- A public warning must exist before we use the tournament clock. Once
-- comparable games are finishing, act sooner on a race already in progress.
-- Suppress counters the empire cannot use (no religion or a full spy corps).
local function counter(s, lane)
    local bands = windows[reference(s.duel, s.enabled)]
    local best, top = nil, 0
    local function consider(target, key, risk)
        if not s.enabled[target] then return end
        local band = bands[target]
        if band and s.age >= 2 * band.early then risk = risk + 10 end
        if risk > top then best, top = key, risk end
    end
    if s.founded and s.conversionRisk then consider("holy", "DENY_FAITH", 85) end
    -- One session can be worth six points and the next is 20 turns away
    -- (Online): favor saved only from the last four points on comes too late.
    if s.rivalDvp and s.rivalDvp >= s.goal - 8 and lane ~= "swing" then
        consider("swing", "DENY_VOTE", 80 + 3 * (4 + s.rivalDvp - s.goal))
    end
    if s.rivalSpace and not s.spyBlocked and not s.queuedSpy and (s.spies or 0) < math.min(2, s.spyCapacity or 2) then
        consider("moonshot", "DENY_SPACE", s.rivalLaunched and 90 or 68)
    end
    if s.rivalTour and lane ~= "tourist" then
        consider("tourist", "DENY_TOUR", math.min(95, 100 * s.rivalTour))
    end
    return best
end

-- ForwardSettle's par-site payback calculation (no_city_limit.rs). Both
-- sides are in Standard turns, cost comes from the city's actual queue.
-- Use the early quartile for this race as a conservative deadline when
-- available. In a local game openPlaces already checked quality, reach and
-- spacing on revealed land. Without that report keep the scout test.
local function canRepay(s, lane)
    if not s.settlerCost then return false end
    if not s.places and (lane == "tourist" or not s.frontier or s.walkers > 0) then return false end
    local band = windows[reference(s.duel, s.enabled)][lane]
    local horizon = math.min(0.78 * s.turnLimit, band and 2 * band.early or math.huge)
    local left = horizon - s.age
    local earning = left - 18 - 22
    if earning <= 0 then return false end
    local par = 0.8 * 0.5 * (0.5 / 2.25) * earning * earning
    local alternative = s.settlerCost * (0.04 / 1.5) * left
    local citizen = 2 * math.min(12, left)
    return par > alternative + citizen
end

-- The simulator stops at a core of six by turn 45 (Online). In the real game
-- the later winners are the seats with the most cities at turns 75 to 100, and
-- the stock AI has six by turn 75 without being asked.
local function wantsCity(s, lane)
    return s.age < 200 and s.era <= 4 and s.cities + s.walkers + (s.queuedSettlers or 0) < (lane == "tourist" and 8 or 10)
end

-- no_city_limit_width_for counts both trained Settlers and those in
-- production. openPlaces has already reserved the walkers' destinations.
-- Without this local report keep the one-queue rule.
local function settlerQueues(s)
    if not s.places then return 1 end
    local width = 1
    if s.cities >= 2 and s.troops >= s.cities then
        width = math.min(6, 1 + math.floor(s.cities / 2))
    end
    return math.min(s.places, width - s.walkers)
end

-- A war with nobody near is no reason to stay home. An exposed seat, or one with
-- an enemy in sight, answers with GUARD or SCREEN before it thinks of settling.
local function canTravel(s)
    return s.cities > 0 and (not s.atWar or s.nearby == 0)
end

-- One short-term priority. Do not compound every possible alarm on a single
-- build queue. Under attack even a space bid steps aside, but retains its lane.
local function response(s, lane, job, guardUntil, screen)
    if s.age < guardUntil then return "GUARD" end
    if s.bankrupt then return "CREDIT" end
    if job == "STATUE" or job == "PORT" or job == "RESEARCH" or job == "LAUNCH" or job == "LASER" then
        return nil
    end
    if screen then return "SCREEN" end
    local answer = counter(s, lane)
    if answer then return answer end
    if s.coast > 0 and s.coast * 2 >= s.cities and s.atWar and s.navy < 2 then return "FLEET" end
    if s.cities == 0 then return nil end
    -- Count walkers and queues toward the opening target. Respect a Prophet
    -- race and the first Campus under construction. Before that Campus is
    -- placed a rival can still reach two cities before Writing.
    local reserved = (lane == "moonshot" and s.cities >= 2 and s.campusStarted)
        or job == "FOUND" or (lane == "siege" and s.troops < 3)
    local limit = settlerQueues(s)
    local ready = not reserved and canTravel(s) and s.canSettle and (s.queuedSettlers or 0) < limit
    local another = ready and wantsCity(s, lane) and (s.places ~= nil or s.walkers <= 1)
    if another and s.age < 90 then return "EXPAND", limit end
    -- After the opening a Trader costs less than a city and pays at once.
    if ready and (s.frontier or s.tradeGap <= 0) and canRepay(s, lane) then return "EXPAND", limit end
    if s.tradeGap > 0 then return "TRADE" end
    if another then return "EXPAND", limit end
    return nil
end

-- Who is about to win, if it is somebody else. In twenty watched games a seat on
-- its way to a win was the friend or ally of half its rivals from turn 80 to the
-- end and at war with one in twenty-five. The first answer is early enough to
-- stop being friends: a friendship lasts 30 turns, and a friend cannot be
-- attacked. The second is whether it is time to fight.
local function leader(s)
    if s.enabled.moonshot and s.launchedId then return s.launchedId, true end
    local near
    if s.enabled.holy and s.faithId then
        if 2 * s.faithWon >= s.majors then return s.faithId, true end
        if 3 * s.faithWon >= s.majors then near = s.faithId end
    end
    if s.enabled.swing and s.voteId and s.rivalDvp > s.dvp then
        if s.rivalDvp >= 0.7 * s.goal then return s.voteId, true end
        if s.rivalDvp >= 0.4 * s.goal then near = near or s.voteId end
    end
    if s.enabled.tourist and s.tourId then
        if s.rivalTour >= 0.9 then return s.tourId, true end
        near = near or s.tourId
    end
    return near, false
end

-- One rival alone would only hand over its cities. Half the leader's strength,
-- and as much as it together with everyone else met, who are asked the same
-- question. Not beside a war it is losing, or while its own ship is flying.
local function attacks(s, target, support)
    if s.launched or (s.atWar and s.outmatched) or s.bankrupt or support == "GUARD" or s.cities < 3 then return false end
    -- A religion that already leads in half of the civilizations wins in peace.
    -- Only at war can soldiers condemn its Missionaries, so strength no longer counts.
    if target == s.faithId and 2 * (s.faithWon or 0) >= s.majors then return true end
    local theirs, all = s.rivals[target] or 0, s.strength
    for id, strength in pairs(s.rivals) do
        if id ~= target then all = all + strength end
    end
    return theirs > 0 and 2 * s.strength >= theirs and all >= theirs
end

local function plan(s, old)
    local lane, opening = choose(s, old)
    local job = objective(s, lane)
    local guardUntil = old.guardUntil or 0
    local thin = s.troops < math.max(3, s.cities)
    local exposed = s.atWar and (s.outmatched or thin)
    local near, enemy = s.nearby or 0, s.enemyNear or 0
    -- A distant war can last an era. Keep the main plan active behind
    -- a light defensive priority unless an actual threat reaches a city.
    -- Without reliable visibility, preserve the original defensive rule.
    if s.attacked or (exposed and (s.nearby == nil or enemy > 0)) or enemy >= 2 then
        guardUntil = s.age + 4
    elseif (exposed and s.approaching) or (s.rangedThreat and (enemy > 0 or s.wallDamage))
        or near >= 3 or (near >= 2 and (s.troops == 0 or s.wallDamage)) then
        -- Even a strong army can be elsewhere when a ranged attack starts.
        guardUntil = math.max(guardUntil, s.age + 2)
    elseif s.age < guardUntil and not s.atWar and s.nearby == 0 then
        -- A clear report at peace ends a stale alert. Missing sight is not a clear report.
        guardUntil = 0
    end
    local screen = exposed or enemy > 0 or near >= 2 or (near > 0 and thin)
    local support, settlerLimit = response(s, lane, job, guardUntil, screen)
    -- A settling party that starts while the only city has one citizen never asks
    -- for its Settler: Civ VI waits 11 turns, gives it up and starts another. So
    -- the second party waits for the second citizen and gets the first Settler.
    local settling = support ~= "GUARD" and canTravel(s) and s.places ~= 0 and (s.walkers > 0 or (s.queuedSettlers or 0) > 0
        or ((s.cities > 1 or s.canSettle) and wantsCity(s, lane)))
    local rival, now = leader(s)
    local target = now and attacks(s, rival, support) and rival or nil
    -- With no enemy near, a soldier for every city is enough, unless a neighbor is much stronger or it is time to stop a winner.
    local calm = not target and lane ~= "siege" and support ~= "GUARD" and support ~= "SCREEN" and support ~= "FLEET" and not screen
        and s.troops >= math.max(3, s.cities) and s.neighbour ~= nil and 4 * s.strength >= 3 * s.neighbour
    return {
        calm = calm,
        fears = rival, urgent = now, attacks = target,
        full = s.places == 0,
        -- A separate offensive must never divert a counter-war or a home defence.
        campaign = lane == "siege" and not now and not s.launched and not s.atWar
            and not s.bankrupt and not s.attacked and s.nearby == 0 and support ~= "GUARD"
            and s.cities >= 3 and s.troops >= math.max(4, s.cities) and s.melee
            and {strength = s.strength, rivals = s.rivals} or nil,
        lane = lane, opening = opening, job = job, support = support, guardUntil = guardUntil, settlerLimit = settlerLimit,
        -- The expansion operation must run even beyond the opening
        -- city target when the payback test asked for another Settler.
        settling = settling or support == "EXPAND",
        -- A single discovery can win without changing the plan for cities or
        -- troops. Respect a player's choice of a different specialist.
        lastPoint = s.enabled.swing and s.goal > 1 and s.dvp == s.goal - 1
            and (s.mode == "swing" or not victories[s.mode] and (s.mode ~= "foundry" or lane == "swing")),
        since = lane == old.lane and old.since or s.age,
    }
end
