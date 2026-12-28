"""Evidence of a no-bonus opening from a private Civ VI trial on Prince.

A zero on the handicap scale alone is ambiguous. Firaxis Prince and the
no-bonus choice both have level zero. Only the latter leaves the ordinary
and stock level properties unset while recording difficulty four.
"""
from pathlib import Path


# Installed only on the lab's simulated human. Observe the game's saved
# properties after opponents have played, independently of their planner.
OBSERVER = r"""
Events.LocalPlayerTurnBegin.Add(function()
    if Game.GetLocalPlayer() ~= 0 then return end
    local function off(id)
        local value = GameConfiguration.GetValue(id)
        return (value == false or value == 0) and "off" or tostring(value)
    end
    local function difficulty(id)
        local key = PlayerConfigurations[id]:GetHandicapTypeID()
        local row = GameInfo.Difficulties[key]
        if row then return row.DifficultyType end
        for item in GameInfo.Difficulties() do
            if item.Hash == key or DB.MakeHash(item.DifficultyType) == key then return item.DifficultyType end
        end
        return "unknown"
    end
    local prefix = "CIVVISLAB fair "..Game.GetCurrentGameTurn().." "
        ..tostring((GameConfiguration.GetValue("CIVVIS_BONUSES"))).." "
        ..tostring(GlobalParameters.CIVVIS_EXACT_OPENING).." "
        ..off("CIVVIS_OPEN_BOOK").." "..off("CIVVIS_SHOW_STRATEGIES").." "
    for id = 0, LAST_SEAT do
        local player = Players[id]
        local function saved(name) return tostring((player:GetProperty("CivvisHandicap"..name))) end
        Automation.Log(prefix..id.." "..difficulty(id).." "..saved("Difficulty").." "..saved("Level")
            .." "..saved("StockLevel").." "..saved("Partial").."\n")
    end
end)
"""


def verify(log: Path, players: int, first: int, last: int, *, reload: bool) -> dict:
    """Require each fresh grant or carried grant and the independent seat observations."""
    if first >= last or players < 2:
        raise ValueError("a no-bonus trial needs two rounds and at least one rival")
    rivals = set(range(1, players))
    loaded = False
    granted = set()
    observed = set()
    grant = "carried level=0" if reload else "applied level=0 attachments=0"
    with log.open(encoding="utf-8-sig", errors="replace") as records:
        for line in records:
            if line.rstrip() == "CIVVIS_HOTSEAT_HANDICAP seat=-1 loaded":
                loaded = True
                continue
            if line.startswith("CIVVIS_HOTSEAT_HANDICAP seat="):
                seat, _, receipt = line.strip().removeprefix("CIVVIS_HOTSEAT_HANDICAP seat=").partition(" ")
                if not seat.isdecimal() or int(seat) not in rivals or receipt != grant:
                    raise ValueError(f"unexpected handicap receipt for seat {seat}")
                granted.add(int(seat))
            if not line.startswith("CIVVISLAB fair "):
                continue
            fields = line.split()
            if len(fields) != 13 or not fields[2].isdecimal() or not fields[7].isdecimal():
                raise ValueError("invalid no-bonus observation")
            turn, seat = int(fields[2]), int(fields[7])
            if seat >= players or fields[3:7] != ["fair4", "1", "off", "off"] or fields[8] != "DIFFICULTY_PRINCE":
                raise ValueError(f"unexpected no-bonus settings on turn {turn}, seat {seat}")
            # On the very first human turn the AI's grant may still be pending.
            properties = fields[9:]
            pending = not reload and turn == first and properties == ["nil"] * 4
            if not pending and properties != ["4" if seat else "nil", "nil", "nil", "nil"]:
                raise ValueError(f"unexpected handicap properties on turn {turn}, seat {seat}")
            if first < turn <= last:
                observed.add((turn, seat))
    if not loaded:
        raise ValueError("missing handicap script load")
    if granted != rivals:
        raise ValueError(f"missing handicap receipts for seats {sorted(rivals - granted)}")
    if len(observed) != (last - first) * players:
        raise ValueError("missing no-bonus seat observations")
    return {"setting": "fair4", "difficulty": "prince", "rivals": sorted(granted),
            "status": "carried" if reload else "applied", "seat_observations": len(observed)}
