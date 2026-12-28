"""Generate or verify a private, uncast Premier League Season 6 draft.

The setting and order come from the sections Joining the lobby, Map Pool,
Bans, Draft, and Bans and picks of the October 2 rule set. See docs/CPL_DRAFT.md.
"""

from __future__ import annotations

import argparse
import json
from collections import Counter
from hashlib import sha256
from pathlib import Path

FORMAT = "cpl-premier-6-practice-1"
MAPS = ("lakes", "pangaea", "rich_highlands", "continents_islands", "east_west",
        "primordial", "rich_riverlands", "seven_seas", "tilted_axis")
TEAMS = (1, 2, 2, 1, 2, 1, 1, 2)
ORDER = tuple((int(team), step) for step, sequence in (
    ("ban", "1212121212"), ("pick", "1221"), ("ban", "212121"), ("pick", "2112")
) for team in sequence)
# DebugConfiguration.sqlite, Players:Expansion2_Players with BBG Expanded 2.1.
# Use configuration for the pool. Several gameplay rows only load on selection.
# StartBiasTerrains.TERRAIN_COAST includes Swahili (Suk_Al_Hasan_Civilizations.sql:105).
COASTAL = frozenset("LEADER_" + name for name in """
CVS_ANACAONA DIDO ELEANOR_ENGLAND ELIZABETH GITARJA HARALD_ALT HARDRADA HOJO JOAO_III
JOHN_CURTIN KUPE LIME_PHOE_AHIRAM LIME_THULE_DAVE PHILIP_II SUK_AL_HASAN TOKUGAWA VICTORIA
VICTORIA_ALT WILHELMINA
""".split())
LEADERS = COASTAL.union("LEADER_" + name for name in """
ABRAHAM_LINCOLN ALEXANDER AMANITORE AMBIORIX BARBAROSSA BASIL CATHERINE_DE_MEDICI
CHANDRAGUPTA CLEOPATRA CLEOPATRA_ALT CYRUS ELEANOR_FRANCE GANDHI GENGHIS_KHAN GILGAMESH
GORGO HAMMURABI JADWIGA JAYAVARMAN JFD_OLYMPIAS JFD_STANISLAW JULIUS_CAESAR KRISTINA
KUBLAI_KHAN_CHINA KUBLAI_KHAN_MONGOLIA LADY_SIX_SKY LADY_TRIEU LAURIER LAUTARO LIME_TEO_OWL
LL_TEKINICH_II LUDWIG MANSA_MUSA MATTHIAS_CORVINUS MENELIK MER_MARIA_THERESA MER_THEODORIC
MONTEZUMA MVEMBA NADER_SHAH NZINGA_MBANDE PACHACUTI PEDRO PERICLES PETER_GREAT POUNDMAKER
QIN QIN_ALT RAMSES ROBERT_THE_BRUCE SALADIN SALADIN_ALT SEJONG SEONDEOK SHAKA SIMON_BOLIVAR
SUK_TRISONG_DETSEN SUK_VERCINGETORIX_DLC SULEIMAN SULEIMAN_ALT SUNDIATA_KEITA TAMAR THEODORA
TOMYRIS TRAJAN T_ROOSEVELT WU_ZETIAN YONGLE
""".split())
MALI = {"LEADER_MANSA_MUSA", "LEADER_SUNDIATA_KEITA"}
