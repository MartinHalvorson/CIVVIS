# Order of work (2026-12-24, 18:55)
1. #9348 (a disaster takes the citizen at work): shipping in background (ghanchor, task b3d2skr25); check that it merged.
2. NEW: the game's disaster wheel in the engine (memory: civvis-the-games-disaster-wheel). `process_disasters`/`disaster_rate` in src/game/disasters.rs roll once a class with whole-map budgets. Build: one roll a turn; floods a river, eruptions an active volcano, x1.3 until the first of that severity there; storms etc. x map tiles/4536; mild tornado does nothing; degrees = 0.5 x CO2 / co2_per_climate_point; no roll on a turn that gains a climate point. Then storms: 8 movement a turn on turns 2 and 3, footprint struck at every step.
   Check with dzsim.py against disasterlog.py; look at what more floods do to city sites, Dams, Aid Requests, mercy.
   Tests that pin today's rates: `every_disaster_follows_the_shipped_rows`, the 56-storm budget. Chaos Monkey's frequency dial must keep working.
3. Leads: King seats leave camps standing 54 turns; Gold a city 16-20% over live at t60-80; boosts with the same goals; RandCalls.csv has 71 kinds of roll, compare others.
Done today: #9603, #9639 merged. Closed: Culture gap, sight gap, slow Deity opening, soldiers lost (an upgrade is not a loss).
