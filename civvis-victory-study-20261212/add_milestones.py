from pathlib import Path
p=Path('tools/victory_gene_recovery.py')
s=p.read_text().replace('"""Compare two', '"""Compare two')
s=s.replace('    measures = [(measurements(x), measurements(y)) for x, y in pairs]', '''    # Every map stays in the denominator, even when a seat was eliminated
    # or the race was decided before the deadline.
    if all("milestones" in row for pair in pairs for row in pair):
        goals = ({"humanism": 100, "cold_war": 145, "targeted_tourism": 155}
                 if a["victory"] == "culture" else {"chemistry": 140, "rocketry": 150})
        for milestone, turn in goals.items():
            wins[f"{milestone}_by_{turn}"] = binary([
                (x["milestones"].get(milestone, math.inf) <= turn,
                 y["milestones"].get(milestone, math.inf) <= turn) for x, y in pairs])
    measures = [(measurements(x), measurements(y)) for x, y in pairs]''')
s=s.replace('        out["tourist_pct_at_decision"] = result["our_culture"]["percent"]','''        out["tourist_pct_at_decision"] = result["our_culture"]["percent"]
        if "targeted_tourism" in result["our_culture"]:
            out["targeted_tourism"] = result["our_culture"]["targeted_tourism"]''')
# Outcomes include both wins and milestones.
s=s.replace('    wins = {key:', '    outcomes = {key:').replace('        wins[','        outcomes[').replace('settings=settings, wins=wins,','settings=settings, outcomes=outcomes,')
s=s.replace('        if row["arm"] != arm','        if row.get("quick_stop"):\n            raise ValueError(f"incomplete game at seed {seed}")\n        if row["arm"] != arm')
p.write_text(s)
p=Path('tools/test_victory_gene_recovery.py')
s=p.read_text().replace('["wins"]','["outcomes"]').replace('        a["first_victory"]["our_alive"] = False','''        a["first_victory"]["our_alive"] = False
        a["milestones"] = {"humanism": 101}
        b["milestones"] = {"humanism": 100, "cold_war": 145}''').replace('        metrics = out["metrics"]','''        self.assertEqual(out["outcomes"]["cold_war_by_145"]["gained"], 1)
        self.assertEqual(out["outcomes"]["humanism_by_100"]["base"], 0)
        self.assertEqual(out["outcomes"]["targeted_tourism_by_155"]["gained"], 0)
        metrics = out["metrics"]''')
p.write_text(s)
