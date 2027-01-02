#!/usr/bin/env python3
"""The live screen's deal and its reader (docs/LIVE_SCREEN.md)."""

from __future__ import annotations

import contextlib
import io
import json
import random
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

import lane_force  # noqa: E402
import live_screen as screen  # noqa: E402

REPO = TOOLS.parent
RULES = {"walls-first": ("city production",), "walls-last": ("city production", "army orders"),
         "ask-friends": ("diplomacy",), "sell-iron": ("trade deals",), "gifts": ("gold purchases",),
         "march": ("army orders",)}


def seatable(tag):
    if tag == "gone":
        return {"arm_flag": None, "reason": "unknown tag"}
    return {"arm_flag": "--civvis-with", "reason": "an opt-in"}


def deal(tags, **words):
    return screen.deal(tags, rules=RULES, live_arm=seatable, **words)


class TheDeal(unittest.TestCase):
    def test_rules_about_different_decisions_share_a_game(self):
        self.assertEqual(deal(["walls-first", "ask-friends", "sell-iron"]),
                         (["walls-first", "ask-friends", "sell-iron"], {}))

    def test_a_pair_on_the_same_decision_keeps_the_first_and_names_the_second(self):
        kept, idle = deal(["walls-first", "ask-friends", "walls-last"])
        self.assertEqual(kept, ["walls-first", "ask-friends"])
        self.assertEqual(list(idle), ["walls-last"])
        self.assertIn("same decision as walls-first: city production", idle["walls-last"])

    def test_two_versions_of_a_rule_and_a_rule_off_the_menu_do_not_share_a_game(self):
        self.assertIn("another version of march", deal(["march", "march-2"])[1]["march-2"])
        kept, idle = deal(["march", "stranger"])
        self.assertEqual(kept, ["march"])
        self.assertIn("stranger not in deploy/live-screen-rules.txt", idle["stranger"])

    def test_one_rule_alone_needs_no_menu(self):
        """The slot dealt one unlisted rule before there was a menu, and still may."""
        self.assertEqual(deal(["stranger"]), (["stranger"], {}))

    def test_a_forced_or_withheld_rule_is_idle_and_the_others_are_still_dealt(self):
        """2026-12-22: the slot's rule was on the force list and nobody knew."""
        kept, idle = deal(["walls-first", "ask-friends", "sell-iron"], with_=["walls-first"], without=["sell-iron"])
        self.assertEqual(kept, ["ask-friends"])
        self.assertIn("force list", idle["walls-first"])
        self.assertIn("withholds it", idle["sell-iron"])

    def test_a_game_carries_four_rules_and_no_unseatable_one(self):
        kept, idle = deal(["gone", "walls-first", "ask-friends", "sell-iron", "gifts", "march"])
        self.assertEqual(kept, ["walls-first", "ask-friends", "sell-iron", "gifts"])
        self.assertEqual(set(idle), {"gone", "march"})
        self.assertIn("at most 4", idle["march"])

    def test_the_words_of_a_run_pair_up_or_are_refused(self):
        self.assertEqual(screen.arms_of("a,b", "on,off"), {"a": "on", "b": "off"})
        self.assertEqual(screen.arms_of(None, None), {})
        for words in (("a,b", "on"), ("a", "maybe"), (None, "on"), ("a", None)):
            with self.subTest(words=words), self.assertRaises(ValueError):
                screen.arms_of(*words)


class TheMenu(unittest.TestCase):
    def test_no_rule_on_the_menu_is_played_one_way_by_a_list(self):
        """The slot's rule was armed in deploy/live-force-on.txt by a pull
        request (#8377), and every game of the next day compared nothing. A
        request that does it again fails here."""
        base = set(lane_force.parse((REPO / "deploy" / "live-force-on.txt").read_text(encoding="utf-8")))
        listed = {"deploy/live-force-on.txt": base,
                  **{f"the {lane} lane list": set(lane_force.read(lane)) for lane in lane_force.lane_files()}}
        for rule in screen.menu():
            for name, tags in listed.items():
                self.assertNotIn(rule, tags, f"{rule} is on {name}: take it off there, or off {screen.MENU.name}")

    def test_every_rule_on_the_menu_can_be_dealt_live(self):
        for rule in screen.menu():
            self.assertEqual(screen.deal([rule]), ([rule], {}))

    def test_the_first_four_rules_share_a_game(self):
        first = list(screen.menu())[:screen.MAX_RULES]
        self.assertEqual(screen.deal(first), (first, {}))

    def test_the_versioned_repo_slot_deals_four_orthogonal_rules_against_every_live_list(self):
        text = screen.REPO_SLOT.read_text(encoding="utf-8")
        self.assertTrue(text.endswith("\n"), "end deploy/live-screen-slot.txt with one newline")
        line = text[:-1]
        self.assertNotIn("\n", line)
        self.assertFalse(re.search(r"\s", line), "whitespace drops the screen at the supervisor boundary")
        raw_tags = line.split(",")
        self.assertEqual(len(raw_tags), screen.MAX_RULES)
        self.assertEqual(len(raw_tags), len(set(raw_tags)))
        base = lane_force.parse((REPO / "deploy" / "live-force-on.txt").read_text(encoding="utf-8"))
        self.assertEqual(screen.deal(raw_tags, with_=base), (raw_tags, {}))
        for lane in lane_force.lane_files():
            combined = [*base, *lane_force.read(lane)]
            self.assertEqual(screen.deal(raw_tags, with_=combined), (raw_tags, {}), lane)

    def test_every_rule_on_the_menu_exists_in_genes_rs_with_zero_family_duplicates(self):
        import genes  # noqa: PLC0415

        registry = {
            row.tag: row
            for row in genes.genes_from_text((REPO / "src" / "ai" / "advanced" / "genes.rs").read_text(encoding="utf-8"))
        }
        menu_rules = screen.menu()
        self.assertGreaterEqual(len(menu_rules), 8)
        seen_families: dict[str, str] = {}
        for tag in menu_rules:
            self.assertIn(tag, registry, f"{tag} in {screen.MENU.name} does not exist in src/ai/advanced/genes.rs")
            fam = lane_force.family(tag)
            self.assertNotIn(fam, seen_families, f"{tag} shares version family {fam!r} with {seen_families.get(fam)}")
            seen_families[fam] = tag

    def test_repo_menu_fills_full_four_orthogonal_slots_cleanly_across_two_waves(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot1 = root / "slot-wave1"
            slot2 = root / "slot-wave2"
            local_force = root / "local-force"
            slot1.write_text("", encoding="utf-8")
            slot2.write_text("", encoding="utf-8")

            # Wave 1: fills 4/4 orthogonal slots cleanly from empty slot.
            plan1 = screen.plan_refill(slot_path=slot1, local_force_path=local_force, environ={})
            self.assertIsNone(plan1["error"])
            self.assertEqual(len(plan1["after"]), screen.MAX_RULES)
            self.assertEqual(plan1["open_slots_after"], 0)
            screen.apply_refill(plan1, slot_path=slot1)
            kept1, idle1 = screen.deal(plan1["after"])
            self.assertEqual(kept1, plan1["after"])
            self.assertEqual(idle1, {})

            # Wave 2: with Wave 1 retired/withheld, menu still fills a second full 4/4 orthogonal set.
            plan2 = screen.plan_refill(
                slot_path=slot2,
                local_force_path=local_force,
                environ={"CIVVIS_WITHOUT": ",".join(plan1["after"])},
            )
            self.assertIsNone(plan2["error"])
            self.assertEqual(len(plan2["after"]), screen.MAX_RULES)
            self.assertEqual(plan2["open_slots_after"], 0)
            self.assertEqual(set(plan1["after"]) & set(plan2["after"]), set())
            kept2, idle2 = screen.deal(plan2["after"], without=plan1["after"])
            self.assertEqual(kept2, plan2["after"])
            self.assertEqual(idle2, {})

    def test_a_line_the_reader_cannot_place_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "menu.txt"
            for text in ("a", "a =", "a = tea", "a = diplomacy\na = research"):
                path.write_text(text)
                with self.subTest(text=text), self.assertRaises(ValueError):
                    screen.menu(path)
            path.write_text("# note\n\na = diplomacy, research  # why\n")
            self.assertEqual(screen.menu(path), {"a": ("diplomacy", "research")})


class TheHostCheck(unittest.TestCase):
    def check(self, slot, forced="", environ=None, repo_slot=None):
        with tempfile.TemporaryDirectory() as directory:
            paths = {name: Path(directory) / name for name in ("SLOT", "REPO_SLOT", "LOCAL_FORCE", "REPO_FORCE")}
            if slot is not None:
                paths["SLOT"].write_text(slot)
            if repo_slot is not None:
                paths["REPO_SLOT"].write_text(repo_slot)
            paths["REPO_FORCE"].write_text(forced + "\n")
            out = io.StringIO()
            with mock.patch.multiple(screen, **paths), mock.patch.dict("os.environ", environ or {}, clear=True), \
                    contextlib.redirect_stdout(out):
                code = screen.main(["check"])
            return code, out.getvalue()

    def test_the_check_fails_loudly_on_every_way_a_slot_goes_idle(self):
        first, second = list(screen.menu())[:2]
        self.assertEqual(self.check(f"{first},{second}\n"), (0, f"dealt: {first}\ndealt: {second}\n"))
        for slot, repo_slot, forced, environ, said in (
                (f"{first},{second}", None, f"x,{second}", {}, f"{second} is dealt to no game: it is on this host's force"),
                (None, None, "", {}, "names no rule"),
                ("", "", "", {}, "names no rule"),
                (None, f"{first}, {second}", "", {}, "holds a space"),
                (f"{first}, {second}", f"{first},{second}\n", "", {}, "holds a space"),
                (first, f"{first},{second}\n", "", {"CIVVIS_SCREEN_GENE": second}, "different rules")):
            with self.subTest(slot=slot, repo_slot=repo_slot, forced=forced):
                code, out = self.check(slot, forced, environ, repo_slot=repo_slot)
                self.assertEqual(code, 1)
                self.assertIn("LIVE SCREEN SLOT IDLE", out)
                self.assertIn(said, out)

    def test_repo_slot_fallback_and_override_precedence(self):
        first, second, third = list(screen.menu())[:3]
        expected_two = f"dealt: {first}\ndealt: {second}\n"
        # Missing or empty local slot falls back to repo_slot.
        self.assertEqual(self.check(None, repo_slot=f"{first},{second}\n"), (0, expected_two))
        self.assertEqual(self.check("", repo_slot=f"{first},{second}\n"), (0, expected_two))
        self.assertEqual(self.check("\n", repo_slot=f"{first},{second}\n"), (0, expected_two))
        # Non-empty local slot overrides repo_slot.
        self.assertEqual(self.check(f"{third}\n", repo_slot=f"{first},{second}\n"), (0, f"dealt: {third}\n"))
        # CIVVIS_SCREEN_GENE overrides repo_slot without conflict when local slot is absent or empty.
        self.assertEqual(
            self.check(None, environ={"CIVVIS_SCREEN_GENE": third}, repo_slot=f"{first},{second}\n"),
            (0, f"dealt: {third}\n"),
        )
        self.assertEqual(
            self.check("", environ={"CIVVIS_SCREEN_GENE": third}, repo_slot=f"{first},{second}\n"),
            (0, f"dealt: {third}\n"),
        )
        # Real repository REPO_SLOT + REPO_FORCE deal 4/4 rules on a host with no local override files.
        with tempfile.TemporaryDirectory() as directory:
            missing_slot = Path(directory) / "no-local-slot"
            missing_local_force = Path(directory) / "no-local-force"
            out = io.StringIO()
            with (
                mock.patch.multiple(screen, SLOT=missing_slot, LOCAL_FORCE=missing_local_force),
                mock.patch.dict("os.environ", {}, clear=True),
                contextlib.redirect_stdout(out),
            ):
                code = screen.main(["check"])
            self.assertEqual(code, 0, out.getvalue())
            expected_tags = screen.split(screen.REPO_SLOT.read_text(encoding="utf-8").strip())
            self.assertEqual(out.getvalue().splitlines(), [f"dealt: {tag}" for tag in expected_tags])


def game(tag, won, arms, level="deity", **marks):
    return {"tag": tag, "level": level, "map": "m", "rival": "r", "lane": "science", "off": "",
            "arms": arms, "won": float(won), "grade": marks.get("grade", float(won))}


class TheReader(unittest.TestCase):
    @staticmethod
    def games(count, effects, seed=1, lean=0.0):
        """Games at two levels, one far easier, each rule dealt by a coin that
        leans to `on` at the easier level by `lean`."""
        rng = random.Random(seed)
        out = []
        for n in range(count):
            easy = rng.random() < 0.5
            arms = {rule: "on" if rng.random() < 0.5 + (lean if easy else -lean) else "off" for rule in effects}
            chance = (0.7 if easy else 0.2) + sum(size * (0.5 if arms[rule] == "on" else -0.5)
                                                 for rule, size in effects.items())
            out.append(game(f"t{n}", rng.random() < chance, arms, "prince" if easy else "deity"))
        return out

    def test_each_rule_gets_its_own_effect_back_from_shared_games(self):
        found = screen.effects(self.games(4000, {"a": 0.15, "b": 0.0, "c": -0.1}), ["a", "b", "c"], "won")["rules"]
        for rule, planted in (("a", 0.15), ("b", 0.0), ("c", -0.1)):
            self.assertAlmostEqual(found[rule]["effect"], planted, delta=3 * found[rule]["error"], msg=rule)
            self.assertLess(found[rule]["error"], 0.02)

    def test_an_uneven_deal_across_levels_is_not_read_as_an_effect(self):
        read = screen.effects(self.games(3000, {"a": 0.0}, lean=0.2), ["a"], "won")["rules"]["a"]
        self.assertGreater(read["mean_on"] - read["mean_off"], 0.12, "the raw rates are misled")
        self.assertLess(abs(read["z"]), 3, "the balanced one is not")

    def test_too_few_games_read_as_no_answer(self):
        read = screen.effects([game("t", 1, {"a": "on"})], ["a"], "won")
        self.assertEqual((read["games"], read["rules"]), (1, {}))

    def test_the_grade_puts_every_win_above_the_same_game_lost(self):
        even = {"150": {"science": 50, "rival_science": 50, "production": 50, "rival_production": 50,
                "population": 30, "rival_population": 30, "cities": 6, "rival_cities": 6}}
        behind = {"150": {**even["150"], "science": 10, "production": 12, "cities": 2}}
        self.assertAlmostEqual(screen.grade(True, 190, even) - screen.grade(False, 190, even), screen.RESULT_SHARE)
        self.assertGreater(screen.grade(False, 190, even), screen.grade(False, 190, behind))
        self.assertEqual((screen.grade(True, 120, {}), screen.grade(False, 120, {})), (1.0, 0.0),
                         "a game over before the mark is graded on its result")


class TheLedger(unittest.TestCase):
    """The reader over a pulled cache."""

    @staticmethod
    def cache(directory, runs):
        for tag, summary in runs.items():
            path = Path(directory) / "runs" / tag / "summary.json"
            path.parent.mkdir(parents=True)
            path.write_text(json.dumps({"tag": tag, **summary}))
        return Path(directory)

    def test_a_game_won_after_a_reload_is_a_win_of_its_first_segments_arm(self):
        """39% v 41% was read from first segments alone: 28 games won after a
        reload had counted as losses."""
        arms = {"screen_gene": "a", "screen_arm": "on", "screen_arms": {"a": "on", "b": "off"}}
        with tempfile.TemporaryDirectory() as directory:
            cache = self.cache(directory, {
                "civvis-20261220T000000Z": {**arms, "outcome": {"kind": "stalled"}, "last_turn": 90},
                "civvis-20261220T000000Z-cont1": {**arms, "outcome": {"kind": "victory", "won": True}, "last_turn": 140},
            })
            read = screen.read_games(cache, "2026-12-01")
        self.assertEqual([(one["won"], one["arms"]) for one in read], [(1.0, {"a": "on", "b": "off"})])


class HealthAndRefillGuard(unittest.TestCase):
    """Hermetic tests for `live_screen.py health` and `live_screen.py refill` (never touches host files)."""

    @staticmethod
    def _write_cache(directory: Path, runs: dict[str, dict]) -> Path:
        for tag, summary in runs.items():
            path = directory / "runs" / tag / "summary.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"tag": tag, **summary}), encoding="utf-8")
        return directory

    def test_health_reports_idle_streak_queue_depth_and_top_ranking_candidates(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            repo_force = root / "repo-force"
            menu_file = root / "menu.txt"
            cache_dir = root / "cache"

            slot_file.write_text("walls-first\n", encoding="utf-8")
            repo_force.write_text("", encoding="utf-8")
            menu_file.write_text(
                "walls-first = city production\n"
                "ask-friends = diplomacy\n"
                "sell-iron = trade deals\n"
                "walls-last = city production, army orders\n"
                "march = army orders\n",
                encoding="utf-8",
            )
            # 6 newest games all undealt, preceded by 1 dealt game -> idle_streak == 6!
            runs = {
                "civvis-20261220T000000Z": {
                    "outcome": {"kind": "victory", "won": True}, "last_turn": 160,
                    "finished_utc": "2026-12-20T01:00:00Z",
                    "screen_arms": {"walls-first": "on"},
                },
            }
            for i in range(6):
                runs[f"civvis-20261223T0{i}0000Z"] = {
                    "outcome": {"kind": "defeat", "won": False}, "last_turn": 140,
                    "finished_utc": f"2026-12-23T0{i}:30:00Z",
                }
            self._write_cache(cache_dir, runs)

            report = screen.health(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                cache=cache_dir,
                window=20,
                idle_streak_alert=5,
                live_arm=seatable,
            )
            self.assertEqual(report["status"], "idle")
            self.assertEqual(report["exit_code"], 1)
            self.assertEqual(report["slot"]["dealt"], ["walls-first"])
            self.assertEqual(report["slot"]["open_slots"], 3)
            self.assertEqual(report["recent"]["games"], 7)
            self.assertEqual(report["recent"]["undealt_games"], 6)
            self.assertEqual(report["recent"]["idle_streak"], 6)
            # walls-last clashes with walls-first on city production and is blocked;
            # ask-friends, sell-iron, march are orthogonal and form the 3-rule refill batch.
            self.assertIn("walls-last", report["queue"]["menu_blocked"])
            self.assertEqual(
                [item["tag"] for item in report["queue"]["menu_refill_plan"]],
                ["ask-friends", "sell-iron", "march"],
            )
            self.assertEqual(report["next_candidate"]["source"], "menu")
            self.assertEqual(report["next_candidate"]["tag"], "ask-friends")
            # Top unarmed candidates from GENE_HEURISTIC_RANKING.md / genome_audit.py are surfaced,
            # and none collide with an already default-ON or force-armed family sibling.
            self.assertGreater(len(report["ranking_candidates"]), 0)
            for cand in report["ranking_candidates"]:
                self.assertEqual(cand["family_default_on"], [])
                self.assertEqual(cand["family_armed"], [])
            self.assertIn("LIVE SCREEN SLOT IDLE", screen.format_health(report))

    def test_health_cli_json_on_real_repo_menu_is_read_only_and_deterministic(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            first_rule = next(iter(screen.menu()))
            slot_file.write_text(first_rule + "\n", encoding="utf-8")
            out = io.StringIO()
            with (
                mock.patch.object(screen, "LOCAL_FORCE", local_force),
                mock.patch.dict("os.environ", {}, clear=True),
                contextlib.redirect_stdout(out),
            ):
                code = screen.main(["health", "--slot", str(slot_file), "--json"])
            self.assertEqual(code, 0)
            parsed = json.loads(out.getvalue())
            self.assertEqual(parsed["status"], "underfilled")
            self.assertEqual(parsed["slot"]["dealt"], [first_rule])
            self.assertEqual(parsed["slot"]["open_slots"], screen.MAX_RULES - 1)
            self.assertEqual(len(parsed["queue"]["menu_refill_plan"]), screen.MAX_RULES - 1)
            # Strict mode flags underfilled slots with exit 1.
            out_strict = io.StringIO()
            with (
                mock.patch.object(screen, "LOCAL_FORCE", local_force),
                mock.patch.dict("os.environ", {}, clear=True),
                contextlib.redirect_stdout(out_strict),
            ):
                code_strict = screen.main(["health", "--slot", str(slot_file), "--strict"])
            self.assertEqual(code_strict, 1)

    def test_refill_dry_run_never_mutates_and_apply_prunes_idle_and_refills_atomically(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            repo_force = root / "repo-force"
            menu_file = root / "menu.txt"

            # walls-first is forced (idle!), ask-friends is valid, sell-iron and march are eligible.
            slot_file.write_text("walls-first,ask-friends\n", encoding="utf-8")
            repo_force.write_text("walls-first\n", encoding="utf-8")
            menu_file.write_text(
                "walls-first = city production\n"
                "ask-friends = diplomacy\n"
                "sell-iron = trade deals\n"
                "march = army orders\n"
                "gifts = gold purchases\n",
                encoding="utf-8",
            )

            # 1. Dry-run via CLI never mutates slot_file.
            before_bytes = slot_file.read_text(encoding="utf-8")
            with mock.patch.multiple(screen, LOCAL_FORCE=local_force, REPO_FORCE=repo_force), \
                    mock.patch.dict("os.environ", {}, clear=True), \
                    mock.patch("genes.live_arm", side_effect=seatable):
                out_dry = io.StringIO()
                with contextlib.redirect_stdout(out_dry):
                    rc_dry = screen.main([
                        "refill", "--dry-run", "--slot", str(slot_file), "--menu", str(menu_file), "--json",
                    ])
                self.assertEqual(rc_dry, 0)
                dry_payload = json.loads(out_dry.getvalue())
                self.assertFalse(dry_payload["applied"])
                self.assertTrue(dry_payload["changed"])
                self.assertIn("walls-first", dry_payload["removed"])
                self.assertEqual(dry_payload["after"], ["ask-friends", "sell-iron", "march", "gifts"])
                self.assertEqual(slot_file.read_text(encoding="utf-8"), before_bytes)

                # 2. Bare `refill` (neither --dry-run nor --apply) also never mutates!
                with contextlib.redirect_stdout(io.StringIO()):
                    rc_bare = screen.main(["refill", "--slot", str(slot_file), "--menu", str(menu_file)])
                self.assertEqual(rc_bare, 0)
                self.assertEqual(slot_file.read_text(encoding="utf-8"), before_bytes)

                # 3. Explicit `--apply` atomically replaces slot_file and leaves zero temp files.
                out_apply = io.StringIO()
                with contextlib.redirect_stdout(out_apply):
                    rc_apply = screen.main([
                        "refill", "--apply", "--slot", str(slot_file), "--menu", str(menu_file), "--json",
                    ])
                self.assertEqual(rc_apply, 0)
                apply_payload = json.loads(out_apply.getvalue())
                self.assertTrue(apply_payload["applied"])
                self.assertEqual(
                    slot_file.read_text(encoding="utf-8"),
                    "ask-friends,sell-iron,march,gifts\n",
                )
                self.assertEqual(
                    sorted(p.name for p in root.iterdir()),
                    ["menu.txt", "repo-force", "slot"],
                )

    def test_refill_refuses_env_conflict_and_supports_ranking_fallback_when_menu_exhausted(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            repo_force = root / "repo-force"
            empty_menu = root / "empty-menu.txt"

            slot_file.write_text("", encoding="utf-8")
            repo_force.write_text("", encoding="utf-8")
            empty_menu.write_text("# empty menu\n", encoding="utf-8")

            # Conflicting CIVVIS_SCREEN_GENE env var fails closed.
            plan_conflict = screen.plan_refill(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=empty_menu,
                environ={"CIVVIS_SCREEN_GENE": "ask-friends"},
                live_arm=seatable,
            )
            self.assertIsNotNone(plan_conflict["error"])
            self.assertIn("CIVVIS_SCREEN_GENE", plan_conflict["error"])

            # Empty menu without --allow-ranking-fallback refuses to fill.
            plan_no_fb = screen.plan_refill(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=empty_menu,
                environ={},
                live_arm=seatable,
            )
            self.assertIsNotNone(plan_no_fb["error"])

            # With --allow-ranking-fallback, selects exactly 1 top-ranked unarmed gene cleanly.
            plan_fb = screen.plan_refill(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=empty_menu,
                environ={},
                allow_ranking_fallback=True,
                live_arm=seatable,
            )
            self.assertIsNone(plan_fb["error"])
            self.assertEqual(len(plan_fb["after"]), 1)
            self.assertEqual(plan_fb["source_by_tag"][plan_fb["after"][0]], "ranking")

    def test_repo_menu_unblocks_free_shot_slot_and_says_which_candidates_it_lacks(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot-free-shot"
            local_force = root / "local-force"
            slot_file.write_text("free-shot-is-taken\n", encoding="utf-8")
            # Even when an operator overrides 8 earlier menu rules locally,
            # free-shot-is-taken is recognized on the menu and refills to 4/4 orthogonal slots.
            local_force.write_text(
                "border-cities-wall-against-the-stronger,capital-founds-before-it-flees,"
                "chemistry-before-the-rocket,culture-counter-declares,parity-reads-the-front,"
                "shooters-man-the-capital,theology-fights-only-to-win,tribute-warms-the-neighbour\n",
                encoding="utf-8",
            )
            plan = screen.plan_refill(
                slot_path=slot_file,
                local_force_path=local_force,
                environ={},
                prefer="ranking",
            )
            self.assertIsNone(plan["error"])
            self.assertEqual(plan["after"][0], "free-shot-is-taken")
            self.assertEqual(len(plan["after"]), screen.MAX_RULES)
            self.assertEqual(plan["open_slots_after"], 0)
            candidates = screen.ranking_candidates(with_=local_force.read_text(encoding="utf-8").strip().split(","))
            # Every published batch ranks the genes afresh, and an entry is written by hand
            # once the rule's code is read. So a candidate may lack one: the list says so.
            self.assertTrue(candidates)
            listed = screen.menu()
            for item in candidates:
                self.assertEqual(item["on_menu"], item["tag"] in listed, item)
                self.assertEqual(item["needs_menu_entry"], item["tag"] not in listed, item)

    def test_overlap_does_not_extend_the_measured_wall_clock(self):
        gaps = screen._summarize_idle_gaps([
            {"started_epoch": a, "finished_epoch": b}
            for a, b in [(0, 60), (20, 40), (45, 70), (100, 120)]
        ])
        self.assertEqual(gaps["active_s"], 90)
        self.assertEqual(gaps["idle_gap_s"], 30)
        self.assertEqual(gaps["idle_share"], 0.25)

    def test_ledger_rotation_uses_launch_window_and_original_deal_on_reload(self):
        old = "game-20261229T152000Z"
        root = "game-20261230T100000Z"
        resumed = root + "-cont1"
        rows = [
            {"tag": old, "outcome": "win", "utc": "2026-12-30T12:00:00Z"},
            {"tag": root, "outcome": "unfinished", "utc": "2026-12-30T10:08:00Z"},
            {"tag": resumed, "outcome": "win", "utc": "2026-12-30T10:15:00Z"},
        ]
        def read(repo, command, path):
            if path == "ledger:results.jsonl":
                return "\n".join(map(json.dumps, rows)).encode()
            tag = path.split("/")[1]
            if tag == resumed:
                return b'{"started_utc":"2026-12-30T10:10:00Z"}'
            return json.dumps({"screen_arms": {"walls-first": "off" if tag == old else "on"}}).encode()

        with mock.patch.object(screen, "_git_readonly", side_effect=read):
            recent = screen.recent_screen_activity(ref="ledger", since="2026-12-30", window=1)
            self.assertEqual(recent["dealt_rules"], {"walls-first": {"on": 1, "off": 0}})
            self.assertEqual(recent["idle_gaps"]["active_s"], 900)
            self.assertEqual(screen.recent_screen_activity(ref="ledger", since="2026-12-31")["games"], 0)

    def test_retirement_needs_a_readable_sample(self):
        with tempfile.TemporaryDirectory() as tmp:
            for opts in ({}, {"cache": Path(tmp) / "missing"}, {"ref": "missing-ledger"}):
                with self.subTest(opts=opts), self.assertRaisesRegex(ValueError, "retire"):
                    screen.plan_refill(retire_completed=True, environ={}, slot_path=Path(tmp) / "slot",
                                       rules=RULES, **opts)

    def test_retire_completed_rotates_sample_complete_rules_and_surfaces_host_idle_gaps(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            slot_file = root / "slot"
            local_force = root / "local-force"
            repo_force = root / "repo-force"
            menu_file = root / "menu.txt"
            cache_dir = root / "cache"

            slot_file.write_text("walls-first,ask-friends\n", encoding="utf-8")
            repo_force.write_text("", encoding="utf-8")
            menu_file.write_text(
                "walls-first = city production\n"
                "ask-friends = diplomacy\n"
                "sell-iron = trade deals\n"
                "march = army orders\n"
                "gifts = gold purchases\n"
                "walls-last = city production\n",
                encoding="utf-8",
            )
            # 6 games where walls-first has 3 on + 3 off (reaches min_arm_games=3!),
            # ask-friends has 4 on + 2 off (stays active because off < 3!),
            # and inter-game timestamps include a 2-hour unattended idle gap!
            runs: dict[str, dict] = {}
            stamps = [
                ("20261223T000000Z", "2026-12-23T00:20:00Z", "on", "on"),
                ("20261223T002200Z", "2026-12-23T00:42:00Z", "off", "on"),
                ("20261223T024200Z", "2026-12-23T03:02:00Z", "on", "on"),  # 2h idle gap before start!
                ("20261223T030400Z", "2026-12-23T03:24:00Z", "off", "on"),
                ("20261223T032600Z", "2026-12-23T03:46:00Z", "on", "off"),
                ("20261223T034800Z", "2026-12-23T04:08:00Z", "off", "off"),
            ]
            for stamp, finished, w_arm, a_arm in stamps:
                runs[f"civvis-{stamp}"] = {
                    "outcome": {"kind": "victory", "won": True},
                    "last_turn": 160,
                    "finished_utc": finished,
                    "screen_arms": {"walls-first": w_arm, "ask-friends": a_arm},
                }
            self._write_cache(cache_dir, runs)

            # Check idle-gap breakdown in health & inline_health_summary
            rep = screen.health(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                cache=cache_dir,
                window=20,
                live_arm=seatable,
            )
            gaps = rep["recent"]["idle_gaps"]
            self.assertEqual(gaps["measured_games"], 6)
            self.assertEqual(gaps["measured_gaps"], 5)
            self.assertEqual(gaps["long_idle_gaps"], 1)
            self.assertAlmostEqual(gaps["max_gap_s"], 7200.0, places=1)
            self.assertGreater(gaps["idle_share"], 0.45)
            self.assertIn("host_idle=", screen.format_health(rep))

            inline = screen.inline_health_summary(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                cache=cache_dir,
                live_arm=seatable,
            )
            self.assertIn("host idle", "\n".join(screen.format_inline_health(inline)))

            # Plan refill with --retire-completed --min-arm-games 3:
            # walls-first (3 on, 3 off) retires, freeing city production for walls-last,
            # while ask-friends (4 on, 2 off) stays and slot fills to 4/4 orthogonal rules!
            plan = screen.plan_refill(
                slot_path=slot_file,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                retire_completed=True,
                min_arm_games=3,
                cache=cache_dir,
                live_arm=seatable,
            )
            self.assertIsNone(plan["error"])
            self.assertEqual(list(plan["retired"]), ["walls-first"])
            self.assertNotIn("walls-first", plan["after"])
            self.assertIn("ask-friends", plan["after"])
            self.assertEqual(len(plan["after"]), 4)
            self.assertEqual(plan["after"], ["ask-friends", "sell-iron", "march", "gifts"])

    def test_health_and_inline_summary_fall_back_to_repo_slot_and_preserve_explicit_slot_contract(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            missing_slot = root / "missing-slot"
            empty_slot = root / "empty-slot"
            local_slot = root / "local-slot"
            repo_slot = root / "repo-slot.txt"
            local_force = root / "local-force"
            repo_force = root / "repo-force.txt"
            menu_file = root / "menu.txt"

            empty_slot.write_text("\n", encoding="utf-8")
            local_slot.write_text("ask-friends\n", encoding="utf-8")
            repo_slot.write_text("walls-first,ask-friends,sell-iron,march\n", encoding="utf-8")
            repo_force.write_text("", encoding="utf-8")
            menu_file.write_text(
                "walls-first = city production\n"
                "ask-friends = diplomacy\n"
                "sell-iron = trade deals\n"
                "march = army orders\n"
                "gifts = gold purchases\n",
                encoding="utf-8",
            )

            # 1. Default host resolution (slot_path=None) falls back to REPO_SLOT and records REPO_SLOT as slot.path.
            with mock.patch.multiple(screen, SLOT=missing_slot, REPO_SLOT=repo_slot):
                rep_default = screen.health(
                    local_force_path=local_force,
                    repo_force_path=repo_force,
                    menu_path=menu_file,
                    environ={},
                    live_arm=seatable,
                )
            self.assertEqual(rep_default["status"], "healthy")
            self.assertEqual(rep_default["exit_code"], 0)
            self.assertEqual(rep_default["slot"]["path"], str(repo_slot))
            self.assertEqual(rep_default["slot"]["dealt"], ["walls-first", "ask-friends", "sell-iron", "march"])
            self.assertEqual(rep_default["slot"]["open_slots"], 0)

            # 2. Explicit empty slot_path WITH repo_slot_path falls back to repo_slot_path.
            rep_fallback = screen.health(
                slot_path=empty_slot,
                repo_slot_path=repo_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                live_arm=seatable,
            )
            self.assertEqual(rep_fallback["status"], "healthy")
            self.assertEqual(rep_fallback["slot"]["path"], str(repo_slot))
            self.assertEqual(rep_fallback["slot"]["active_count"], 4)

            # 3. Non-empty local slot_path overrides repo_slot_path and records local_slot as slot.path.
            rep_local = screen.health(
                slot_path=local_slot,
                repo_slot_path=repo_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                live_arm=seatable,
            )
            self.assertEqual(rep_local["status"], "underfilled")
            self.assertEqual(rep_local["slot"]["path"], str(local_slot))
            self.assertEqual(rep_local["slot"]["dealt"], ["ask-friends"])

            # 4. CIVVIS_SCREEN_GENE overrides repo_slot_path and keeps resolved_slot as slot.path.
            rep_env = screen.health(
                slot_path=empty_slot,
                repo_slot_path=repo_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={"CIVVIS_SCREEN_GENE": "gifts"},
                live_arm=seatable,
            )
            self.assertEqual(rep_env["slot"]["path"], str(empty_slot))
            self.assertEqual(rep_env["slot"]["dealt"], ["gifts"])

            # 5. Missing repo_slot_path keeps resolved_slot as slot.path and reports idle.
            rep_missing_repo = screen.health(
                slot_path=missing_slot,
                repo_slot_path=root / "no-repo-slot.txt",
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                live_arm=seatable,
            )
            self.assertEqual(rep_missing_repo["status"], "idle")
            self.assertEqual(rep_missing_repo["slot"]["path"], str(missing_slot))

            # 6. Explicit empty slot_path WITHOUT repo_slot_path preserves isolated idle behavior.
            rep_isolated = screen.health(
                slot_path=empty_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                environ={},
                live_arm=seatable,
            )
            self.assertEqual(rep_isolated["status"], "idle")
            self.assertEqual(rep_isolated["slot"]["path"], str(empty_slot))
            self.assertEqual(rep_isolated["slot"]["dealt"], [])

            # 7. inline_health_summary forwards repo_slot_path to both health and forced-tag resolution.
            repo_force.write_text("walls-first\n", encoding="utf-8")
            inline = screen.inline_health_summary(
                slot_path=missing_slot,
                repo_slot_path=repo_slot,
                local_force_path=local_force,
                repo_force_path=repo_force,
                menu_path=menu_file,
                scoreboard_path=root / "no-sb.json",
                hold_path=root / "no-hold.json",
                environ={},
                live_arm=seatable,
            )
            self.assertEqual(inline["occupancy"], "3/4")
            self.assertEqual(inline["dealt"], ["ask-friends", "sell-iron", "march"])
            self.assertNotIn("walls-first", inline["ready_candidates"])
            self.assertIn("gifts", inline["ready_candidates"])


if __name__ == "__main__":
    unittest.main()
