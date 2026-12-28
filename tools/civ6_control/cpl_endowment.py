"""Match turn-one Firaxis treasuries and military counts to an imported board."""

import csv
import hashlib
import io
from pathlib import Path

from .cpl_draft import CIVILIZATIONS

HEADER = ("Game Turn,Player,Num Cities,Population,Techs,Civics,Land Units,corps,Armies,Naval Units,"
          "TILES: Owned,Improved,BALANCE: Gold,Faith,YIELDS: Science,Culture,Gold,Faith,Production,Food").split(",")


def compare(folder: Path, grid: dict, balances: list) -> dict:
    """Use the order of the verified grid, which can have gaps in native player IDs."""
    majors = [CIVILIZATIONS[leader] for leader in grid["leaders"]]
    minors = [name for _, name in grid["minor_seats"]]
    if len(majors) != 8 or len(minors) != 12:
        raise ValueError("expected eight major and twelve city-state seats")
    data = (folder / "Player_Stats.csv").read_bytes()
    reader = csv.reader(io.StringIO(data.decode("utf-8-sig"), newline=""), skipinitialspace=True)
    if next(reader, None) != HEADER:
        raise ValueError("unexpected Player_Stats header")
    first, second = [], []
    for row in reader:
        if row and row[0] == "1":
            first.append(row)
        elif row and row[0] == "2":
            second.append(row)
    if len(first) != 21 or any(len(row) != len(HEADER) for row in first):
        raise ValueError("incomplete or repeated turn-one records")
    if [r[1] for r in first] != majors + minors + ["CIVILIZATION_FREE_CITIES"]:
        raise ValueError("turn-one seat order differs from the approved opening")
    if len(second) != 21 or any(len(row) != len(HEADER) for row in second):
        raise ValueError("incomplete or repeated turn-two records")
    if [r[1] for r in second] != [r[1] for r in first] or any(
            row[2:4] != ["1", "1"] for row in second[8:20]):
        raise ValueError("turn-two city-state settlements differ from the opening")
    expected = []
    for seat, row in enumerate(first):
        # Before the first settlements the only nonzero counts are the
        # military land units and treasury. Free Cities receive neither.
        counts = ["0"] * (len(HEADER) - 2)
        if seat < 20:
            counts[HEADER.index("Land Units") - 2] = "1" if seat < 8 else "2"
            counts[HEADER.index("BALANCE: Gold") - 2] = "5"
        if row[2:] != counts:
            raise ValueError(f"unexpected host endowment in seat {seat}")
        if seat < 20:
            expected.append(dict(seat=seat, city_state=seat >= 8, gold=int(row[12]), faith=int(row[13]),
                                 cities=int(row[2]), settlers=1, land=int(row[6]), naval=int(row[9])))
    if balances != expected or any(type(r["city_state"]) is not bool or
                                   any(type(r[k]) not in (int, float) for k in r if k != "city_state")
                                   for r in balances):
        raise ValueError("simulator starting balances, settlers or military counts differ from the host")
    return dict(seats=len(expected), host_minor_cities_turn_two=12, stats_sha256=hashlib.sha256(data).hexdigest())
