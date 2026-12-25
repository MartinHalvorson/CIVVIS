"""Deal shuffled difficulty blocks and advance only on a verified native result.

The climb process owns this small cursor for a batch. It reserves the next
slot before starting Civ VI, so a failed start or a restart cannot silently
skip a scarce difficulty. A resumed game can fill the slot exactly once.
"""

from __future__ import annotations

import collections
import hashlib
import json
import math
import os
import random
import re
import tempfile
from pathlib import Path


DEITY = "DIFFICULTY_DEITY"


def block_weights(mix: list[tuple[str, float]]) -> tuple[tuple[str, int], ...]:
    """Reduce a whole-number ratio to the smallest exact block, at most 256."""
    if any(not math.isfinite(weight) or weight < 0 or weight != int(weight)
           for _, weight in mix):
        raise ValueError("shuffled difficulty blocks need whole-number weights")
    weights: collections.Counter[str] = collections.Counter()
    for name, weight in mix:
        if weight:
            weights[name] += int(weight)
    if not weights:
        raise ValueError("a difficulty block needs a positive weight")
    divisor = math.gcd(*weights.values())
    reduced = tuple(sorted((name, weight // divisor) for name, weight in weights.items()))
    if sum(weight for _, weight in reduced) > 256:
        raise ValueError("the smallest exact difficulty block exceeds 256 games")
    return reduced


def _object(path: Path) -> dict:
    try:
        value = json.loads(path.read_text(encoding="utf-8"))
    except (FileNotFoundError, ValueError):
        return {}
    return value if isinstance(value, dict) else {}


def _native_seat(seat, tag: str, wanted: dict) -> bool:
    if (not isinstance(seat, dict) or seat.get("ctx") != "agent" or seat.get("run") != tag
            or seat.get("kind") != "seat"):
        return False
    for key, value in wanted.items():
        if key == "victories":
            switches = seat.get(key)
            if not isinstance(switches, dict) or any(switches.get(k) is not v for k, v in value.items()):
                return False
        elif key not in seat or type(seat[key]) is not type(value) or seat[key] != value:
            return False
    return True


def _native_result(record: dict, tag: str, wanted: dict) -> bool:
    result = record.get("outcome")
    # A game off the record (AI bonuses for our seat, ai_bonuses.py) fills no slot.
    if record.get("diagnostic"):
        return False
    if (not _native_seat(record.get("seat"), tag, wanted) or not isinstance(result, dict)
            or result.get("ctx") != "agent" or result.get("run") != tag):
        return False
    if result.get("kind") == "defeat":
        return result.get("ours") is True and type(result.get("turn")) is int
    victory = result.get("victory_type")
    switches = wanted.get("victories", {})
    return (result.get("kind") == "victory" and type(result.get("won")) is bool
            and type(result.get("turns_played")) is int and result["turns_played"] > 0
            and isinstance(victory, str) and victory.startswith("VICTORY_")
            and (not switches or switches.get(victory.removeprefix("VICTORY_").lower()) is True))


class DifficultyBlocks:
    """An atomic host-local cursor bound to the tournament and requested seat."""

    def __init__(self, runs: Path, prefix: str, weights: tuple[tuple[str, int], ...],
                 seat: dict, rng=None, *, deity_leaders: tuple[str, ...] = (),
                 block_leaders: tuple[str, ...] = ()):
        self.runs = runs
        self.prefix = prefix
        self.seat = seat
        self.rng = random.SystemRandom() if rng is None else rng
        self.slots = [name for name, weight in weights for _ in range(weight)]
        self.deity_leaders = deity_leaders
        self.block_leaders = block_leaders
        self.leader_offsets = {level: index for index, level in enumerate(sorted(set(self.slots)))}
        # Leader rosters decorate a reservation. Changing either roster does
        # not start another cursor or invalidate the completed part of a block.
        config = json.dumps([prefix, weights, seat], sort_keys=True).encode()
        key = hashlib.sha256(config).hexdigest()[:24]
        self.directory = runs / ".difficulty-blocks"
        self.path = self.directory / f"{key}.json"
        self.state: dict = {}

    def __enter__(self):
        import fcntl
        self.directory.mkdir(parents=True, exist_ok=True)
        self.lock = (self.directory / "owner.lock").open("a")
        try:
            fcntl.flock(self.lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            try:
                self.state = json.loads(self.path.read_text(encoding="utf-8"))
            except FileNotFoundError:
                self.state = {"block": 0, "cursor": len(self.slots), "pending": None,
                              "order": list(self.slots), "last_verified": None}
            self._validate()
        except BaseException:
            self.lock.close()
            raise
        return self

    def __exit__(self, *_):
        self.lock.close()

    def _root_tag(self, tag) -> bool:
        return bool(isinstance(tag, str) and re.fullmatch(
            re.escape(self.prefix) + r"\d{8}T\d{6}Z", tag))

    def _validate(self) -> None:
        state = self.state
        if (not isinstance(state, dict) or type(state.get("block")) is not int
                or state["block"] < 0 or type(state.get("cursor")) is not int
                or not 0 <= state["cursor"] <= len(self.slots)
                or not isinstance(state.get("order"), list)
                or not all(isinstance(name, str) for name in state["order"])
                or sorted(state["order"]) != sorted(self.slots)
                or (state.get("pending") is not None and (
                    not self._root_tag(state["pending"]) or state["cursor"] == len(self.slots)))):
            raise ValueError(f"invalid difficulty block cursor at {self.path}")
        leader = state.get("pending_leader")
        if leader is not None and (
            not isinstance(leader, str)
            or not re.fullmatch(r"LEADER_[A-Z0-9_]+", leader)
            or state.get("pending") is None
        ):
            raise ValueError(f"invalid block leader reservation at {self.path}")

    def _save(self) -> None:
        temporary = None
        try:
            with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=self.directory,
                                             prefix=".cursor-", delete=False) as handle:
                temporary = Path(handle.name)
                json.dump(self.state, handle, sort_keys=True)
                handle.write("\n")
                handle.flush()
                os.fsync(handle.fileno())
            os.replace(temporary, self.path)
        finally:
            if temporary is not None:
                temporary.unlink(missing_ok=True)

    def _continuation(self, root: str, segment: str) -> bool:
        if not re.fullmatch(re.escape(root) + r"-cont[1-9]\d*", segment):
            return False
        chain = _object(self.runs / segment / "recovery-chain.json")
        return (chain.get("schema") == 1 and chain.get("source") == "civ6_civvis_climb"
                and chain.get("root") == root and chain.get("current") == segment)

    def _duel_opening_matches(self, tag: str, resumed: dict, wanted: dict) -> bool:
        # A save reports its *living* majors. A three-player opening can look
        # like a duel after an elimination, even with genuine climb ancestry.
        # Use the local opening receipt the climb saves before its first reload.
        leader = resumed.get("leader")
        if not isinstance(leader, str) or not leader or resumed.get("modes") != []:
            return False
        opening = _object(self.runs / tag / "summary.json").get("seat")
        return (_native_seat(opening, tag, {**wanted, "leader": leader, "modes": []})
                and all(type(opening.get(key)) is int and type(resumed.get(key)) is int
                        and opening[key] == resumed[key] for key in ("map_seed", "game_seed")))

    def settle(self, tag: str, segment: str, record: dict) -> bool:
        """Advance the reserved slot once, using the child’s native seat and outcome."""
        if self.state.get("pending") != tag:
            return False
        if segment != tag and not self._continuation(tag, segment):
            return False
        difficulty = self.state["order"][self.state["cursor"]]
        wanted = {**self.seat, "difficulty": difficulty}
        if leader := self.state.get("pending_leader"):
            wanted["leader"] = leader
        if not _native_result(record, segment, wanted):
            return False
        if (segment != tag and self.prefix == "civvis-t9-" and wanted.get("players") == 2
                and not self._duel_opening_matches(tag, record["seat"], wanted)):
            return False
        self.state["cursor"] += 1
        self.state["pending"] = None
        self.state.pop("pending_leader", None)
        self.state["last_verified"] = segment
        self._save()
        return True

    def reserve(self, tag: str) -> dict:
        """Recover a completed reservation, or retry its unfilled difficulty."""
        if not self._root_tag(tag) or (self.runs / tag).exists():
            raise ValueError(f"new difficulty reservation requires an unused {self.prefix} tag")
        previous = self.state.get("pending")
        if previous and previous != tag:
            segments = [self.runs / previous, *sorted(self.runs.glob(f"{previous}-cont*"))]
            for segment in segments:
                if self.settle(previous, segment.name, _object(segment / "summary.json")):
                    break
        if self.state["cursor"] == len(self.slots):
            order = list(self.slots)
            self.rng.shuffle(order)
            self.state.update(block=self.state["block"] + 1, cursor=0, order=order)
        cursor = self.state["cursor"]
        difficulty = self.state["order"][cursor]
        leader = self.state.get("pending_leader")
        deity_override = difficulty == DEITY and bool(self.deity_leaders)
        roster = self.deity_leaders if deity_override else self.block_leaders
        if leader is None and roster:
            # Advance each difficulty only on its own verified results.
            # Stagger the shared roster's start so rare difficulties do not
            # all spend a whole block with the same leader.
            offset = 0 if deity_override else self.leader_offsets[difficulty]
            index = ((self.state["block"] - 1) * self.slots.count(difficulty)
                     + self.state["order"][:cursor].count(difficulty) + offset)
            leader = roster[index % len(roster)]
            self.state["pending_leader"] = leader
        self.state["pending"] = tag
        self._save()
        result = {"id": self.path.stem, "block": self.state["block"], "slot": cursor + 1,
                  "slots": len(self.slots), "difficulty": difficulty}
        if leader is not None:
            result["leader"] = leader
        return result
