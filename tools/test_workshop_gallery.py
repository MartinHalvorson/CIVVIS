#!/usr/bin/env python3
"""Verify the Steam Workshop visual gallery cards stay accurate and upload-ready."""

from __future__ import annotations

import re
import struct
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools" / "civ6_control"))

import workshop_gallery as gallery  # noqa: E402


def jpeg_dimensions(data: bytes) -> tuple[int, int]:
    """Read (width, height) from a JPEG SOF0/SOF2 frame header."""
    if not data.startswith(b"\xff\xd8"):
        raise ValueError("not a JPEG")
    i = 2
    while i + 4 <= len(data):
        if data[i] != 0xFF:
            raise ValueError(f"corrupt JPEG marker at {i}")
        while i < len(data) and data[i] == 0xFF:
            i += 1
        marker = data[i]
        i += 1
        if marker in (0xD8, 0xD9) or 0xD0 <= marker <= 0xD7:
            continue
        length = struct.unpack(">H", data[i:i + 2])[0]
        if marker in (0xC0, 0xC1, 0xC2):
            height, width = struct.unpack(">HH", data[i + 3:i + 7])
            return width, height
        i += length
    raise ValueError("no SOF frame found in JPEG")


class WorkshopGalleryTest(unittest.TestCase):
    def test_cards_match_setup_strategies_and_key_clarity_facts(self):
        cards = gallery.cards_html()
        self.assertEqual(
            list(cards.keys()),
            [
                "01-how-civvis-works.jpg",
                "02-three-step-setup.jpg",
                "03-eight-strategies.jpg",
                "04-real-civ6-and-simulator.jpg",
                "05-in-game-tools-and-alerts.jpg",
                "06-independent-ai-bonuses.jpg",
            ],
        )

        # Card 1: core differentiation & myth-busters.
        how = cards["01-how-civvis-works.jpg"]
        for phrase in (
            "no modded units or balance changes",
            "replaces the AI brain itself",
            "beating Firaxis Lv 8 Deity &amp; all known Civ AI mods with zero AI bonuses",
            "not an LLM",
            "offline",
            "No external app or API key",
            "Fog of war",
            "Zero hidden cheats",
            "open-source simulator (civvis.ai)",
            "Nudges Civ VI’s built-in AI weights",
            "RomanHoliday’s AI Rework / RHAI, Real Strategy, AI+",
            "9 distinct victory strategies",
            "millions of simulator games",
            "extra AI-only bonuses",
            "CIVVIS AI fix",
            "Windows · macOS · Linux / Steam Deck",
        ):
            self.assertIn(phrase, how)

        # Card 2: exact in-game menu labels from CivvisSetup.sql & Workshop.txt.
        setup = cards["02-three-step-setup.jpg"]
        for phrase in (
            "let Steam finish downloading",
            "normal Civ VI rules, 100% offline",
            "Single Player → Create Game",
            "Choose AI",
            "CIVVIS - civvis.ai lineup",
            '<span class="box">✓</span><span>Show CIVVIS strategies',
            "Computer",
            "CIVVIS bonuses",
            "Lv 4 (Prince) - No bonuses",
            "CIVVIS open playbooks",
            "Hide HUD between turns",
            "Reports → Global",
            "Top-right · Turn 2+",
            "CIVVIS ready",
            "CIVVIS active",
            "Additional Content → Mods",
            "RomanHoliday’s AI Rework / RHAI, Real Strategy, AI+",
            "CQUI, BBG &amp; Tech/Civic Shuffle",
            "9 Playbooks",
            "Victory threat alerts",
            "grid-template-columns: repeat(2, minmax(0, 1fr))",
        ):
            self.assertIn(phrase, setup)

        # Card 3: every deployed strategy from CivvisSetup.sql appears verbatim.
        setup_sql = (ROOT / "tools" / "civ6_control" / "rivals" / "CivvisSetup.sql").read_text(encoding="utf-8")
        sql_strategies = set(re.findall(
            r"\('CivvisLineups',\s*'(?:jack|forward|tally|foundry|holy|tourist|moonshot|swing|siege)',\s*'([^']+)'",
            setup_sql,
        ))
        self.assertEqual(len(sql_strategies), 9)
        roster = cards["03-eight-strategies.jpg"]
        for name in sql_strategies:
            self.assertIn(name, roster)
        self.assertIn("founding new cities wherever another city pays back its cost", roster)
        self.assertNotIn("aggressive Settlers", roster)
        self.assertIn("Zero-cheat victory strategies", roster)
        self.assertIn("proven beating Lv 8 Deity with zero AI bonuses", roster)
        self.assertIn("Science, Culture, Religion, Diplomacy, Domination, and Score", roster)
        for former in ("(was ScoreToSettle)", "(was ProdMaxxer)", "(was TouristTrap)", "(was HolyRoller)", "(was MoonshotMaven)"):
            self.assertIn(former, roster)

        # Card 4: connects real Civ VI verification with live browser simulator.
        proof = cards["04-real-civ6-and-simulator.jpg"]
        for phrase in (
            "Tested in the CIVVIS Simulator",
            "Verified in Real Civ VI",
            "Beats Lv 8 Deity (0% Bonuses)",
            "Zero-bonus CIVVIS beats Firaxis Lv 8 Deity &amp; all known Civ AI mods",
            "RomanHoliday’s AI Rework / RHAI, Real Strategy, AI+",
            "Try Live in Browser",
            "AI Debugger",
            "civvis.ai",
        ):
            self.assertIn(phrase, proof)

        # Card 5: in-game tools, victory threat alerts, offline Your Elo, and between-turns QoL.
        tools = cards["05-in-game-tools-and-alerts.jpg"]
        for phrase in (
            "normal Civ VI rules",
            "Leader Portrait Hover",
            "Show CIVVIS strategies",
            "Lv 4 (Prince, no bonuses) CIVVIS MoonshotFactory",
            "Built-In Victory Threat Alerts",
            "Culture Victory",
            "Top-right · Reports",
            "Your Elo",
            "Win 1720 / Loss 1390",
            "Victory/Defeat screens",
            "win/loss stakes",
            "Reports → Global",
            "top-right toolbar",
            "Quick Deals",
            "pushes back on runaway leaders",
            "Smooth, quiet between-turns",
            "almost always without map flashes or unit sounds",
            "Normal Civ VI rules, full fog of war, zero hidden cheats",
            "Faster CIVVIS turns",
            "Hide HUD between turns",
            "CIVVIS last sightings",
        ):
            self.assertIn(phrase, tools)
        self.assertNotIn("Flicker-free, silent between-turns", tools)

        # Card 6: independent AI bonuses ladder matches CivvisBonusOptions.sql verbatim.
        bonus_sql = (ROOT / "tools" / "civ6_control" / "rivals" / "CivvisBonusOptions.sql").read_text(encoding="utf-8")
        sql_bonuses = re.findall(
            r"\('CivvisBonusLevels',\s*'(?:fair4|ai4|ai5|ai6|ai7|ai8|lv9|lv10)',\s*'([^']+)'",
            bonus_sql,
        )
        self.assertEqual(len(sql_bonuses), 8)
        bonuses = cards["06-independent-ai-bonuses.jpg"]
        for label in sql_bonuses:
            self.assertIn(label, bonuses)
        for phrase in (
            "Advanced Setup → CIVVIS bonuses",
            "separately from your game difficulty",
            "Normal Civ VI rules · Human, city-states &amp; stock AI untouched",
            "removes built-in Prince AI yields",
            "Match game difficulty",
            "Best first-game pick",
            "Why start at 0% bonuses?",
            "proven beating Lv 8 Deity with 0% bonuses",
            "First time?",
            "+8%",
            "+40%",
            "+100%",
            "+56%",
            "+140%",
            "civvis.ai/charts/elo-rankings",
        ):
            self.assertIn(phrase, bonuses)
        self.assertNotIn("hidden Prince AI", bonuses)

        # Single naming rule across all cards (matching Workshop.txt: no legacy Rivals wording
        # and no retired battle-civvis-ai-in-civ-6 URL).
        self.assertIn("civvis.ai/steam-mod-civvis-ai-fix", setup)
        self.assertIn("civvis.ai/steam-mod-civvis-ai-fix", tools)
        for filename, html_text in cards.items():
            self.assertNotRegex(html_text, r"(?i)\brivals?\b", filename)
            self.assertNotIn("battle-civvis-ai-in-civ-6", html_text, filename)

    def test_committed_jpegs_meet_steam_workshop_specs(self):
        for filename in gallery.cards_html():
            path = gallery.OUT_DIR / filename
            self.assertTrue(path.is_file(), f"missing {path}")
            data = path.read_bytes()
            self.assertGreater(len(data), 10_000, filename)
            self.assertLessEqual(len(data), gallery.MAX_BYTES, filename)
            self.assertEqual(jpeg_dimensions(data), (gallery.WIDTH, gallery.HEIGHT), filename)

        battle_card = ROOT / "beta" / "assets" / "battle-civ6-card.jpg"
        self.assertTrue(battle_card.is_file(), f"missing {battle_card}")
        self.assertEqual(
            battle_card.read_bytes(),
            (gallery.OUT_DIR / "01-how-civvis-works.jpg").read_bytes(),
            "beta/assets/battle-civ6-card.jpg must stay synced with 01-how-civvis-works.jpg",
        )


if __name__ == "__main__":
    unittest.main()
