#!/usr/bin/env python3
"""Generate 1280x720 (16:9) visual explainer gallery cards for the Steam Workshop page.

    python3 tools/civ6_control/workshop_gallery.py

Each slide is rendered at 1280x720 (Steam's native HD 16:9 gallery aspect ratio,
also crisp when scaled to the 637x358 Workshop carousel) and saved as a JPEG
under 1 MiB in `docs/workshop_gallery/`.
"""

from __future__ import annotations

import base64
import html
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT_DIR = ROOT / "docs" / "workshop_gallery"
WIDTH = 1280
HEIGHT = 720
MAX_BYTES = 1024 * 1024  # Steam Workshop 1 MiB image cap

STRATEGIES: tuple[tuple[str, str, str, str], ...] = (
    ("JackOfAllTrades", "Adaptive", "#66c0f4",
     "Reads the map and pivots toward whichever victory path is most open."),
    ("ForwardSettle", "Expansion", "#56d39c",
     "Same adaptive planner as JackOfAllTrades, founding new cities wherever another city pays back its cost."),
    ("RunUpTheScore", "Score", "#b594ff",
     "Builds districts and wonders for early points, then pursues Science or another open victory."),
    ("HammerTime", "Industry", "#f0b756",
     "Builds Mines, Workshops, and Factories first, then channels high Production into an open victory."),
    ("MoonshotFactory", "Science", "#5fa8ff",
     "Prioritizes Campuses, industry, and Spaceports to race straight through space projects."),
    ("CultureShock", "Culture", "#f28b50",
     "Builds a cultural core, Theater Squares, and Great Works to push Tourism."),
    ("LeapOfFaith", "Religion", "#e8c97a",
     "Races for a Great Prophet, develops Holy Sites, and sends coordinated Apostle waves."),
    ("SwingVote", "Diplomacy", "#4fd1b5",
     "Courts city-states, banks Diplomatic Favor, and contests World Congress & Statue of Liberty."),
    ("SiegeTheDay", "Domination", "#f06c88",
     "Assembles a combined field army and late air power to press directly for capitals."),
)

COMMON_CSS = """
  * { box-sizing: border-box; margin: 0; padding: 0; }
  html, body {
    width: 1280px; height: 720px; overflow: hidden;
    background:
      radial-gradient(ellipse 85% 65% at 15% 0%, rgba(44, 118, 178, 0.28), transparent 65%),
      radial-gradient(ellipse 70% 60% at 88% 100%, rgba(215, 182, 106, 0.16), transparent 60%),
      linear-gradient(180deg, #0b1520 0%, #0e1722 52%, #09111a 100%);
    color: #eaf2fa;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, Arial, sans-serif;
    -webkit-font-smoothing: antialiased;
  }
  .frame {
    position: relative; width: 1280px; height: 720px;
    padding: 32px 44px 28px;
    display: flex; flex-direction: column; justify-content: space-between;
  }
  .frame::before {
    content: ""; position: absolute; inset: 12px;
    border: 1px solid rgba(215, 182, 106, 0.24); border-radius: 14px;
    pointer-events: none;
  }
  .top { display: flex; align-items: flex-start; justify-content: space-between; gap: 20px; }
  .eyebrow {
    color: #e8c97a; font-size: 14px; font-weight: 800;
    letter-spacing: 0.14em; text-transform: uppercase;
  }
  h1 {
    margin-top: 6px; color: #ffffff; font-size: 38px; font-weight: 800;
    line-height: 1.12; letter-spacing: -0.01em;
  }
  .brand-pill {
    flex: none; padding: 8px 16px; border-radius: 999px;
    border: 1px solid rgba(215, 182, 106, 0.48);
    background: linear-gradient(180deg, rgba(215, 182, 106, 0.16), rgba(16, 28, 42, 0.85));
    color: #f6e4ac; font-size: 15px; font-weight: 800; letter-spacing: 0.08em;
  }
  .brand-pill span { color: #66c0f4; }
  .footer {
    display: flex; align-items: center; justify-content: space-between; gap: 16px;
    padding-top: 12px; border-top: 1px solid rgba(102, 192, 244, 0.18);
    color: #a9bfd4; font-size: 15px; font-weight: 600;
  }
  .footer b { color: #ffffff; }
  .footer .url { color: #66c0f4; font-weight: 800; }
"""


def _wrap(title: str, extra_css: str, body: str) -> str:
    return (
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">"
        f"<title>{html.escape(title)}</title>"
        f"<style>{COMMON_CSS}\n{extra_css}</style>"
        f"</head><body><div class=\"frame\">{body}</div></body></html>"
    )


def card_how_it_works() -> str:
    css = """
  .frame { padding: 28px 44px 24px; }
  .sub {
    margin-top: 6px; color: #c9ddf0; font-size: 14.4px; font-weight: 500; line-height: 1.32;
    letter-spacing: -0.005em;
  }
  .sub b { color: #ffffff; font-weight: 800; }
  .badges { display: flex; gap: 12px; margin-top: 10px; }
  .badge {
    padding: 6px 14px; border-radius: 8px;
    border: 1px solid rgba(102, 192, 244, 0.34);
    background: rgba(20, 42, 64, 0.78);
    color: #e4f1fc; font-size: 15px; font-weight: 700;
  }
  .badge.is-gold {
    border-color: rgba(215, 182, 106, 0.45);
    background: rgba(54, 44, 20, 0.65); color: #fce8b3;
  }
  .badge.is-green {
    border-color: rgba(110, 219, 159, 0.42);
    background: rgba(18, 56, 42, 0.72); color: #9cf0c0;
  }
  .flow {
    display: grid; grid-template-columns: 1fr auto 1fr auto 1fr; align-items: stretch;
    gap: 12px; margin-top: 12px;
  }
  .node {
    padding: 12px 15px; border-radius: 10px;
    border: 1px solid rgba(102, 192, 244, 0.25);
    background: linear-gradient(180deg, rgba(24, 38, 54, 0.92), rgba(16, 25, 36, 0.92));
  }
  .node.is-mid {
    border-color: rgba(102, 192, 244, 0.62);
    background: linear-gradient(180deg, rgba(24, 54, 82, 0.94), rgba(15, 31, 48, 0.94));
  }
  .node.is-ok {
    border-color: rgba(110, 219, 159, 0.46);
    background: linear-gradient(180deg, rgba(19, 52, 42, 0.9), rgba(13, 30, 26, 0.92));
  }
  .node b { display: block; color: #fff; font-size: 16.5px; margin-bottom: 4px; }
  .node p { color: #bed1e3; font-size: 14px; line-height: 1.36; }
  .arrow { display: flex; align-items: center; color: #66c0f4; font-size: 26px; font-weight: 800; }
  table {
    width: 100%; border-collapse: separate; border-spacing: 0; margin-top: 12px;
    border: 1px solid rgba(102, 192, 244, 0.24); border-radius: 10px; overflow: hidden;
    background: rgba(15, 23, 34, 0.92);
  }
  th, td {
    padding: 9px 14px; text-align: left; font-size: 14.5px; line-height: 1.32;
    border-bottom: 1px solid rgba(102, 192, 244, 0.14);
  }
  tr:last-child td { border-bottom: 0; }
  th {
    background: rgba(24, 36, 52, 0.95); color: #9eb7cf;
    font-size: 13px; font-weight: 800; letter-spacing: 0.08em; text-transform: uppercase;
    white-space: nowrap;
  }
  td:first-child { width: 17%; color: #ffffff; font-weight: 700; }
  td:nth-child(2) { width: 19.5%; color: #a7bccf; }
  td:nth-child(3) { width: 27.5%; color: #a7bccf; }
  th.is-ours {
    background: linear-gradient(180deg, rgba(31, 76, 118, 0.96), rgba(24, 58, 92, 0.96));
    color: #ffffff; border-left: 2px solid #66c0f4;
  }
  td.is-ours {
    background: rgba(24, 56, 86, 0.42); color: #f0f7ff; font-weight: 600;
    border-left: 2px solid #66c0f4;
  }
  td.is-ours b { color: #ffffff; font-weight: 800; }
"""
    body = """
  <div>
    <div class="top">
      <div>
        <div class="eyebrow">CIVVIS AI fix · Free Steam Workshop Mod for Civilization VI</div>
        <h1>A Real Custom AI Engine — Built Inside Civ VI</h1>
      </div>
      <div class="brand-pill">CIVVIS<span>.ai</span></div>
    </div>
    <p class="sub">Normal Civ VI rules (<b>no modded units or balance changes</b>) — replaces the AI brain itself, proven <b>beating Firaxis Lv 8 Deity &amp; all known Civ AI mods with zero AI bonuses</b>.</p>
    <div class="badges">
      <div class="badge is-gold">✓ Fast game AI (not an LLM)</div>
      <div class="badge">✓ 100% offline · No external app or API key</div>
      <div class="badge is-green">✓ Zero hidden cheats · Full fog of war</div>
    </div>
    <div class="flow">
      <div class="node">
        <b>1. Fog of war enforced</b>
        <p>Civ VI exports only tiles and units each AI opponent can legally see — never hidden armies or unexplored maps.</p>
      </div>
      <div class="arrow">→</div>
      <div class="node is-mid">
        <b>2. CIVVIS engine plans offline</b>
        <p>Built from CIVVIS's open-source simulator (civvis.ai) right into this Steam mod. Plans tech, cities, fair deals &amp; unit moves.</p>
      </div>
      <div class="arrow">→</div>
      <div class="node is-ok">
        <b>3. Civ VI validates every rule</b>
        <p>Normal Civ VI rules &amp; costs, zero hidden cheats — set AI bonuses independently from no-bonus Prince to Deity+2.</p>
      </div>
    </div>
    <table>
      <thead>
        <tr>
          <th>Feature</th>
          <th>Stock Firaxis AI</th>
          <th>Other AI Mods (Weight Tweaks)</th>
          <th class="is-ours">CIVVIS AI fix</th>
        </tr>
      </thead>
      <tbody>
        <tr>
          <td>Who plays AI turns</td>
          <td>Civ VI’s built-in AI</td>
          <td>Nudges Civ VI’s built-in AI weights (RomanHoliday’s AI Rework / RHAI, Real Strategy, AI+)</td>
          <td class="is-ours"><b>Replaces the AI brain itself</b> — plans cities, tech, fair deals &amp; every unit move</td>
        </tr>
        <tr>
          <td>Fair play &amp; handicaps</td>
          <td>Leans on huge Deity cheats (fixed to difficulty)</td>
          <td>Tied to game difficulty (some add extra AI-only bonuses)</td>
          <td class="is-ours"><b>Zero hidden cheats</b> — beats Lv 8 Deity &amp; AI mods with no bonuses, or scale Prince to Deity+2</td>
        </tr>
        <tr>
          <td>Strategy depth</td>
          <td>Generic defaults</td>
          <td>Hand-tuned modifier weights</td>
          <td class="is-ours"><b>9 distinct victory strategies</b> tested across millions of simulator games</td>
        </tr>
        <tr>
          <td>In-game tools &amp; alerts</td>
          <td>Culture warning only</td>
          <td>Standard Civ VI UI</td>
          <td class="is-ours"><b>Offline Your Elo</b>, Victory pace, Religion/Science/Diplo threat alerts</td>
        </tr>
      </tbody>
    </table>
  </div>
  <div class="footer">
    <span><b>Windows · macOS · Linux / Steam Deck</b> · Standard Rules, Rise &amp; Fall &amp; Gathering Storm</span>
    <span class="url">Watch live AI games &amp; Elo rankings → civvis.ai</span>
  </div>
"""
    return _wrap("CIVVIS AI fix — How it works", css, body)


def card_three_step_setup() -> str:
    css = """
  .sub { margin-top: 6px; color: #bdd2e6; font-size: 17.5px; font-weight: 500; }
  .steps { display: grid; grid-template-columns: repeat(3, 1fr); gap: 18px; margin-top: 16px; flex: 1; }
  .step {
    display: flex; flex-direction: column;
    border: 1px solid rgba(215, 182, 106, 0.44); border-radius: 12px; overflow: hidden;
    background: linear-gradient(180deg, #102234 0%, #0d1825 100%);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.38);
  }
  .step-bar {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 12px 16px; border-bottom: 1px solid rgba(215, 182, 106, 0.3);
    background: linear-gradient(180deg, rgba(215, 182, 106, 0.18), rgba(14, 24, 37, 0.85));
  }
  .step-bar-left { display: flex; align-items: center; gap: 10px; }
  .num {
    display: grid; place-items: center; width: 30px; height: 30px; border-radius: 50%;
    background: linear-gradient(135deg, #1a58b5, #56bff7); color: #fff;
    font-size: 16px; font-weight: 800;
  }
  .step-title { color: #f6e1a2; font-size: 16px; font-weight: 800; letter-spacing: 0.06em; text-transform: uppercase; }
  .step-tag { color: #a7c0d6; font-size: 13px; font-weight: 700; }
  .step-body {
    flex: 1; display: flex; flex-direction: column; gap: 8px; padding: 12px 15px;
  }
  .mock-row {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 8px 11px; border: 1px solid rgba(102, 192, 244, 0.18); border-radius: 8px;
    background: rgba(18, 32, 48, 0.82); color: #9db6cc; font-size: 14.5px; font-weight: 700;
  }
  .mock-row.is-dim { opacity: 0.62; }
  .mock-row.is-focus {
    border: 2px solid #d7b66a; background: rgba(31, 53, 78, 0.96); color: #ffffff;
    box-shadow: 0 0 0 2px rgba(215, 182, 106, 0.16);
  }
  .select {
    padding: 4px 10px; border-radius: 6px;
    border: 1px solid rgba(102, 192, 244, 0.4); background: #0e1d2e;
    color: #dcebf8; font-size: 13.5px; font-weight: 700; white-space: nowrap;
  }
  .mock-row.is-focus .select {
    border-color: #e8c97a; background: #1a3149; color: #fff5d6;
  }
  .check {
    display: flex; align-items: center; gap: 9px; padding: 8px 11px;
    border-radius: 8px; background: rgba(18, 32, 48, 0.72);
    color: #dbe8f5; font-size: 14px; font-weight: 600;
  }
  .box {
    display: grid; place-items: center; width: 20px; height: 20px; flex: none;
    border: 1.5px solid #66c0f4; border-radius: 4px; background: #265070;
    color: #fff; font-size: 13px; font-weight: 800;
  }
  .box.is-off { border-color: #5b7287; background: rgba(15, 25, 37, 0.75); }
  .tabs { display: flex; gap: 8px; }
  .tab {
    padding: 8px 12px; border-radius: 7px;
    border: 1px solid rgba(102, 192, 244, 0.24); background: rgba(18, 32, 48, 0.8);
    color: #9cb4ca; font-size: 14.5px; font-weight: 700;
  }
  .tab.is-active {
    border: 2px solid #63d69b; background: linear-gradient(180deg, #1b5940, #133f2e);
    color: #a9f7cb; font-weight: 800; box-shadow: 0 0 14px rgba(99, 214, 155, 0.24);
  }
  .info-box {
    padding: 12px 13px; border-radius: 8px;
    border: 1px solid rgba(102, 192, 244, 0.2); background: rgba(14, 26, 40, 0.85);
    color: #cfe0f0; font-size: 14.5px; line-height: 1.45;
  }
  .info-box b { color: #ffffff; }
  .pills { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 7px; margin-top: 2px; }
  .pill {
    padding: 5px 10px; border-radius: 999px; text-align: center; white-space: nowrap;
    border: 1px solid rgba(102, 192, 244, 0.3); background: rgba(24, 46, 68, 0.8);
    color: #d6eafc; font-size: 13px; font-weight: 700;
  }
  .step-cap {
    padding: 11px 16px; border-top: 1px solid rgba(102, 192, 244, 0.16);
    background: rgba(9, 17, 26, 0.85); color: #dce8f5; font-size: 14.5px; line-height: 1.4;
  }
  .step-cap b { color: #ffffff; }
  .help-bar {
    margin: 12px 0 12px; padding: 10px 15px; border-radius: 9px;
    border: 1px solid rgba(102, 192, 244, 0.24); border-left: 4px solid #66c0f4;
    background: rgba(18, 30, 44, 0.86); color: #cde0f2; font-size: 14.5px; line-height: 1.38;
  }
  .help-bar b { color: #ffffff; }
"""
    body = """
  <div style="display:flex; flex-direction:column; flex:1;">
    <div class="top">
      <div>
        <div class="eyebrow">CIVVIS AI fix · Single Player Quick Start</div>
        <h1>Start Your First Game in 3 Steps</h1>
      </div>
      <div class="brand-pill">CIVVIS<span>.ai</span></div>
    </div>
    <p class="sub">Close Civ VI, click <b>Subscribe</b>, let Steam finish downloading, then launch — normal Civ VI rules, 100% offline, no external app or API key.</p>
    <div class="steps">
      <div class="step">
        <div class="step-bar">
          <div class="step-bar-left"><span class="num">1</span><span class="step-title">Create Game</span></div>
          <span class="step-tag">Single Player</span>
        </div>
        <div class="step-body">
          <div class="mock-row is-dim"><span>Game Modes</span><span class="select">Optional</span></div>
          <div class="mock-row is-focus"><span>Choose AI</span><span class="select">CIVVIS - civvis.ai lineup ▾</span></div>
          <div class="check"><span class="box">✓</span><span>Show CIVVIS strategies (portrait hover)</span></div>
          <div class="mock-row"><span>Opponents</span><span class="select">Computer</span></div>
          <div class="info-box"><b>Pre-selected by default.</b> Pick your leader &amp; difficulty as usual, then start.</div>
        </div>
        <div class="step-cap">Open <b>Single Player → Create Game</b> and leave <b>Choose AI</b> on its default lineup.</div>
      </div>
      <div class="step">
        <div class="step-bar">
          <div class="step-bar-left"><span class="num">2</span><span class="step-title">Advanced Setup</span></div>
          <span class="step-tag">Optional</span>
        </div>
        <div class="step-body">
          <div class="mock-row is-focus"><span>CIVVIS bonuses</span><span class="select">Match game difficulty ▾</span></div>
          <div class="info-box">Defaults to <b>Match game difficulty</b> — or set AI bonuses independently from <b>zero-bonus Prince</b> up to <b>Lv 10 (Deity+2)</b>.</div>
          <div class="check"><span class="box">✓</span><span>CIVVIS competition tactics</span></div>
          <div class="check"><span class="box is-off"></span><span>CIVVIS open playbooks (in Reports)</span></div>
        </div>
        <div class="step-cap">Try <b>Lv 4 (Prince) - No bonuses</b> for a fair, zero-cheat challenge even if you play Deity.</div>
      </div>
      <div class="step">
        <div class="step-bar">
          <div class="step-bar-left"><span class="num">3</span><span class="step-title">Reports → Global</span></div>
          <span class="step-tag">Top-right · Turn 2+</span>
        </div>
        <div class="step-body">
          <div class="tabs">
            <span class="tab">Yields</span>
            <span class="tab">Resources</span>
            <span class="tab is-active">CIVVIS active</span>
          </div>
          <div class="info-box">After the first computer turn, the green <b>CIVVIS active</b> button confirms the built-in CIVVIS engine is playing your AI opponents (shows <b>CIVVIS ready</b> on turn 1).</div>
          <div class="pills">
            <span class="pill">Offline Your Elo</span>
            <span class="pill">Victory pace</span>
            <span class="pill">9 Playbooks</span>
            <span class="pill">Victory threat alerts</span>
          </div>
        </div>
        <div class="step-cap">Click <b>CIVVIS active</b> anytime to view victory pace, counterplay guides, and your offline Elo.</div>
      </div>
    </div>
    <div class="help-bar">
      <b>Can’t find Choose AI?</b> Enable <b>CIVVIS AI fix</b> in <b>Additional Content → Mods</b> and disable other AI overhauls (RomanHoliday’s AI Rework / RHAI, Real Strategy, AI+). Compatible with Quick Deals, Detailed Map Tacks, CQUI, BBG &amp; Tech/Civic Shuffle; unsubscribing never alters base files.
    </div>
  </div>
  <div class="footer">
    <span><b>Optional:</b> Faster CIVVIS turns · Hide HUD between turns (Advanced Setup)</span>
    <span class="url">Full setup guide &amp; FAQ → civvis.ai/steam-mod-civvis-ai-fix</span>
  </div>
"""
    return _wrap("CIVVIS AI fix — Start in 3 steps", css, body)


def card_eight_strategies() -> str:
    css = """
  .frame { padding: 28px 42px 24px; }
  .sub { margin-top: 5px; color: #bdd2e6; font-size: 16.5px; font-weight: 500; }
  .grid {
    flex: 1; display: grid; grid-template-columns: repeat(3, 1fr); grid-template-rows: repeat(3, 1fr);
    gap: 11px 13px; margin-top: 13px;
  }
  .strat {
    display: flex; flex-direction: column; justify-content: center; gap: 6px;
    padding: 12px 15px; border-radius: 10px;
    border: 1px solid rgba(102, 192, 244, 0.24);
    background: linear-gradient(180deg, rgba(24, 38, 54, 0.94), rgba(15, 24, 35, 0.94));
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.28);
  }
  .strat-head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .strat-name-wrap { display: flex; flex-direction: column; gap: 1px; min-width: 0; }
  .strat-name { color: #ffffff; font-size: 18px; font-weight: 800; letter-spacing: -0.01em; line-height: 1.15; }
  .strat-was { color: #8da9c2; font-size: 12px; font-weight: 600; white-space: nowrap; }
  .strat-tag {
    flex: none; padding: 3px 9px; border-radius: 999px; font-size: 11.5px; font-weight: 800;
    letter-spacing: 0.05em; text-transform: uppercase;
    background: rgba(16, 26, 38, 0.9); border: 1.5px solid var(--c); color: var(--c);
  }
  .strat-desc { color: #cbdced; font-size: 14px; line-height: 1.38; }
  .modes {
    margin: 13px 0 12px; display: grid; grid-template-columns: repeat(3, 1fr); gap: 13px;
  }
  .mode {
    padding: 11px 14px; border-radius: 9px;
    border: 1px solid rgba(215, 182, 106, 0.32);
    background: rgba(24, 34, 48, 0.86); color: #cde0f2; font-size: 13.8px; line-height: 1.36;
  }
  .mode b { color: #f6e1a2; display: block; font-size: 14.5px; margin-bottom: 3px; }
"""
    former_names = {
        "RunUpTheScore": "ScoreToSettle",
        "HammerTime": "ProdMaxxer",
        "CultureShock": "TouristTrap",
        "LeapOfFaith": "HolyRoller",
        "MoonshotFactory": "MoonshotMaven",
    }
    cards = []
    for name, role, color, desc in STRATEGIES:
        was = former_names.get(name)
        was_html = f'<span class="strat-was">(was {html.escape(was)})</span>' if was else ""
        cards.append(
            f'<div class="strat" style="--c:{color}">'
            f'<div class="strat-head"><span class="strat-name-wrap"><span class="strat-name">{html.escape(name)}</span>{was_html}</span>'
            f'<span class="strat-tag">{html.escape(role)}</span></div>'
            f'<div class="strat-desc">{html.escape(desc)}</div>'
            "</div>"
        )
    body = f"""
  <div style="display:flex; flex-direction:column; flex:1;">
    <div class="top">
      <div>
        <div class="eyebrow">CIVVIS AI fix · 9 Built-In AI Strategies</div>
        <h1>Every Opponent Follows a Real Victory Plan</h1>
      </div>
      <div class="brand-pill">CIVVIS<span>.ai</span></div>
    </div>
    <p class="sub">Zero-cheat victory strategies tested in CIVVIS's simulator &amp; real Civ VI — pick a mix or one strategy under Choose AI (kept on reload).</p>
    <div class="grid">
      {''.join(cards)}
    </div>
    <div class="modes">
      <div class="mode"><b>CIVVIS - civvis.ai lineup (default)</b>Mixes top-rated strategies proven beating Lv 8 Deity with zero AI bonuses.</div>
      <div class="mode"><b>CIVVIS - Mixed AI Strategies</b>Different victory goals: Science, Culture, Religion, Diplomacy, Domination, and Score.</div>
      <div class="mode"><b>CIVVIS + Firaxis</b>Alternates CIVVIS and stock Firaxis AI on one map to compare head-to-head.</div>
    </div>
  </div>
  <div class="footer">
    <span><b>Independent bonuses:</b> Lv 4 (Prince) - No bonuses up to Lv 10 (Deity+2) in Advanced Setup</span>
    <span class="url">Live Elo Leaderboard &amp; Win Analytics → civvis.ai/charts/elo-rankings</span>
  </div>
"""
    return _wrap("CIVVIS AI fix — 9 distinct strategies", css, body)


def _data_uri(rel_path: str) -> str:
    raw = (ROOT / rel_path).read_bytes()
    return "data:image/webp;base64," + base64.b64encode(raw).decode("ascii")


def card_real_and_simulator() -> str:
    css = """
  .sub { margin-top: 6px; color: #bdd2e6; font-size: 17px; font-weight: 500; }
  .pair {
    display: grid; grid-template-columns: repeat(2, 1fr); gap: 20px;
    margin: 14px 0 12px;
  }
  .panel {
    display: flex; flex-direction: column; overflow: hidden;
    border: 1px solid rgba(215, 182, 106, 0.42); border-radius: 12px;
    background: linear-gradient(180deg, #102234 0%, #0d1825 100%);
    box-shadow: 0 12px 28px rgba(0, 0, 0, 0.38);
  }
  .panel.is-sim { border-color: rgba(102, 192, 244, 0.46); }
  .panel-head {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 10px 16px; border-bottom: 1px solid rgba(215, 182, 106, 0.24);
    background: linear-gradient(180deg, rgba(215, 182, 106, 0.14), rgba(14, 24, 37, 0.85));
  }
  .panel.is-sim .panel-head {
    border-bottom-color: rgba(102, 192, 244, 0.26);
    background: linear-gradient(180deg, rgba(102, 192, 244, 0.16), rgba(14, 24, 37, 0.85));
  }
  .panel-title { color: #f6e1a2; font-size: 16px; font-weight: 800; letter-spacing: 0.06em; text-transform: uppercase; }
  .panel.is-sim .panel-title { color: #91d8ff; }
  .panel-tag {
    padding: 3px 10px; border-radius: 999px; font-size: 12.5px; font-weight: 800;
    background: rgba(14, 26, 40, 0.9); border: 1px solid rgba(215, 182, 106, 0.4); color: #f6e4ac;
  }
  .panel.is-sim .panel-tag { border-color: rgba(102, 192, 244, 0.45); color: #bfe6ff; }
  .shot-wrap {
    position: relative; height: 350px; overflow: hidden; background: #070d14;
  }
  .shot-wrap img {
    display: block; width: 100%; height: 100%; object-fit: cover; object-position: center top;
  }
  .panel-cap {
    padding: 12px 16px; border-top: 1px solid rgba(102, 192, 244, 0.16);
    background: rgba(9, 17, 26, 0.9); color: #d6e4f2; font-size: 14.5px; line-height: 1.4;
  }
  .panel-cap b { color: #ffffff; }
"""
    civ6_img = _data_uri("beta/assets/firaxis-civ6.webp")
    sim_img = _data_uri("beta/assets/civvis-sim.webp")
    body = f"""
  <div style="display:flex; flex-direction:column; flex:1;">
    <div class="top">
      <div>
        <div class="eyebrow">CIVVIS AI fix · Open-Source Simulator &amp; Live Benchmarks</div>
        <h1>Tested in the CIVVIS Simulator — Verified in Real Civ VI</h1>
        <p class="sub">Millions of fast simulator games build the AI; real Civilization VI matches prove it beats Lv 8 Deity with zero AI bonuses.</p>
      </div>
      <div class="brand-pill">CIVVIS<span>.ai</span></div>
    </div>
    <div class="pair">
      <div class="panel">
        <div class="panel-head">
          <span class="panel-title">1. Verified in Real Civ VI</span>
          <span class="panel-tag">Beats Lv 8 Deity (0% Bonuses)</span>
        </div>
        <div class="shot-wrap"><img src="{civ6_img}" alt="Civilization VI match"></div>
        <div class="panel-cap"><b>Zero-bonus CIVVIS beats Firaxis Lv 8 Deity &amp; all known Civ AI mods</b> (RomanHoliday’s AI Rework / RHAI, Real Strategy, AI+). Live ratings at <b>civvis.ai/charts/elo-rankings</b>.</div>
      </div>
      <div class="panel is-sim">
        <div class="panel-head">
          <span class="panel-title">2. Try Live in Browser</span>
          <span class="panel-tag">Nothing to Install</span>
        </div>
        <div class="shot-wrap"><img src="{sim_img}" alt="CIVVIS browser simulator"></div>
        <div class="panel-cap"><b>Watch 6 AI civs battle in seconds</b> (nothing to install), inspect turn-by-turn decisions, or rewind &amp; branch timelines in the <b>AI Debugger</b> at <b>civvis.ai</b>.</div>
      </div>
    </div>
  </div>
  <div class="footer">
    <span><b>100% Free &amp; Open Source (MIT)</b> · No account, subscription, or API key required</span>
    <span class="url">Watch live simulator &amp; read the code → civvis.ai</span>
  </div>
"""
    return _wrap("CIVVIS AI fix — Real Civ VI and live browser simulator", css, body)


def card_in_game_tools() -> str:
    css = """
  .sub { margin-top: 4px; color: #bdd2e6; font-size: 16.5px; font-weight: 500; }
  .grid {
    display: grid; grid-template-columns: repeat(2, 1fr); grid-template-rows: repeat(2, 1fr);
    gap: 11px 14px; margin: 11px 0 9px; flex: 1; min-height: 0;
  }
  .panel {
    display: flex; flex-direction: column; overflow: hidden; min-height: 0;
    border: 1px solid rgba(215, 182, 106, 0.4); border-radius: 11px;
    background: linear-gradient(180deg, #102234 0%, #0d1825 100%);
    box-shadow: 0 10px 24px rgba(0, 0, 0, 0.36);
  }
  .panel-head {
    display: flex; align-items: center; justify-content: space-between; gap: 10px;
    padding: 7px 14px; border-bottom: 1px solid rgba(215, 182, 106, 0.28);
    background: linear-gradient(180deg, rgba(215, 182, 106, 0.16), rgba(14, 24, 37, 0.85));
  }
  .panel-title { color: #f6e1a2; font-size: 14.5px; font-weight: 800; letter-spacing: 0.05em; text-transform: uppercase; }
  .panel-tag {
    padding: 2px 9px; border-radius: 999px;
    border: 1px solid rgba(102, 192, 244, 0.36); background: rgba(20, 44, 68, 0.85);
    color: #9ed9ff; font-size: 11.5px; font-weight: 700; white-space: nowrap;
  }
  .panel-body {
    flex: 1; display: flex; flex-direction: column; justify-content: center; gap: 5px;
    padding: 8px 14px; min-height: 0;
  }
  .panel-cap {
    padding: 6px 14px 7px; border-top: 1px solid rgba(102, 192, 244, 0.14);
    background: rgba(9, 17, 26, 0.88); color: #cde0f2; font-size: 12.5px; line-height: 1.32;
  }
  .panel-cap b { color: #ffffff; }
  .ribbon-wrap { display: flex; align-items: center; gap: 12px; }
  .portraits { display: flex; flex-direction: column; gap: 5px; }
  .portrait {
    display: flex; align-items: center; gap: 8px; padding: 5px 10px;
    border: 1px solid rgba(102, 192, 244, 0.22); border-radius: 8px;
    background: rgba(16, 28, 43, 0.85); color: #9db6cc; font-size: 13px; font-weight: 700;
  }
  .portrait.is-hover {
    border: 2px solid #e8c97a; background: rgba(31, 53, 78, 0.96); color: #ffffff;
    box-shadow: 0 0 12px rgba(215, 182, 106, 0.22);
  }
  .crest {
    display: grid; place-items: center; width: 22px; height: 22px; border-radius: 50%;
    font-size: 11.5px; font-weight: 800; color: #fff; background: #2c4a66;
  }
  .portrait.is-hover .crest { background: linear-gradient(135deg, #8b1e2b, #d7b66a); color: #16100a; }
  .tooltip {
    flex: 1; padding: 8px 12px; border-radius: 8px;
    border: 1px solid rgba(215, 182, 106, 0.65); background: #0c1723;
    box-shadow: 0 8px 20px rgba(0, 0, 0, 0.45);
  }
  .tooltip-name { color: #ffffff; font-size: 14.5px; font-weight: 800; }
  .tooltip-ai { margin-top: 3px; color: #f6e1a2; font-size: 13.5px; font-weight: 700; }
  .tooltip-meta { margin-top: 3px; color: #95b0c7; font-size: 11.5px; }
  .alert {
    display: flex; align-items: center; justify-content: space-between; gap: 8px;
    padding: 5px 10px; border-radius: 7px;
    border: 1px solid rgba(102, 192, 244, 0.2); background: rgba(15, 28, 42, 0.88);
    font-size: 13px; color: #e2eef9;
  }
  .alert-left { display: flex; align-items: center; gap: 7px; min-width: 0; }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .dot.is-sci { background: #5fa8ff; }
  .dot.is-rel { background: #e8c97a; }
  .dot.is-dip { background: #4fd1b5; }
  .alert b { color: #ffffff; font-weight: 800; }
  .alert-jump { color: #7ac9f7; font-size: 11.5px; font-weight: 700; white-space: nowrap; }
  .elo-top {
    display: flex; align-items: baseline; justify-content: space-between; gap: 10px;
    padding: 0 2px 1px;
  }
  .elo-score { color: #f6e1a2; font-size: 16.5px; font-weight: 800; }
  .elo-pace { color: #84ddd0; font-size: 12.5px; font-weight: 700; }
  table.elo-tbl {
    width: 100%; border-collapse: collapse; font-size: 12.5px; font-variant-numeric: tabular-nums;
    border: 1px solid rgba(102, 192, 244, 0.22); border-radius: 7px; overflow: hidden;
    background: rgba(13, 25, 38, 0.9);
  }
  .elo-tbl th, .elo-tbl td {
    padding: 3px 9px; text-align: right; border-bottom: 1px solid rgba(102, 192, 244, 0.12);
  }
  .elo-tbl tr:last-child td { border-bottom: 0; }
  .elo-tbl th { color: #9ab3c8; font-size: 11px; font-weight: 800; letter-spacing: 0.06em; background: rgba(23, 47, 63, 0.85); }
  .elo-tbl th:first-child, .elo-tbl td:first-child { text-align: left; }
  .elo-tbl td { color: #d3e2f0; }
  .elo-tbl th.is-you, .elo-tbl td.is-you { background: rgba(35, 67, 79, 0.72); color: #f6e1a2; font-weight: 800; }
  .qol {
    display: flex; align-items: flex-start; gap: 8px;
    padding: 4.5px 9px; border-radius: 7px;
    border: 1px solid rgba(102, 192, 244, 0.18); background: rgba(15, 28, 42, 0.84);
    font-size: 12.5px; line-height: 1.3; color: #cde0f2;
  }
  .qol-mark { color: #6ee0a5; font-weight: 800; flex: none; }
  .qol b { color: #ffffff; }
"""
    body = """
  <div style="display:flex; flex-direction:column; flex:1;">
    <div class="top">
      <div>
        <div class="eyebrow">CIVVIS AI fix · Built-In Tools &amp; Quality of Life</div>
        <h1>What You Get Inside Every Single Player Match</h1>
        <p class="sub">Portrait strategy tooltips, early victory warnings, offline Your Elo, and smooth between-turns — normal Civ VI rules.</p>
      </div>
      <div class="brand-pill">CIVVIS<span>.ai</span></div>
    </div>
    <div class="grid">
      <div class="panel">
        <div class="panel-head">
          <span class="panel-title">1. Leader Portrait Hover</span>
          <span class="panel-tag">On by default</span>
        </div>
        <div class="panel-body">
          <div class="ribbon-wrap">
            <div class="portraits">
              <div class="portrait is-hover"><span class="crest">R</span><span>Rome</span></div>
              <div class="portrait"><span class="crest">F</span><span>France</span></div>
            </div>
            <div class="tooltip">
              <div class="tooltip-name">Trajan (Rome)</div>
              <div class="tooltip-ai">Lv 4 (Prince, no bonuses) CIVVIS MoonshotFactory</div>
              <div class="tooltip-meta">Hovered leader portrait · Top-right diplomacy ribbon</div>
            </div>
          </div>
        </div>
        <div class="panel-cap">Hover any met leader’s portrait to see their <b>CIVVIS strategy &amp; bonus tier</b> — or uncheck <b>Show CIVVIS strategies</b> to keep plans secret.</div>
      </div>

      <div class="panel">
        <div class="panel-head">
          <span class="panel-title">2. Built-In Victory Threat Alerts</span>
          <span class="panel-tag">Beyond Culture</span>
        </div>
        <div class="panel-body">
          <div class="alert"><span class="alert-left"><span class="dot is-sci"></span><span><b>Science:</b> Germany Needs One More Launch</span></span><span class="alert-jump">Click → Capital</span></div>
          <div class="alert"><span class="alert-left"><span class="dot is-rel"></span><span><b>Religion:</b> Spain Needs One More of Your Cities</span></span><span class="alert-jump">Click → City</span></div>
          <div class="alert"><span class="alert-left"><span class="dot is-dip"></span><span><b>Diplomacy:</b> Canada Has 16 of 20 Victory Points</span></span><span class="alert-jump">Click → Capital</span></div>
        </div>
        <div class="panel-cap">Stock Civ VI only warns about Culture Victory. Click any <b>CIVVIS alert</b> to jump straight to the decisive city or seen capital.</div>
      </div>

      <div class="panel">
        <div class="panel-head">
          <span class="panel-title">3. Offline Your Elo &amp; Victory Pace</span>
          <span class="panel-tag">Top-right · Reports</span>
        </div>
        <div class="panel-body">
          <div class="elo-top"><span class="elo-score">Your Elo · 1580</span><span class="elo-pace">Closest to Emperor · Win 1720 / Loss 1390</span></div>
          <table class="elo-tbl">
            <thead><tr><th>PACE</th><th class="is-you">YOU</th><th>PRINCE</th><th>DEITY</th></tr></thead>
            <tbody>
              <tr><td>Score</td><td class="is-you">412</td><td>339</td><td>606</td></tr>
              <tr><td>Science / turn</td><td class="is-you">94</td><td>57</td><td>145</td></tr>
              <tr><td>Culture / turn</td><td class="is-you">82</td><td>47</td><td>153</td></tr>
            </tbody>
          </table>
        </div>
        <div class="panel-cap">Open <b>Reports → Global</b> (top-right toolbar); also on <b>Escape pause &amp; Victory/Defeat screens</b> with live win/loss stakes — 100% offline.</div>
      </div>

      <div class="panel">
        <div class="panel-head">
          <span class="panel-title">4. Fair Trades &amp; Smooth Between-Turns</span>
          <span class="panel-tag">Zero Hidden Cheats</span>
        </div>
        <div class="panel-body">
          <div class="qol"><span class="qol-mark">✓</span><span><b>Fair deals &amp; diplomacy:</b> Quick Deals compatible; no exploitative free gifts; pushes back on runaway leaders.</span></div>
          <div class="qol"><span class="qol-mark">✓</span><span><b>Smooth, quiet between-turns:</b> Pan, zoom, or inspect cities while AI plans — almost always without map flashes or unit sounds.</span></div>
          <div class="qol"><span class="qol-mark">✓</span><span><b>Advanced Setup options:</b> Faster CIVVIS turns · Hide HUD between turns · CIVVIS last sightings.</span></div>
        </div>
        <div class="panel-cap">Normal Civ VI rules, full fog of war, zero hidden cheats — <b>Civ VI validates every move</b> and base game files stay untouched.</div>
      </div>
    </div>
  </div>
  <div class="footer">
    <span><b>100% Offline Inside Civ VI</b> · No telemetry, account, or API key required</span>
    <span class="url">Full setup guide, playbooks &amp; FAQ → civvis.ai/steam-mod-civvis-ai-fix</span>
  </div>
"""
    return _wrap("CIVVIS AI fix — Built-in tools, victory alerts, and Your Elo", css, body)


def card_independent_bonuses() -> str:
    css = """
  .sub { margin-top: 5px; color: #bdd2e6; font-size: 16.5px; font-weight: 500; }
  .sub b { color: #ffffff; }
  .badges { display: flex; gap: 10px; margin-top: 11px; }
  .badge {
    padding: 6px 12px; border-radius: 8px;
    border: 1px solid rgba(102, 192, 244, 0.34);
    background: rgba(20, 42, 64, 0.78);
    color: #e4f1fc; font-size: 14px; font-weight: 700;
  }
  .badge.is-green {
    border-color: rgba(110, 219, 159, 0.44);
    background: rgba(18, 56, 42, 0.76); color: #9cf0c0;
  }
  .badge.is-gold {
    border-color: rgba(215, 182, 106, 0.48);
    background: rgba(54, 44, 20, 0.68); color: #fce8b3;
  }
  table {
    width: 100%; border-collapse: separate; border-spacing: 0; margin-top: 12px;
    border: 1px solid rgba(102, 192, 244, 0.28); border-radius: 11px; overflow: hidden;
    background: rgba(14, 23, 35, 0.94);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.34);
  }
  th, td {
    padding: 10.5px 13px; text-align: left; font-size: 14.5px; line-height: 1.24;
    border-bottom: 1px solid rgba(102, 192, 244, 0.13);
    font-variant-numeric: tabular-nums;
  }
  tr:last-child td { border-bottom: 0; }
  th {
    padding: 10px 13px; background: rgba(24, 38, 56, 0.96); color: #9eb7cf;
    font-size: 12.5px; font-weight: 800; letter-spacing: 0.08em; text-transform: uppercase;
  }
  th.num, td.num { text-align: right; white-space: nowrap; }
  td:first-child { width: 29%; color: #eaf2fa; font-weight: 700; white-space: nowrap; }
  td:nth-child(2) { width: 13%; color: #cfe0f0; }
  td:nth-child(3) { width: 11%; color: #cfe0f0; }
  td:nth-child(4) { width: 8.5%; color: #cfe0f0; }
  td:nth-child(5) { width: 8.5%; color: #cfe0f0; }
  td:nth-child(6) { width: 30%; color: #b8cde0; white-space: nowrap; }
  tr.is-fair td {
    background: rgba(22, 68, 49, 0.52);
    color: #dffbeb; border-bottom-color: rgba(110, 219, 159, 0.25);
  }
  tr.is-fair td:first-child { color: #ffffff; }
  tr.is-fair td.num b { color: #9cf0c0; font-weight: 800; }
  tr.is-stock td { background: rgba(20, 31, 45, 0.72); color: #9db4ca; font-weight: 500; }
  tr.is-deity td { background: rgba(26, 52, 80, 0.44); color: #eaf3fc; }
  tr.is-beyond td {
    background: rgba(58, 46, 18, 0.44);
    color: #faecc4;
  }
  tr.is-beyond td:first-child { color: #fff5d6; }
  .footer .url { white-space: nowrap; }
  .tag {
    display: inline-block; margin-left: 7px; padding: 2px 7px; border-radius: 999px;
    border: 1px solid rgba(154, 178, 201, 0.36); background: rgba(14, 24, 36, 0.85);
    color: #adc3d8; font-size: 10.5px; font-weight: 800; letter-spacing: 0.06em;
    vertical-align: 1px;
  }
  .tag.is-fair { border-color: rgba(110, 219, 159, 0.65); background: rgba(16, 58, 42, 0.9); color: #9cf0c0; }
  .tag.is-blue { border-color: rgba(102, 192, 244, 0.55); background: rgba(18, 46, 72, 0.9); color: #a9d9fb; }
  .tag.is-gold { border-color: rgba(232, 201, 122, 0.65); background: rgba(62, 48, 18, 0.9); color: #fce8b3; }
  .why-bar {
    margin-top: 14px; padding: 11px 16px; border-radius: 9px;
    border: 1px solid rgba(110, 219, 159, 0.34); border-left: 4px solid #63d69b;
    background: rgba(16, 46, 36, 0.78); color: #d5f5e5; font-size: 14.5px; line-height: 1.38;
  }
  .why-bar b { color: #ffffff; }
"""
    body = """
  <div>
    <div class="top">
      <div>
        <div class="eyebrow">CIVVIS AI fix · Independent AI Handicaps</div>
        <h1>Control AI Bonuses Separately — Zero Cheats to Deity+2</h1>
        <p class="sub"><b>Advanced Setup → CIVVIS bonuses</b> sets AI bonuses separately from your game difficulty (default: <b>Match game difficulty</b>).</p>
      </div>
      <div class="brand-pill">CIVVIS<span>.ai</span></div>
    </div>
    <div class="badges">
      <div class="badge is-green">✓ Best first-game pick · 0% fair play even on Deity</div>
      <div class="badge">✓ Normal Civ VI rules · Human, city-states &amp; stock AI untouched</div>
      <div class="badge is-gold">✓ Two extra tiers past Deity (Lv 9 &amp; Lv 10)</div>
    </div>
    <table>
      <thead>
        <tr>
          <th>CIVVIS bonuses option</th>
          <th class="num">Sci / Cul / Faith</th>
          <th class="num">Prod / Gold</th>
          <th class="num">Unit XP</th>
          <th class="num">Combat</th>
          <th>Extra starting units &amp; notes</th>
        </tr>
      </thead>
      <tbody>
        <tr class="is-fair">
          <td>Lv 4 (Prince) - No bonuses<span class="tag is-fair">FAIR PLAY</span></td>
          <td class="num"><b>0%</b></td>
          <td class="num"><b>0%</b></td>
          <td class="num"><b>0%</b></td>
          <td class="num"><b>+0</b></td>
          <td><b>None</b> — removes built-in Prince AI yields</td>
        </tr>
        <tr class="is-stock">
          <td>Prince with Firaxis bonuses<span class="tag">STOCK PRINCE</span></td>
          <td class="num">+8%</td>
          <td class="num">+20%</td>
          <td class="num">+10%</td>
          <td class="num">+0</td>
          <td>None (stock Civ VI Prince AI package)</td>
        </tr>
        <tr>
          <td>Lv 5 (King)</td>
          <td class="num">+16%</td>
          <td class="num">+40%</td>
          <td class="num">+20%</td>
          <td class="num">+1</td>
          <td>+1 military unit, +1 Builder</td>
        </tr>
        <tr>
          <td>Lv 6 (Emperor)</td>
          <td class="num">+24%</td>
          <td class="num">+60%</td>
          <td class="num">+30%</td>
          <td class="num">+2</td>
          <td>+2 military, +1 Builder, +1 Settler</td>
        </tr>
        <tr>
          <td>Lv 7 (Immortal)</td>
          <td class="num">+32%</td>
          <td class="num">+80%</td>
          <td class="num">+40%</td>
          <td class="num">+3</td>
          <td>+3 military, +2 Builders, +1 Settler</td>
        </tr>
        <tr class="is-deity">
          <td>Lv 8 (Deity)<span class="tag is-blue">DEITY</span></td>
          <td class="num">+40%</td>
          <td class="num">+100%</td>
          <td class="num">+50%</td>
          <td class="num">+4</td>
          <td>+4 military, +2 Builders, +2 Settlers</td>
        </tr>
        <tr class="is-beyond">
          <td>Lv 9 (Deity+1)<span class="tag is-gold">BEYOND</span></td>
          <td class="num">+48%</td>
          <td class="num">+120%</td>
          <td class="num">+60%</td>
          <td class="num">+5</td>
          <td>+5 military, +3 Builders, +2 Settlers</td>
        </tr>
        <tr class="is-beyond">
          <td>Lv 10 (Deity+2)<span class="tag is-gold">MAX</span></td>
          <td class="num">+56%</td>
          <td class="num">+140%</td>
          <td class="num">+70%</td>
          <td class="num">+6</td>
          <td>+6 military, +3 Builders, +3 Settlers</td>
        </tr>
      </tbody>
    </table>
    <div class="why-bar">
      <b>Why start at 0% bonuses?</b> Stock Deity relies on extra Settlers &amp; yield cheats — <b>CIVVIS wins on strategy alone</b>, proven beating Lv 8 Deity with 0% bonuses.
    </div>
  </div>
  <div class="footer">
    <span><b>First time?</b> Try <b>Lv 4 (Prince) - No bonuses</b> first (even if you beat Deity), then step up · Lv 1–3 also 0%</span>
    <span class="url">Compare Elo → civvis.ai/charts/elo-rankings</span>
  </div>
"""
    return _wrap("CIVVIS AI fix — Control AI bonuses independently (Zero Cheats to Deity+2)", css, body)


def cards_html() -> dict[str, str]:
    return {
        "01-how-civvis-works.jpg": card_how_it_works(),
        "02-three-step-setup.jpg": card_three_step_setup(),
        "03-eight-strategies.jpg": card_eight_strategies(),
        "04-real-civ6-and-simulator.jpg": card_real_and_simulator(),
        "05-in-game-tools-and-alerts.jpg": card_in_game_tools(),
        "06-independent-ai-bonuses.jpg": card_independent_bonuses(),
    }


def render_all(out_dir: Path = OUT_DIR) -> dict[str, int]:
    sys.path.insert(0, str(ROOT / "beta"))
    import pages_draw_test as pdt  # noqa: E402

    out_dir.mkdir(parents=True, exist_ok=True)
    sizes: dict[str, int] = {}
    dev, close = pdt._Chrome.shared().page()
    try:
        dev.call("Emulation.setDeviceMetricsOverride", {
            "width": WIDTH, "height": HEIGHT,
            "deviceScaleFactor": 1, "mobile": False,
        })
        with tempfile.TemporaryDirectory(prefix="civvis-gallery-") as tmp:
            for filename, markup in cards_html().items():
                html_path = Path(tmp) / f"{filename}.html"
                html_path.write_text(markup, encoding="utf-8")
                pdt.opened(dev, html_path.as_uri(), WIDTH, False)
                dev.call("Emulation.setDeviceMetricsOverride", {
                    "width": WIDTH, "height": HEIGHT,
                    "deviceScaleFactor": 1, "mobile": False,
                })
                dev.evaluate("new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
                metrics = dev.evaluate("""(() => {
                    const foot = document.querySelector(".footer").getBoundingClientRect();
                    return {
                        sw: document.documentElement.scrollWidth,
                        sh: document.documentElement.scrollHeight,
                        footBottom: Math.round(foot.bottom),
                        footRight: Math.round(foot.right),
                    };
                })()""")
                if metrics["sw"] > WIDTH or metrics["sh"] > HEIGHT or metrics["footBottom"] > HEIGHT - 20:
                    raise RuntimeError(f"{filename} overflowed safe frame {WIDTH}x{HEIGHT}: {metrics}")
                data = base64.b64decode(dev.call(
                    "Page.captureScreenshot", {"format": "jpeg", "quality": 92}
                )["data"])
                if len(data) > MAX_BYTES:
                    raise RuntimeError(f"{filename} is {len(data)} bytes (> {MAX_BYTES})")
                (out_dir / filename).write_bytes(data)
                sizes[filename] = len(data)
    finally:
        close()
    return sizes


def main() -> int:
    sizes = render_all()
    for name, nbytes in sizes.items():
        print(f"wrote docs/workshop_gallery/{name} ({nbytes:,} bytes)")
    battle_card = ROOT / "beta" / "assets" / "battle-civ6-card.jpg"
    battle_card.write_bytes((OUT_DIR / "01-how-civvis-works.jpg").read_bytes())
    print(f"synced beta/assets/{battle_card.name} ({battle_card.stat().st_size:,} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
